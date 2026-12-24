//! SQLite event store implementation for fmodel-rust.
//!
//! Implements the `EventRepository` trait from fmodel-rust for SQLite, enabling
//! event sourcing with optimistic locking via previous_id chain.
//!
//! # Schema
//!
//! See `EVENTS_MIGRATION_SQL` for the event store schema. Key features:
//! - Global monotonic `id` for SSE Last-Event-ID semantics
//! - `previous_id` chain for optimistic locking (first event has NULL)
//! - Triggers enforce immutability and chain integrity
//!
//! # Extension methods
//!
//! Beyond the `EventRepository` trait, this module provides:
//! - `query_all()` — projection rebuild on startup
//! - `query_since_sequence(since)` — SSE reconnection via Last-Event-ID
//! - `earliest_sequence()` / `latest_sequence()` — stream bounds
//!
//! # Schema versioning
//!
//! All events are stored with `schema_version = 1` by default. When event
//! schemas evolve, implement upcasters that transform older versions to the
//! current schema during deserialization. The version column enables routing
//! events to appropriate upcasters without modifying stored data.

use crate::error::EventStoreError;
use fmodel_rust::aggregate::EventRepository;
use ironstar_core::{DeciderType, EventType, Identifier, IsFinal};
use serde::{Serialize, de::DeserializeOwned};
use sqlx::Row;
use sqlx::sqlite::SqlitePool;
use std::marker::PhantomData;
use tracing::instrument;
use uuid::Uuid;

/// Stored event with global sequence for SSE streaming.
#[derive(Debug, Clone)]
pub struct StoredEvent<E> {
    /// Global monotonic sequence (SSE Last-Event-ID)
    pub sequence: i64,
    /// Event UUID (version for optimistic locking)
    pub event_id: String,
    /// Aggregate type
    pub aggregate_type: String,
    /// Aggregate identifier
    pub aggregate_id: String,
    /// Event type name
    pub event_type: String,
    /// Schema version for upcasting (currently always 1, see module docs)
    pub schema_version: i64,
    /// Deserialized event payload
    pub event: E,
    /// Command that caused this event
    pub command_id: Option<String>,
    /// Whether this event finalizes the aggregate
    pub is_final: bool,
    /// Event creation timestamp (ISO 8601)
    pub created_at: String,
}

/// SQLite event repository implementing fmodel-rust's EventRepository trait.
///
/// Generic over command and event types to support multiple aggregates.
/// The repository uses the `Identifier`, `DeciderType`, `EventType`, and `IsFinal`
/// traits to extract routing and metadata from domain types.
///
/// # Type parameters
///
/// - `C`: Command type implementing `Identifier + DeciderType`
/// - `E`: Event type implementing `Identifier + EventType + DeciderType + IsFinal + Serialize + DeserializeOwned`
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

        let mut events = Vec::with_capacity(rows.len());
        for row in rows {
            let event_id: String = row.get("event_id");
            let payload: String = row.get("payload");
            let event: E = serde_json::from_str(&payload)?;
            events.push((event, event_id));
        }

        tracing::Span::current().record("event_count", events.len());
        tracing::debug!(
            event_count = events.len(),
            "fetched events by aggregate type"
        );
        Ok(events)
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
        let rows = sqlx::query(
            r#"
            SELECT event_id, payload
            FROM events
            WHERE aggregate_type = ? AND aggregate_id = ?
            ORDER BY id
            "#,
        )
        .bind(aggregate_type)
        .bind(aggregate_id)
        .fetch_all(&self.pool)
        .await?;

        let mut events = Vec::with_capacity(rows.len());
        for row in rows {
            let event_id: String = row.get("event_id");
            let payload: String = row.get("payload");
            let event: E = serde_json::from_str(&payload)?;
            events.push((event, event_id));
        }

        tracing::Span::current().record("event_count", events.len());
        tracing::debug!(event_count = events.len(), "fetched events by aggregate");
        Ok(events)
    }

    /// Query all events across all aggregates, ordered by global sequence.
    ///
    /// Used for projection rebuild on application startup.
    #[instrument(name = "event_store.query_all", skip(self), fields(event_count))]
    pub async fn query_all(&self) -> Result<Vec<StoredEvent<E>>, EventStoreError> {
        let rows = sqlx::query(
            r#"
            SELECT id, event_id, aggregate_type, aggregate_id, event_type,
                   schema_version, payload, command_id, final, created_at
            FROM events
            ORDER BY id
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        let mut events = Vec::with_capacity(rows.len());
        for row in rows {
            let payload: String = row.get("payload");
            let event: E = serde_json::from_str(&payload)?;
            events.push(StoredEvent {
                sequence: row.get("id"),
                event_id: row.get("event_id"),
                aggregate_type: row.get("aggregate_type"),
                aggregate_id: row.get("aggregate_id"),
                event_type: row.get("event_type"),
                schema_version: row.get("schema_version"),
                event,
                command_id: row.get("command_id"),
                is_final: row.get::<i64, _>("final") != 0,
                created_at: row.get("created_at"),
            });
        }

        tracing::Span::current().record("event_count", events.len());
        tracing::debug!(
            event_count = events.len(),
            "queried all events for projection rebuild"
        );
        Ok(events)
    }

    /// Query events since a global sequence (exclusive).
    ///
    /// Used for SSE reconnection via Last-Event-ID header.
    #[instrument(
        name = "event_store.query_since",
        skip(self),
        fields(since = since, event_count),
    )]
    pub async fn query_since_sequence(
        &self,
        since: i64,
    ) -> Result<Vec<StoredEvent<E>>, EventStoreError> {
        let rows = sqlx::query(
            r#"
            SELECT id, event_id, aggregate_type, aggregate_id, event_type,
                   schema_version, payload, command_id, final, created_at
            FROM events
            WHERE id > ?
            ORDER BY id
            "#,
        )
        .bind(since)
        .fetch_all(&self.pool)
        .await?;

        let mut events = Vec::with_capacity(rows.len());
        for row in rows {
            let payload: String = row.get("payload");
            let event: E = serde_json::from_str(&payload)?;
            events.push(StoredEvent {
                sequence: row.get("id"),
                event_id: row.get("event_id"),
                aggregate_type: row.get("aggregate_type"),
                aggregate_id: row.get("aggregate_id"),
                event_type: row.get("event_type"),
                schema_version: row.get("schema_version"),
                event,
                command_id: row.get("command_id"),
                is_final: row.get::<i64, _>("final") != 0,
                created_at: row.get("created_at"),
            });
        }

        tracing::Span::current().record("event_count", events.len());
        tracing::debug!(
            event_count = events.len(),
            since = since,
            "queried events since sequence for SSE reconnection"
        );
        Ok(events)
    }

    /// Get the earliest global sequence in the event store.
    ///
    /// Returns `None` if the event store is empty.
    #[instrument(name = "event_store.earliest_sequence", skip(self))]
    pub async fn earliest_sequence(&self) -> Result<Option<i64>, EventStoreError> {
        let row = sqlx::query("SELECT MIN(id) as min_id FROM events")
            .fetch_one(&self.pool)
            .await?;
        Ok(row.get("min_id"))
    }

    /// Get the latest global sequence in the event store.
    ///
    /// Returns `None` if the event store is empty.
    #[instrument(name = "event_store.latest_sequence", skip(self))]
    pub async fn latest_sequence(&self) -> Result<Option<i64>, EventStoreError> {
        let row = sqlx::query("SELECT MAX(id) as max_id FROM events")
            .fetch_one(&self.pool)
            .await?;
        Ok(row.get("max_id"))
    }
}

impl<C, E> SqliteEventRepository<C, E>
where
    C: Identifier + DeciderType + Sync,
    E: Identifier + EventType + DeciderType + IsFinal + Serialize + DeserializeOwned + Clone + Sync,
{
    /// Save events with optional command_id for causation tracking.
    ///
    /// This is the primary save implementation with transaction-based optimistic locking.
    /// The fmodel-rust trait's `save()` delegates to this method with `command_id = None`.
    ///
    /// # Transaction isolation
    ///
    /// Uses SQLite IMMEDIATE transaction to acquire write lock before reading
    /// the current version, preventing race conditions where concurrent writers
    /// could claim the same `previous_id`.
    ///
    /// # Optimistic locking
    ///
    /// If another transaction commits between our BEGIN IMMEDIATE and INSERT,
    /// the UNIQUE constraint on `previous_id` will fail. This is caught and
    /// translated to `OptimisticLockingConflict`.
    #[instrument(
        name = "event_store.append",
        skip(self, events, command_id),
        fields(event_count = events.len()),
    )]
    pub async fn save_with_command(
        &self,
        events: &[E],
        command_id: Option<&str>,
    ) -> Result<Vec<(E, String)>, EventStoreError> {
        if events.is_empty() {
            return Ok(Vec::new());
        }

        // Take the write lock first. A transaction that reads and then wants to write is
        // refused at once, without waiting, when another one holds it.
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;

        let mut results = Vec::with_capacity(events.len());

        for event in events {
            let event_id = Uuid::new_v4().to_string();
            let aggregate_id = event.identifier();
            let aggregate_type = event.decider_type();
            let event_type = event.event_type();
            let is_final = if event.is_final() { 1_i64 } else { 0_i64 };
            let payload = serde_json::to_string(event)?;

            // Fetch latest version within transaction
            let previous_id: Option<String> = sqlx::query_scalar(
                r#"
                SELECT event_id
                FROM events
                WHERE aggregate_type = ? AND aggregate_id = ?
                ORDER BY id DESC
                LIMIT 1
                "#,
            )
            .bind(&aggregate_type)
            .bind(&aggregate_id)
            .fetch_optional(&mut *tx)
            .await?;

            let result = sqlx::query(
                r#"
                INSERT INTO events (
                    event_id, aggregate_type, aggregate_id, previous_id,
                    event_type, payload, command_id, final
                )
                VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                "#,
            )
            .bind(&event_id)
            .bind(&aggregate_type)
            .bind(&aggregate_id)
            .bind(&previous_id)
            .bind(&event_type)
            .bind(&payload)
            .bind(command_id)
            .bind(is_final)
            .execute(&mut *tx)
            .await;

            // Translate UNIQUE constraint violation on previous_id to OptimisticLockingConflict
            if let Err(sqlx::Error::Database(db_err)) = &result
                && db_err.message().contains("UNIQUE constraint failed")
                && db_err.message().contains("previous_id")
            {
                return Err(EventStoreError::optimistic_locking_conflict(
                    &aggregate_type,
                    &aggregate_id,
                ));
            }

            result?;
            results.push((event.clone(), event_id));
        }

        tx.commit().await?;

        // Emit metrics for each distinct aggregate type in the batch.
        // Typical batches contain events for a single aggregate, but the loop
        // handles mixed batches correctly.
        let mut counted: std::collections::HashMap<&str, u64> = std::collections::HashMap::new();
        for (event, _version) in &results {
            *counted.entry(leak_str(&event.decider_type())).or_default() += 1;
        }
        for (agg_type, count) in &counted {
            metrics::counter!("events_persisted_total", "aggregate_type" => *agg_type)
                .increment(*count);
        }

        tracing::debug!(
            event_count = results.len(),
            "persisted events to event store"
        );
        Ok(results)
    }
}

/// Intern aggregate type strings for use as metric labels.
///
/// The `metrics` crate requires `&'static str` for label values. Aggregate type
/// names are a small, fixed set of strings (e.g., "Todo", "Session"), so leaking
/// them is bounded and avoids per-call allocation of owned `String` labels.
fn leak_str(s: &str) -> &'static str {
    use std::sync::LazyLock;
    use std::sync::Mutex;

    static INTERNED: LazyLock<Mutex<std::collections::HashSet<&'static str>>> =
        LazyLock::new(|| Mutex::new(std::collections::HashSet::new()));

    let mut set = INTERNED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(&existing) = set.get(s) {
        return existing;
    }
    let leaked: &'static str = Box::leak(s.to_owned().into_boxed_str());
    set.insert(leaked);
    leaked
}

/// Implementation of fmodel-rust's EventRepository trait for SQLite.
///
/// The `Version` type is `String` representing the event UUID, used for
/// optimistic locking via the previous_id chain.
impl<C, E> EventRepository<C, E, String, EventStoreError> for SqliteEventRepository<C, E>
where
    C: Identifier + DeciderType + Sync + Send,
    E: Identifier
        + EventType
        + DeciderType
        + IsFinal
        + Serialize
        + DeserializeOwned
        + Clone
        + Sync
        + Send,
{
    /// Fetch all events for the aggregate identified by the command.
    ///
    /// Returns events ordered by global sequence (id), with each event
    /// paired with its event_id (version) for optimistic locking.
    #[instrument(
        name = "event_store.fetch_events",
        skip_all,
        fields(aggregate_type, aggregate_id, event_count)
    )]
    async fn fetch_events(&self, command: &C) -> Result<Vec<(E, String)>, EventStoreError> {
        let aggregate_id = command.identifier();
        let aggregate_type = command.decider_type();

        let span = tracing::Span::current();
        span.record("aggregate_type", aggregate_type.as_str());
        span.record("aggregate_id", aggregate_id.as_str());

        let rows = sqlx::query(
            r#"
            SELECT event_id, payload
            FROM events
            WHERE aggregate_type = ? AND aggregate_id = ?
            ORDER BY id
            "#,
        )
        .bind(&aggregate_type)
        .bind(&aggregate_id)
        .fetch_all(&self.pool)
        .await?;

        let mut events = Vec::with_capacity(rows.len());
        for row in rows {
            let event_id: String = row.get("event_id");
            let payload: String = row.get("payload");
            let event: E = serde_json::from_str(&payload)?;
            events.push((event, event_id));
        }

        span.record("event_count", events.len());
        tracing::debug!(event_count = events.len(), "fetched events for command");
        Ok(events)
    }

    /// Save events to the event store with optimistic locking.
    ///
    /// Delegates to `save_with_command()` with `command_id = None`.
    /// Use `save_with_command()` directly when causation tracking is needed.
    #[instrument(
        name = "event_store.save",
        skip_all,
        fields(event_count = events.len()),
    )]
    async fn save(&self, events: &[E]) -> Result<Vec<(E, String)>, EventStoreError> {
        self.save_with_command(events, None).await
    }

    /// Get the latest event_id (version) for the aggregate this event belongs to.
    ///
    /// Returns `None` if this would be the first event in the aggregate.
    /// Used for optimistic locking: the returned version becomes the
    /// previous_id of the next event.
    #[instrument(
        name = "event_store.version_provider",
        skip_all,
        fields(aggregate_type, aggregate_id)
    )]
    async fn version_provider(&self, event: &E) -> Result<Option<String>, EventStoreError> {
        let aggregate_id = event.identifier();
        let aggregate_type = event.decider_type();

        let span = tracing::Span::current();
        span.record("aggregate_type", aggregate_type.as_str());
        span.record("aggregate_id", aggregate_id.as_str());

        let row = sqlx::query(
            r#"
            SELECT event_id
            FROM events
            WHERE aggregate_type = ? AND aggregate_id = ?
            ORDER BY id DESC
            LIMIT 1
            "#,
        )
        .bind(&aggregate_type)
        .bind(&aggregate_id)
        .fetch_optional(&self.pool)
        .await?;

        let has_version = row.is_some();
        tracing::trace!(has_version, "checked aggregate version");
        Ok(row.map(|r| r.get("event_id")))
    }
}

/// SQL migration for the events table.
///
/// Embedded directly so tests can create the schema without depending on
/// the monolith's migrations directory.
pub const EVENTS_MIGRATION_SQL: &str = include_str!("events_migration.sql");

#[cfg(test)]
#[allow(clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::error::EventStoreErrorKind;
    use sqlx::sqlite::SqlitePoolOptions;

    // Test helpers - minimal event/command types for testing
    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
    struct TestEvent {
        id: String,
        data: String,
    }

    impl Identifier for TestEvent {
        fn identifier(&self) -> String {
            self.id.clone()
        }
    }

    impl EventType for TestEvent {
        fn event_type(&self) -> String {
            "TestEvent".to_string()
        }
    }

    impl DeciderType for TestEvent {
        fn decider_type(&self) -> String {
            "Test".to_string()
        }
    }

    impl IsFinal for TestEvent {
        fn is_final(&self) -> bool {
            false
        }
    }

    #[derive(Debug, Clone)]
    struct TestCommand {
        id: String,
    }

    impl Identifier for TestCommand {
        fn identifier(&self) -> String {
            self.id.clone()
        }
    }

    impl DeciderType for TestCommand {
        fn decider_type(&self) -> String {
            "Test".to_string()
        }
    }

    async fn create_test_pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("Failed to create test pool");

        // Run migration
        sqlx::query(EVENTS_MIGRATION_SQL)
            .execute(&pool)
            .await
            .expect("Failed to run migration");

        pool
    }

    #[tokio::test]
    async fn test_save_and_fetch_events() {
        let pool = create_test_pool().await;
        let repo: SqliteEventRepository<TestCommand, TestEvent> = SqliteEventRepository::new(pool);

        let event = TestEvent {
            id: "agg-1".to_string(),
            data: "test data".to_string(),
        };

        // Save event
        let saved = repo.save(std::slice::from_ref(&event)).await.unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].0, event);

        // Fetch events
        let command = TestCommand {
            id: "agg-1".to_string(),
        };
        let fetched = repo.fetch_events(&command).await.unwrap();
        assert_eq!(fetched.len(), 1);
        assert_eq!(fetched[0].0, event);
    }

    #[tokio::test]
    async fn many_saves_at_once_are_all_kept() {
        let folder = std::env::temp_dir().join(format!("ironstar-store-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let _ = std::fs::remove_file(folder.join("log.db"));
        let url = format!("sqlite:{}?mode=rwc", folder.join("log.db").display());
        let pool = SqlitePoolOptions::new().connect(&url).await.unwrap();
        sqlx::raw_sql(EVENTS_MIGRATION_SQL)
            .execute(&pool)
            .await
            .unwrap();
        let repo: SqliteEventRepository<TestCommand, TestEvent> = SqliteEventRepository::new(pool);

        let saves = (0..40).map(|n| {
            let repo = &repo;
            async move {
                let event = TestEvent {
                    id: format!("agg-{n}"),
                    data: String::new(),
                };
                repo.save(&[event]).await.map(|saved| saved.len())
            }
        });
        let refused: Vec<String> = futures::future::join_all(saves)
            .await
            .into_iter()
            .filter_map(|saved| saved.err().map(|e| e.to_string()))
            .collect();
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(refused, Vec::<String>::new());
    }

    #[tokio::test]
    async fn test_previous_id_chain() {
        let pool = create_test_pool().await;
        let repo: SqliteEventRepository<TestCommand, TestEvent> = SqliteEventRepository::new(pool);

        let event1 = TestEvent {
            id: "agg-1".to_string(),
            data: "first".to_string(),
        };
        let event2 = TestEvent {
            id: "agg-1".to_string(),
            data: "second".to_string(),
        };

        // Save first event (previous_id should be NULL)
        let saved1 = repo.save(&[event1]).await.unwrap();
        let version1 = saved1[0].1.clone();

        // Save second event (previous_id should be version1)
        let saved2 = repo.save(&[event2]).await.unwrap();
        let version2 = saved2[0].1.clone();

        // Verify chain via version_provider
        let latest_version = repo.version_provider(&saved2[0].0).await.unwrap();
        assert_eq!(latest_version, Some(version2.clone()));

        // Fetch all events - should be ordered
        let command = TestCommand {
            id: "agg-1".to_string(),
        };
        let events = repo.fetch_events(&command).await.unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].1, version1);
        assert_eq!(events[1].1, version2);
    }

    #[tokio::test]
    async fn test_query_all_and_since_sequence() {
        let pool = create_test_pool().await;
        let repo: SqliteEventRepository<TestCommand, TestEvent> = SqliteEventRepository::new(pool);

        // Save events for two aggregates
        let event1 = TestEvent {
            id: "agg-1".to_string(),
            data: "first".to_string(),
        };
        let event2 = TestEvent {
            id: "agg-2".to_string(),
            data: "second".to_string(),
        };
        let event3 = TestEvent {
            id: "agg-1".to_string(),
            data: "third".to_string(),
        };

        repo.save(&[event1]).await.unwrap();
        repo.save(&[event2]).await.unwrap();
        repo.save(&[event3]).await.unwrap();

        // Query all
        let all_events = repo.query_all().await.unwrap();
        assert_eq!(all_events.len(), 3);

        // Query since sequence 1 (should get events 2 and 3)
        let since_events = repo.query_since_sequence(1).await.unwrap();
        assert_eq!(since_events.len(), 2);
        assert_eq!(since_events[0].sequence, 2);
        assert_eq!(since_events[1].sequence, 3);
    }

    #[tokio::test]
    async fn test_sequence_bounds() {
        let pool = create_test_pool().await;
        let repo: SqliteEventRepository<TestCommand, TestEvent> = SqliteEventRepository::new(pool);

        // Empty store
        assert_eq!(repo.earliest_sequence().await.unwrap(), None);
        assert_eq!(repo.latest_sequence().await.unwrap(), None);

        // Add events
        let event = TestEvent {
            id: "agg-1".to_string(),
            data: "test".to_string(),
        };
        repo.save(&[event]).await.unwrap();

        assert_eq!(repo.earliest_sequence().await.unwrap(), Some(1));
        assert_eq!(repo.latest_sequence().await.unwrap(), Some(1));
    }

    // Test helper: event that marks aggregate as finalized
    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
    struct FinalTestEvent {
        id: String,
        data: String,
    }

    impl Identifier for FinalTestEvent {
        fn identifier(&self) -> String {
            self.id.clone()
        }
    }

    impl EventType for FinalTestEvent {
        fn event_type(&self) -> String {
            "FinalTestEvent".to_string()
        }
    }

    impl DeciderType for FinalTestEvent {
        fn decider_type(&self) -> String {
            "Test".to_string()
        }
    }

    impl IsFinal for FinalTestEvent {
        fn is_final(&self) -> bool {
            true
        }
    }

    #[tokio::test]
    async fn test_finalized_aggregate_rejects_new_events() {
        // Tests the check_not_final trigger: once an aggregate has a final event,
        // no further events can be appended to it.
        let pool = create_test_pool().await;
        let repo: SqliteEventRepository<TestCommand, FinalTestEvent> =
            SqliteEventRepository::new(pool.clone());

        // Save a final event
        let final_event = FinalTestEvent {
            id: "agg-final".to_string(),
            data: "closing event".to_string(),
        };
        repo.save(&[final_event]).await.unwrap();

        // Attempt to save another event to the same aggregate should fail
        let another_event = FinalTestEvent {
            id: "agg-final".to_string(),
            data: "should not be allowed".to_string(),
        };
        let result = repo.save(&[another_event]).await;

        assert!(result.is_err());
        let err = result.unwrap_err();
        let err_msg = err.to_string();
        assert!(
            err_msg.contains("finalized aggregate stream"),
            "Expected trigger error message, got: {err_msg}"
        );
    }

    #[tokio::test]
    async fn test_is_final_flag_round_trip() {
        // Verify that is_final=true is correctly stored and retrieved via query_all()
        let pool = create_test_pool().await;
        let repo: SqliteEventRepository<TestCommand, FinalTestEvent> =
            SqliteEventRepository::new(pool);

        let final_event = FinalTestEvent {
            id: "agg-final-rt".to_string(),
            data: "terminal state".to_string(),
        };
        repo.save(&[final_event]).await.unwrap();

        let stored_events = repo.query_all().await.unwrap();
        assert_eq!(stored_events.len(), 1);
        assert!(
            stored_events[0].is_final,
            "Expected is_final=true for FinalTestEvent"
        );
        assert_eq!(stored_events[0].event.data, "terminal state");
    }

    #[tokio::test]
    async fn test_non_final_event_flag_round_trip() {
        // Verify that is_final=false is correctly stored and retrieved
        let pool = create_test_pool().await;
        let repo: SqliteEventRepository<TestCommand, TestEvent> = SqliteEventRepository::new(pool);

        let event = TestEvent {
            id: "agg-normal".to_string(),
            data: "regular event".to_string(),
        };
        repo.save(&[event]).await.unwrap();

        let stored_events = repo.query_all().await.unwrap();
        assert_eq!(stored_events.len(), 1);
        assert!(
            !stored_events[0].is_final,
            "Expected is_final=false for TestEvent"
        );
    }

    #[tokio::test]
    async fn test_optimistic_locking_conflict_error_variant() {
        // Verify the OptimisticLockingConflict error variant can be constructed
        // and produces correct error messages and codes.
        let err = EventStoreError::optimistic_locking_conflict("Todo", "todo-123");

        assert_eq!(
            err.to_string(),
            "optimistic locking conflict for Todo/todo-123"
        );

        match err.kind() {
            EventStoreErrorKind::OptimisticLockingConflict {
                aggregate_type,
                aggregate_id,
            } => {
                assert_eq!(aggregate_type, "Todo");
                assert_eq!(aggregate_id, "todo-123");
            }
            _ => panic!("Expected OptimisticLockingConflict variant"),
        }
    }
}
