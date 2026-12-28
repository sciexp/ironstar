//! What is kept of a sign-in outside the log.
//!
//! The log says that somebody has a session, and is never erased. Here is what must not stand
//! there: by which text a browser shows that the session is its own (only the hash of it),
//! which session of the sign-in server it came from, and what was asked of that server while
//! somebody is on his way there and back.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Utc};
use ironstar_database::{Database, Writing, get};
use rand::RngExt;
use sha2::{Digest, Sha256};

use crate::error::SessionStoreError;

/// A text of 256 random bits that nobody can guess.
#[must_use]
pub fn random_text() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn hash(text: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(text))
}

/// A session, with that of the sign-in server it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub session: String,
    pub there: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SessionStore {
    database: Database,
}

impl SessionStore {
    #[must_use]
    pub fn new(database: Database) -> Self {
        Self { database }
    }

    /// Keeps a session, and gives the text for the browser. It cannot be got again. It is kept
    /// with the event that begins it, so whoever looks for sessions to end misses none.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub async fn open(
        &self,
        writing: &Writing<'_>,
        kept: &Kept,
        now: DateTime<Utc>,
        ends: DateTime<Utc>,
    ) -> Result<String, SessionStoreError> {
        let token = random_text();
        forget_what_is_over(writing, now).await?;
        let sql = "INSERT INTO sessions (hash, session, there, ends) VALUES (?, ?, ?, ?)";
        let there = kept.there.as_deref();
        let with = (hash(&token), kept.session.as_str(), there, ends.timestamp());
        writing.change(sql, with).await?;
        Ok(token)
    }

    /// The session whose text this is.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub async fn find(&self, token: &str) -> Result<Option<String>, SessionStoreError> {
        let sql = "SELECT session FROM sessions WHERE hash = ?";
        let rows = self.database.rows(sql, [hash(token)]).await?;
        Ok(rows.first().map(|row| get(row, 0)).transpose()?)
    }

    /// # Errors
    ///
    /// When the database cannot be read.
    pub async fn all(&self) -> Result<Vec<Kept>, SessionStoreError> {
        let sql = "SELECT session, there FROM sessions";
        let rows = self.database.rows(sql, ()).await?;
        rows.iter()
            .map(|row| {
                Ok(Kept {
                    session: get(row, 0)?,
                    there: get(row, 1)?,
                })
            })
            .collect()
    }

    /// # Errors
    ///
    /// When the database cannot be written.
    pub async fn close(&self, session: &str) -> Result<(), SessionStoreError> {
        let sql = "DELETE FROM sessions WHERE session = ?";
        self.database.change(sql, [session]).await?;
        Ok(())
    }

    /// Keeps what was asked of the sign-in server.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub async fn ask(
        &self,
        state: &str,
        asked: &str,
        now: DateTime<Utc>,
        ends: DateTime<Utc>,
    ) -> Result<(), SessionStoreError> {
        let writing = self.database.write().await?;
        forget_what_is_over(&writing, now).await?;
        let sql = "INSERT INTO asked (state, asked, ends) VALUES (?, ?, ?)";
        let with = (state, asked, ends.timestamp());
        writing.change(sql, with).await?;
        Ok(writing.commit().await?)
    }

    /// Takes it back. Of two answers with the same `state` only one finds it.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub async fn take(&self, state: &str) -> Result<Option<String>, SessionStoreError> {
        let sql = "DELETE FROM asked WHERE state = ? RETURNING asked";
        let rows = self.database.rows(sql, [state]).await?;
        Ok(rows.first().map(|row| get(row, 0)).transpose()?)
    }
}

async fn forget_what_is_over(
    writing: &Writing<'_>,
    now: DateTime<Utc>,
) -> Result<(), SessionStoreError> {
    for table in [
        "DELETE FROM sessions WHERE ends <= ?",
        "DELETE FROM asked WHERE ends <= ?",
    ] {
        writing.change(table, [now.timestamp()]).await?;
    }
    Ok(())
}

/// The tables. A program runs them as one of its scripts, so once this was published, what it
/// does never changes: something new gets a script of its own.
pub const SESSIONS_MIGRATION_SQL: &str = include_str!("sessions_migration.sql");

/// The table for a program that has keys, a script of its own like the one above.
pub const KEYS_MIGRATION_SQL: &str = include_str!("keys_migration.sql");

#[cfg(test)]
#[expect(clippy::expect_used, reason = "tests")]
mod tests {
    use super::*;
    use chrono::TimeDelta;

    async fn store() -> SessionStore {
        let database = Database::in_memory().await.expect("a database");
        let tables = database.bring_up_to_date(&[SESSIONS_MIGRATION_SQL]);
        tables.await.expect("its tables");
        SessionStore::new(database)
    }

    #[tokio::test]
    async fn the_text_of_a_browser_is_not_in_the_database() {
        let store = store().await;
        let now = Utc::now();
        let kept = Kept {
            session: "s1".into(),
            there: None,
        };
        let ends = now + TimeDelta::hours(1);
        let writing = store.database.write().await.expect("to write");
        let token = store.open(&writing, &kept, now, ends).await.expect("open");
        writing.commit().await.expect("kept");
        assert_eq!(store.find(&token).await.expect("find"), Some("s1".into()));

        let rows = store.database.rows("SELECT hash FROM sessions", ()).await;
        let written: String = get(&rows.expect("rows")[0], 0).expect("a text");
        assert_ne!(written, token);
        assert_eq!(store.find(&written).await.expect("find"), None);

        store.close("s1").await.expect("close");
        assert_eq!(store.find(&token).await.expect("find"), None);
    }

    #[tokio::test]
    async fn what_was_asked_is_taken_once_and_not_kept_for_ever() {
        let store = store().await;
        let now = Utc::now();
        let ends = now + TimeDelta::minutes(10);
        store.ask("a", "{}", now, ends).await.expect("ask");
        assert_eq!(store.take("a").await.expect("take"), Some("{}".into()));
        assert_eq!(store.take("a").await.expect("take"), None);

        store.ask("b", "{}", now, ends).await.expect("ask");
        let later = now + TimeDelta::minutes(20);
        store
            .ask("c", "{}", later, later + TimeDelta::minutes(10))
            .await
            .expect("ask");
        assert_eq!(store.take("b").await.expect("take"), None);
    }
}
