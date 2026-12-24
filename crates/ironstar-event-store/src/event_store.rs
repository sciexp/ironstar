//! The log, kept in SQLite.
//!
//! See `EVENTS_MIGRATION_SQL` for the schema: a global `id` that only grows, a chain of
//! `previous_id` in each stream, and triggers that keep every event as it was written.
//!
//! All events are stored with `schema_version = 1`. When events change their shape, a
//! function that turns the old one into the new one belongs where they are read.

use crate::error::EventStoreError;
use ironstar_core::{Decider, DeciderType, EventType, IsFinal};
use serde::{Serialize, de::DeserializeOwned};
use sqlx::sqlite::{SqlitePool, SqliteRow};
use sqlx::{Row, SqliteConnection};
use std::marker::PhantomData;
use tracing::instrument;
use uuid::Uuid;

/// An event as it stands in the log.
#[derive(Debug, Clone)]
pub struct StoredEvent<E> {
    /// Its place in the log, for `Last-Event-ID`.
    pub sequence: i64,
    pub aggregate_id: String,
    pub event_type: String,
    pub event: E,
}

/// Why a command wrote nothing.
#[derive(Debug, thiserror::Error)]
pub enum GiveError<W> {
    #[error("refused")]
    Refused(W),
    #[error(transparent)]
    Store(#[from] EventStoreError),
}

impl<W> From<sqlx::Error> for GiveError<W> {
    fn from(e: sqlx::Error) -> Self {
        Self::Store(e.into())
    }
}

/// The events of one kind in the log, and the commands that write them.
#[derive(Debug, Clone)]
pub struct SqliteEventRepository<C, E> {
    pool: SqlitePool,
    _phantom: PhantomData<(C, E)>,
}

impl<C, E> SqliteEventRepository<C, E> {
    /// Create a new event repository with the given connection pool.
    #[must_use]
    pub fn new(pool: SqlitePool) -> Self {
        Self {
            pool,
            _phantom: PhantomData,
        }
    }

    /// Get a reference to the connection pool.
    #[must_use]
    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }
}

impl<C, E> SqliteEventRepository<C, E>
where
    E: DeserializeOwned + Clone,
{
    /// Fetch all events for a given aggregate type.
    ///
    /// This method retrieves events across all aggregate instances of the specified type,
    /// useful for building list-oriented read models that aggregate data from multiple
    /// aggregate instances (e.g., listing all todos from all TodoId aggregates).
    ///
    /// Returns events ordered by global sequence (id), with each event
    /// paired with its event_id (version).
    #[instrument(
        name = "event_store.fetch_all_by_type",
        skip(self),
        fields(aggregate_type = %aggregate_type, event_count),
    )]
    pub async fn fetch_all_events_by_type(
        &self,
        aggregate_type: &str,
    ) -> Result<Vec<(E, String)>, EventStoreError> {
        let rows = sqlx::query(
            r#"
            SELECT event_id, payload
            FROM events
            WHERE aggregate_type = ?
            ORDER BY id
            "#,
        )
        .bind(aggregate_type)
        .fetch_all(&self.pool)
        .await?;

        tracing::Span::current().record("event_count", rows.len());
        rows.iter().map(event_and_id).collect()
    }

    /// Fetch events by aggregate type and ID.
    ///
    /// This method provides direct access to events without requiring a command,
    /// useful for query handlers that need to replay events through a View.
    ///
    /// Returns events ordered by global sequence (id), with each event
    /// paired with its event_id (version).
    #[instrument(
        name = "event_store.fetch_by_aggregate",
        skip(self),
        fields(
            aggregate_type = %aggregate_type,
            aggregate_id = %aggregate_id,
            event_count,
        ),
    )]
    pub async fn fetch_events_by_aggregate(
        &self,
        aggregate_type: &str,
        aggregate_id: &str,
    ) -> Result<Vec<(E, String)>, EventStoreError> {
        let mut connection = self.pool.acquire().await?;
        let events = events_of(&mut connection, aggregate_type, aggregate_id).await?;
        tracing::Span::current().record("event_count", events.len());
        Ok(events)
    }

    /// The events of some kinds after a place in the log, in order. The kinds are read
    /// together: of two readings the second could see an event that is later than one the
    /// first has missed.
    #[instrument(name = "event_store.fetch_since", skip(self), fields(event_count))]
    pub async fn fetch_since(
        &self,
        aggregate_types: &[&str],
        since: i64,
    ) -> Result<Vec<StoredEvent<E>>, EventStoreError> {
        let rows = sqlx::query(
            r#"
            SELECT id, aggregate_id, event_type, payload
            FROM events
            WHERE id > ? AND aggregate_type IN (SELECT value FROM json_each(?))
            ORDER BY id
            "#,
        )
        .bind(since)
        .bind(serde_json::to_string(aggregate_types)?)
        .fetch_all(&self.pool)
        .await?;

        tracing::Span::current().record("event_count", rows.len());
        rows.iter()
            .map(|row| {
                Ok(StoredEvent {
                    sequence: row.get("id"),
                    aggregate_id: row.get("aggregate_id"),
                    event_type: row.get("event_type"),
                    event: serde_json::from_str(row.get("payload"))?,
                })
            })
            .collect()
    }
}

impl<C, E> SqliteEventRepository<C, E>
where
    C: DeciderType + Sync,
    E: EventType + IsFinal + Serialize + DeserializeOwned + Clone + Send + Sync,
{
    /// Decides on a command and writes what follows from it, as one thing: nobody else can
    /// write in between, so a command is always decided on everything that was written before.
    #[instrument(
        name = "event_store.give",
        skip_all,
        fields(aggregate_type, stream, event_count)
    )]
    pub async fn give<S, W>(
        &self,
        decider: &Decider<'_, C, S, E, W>,
        stream: &str,
        command: &C,
    ) -> Result<Vec<(E, String)>, GiveError<W>> {
        let aggregate_type = command.decider_type();
        let span = tracing::Span::current();
        span.record("aggregate_type", aggregate_type.as_str());
        span.record("stream", stream);

        // Take the write lock first. A transaction that reads and then wants to write is
        // refused at once, without waiting, when another one holds it.
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let before = events_of::<E>(&mut tx, &aggregate_type, stream).await?;
        let events = {
            let state = before
                .iter()
                .fold((decider.initial_state)(), |state, (event, _)| {
                    (decider.evolve)(&state, event)
                });
            (decider.decide)(command, &state).map_err(GiveError::Refused)?
        };
        span.record("event_count", events.len());
        let last = before.into_iter().next_back().map(|(_, id)| id);
        let written = append(&mut tx, &aggregate_type, stream, last, events).await?;
        tx.commit().await?;

        if !written.is_empty() {
            let count = u64::try_from(written.len()).unwrap_or(u64::MAX);
            metrics::counter!("events_persisted_total", "aggregate_type" => aggregate_type)
                .increment(count);
        }
        Ok(written)
    }
}

async fn events_of<E: DeserializeOwned>(
    connection: &mut SqliteConnection,
    aggregate_type: &str,
    stream: &str,
) -> Result<Vec<(E, String)>, EventStoreError> {
    let rows = sqlx::query(
        r#"
        SELECT event_id, payload
        FROM events
        WHERE aggregate_type = ? AND aggregate_id = ?
        ORDER BY id
        "#,
    )
    .bind(aggregate_type)
    .bind(stream)
    .fetch_all(connection)
    .await?;
    rows.iter().map(event_and_id).collect()
}

fn event_and_id<E: DeserializeOwned>(row: &SqliteRow) -> Result<(E, String), EventStoreError> {
    Ok((
        serde_json::from_str(row.get("payload"))?,
        row.get("event_id"),
    ))
}

/// The kind is that of the command. Were it asked of the event, and the two differed, the next
/// command would not find what this one has written.
async fn append<E>(
    connection: &mut SqliteConnection,
    aggregate_type: &str,
    stream: &str,
    mut last: Option<String>,
    events: Vec<E>,
) -> Result<Vec<(E, String)>, EventStoreError>
where
    E: EventType + IsFinal + Serialize,
{
    let mut written = Vec::with_capacity(events.len());
    for event in events {
        let event_id = Uuid::new_v4().to_string();
        sqlx::query(
            r#"
            INSERT INTO events (
                event_id, aggregate_type, aggregate_id, previous_id, event_type, payload, final
            )
            VALUES (?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&event_id)
        .bind(aggregate_type)
        .bind(stream)
        .bind(&last)
        .bind(event.event_type())
        .bind(serde_json::to_string(&event)?)
        .bind(event.is_final())
        .execute(&mut *connection)
        .await?;
        last = Some(event_id.clone());
        written.push((event, event_id));
    }
    Ok(written)
}

/// SQL migration for the events table.
///
/// Embedded directly so tests can create the schema without depending on
/// the monolith's migrations directory.
pub const EVENTS_MIGRATION_SQL: &str = include_str!("events_migration.sql");

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::SqlitePoolOptions;

    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
    enum Seat {
        Taken(String),
        Closed,
    }

    impl EventType for Seat {
        fn event_type(&self) -> String {
            "Seat".to_owned()
        }
    }

    impl IsFinal for Seat {
        fn is_final(&self) -> bool {
            *self == Self::Closed
        }
    }

    struct Take(&'static str);

    impl DeciderType for Take {
        fn decider_type(&self) -> String {
            "Seat".to_owned()
        }
    }

    /// A seat is taken once. "close" closes it, whether or not it is taken.
    fn decider() -> Decider<'static, Take, bool, Seat, &'static str> {
        Decider {
            decide: Box::new(|Take(who), taken| match (*who, taken) {
                ("close", _) => Ok(vec![Seat::Closed]),
                ("nobody", _) => Ok(vec![]),
                (_, true) => Err("taken"),
                (who, false) => Ok(vec![Seat::Taken(who.to_owned())]),
            }),
            evolve: Box::new(|_, _| true),
            initial_state: Box::new(|| false),
        }
    }

    async fn in_memory() -> SqliteEventRepository<Take, Seat> {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::raw_sql(EVENTS_MIGRATION_SQL)
            .execute(&pool)
            .await
            .unwrap();
        SqliteEventRepository::new(pool)
    }

    #[tokio::test]
    async fn a_command_is_decided_on_what_was_written() {
        let log = in_memory().await;
        let ada = log.give(&decider(), "1", &Take("ada")).await.unwrap();
        assert_eq!(ada[0].0, Seat::Taken("ada".to_owned()));
        assert!(matches!(
            log.give(&decider(), "1", &Take("bob")).await,
            Err(GiveError::Refused("taken"))
        ));
        assert!(
            log.give(&decider(), "2", &Take("nobody"))
                .await
                .unwrap()
                .is_empty()
        );
        log.give(&decider(), "2", &Take("bob")).await.unwrap();

        assert_eq!(
            log.fetch_events_by_aggregate("Seat", "1").await.unwrap(),
            ada
        );
        assert_eq!(log.fetch_all_events_by_type("Seat").await.unwrap().len(), 2);
        let later = log.fetch_since(&["Seat"], 1).await.unwrap();
        assert_eq!(
            later
                .iter()
                .map(|e| (e.sequence, e.aggregate_id.as_str()))
                .collect::<Vec<_>>(),
            [(2, "2")]
        );
        assert!(log.fetch_since(&["Other"], 0).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn nothing_is_written_after_the_last_event() {
        let log = in_memory().await;
        log.give(&decider(), "1", &Take("close")).await.unwrap();
        let again = log.give(&decider(), "1", &Take("close")).await;
        assert!(again.is_err_and(|e| e.to_string().contains("finalized aggregate stream")),);
    }

    /// Forty people want the same ten seats at the same moment.
    #[tokio::test]
    async fn of_many_at_once_one_gets_the_seat() {
        let folder = std::env::temp_dir().join(format!("ironstar-store-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let _ = std::fs::remove_file(folder.join("log.db"));
        let url = format!("sqlite:{}?mode=rwc", folder.join("log.db").display());
        let pool = SqlitePoolOptions::new().connect(&url).await.unwrap();
        sqlx::raw_sql(EVENTS_MIGRATION_SQL)
            .execute(&pool)
            .await
            .unwrap();
        let log: SqliteEventRepository<Take, Seat> = SqliteEventRepository::new(pool);

        let answers = (0..40).map(|n: usize| {
            let log = &log;
            async move {
                let seat = (n % 10).to_string();
                match log.give(&decider(), &seat, &Take("somebody")).await {
                    Ok(_) => "got it".to_owned(),
                    Err(GiveError::Refused(why)) => why.to_owned(),
                    Err(GiveError::Store(e)) => e.to_string(),
                }
            }
        });
        let mut answers = futures::future::join_all(answers).await;
        let _ = std::fs::remove_dir_all(&folder);
        answers.sort();
        assert_eq!(answers, [vec!["got it"; 10], vec!["taken"; 30]].concat());
    }
}
