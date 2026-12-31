//! The one file with the log and the sign-ins.
//!
//! It is kept by Turso, which reads and writes the format of SQLite. One program has the file
//! open at a time, and a second one is refused. Whatever else wants something of it asks the
//! program that has it. No other tool may open the file meanwhile, `sqlite3` included: both
//! would write as if they were alone.

// Whether a request can move between threads is asked through all layers of the database.
#![recursion_limit = "256"]

pub mod commands;
mod copy;

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

pub use copy::{UNFINISHED, keep_name};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use turso::Connection;
pub use turso::{IntoParams, Row, Value};

/// How many can read or write at the same time. The others wait.
const CONNECTIONS: usize = 5;
/// How long somebody waits until he may write.
const TURN: Duration = Duration::from_secs(5);

#[derive(Debug, thiserror::Error)]
pub enum DatabaseError {
    #[error("another program has the database open")]
    InUse,
    #[error("there is no database {0}")]
    Missing(String),
    #[error("{0} exists already")]
    Exists(String),
    #[error("{0} is not a valid path for the database: it must be UTF-8")]
    Name(String),
    #[error("the copy is damaged: {0}")]
    Damaged(String),
    #[error("the database was made by a later version of the program")]
    Later,
    #[error(transparent)]
    Turso(turso::Error),
    #[error(transparent)]
    File(#[from] std::io::Error),
}

impl From<turso::Error> for DatabaseError {
    fn from(e: turso::Error) -> Self {
        // It has no kind of its own for this.
        if e.to_string().contains("locked by another process") {
            Self::InUse
        } else {
            Self::Turso(e)
        }
    }
}

/// What stands in a column of a row. The columns are counted from 0.
///
/// # Errors
///
/// When there is no such column, or it holds something else.
pub fn get<T: Column>(row: &Row, column: usize) -> Result<T> {
    let wrong = || turso::Error::ConversionFailure(format!("unexpected type in column {column}"));
    Ok(T::of(row.get_value(column)?).ok_or_else(wrong)?)
}

/// The kinds that the columns here have.
pub trait Column: Sized {
    fn of(value: Value) -> Option<Self>;
}

impl Column for i64 {
    fn of(value: Value) -> Option<Self> {
        match value {
            Value::Integer(number) => Some(number),
            _ => None,
        }
    }
}

impl Column for String {
    fn of(value: Value) -> Option<Self> {
        match value {
            Value::Text(text) => Some(text),
            _ => None,
        }
    }
}

impl<T: Column> Column for Option<T> {
    fn of(value: Value) -> Option<Self> {
        match value {
            Value::Null => Some(None),
            value => T::of(value).map(Some),
        }
    }
}

impl DatabaseError {
    /// Whether what was to be written breaks a rule of the tables. Then it does so again.
    #[must_use]
    pub fn breaks_a_rule(&self) -> bool {
        matches!(self, Self::Turso(turso::Error::Constraint(_)))
    }
}

type Result<T> = std::result::Result<T, DatabaseError>;

/// The open file. A clone is the same one.
#[derive(Clone)]
pub struct Database {
    file: turso::Database,
    idle: Arc<Mutex<Vec<Connection>>>,
    places: Arc<Semaphore>,
}

impl std::fmt::Debug for Database {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Database").finish_non_exhaustive()
    }
}

/// One connection. It is used again only after [`Self::done`]. Whoever drops it, because
/// something failed or nobody waits any more, closes it, and a transaction on it is undone.
struct Lent {
    connection: Connection,
    _place: OwnedSemaphorePermit,
}

impl Lent {
    async fn rows(&self, sql: &str, with: impl IntoParams) -> Result<Vec<Row>> {
        let mut rows = self
            .connection
            .prepare_cached(sql)
            .await?
            .query(with)
            .await?;
        let mut all = Vec::new();
        while let Some(row) = rows.next().await? {
            all.push(row);
        }
        Ok(all)
    }

    async fn change(&self, sql: &str, with: impl IntoParams) -> Result<u64> {
        let mut statement = self.connection.prepare_cached(sql).await?;
        Ok(statement.execute(with).await?)
    }

    fn done(self, database: &Database) {
        let mut idle = database.idle.lock().unwrap_or_else(PoisonError::into_inner);
        idle.push(self.connection);
    }
}

impl Database {
    /// Opens the file, and makes it if there is none.
    ///
    /// # Errors
    ///
    /// When another program has it open, or it is not a database.
    pub async fn open(place: &Path) -> Result<Self> {
        let name = place
            .to_str()
            .ok_or_else(|| DatabaseError::Name(place.display().to_string()))?;
        Self::named(name, CONNECTIONS).await
    }

    /// A database for tests, with one connection. It is gone with the last clone.
    ///
    /// # Errors
    ///
    /// When there is no memory for it.
    pub async fn in_memory() -> Result<Self> {
        Self::named(":memory:", 1).await
    }

    async fn named(name: &str, connections: usize) -> Result<Self> {
        let database = Self {
            file: turso::Builder::new_local(name).build().await?,
            idle: Arc::default(),
            places: Arc::new(Semaphore::new(connections)),
        };
        // An answer to a first question shows that it is one.
        database
            .rows("SELECT count(*) FROM sqlite_schema", ())
            .await?;
        Ok(database)
    }

    async fn lend(&self) -> Result<Lent> {
        let place = Arc::clone(&self.places);
        // Nobody closes the semaphore.
        let place = place
            .acquire_owned()
            .await
            .map_err(|e| turso::Error::Misuse(e.to_string()))?;
        let idle = self
            .idle
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop();
        let connection = match idle {
            Some(connection) => connection,
            None => {
                let connection = self.file.connect()?;
                connection.busy_timeout(TURN)?;
                connection.pragma_update("foreign_keys", "ON").await?;
                connection
            }
        };
        Ok(Lent {
            connection,
            _place: place,
        })
    }

    /// What a question answers.
    ///
    /// # Errors
    ///
    /// When it fails.
    pub async fn rows(&self, sql: &str, with: impl IntoParams) -> Result<Vec<Row>> {
        let lent = self.lend().await?;
        let rows = lent.rows(sql, with).await?;
        lent.done(self);
        Ok(rows)
    }

    /// The first row, if there is one.
    ///
    /// # Errors
    ///
    /// When the question fails.
    pub async fn row(&self, sql: &str, with: impl IntoParams) -> Result<Option<Row>> {
        Ok(self.rows(sql, with).await?.into_iter().next())
    }

    /// One change by itself. Answers how many rows it changed.
    ///
    /// # Errors
    ///
    /// When it fails. The change is then not made.
    pub async fn change(&self, sql: &str, with: impl IntoParams) -> Result<u64> {
        let lent = self.lend().await?;
        let changed = lent.change(sql, with).await?;
        lent.done(self);
        Ok(changed)
    }

    /// Begins to write. Until [`Writing::commit`] nobody else writes, so what is read here is
    /// still so when something is written on account of it.
    ///
    /// # Errors
    ///
    /// When somebody else writes for too long.
    pub async fn write(&self) -> Result<Writing<'_>> {
        let lent = self.lend().await?;
        // A transaction that reads first and writes later could be refused at the first write.
        lent.change("BEGIN IMMEDIATE", ()).await?;
        Ok(Writing {
            lent,
            database: self,
        })
    }

    /// Brings the tables up to date. Each of the scripts is run once, in this order; new ones
    /// come at the end.
    ///
    /// # Errors
    ///
    /// When a script fails: then none of them has an effect. Or when more scripts have been run
    /// than are here.
    pub async fn bring_up_to_date(&self, scripts: &[&str]) -> Result<()> {
        let writing = self.write().await?;
        let mut done = writing.number("PRAGMA user_version").await?;
        let before = "SELECT count(*) FROM sqlite_schema WHERE name = '_sqlx_migrations'";
        if done == 0 && writing.number(before).await? == 1 {
            // Files that were made with sqlx count them there.
            done = writing
                .number("SELECT count(*) FROM _sqlx_migrations")
                .await?;
        }
        let done = usize::try_from(done).map_err(|_| DatabaseError::Later)?;
        for script in scripts.get(done..).ok_or(DatabaseError::Later)? {
            writing.script(script).await?;
        }
        let version = format!("PRAGMA user_version = {}", scripts.len());
        writing.script(&version).await?;
        writing.commit().await
    }
}

/// A transaction that may write. Dropped without [`Self::commit`], it is undone.
pub struct Writing<'a> {
    lent: Lent,
    database: &'a Database,
}

impl Writing<'_> {
    /// # Errors
    ///
    /// When the question fails.
    pub async fn rows(&self, sql: &str, with: impl IntoParams) -> Result<Vec<Row>> {
        self.lent.rows(sql, with).await
    }

    /// The first row, if there is one.
    ///
    /// # Errors
    ///
    /// When the question fails.
    pub async fn row(&self, sql: &str, with: impl IntoParams) -> Result<Option<Row>> {
        Ok(self.rows(sql, with).await?.into_iter().next())
    }

    /// Answers how many rows it changed.
    ///
    /// # Errors
    ///
    /// When it fails.
    pub async fn change(&self, sql: &str, with: impl IntoParams) -> Result<u64> {
        self.lent.change(sql, with).await
    }

    /// Several statements, without an answer.
    ///
    /// # Errors
    ///
    /// When one of them fails.
    pub async fn script(&self, sql: &str) -> Result<()> {
        Ok(self.lent.connection.execute_batch(sql).await?)
    }

    async fn number(&self, sql: &str) -> Result<i64> {
        let rows = self.rows(sql, ()).await?;
        let row = rows.first().ok_or(turso::Error::QueryReturnedNoRows)?;
        get(row, 0)
    }

    /// Undoes everything, and keeps the connection. To drop it does the same, and closes it.
    pub async fn undo(self) {
        if self.lent.change("ROLLBACK", ()).await.is_ok() {
            self.lent.done(self.database);
        }
    }

    /// # Errors
    ///
    /// When it cannot be saved, and nothing is changed then; or when it cannot be known whether it
    /// was, because the disk failed while it was written. Whoever reads it again finds all or nothing.
    pub async fn commit(self) -> Result<()> {
        self.lent.change("COMMIT", ()).await?;
        self.lent.done(self.database);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "CREATE TABLE a (n INTEGER) STRICT;";

    pub(crate) struct Folder(pub std::path::PathBuf);

    impl Folder {
        pub fn new(name: &str) -> Self {
            let name = format!("ironstar-database-{name}-{}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    async fn count(database: &Database) -> i64 {
        let rows = database.rows("SELECT count(*) FROM a", ()).await.unwrap();
        get(&rows[0], 0).unwrap()
    }

    #[tokio::test]
    async fn what_is_not_committed_never_was() {
        let database = Database::in_memory().await.unwrap();
        database.bring_up_to_date(&[TABLE]).await.unwrap();
        // More often than there are connections: each has to be free again.
        for _ in 0..2 * CONNECTIONS {
            let writing = database.write().await.unwrap();
            writing
                .change("INSERT INTO a VALUES (?)", [1])
                .await
                .unwrap();
            drop(writing);
            assert_eq!(count(&database).await, 0);
        }
        let writing = database.write().await.unwrap();
        writing
            .change("INSERT INTO a VALUES (?)", [1])
            .await
            .unwrap();
        writing.commit().await.unwrap();
        assert_eq!(count(&database).await, 1);
    }

    #[tokio::test]
    async fn a_statement_that_fails_leaves_the_database_free() {
        let database = Database::in_memory().await.unwrap();
        database.bring_up_to_date(&[TABLE]).await.unwrap();
        for _ in 0..2 * CONNECTIONS {
            let writing = database.write().await.unwrap();
            writing
                .change("INSERT INTO a VALUES (1)", ())
                .await
                .unwrap();
            assert!(
                writing
                    .change("INSERT INTO a VALUES ('x')", ())
                    .await
                    .is_err()
            );
        }
        database
            .change("INSERT INTO a VALUES (1)", ())
            .await
            .unwrap();
        assert_eq!(count(&database).await, 1);
    }

    #[tokio::test]
    async fn each_script_is_run_once_and_not_by_an_older_program() {
        let folder = Folder::new("scripts");
        let file = folder.0.join("log.db");
        let more = "INSERT INTO a VALUES (1)";
        for scripts in [&[TABLE][..], &[TABLE, more], &[TABLE, more]] {
            let database = Database::open(&file).await.unwrap();
            database.bring_up_to_date(scripts).await.unwrap();
        }
        let database = Database::open(&file).await.unwrap();
        assert_eq!(count(&database).await, 1);
        let older = database.bring_up_to_date(&[TABLE]).await;
        assert!(matches!(older, Err(DatabaseError::Later)));
        // The first of two works, and with the second it is undone.
        let bad = [TABLE, more, "INSERT INTO a VALUES (2)", "no SQL"];
        assert!(database.bring_up_to_date(&bad).await.is_err());
        assert_eq!(count(&database).await, 1);
    }

    #[tokio::test]
    async fn a_file_that_was_made_with_sqlx_goes_on() {
        let database = Database::in_memory().await.unwrap();
        let writing = database.write().await.unwrap();
        writing.script(TABLE).await.unwrap();
        writing
            .script("CREATE TABLE _sqlx_migrations (version BIGINT PRIMARY KEY); INSERT INTO _sqlx_migrations VALUES (1);")
            .await
            .unwrap();
        writing.commit().await.unwrap();
        let more = "INSERT INTO a VALUES (1)";
        for _ in 0..2 {
            database.bring_up_to_date(&[TABLE, more]).await.unwrap();
            assert_eq!(count(&database).await, 1);
        }
    }

    #[tokio::test]
    async fn what_is_no_database_is_refused() {
        let folder = Folder::new("other");
        let file = folder.0.join("log.db");
        std::fs::write(
            &file,
            "a text that is long enough to be read as a page".repeat(200),
        )
        .unwrap();
        assert!(Database::open(&file).await.is_err());
    }
}
