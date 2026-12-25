//! A copy of the database, made while the program is running.
//!
//! The database is the only thing that cannot be made again. To copy its file as it stands is
//! not safe: a command can be written meanwhile. SQLite makes the copy itself, in one
//! transaction, and nobody has to wait for it to end.

use std::path::Path;
use std::str::FromStr;

use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection};
use sqlx::{Connection, Row};

#[derive(Debug, thiserror::Error)]
pub enum CopyError {
    #[error("{0} exists already")]
    Exists(String),
    #[error("{0} is not a name that SQLite can take")]
    Name(String),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    #[error("the copy is damaged: {0}")]
    Damaged(String),
    #[error(transparent)]
    File(#[from] std::io::Error),
}

/// Copies the database to a file that is not there yet, and reads the copy through.
///
/// The copy is written under another name first, so a file of the right name is always whole.
///
/// # Errors
///
/// When there is no such database, the file exists, or the copy cannot be written or read.
pub async fn copy_database(url: &str, place: &Path) -> Result<(), CopyError> {
    if place.exists() {
        return Err(CopyError::Exists(place.display().to_string()));
    }
    let unfinished = place.with_added_extension("unfinished");
    let name = unfinished
        .to_str()
        .ok_or_else(|| CopyError::Name(unfinished.display().to_string()))?;
    if unfinished.exists() {
        std::fs::remove_file(&unfinished)?;
    }
    // Everything that people have written will be in it, so only its owner may read it, from
    // the beginning on. SQLite fills a file that is empty.
    let mut empty = std::fs::OpenOptions::new();
    empty.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut empty, 0o600);
    empty.open(&unfinished)?;

    // Not made when it is missing: an empty copy would look like a good one.
    let from = SqliteConnectOptions::from_str(url)?.create_if_missing(false);
    let mut from = SqliteConnection::connect_with(&from).await?;
    sqlx::query("VACUUM INTO ?")
        .bind(name)
        .execute(&mut from)
        .await?;
    from.close().await?;

    let copy = SqliteConnectOptions::new()
        .filename(&unfinished)
        .create_if_missing(false);
    let mut copy = SqliteConnection::connect_with(&copy).await?;
    let said: String = sqlx::query("PRAGMA integrity_check")
        .fetch_one(&mut copy)
        .await?
        .get(0);
    // Whoever takes it for a copy of ironstar's database finds its log in it.
    sqlx::query("SELECT count(*) FROM events")
        .execute(&mut copy)
        .await?;
    copy.close().await?;
    if said != "ok" {
        return Err(CopyError::Damaged(said));
    }
    std::fs::File::open(&unfinished)?.sync_all()?;
    std::fs::rename(&unfinished, place)?;
    Ok(())
}

#[cfg(test)]
#[expect(clippy::expect_used, reason = "tests")]
mod tests {
    use super::*;
    use crate::infrastructure::EVENTS_MIGRATION_SQL;
    use sqlx::sqlite::SqlitePoolOptions;

    async fn count(url: &str) -> i64 {
        let mut log = SqliteConnection::connect(url).await.expect("a log");
        sqlx::query_scalar("SELECT count(*) FROM events")
            .fetch_one(&mut log)
            .await
            .expect("a number")
    }

    #[tokio::test]
    async fn a_copy_is_one_moment_of_a_log_that_is_written() {
        let folder = std::env::temp_dir().join(format!("ironstar-copy-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let url = format!("sqlite:{}", folder.join("log.db").display());
        let place = folder.join("copy.db");

        assert!(copy_database(&url, &place).await.is_err(), "no database");
        assert!(!folder.join("log.db").exists());

        let pool = SqlitePoolOptions::new()
            .connect(&format!("{url}?mode=rwc"))
            .await
            .expect("a log");
        sqlx::raw_sql(EVENTS_MIGRATION_SQL)
            .execute(&pool)
            .await
            .expect("its table");
        // Two events are written at a time, so half a pair would be half a command.
        let writing = tokio::spawn({
            let pool = pool.clone();
            async move {
                for _ in 0..200 {
                    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.expect("a turn");
                    for _ in 0..2 {
                        let id = uuid::Uuid::new_v4().to_string();
                        sqlx::query(
                            "INSERT INTO events (event_id, aggregate_type, aggregate_id, event_type, payload)
                             VALUES (?1, 'T', ?1, 'E', '{}')",
                        )
                        .bind(id)
                        .execute(&mut *tx)
                        .await
                        .expect("an event");
                    }
                    tx.commit().await.expect("a commit");
                }
            }
        });
        for n in 0..5 {
            let place = folder.join(format!("{n}.db"));
            copy_database(&url, &place).await.expect("a copy");
            let events = count(&format!("sqlite:{}", place.display())).await;
            assert_eq!(events % 2, 0, "copy {n} has {events} events");
        }
        writing.await.expect("the writer");
        copy_database(&url, &place).await.expect("a copy");
        assert_eq!(count(&format!("sqlite:{}", place.display())).await, 400);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let about = std::fs::metadata(&place).expect("the copy");
            assert_eq!(about.permissions().mode() & 0o777, 0o600);
        }
        let again = copy_database(&url, &place).await;
        assert!(matches!(again, Err(CopyError::Exists(_))), "{again:?}");
        std::fs::remove_dir_all(&folder).expect("clean");
    }
}
