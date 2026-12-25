//! What is kept of a sign-in outside the log.
//!
//! The log says that somebody has a session, and is never erased. Here is what must not stand
//! there: by which text a browser shows that the session is its own (only the hash of it),
//! which session of the sign-in server it came from, and what was asked of that server while
//! somebody is on his way there and back.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Utc};
use rand::RngExt;
use sha2::{Digest, Sha256};
use sqlx::Row;
use sqlx::sqlite::SqlitePool;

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
    pool: SqlitePool,
}

impl SessionStore {
    #[must_use]
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    /// Keeps a session, and gives the text for the browser. It cannot be got again.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub async fn open(
        &self,
        kept: &Kept,
        now: DateTime<Utc>,
        ends: DateTime<Utc>,
    ) -> Result<String, SessionStoreError> {
        let token = random_text();
        self.forget_what_is_over(now).await?;
        sqlx::query("INSERT INTO sessions (hash, session, there, ends) VALUES (?, ?, ?, ?)")
            .bind(hash(&token))
            .bind(&kept.session)
            .bind(&kept.there)
            .bind(ends.timestamp())
            .execute(&self.pool)
            .await?;
        Ok(token)
    }

    /// The session whose text this is.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub async fn find(&self, token: &str) -> Result<Option<String>, SessionStoreError> {
        let row = sqlx::query("SELECT session FROM sessions WHERE hash = ?")
            .bind(hash(token))
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(|row| row.get("session")))
    }

    /// # Errors
    ///
    /// When the database cannot be read.
    pub async fn all(&self) -> Result<Vec<Kept>, SessionStoreError> {
        let rows = sqlx::query("SELECT session, there FROM sessions")
            .fetch_all(&self.pool)
            .await?;
        Ok(rows
            .iter()
            .map(|row| Kept {
                session: row.get("session"),
                there: row.get("there"),
            })
            .collect())
    }

    /// # Errors
    ///
    /// When the database cannot be written.
    pub async fn close(&self, session: &str) -> Result<(), SessionStoreError> {
        sqlx::query("DELETE FROM sessions WHERE session = ?")
            .bind(session)
            .execute(&self.pool)
            .await?;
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
        self.forget_what_is_over(now).await?;
        sqlx::query("INSERT INTO asked (state, asked, ends) VALUES (?, ?, ?)")
            .bind(state)
            .bind(asked)
            .bind(ends.timestamp())
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Takes it back. Of two answers with the same `state` only one finds it.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub async fn take(&self, state: &str) -> Result<Option<String>, SessionStoreError> {
        let row = sqlx::query("DELETE FROM asked WHERE state = ? RETURNING asked")
            .bind(state)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(|row| row.get("asked")))
    }

    async fn forget_what_is_over(&self, now: DateTime<Utc>) -> Result<(), SessionStoreError> {
        for table in [
            "DELETE FROM sessions WHERE ends <= ?",
            "DELETE FROM asked WHERE ends <= ?",
        ] {
            sqlx::query(table)
                .bind(now.timestamp())
                .execute(&self.pool)
                .await?;
        }
        Ok(())
    }
}

/// The tables. ironstar runs the same file as a migration.
pub const SESSIONS_MIGRATION_SQL: &str = include_str!("sessions_migration.sql");

#[cfg(test)]
#[expect(clippy::expect_used, reason = "tests")]
mod tests {
    use super::*;
    use chrono::TimeDelta;

    async fn store() -> SessionStore {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("a database");
        sqlx::raw_sql(SESSIONS_MIGRATION_SQL)
            .execute(&pool)
            .await
            .expect("its tables");
        SessionStore::new(pool)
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
        let token = store.open(&kept, now, ends).await.expect("open");
        assert_eq!(store.find(&token).await.expect("find"), Some("s1".into()));

        let row = sqlx::query("SELECT hash FROM sessions")
            .fetch_one(&store.pool)
            .await
            .expect("a row");
        let written: String = row.get("hash");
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
