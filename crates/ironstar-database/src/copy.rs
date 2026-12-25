//! A copy of the database, made by the program that has it open.
//!
//! What people have said and asked is in the database and nowhere else. To copy its file as it stands is
//! not safe: a command can be written meanwhile. The database makes the copy itself, from one
//! moment of it, and nobody has to wait for it to end.

use std::path::Path;

use crate::{Database, DatabaseError, get};

/// A copy that is being made stands under its name with this ending.
pub const UNFINISHED: &str = "unfinished";

impl Database {
    /// Copies everything to a file that is not there yet, and reads the copy through.
    ///
    /// The copy is written under another name first, so a file of the right name is always
    /// whole.
    ///
    /// # Errors
    ///
    /// When the file exists, or the copy cannot be written or read.
    pub async fn copy(&self, place: &Path) -> Result<(), DatabaseError> {
        if place.exists() {
            return Err(DatabaseError::Exists(place.display().to_string()));
        }
        // Everything that people have written will be in it, so only its owner may read it,
        // from the beginning on.
        let folder = place.with_added_extension(UNFINISHED);
        if folder.exists() {
            std::fs::remove_dir_all(&folder)?;
        }
        let mut private = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut private, 0o700);
        private.create(&folder)?;
        let copy = folder.join("copy");
        let made = self.copy_and_read(&copy).await;
        let made = made.and_then(|()| {
            #[cfg(unix)]
            std::fs::set_permissions(&copy, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
            std::fs::File::open(&copy)?.sync_all()?;
            std::fs::rename(&copy, place)?;
            Ok(keep_name(place)?)
        });
        let _ = std::fs::remove_dir_all(&folder);
        made
    }

    async fn copy_and_read(&self, copy: &Path) -> Result<(), DatabaseError> {
        let name = copy
            .to_str()
            .ok_or_else(|| DatabaseError::Name(copy.display().to_string()))?;
        let lent = self.lend().await?;
        let sql = format!("VACUUM INTO '{}'", name.replace('\'', "''"));
        lent.connection.execute(&sql, ()).await?;
        lent.done(self);

        let copy = Self::open(copy).await?;
        let said = copy.rows("PRAGMA integrity_check", ()).await?;
        let said = said.first().ok_or(turso::Error::QueryReturnedNoRows)?;
        let said: String = get(said, 0)?;
        if said == "ok" {
            Ok(())
        } else {
            Err(DatabaseError::Damaged(said))
        }
    }
}

/// A file that has got its name now has it also after the power has gone.
///
/// # Errors
///
/// When the folder cannot be read or the disk does not say that it is done.
pub fn keep_name(file: &Path) -> std::io::Result<()> {
    let folder = file.parent().filter(|f| !f.as_os_str().is_empty());
    std::fs::File::open(folder.unwrap_or_else(|| Path::new(".")))?.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Folder;

    async fn count(database: &Database) -> i64 {
        let rows = database.rows("SELECT count(*) FROM a", ()).await.unwrap();
        get(&rows[0], 0).unwrap()
    }

    #[tokio::test]
    async fn a_copy_is_one_moment_of_a_database_that_is_written() {
        let folder = Folder::new("it's a copy");
        let database = Database::open(&folder.0.join("log.db")).await.unwrap();
        let table = "CREATE TABLE a (n INTEGER) STRICT;";
        database.bring_up_to_date(&[table]).await.unwrap();
        // Two rows are written at a time, so half a pair would be half a command.
        let writing = tokio::spawn({
            let database = database.clone();
            async move {
                for n in 0..200 {
                    let writing = database.write().await.unwrap();
                    for _ in 0..2 {
                        writing
                            .change("INSERT INTO a VALUES (?)", [n])
                            .await
                            .unwrap();
                    }
                    writing.commit().await.unwrap();
                }
            }
        });
        let mut before = 0;
        for n in 0..5 {
            // What this program has saved until now has to be in it.
            let saved = count(&database).await;
            let place = folder.0.join(format!("{n}.db"));
            database.copy(&place).await.unwrap();
            let rows = count(&Database::open(&place).await.unwrap()).await;
            assert!(rows % 2 == 0 && rows >= saved && rows >= before, "{rows}");
            before = rows;
        }
        writing.await.unwrap();
        let place = folder.0.join("copy.db");
        database.copy(&place).await.unwrap();
        assert_eq!(count(&Database::open(&place).await.unwrap()).await, 400);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let about = std::fs::metadata(&place).unwrap();
            assert_eq!(about.permissions().mode() & 0o777, 0o600);
        }
        let again = database.copy(&place).await;
        assert!(matches!(again, Err(DatabaseError::Exists(_))), "{again:?}");
        assert!(!place.with_added_extension(UNFINISHED).exists());
    }

    #[tokio::test]
    async fn a_copy_that_is_put_back_is_what_it_was() {
        let folder = Folder::new("put-back");
        let place = folder.0.join("log.db");
        let copy = folder.0.join("copy.db");
        let beside = folder.0.join("log.db-wal");
        let database = Database::open(&place).await.unwrap();
        let table = "CREATE TABLE a (n INTEGER) STRICT;";
        database.bring_up_to_date(&[table]).await.unwrap();
        database
            .change("INSERT INTO a VALUES (1)", ())
            .await
            .unwrap();
        database.copy(&copy).await.unwrap();
        for n in 0..50 {
            database
                .change("INSERT INTO a VALUES (?)", [n])
                .await
                .unwrap();
        }
        drop(database);
        assert!(beside.exists(), "then nobody has to move it away");
        // As the README says.
        std::fs::rename(&place, folder.0.join("before.db")).unwrap();
        std::fs::rename(&beside, folder.0.join("before.db-wal")).unwrap();
        std::fs::copy(&copy, &place).unwrap();
        for more in 1..4 {
            let database = Database::open(&place).await.unwrap();
            assert_eq!(count(&database).await, more);
            database
                .change("INSERT INTO a VALUES (7)", ())
                .await
                .unwrap();
        }
        let before = Database::open(&folder.0.join("before.db")).await.unwrap();
        assert_eq!(count(&before).await, 51);
    }
}
