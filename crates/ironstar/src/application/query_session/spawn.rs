//! Spawn-after-persist pattern for running queries.
//!
//! After a `QueryStarted` event is persisted, this module spawns a background
//! tokio task that:
//!
//! 1. Issues `BeginExecution` command through the Decider (persists `ExecutionBegan`)
//! 2. Runs the query on the tables
//! 3. Issues `CompleteQuery` or `FailQuery` command through the Decider
//!
//! All state transitions flow through the Decider, preserving the aggregate
//! invariant. The spawned task is just an async command issuer.
//!
//! # Error handling
//!
//! Errors in the spawned task are logged but do not propagate to the caller.
//! The caller has already received 202 Accepted after the initial `StartQuery`
//! command succeeded. Clients observe query progress via SSE events published
//! by the Decider's event bus integration.

use crate::domain::analytics::{QueryId, SqlQuery};
use crate::domain::query_session::{QuerySessionCommand, QuerySessionEvent};
use crate::infrastructure::analytics::Tables;
use crate::infrastructure::event_bus::ZenohEventBus;
use crate::infrastructure::event_store::SqliteEventRepository;
use chrono::Utc;
use std::sync::Arc;
use std::sync::{Mutex, PoisonError};
use tokio::task::{AbortHandle, JoinHandle};

use super::handlers::handle_query_session_command_zenoh;

/// Parameters extracted from a persisted `QueryStarted` event for spawning
/// its execution.
#[derive(Debug, Clone)]
pub struct QueryExecutionParams {
    /// The query ID from the `QueryStarted` event.
    pub query_id: QueryId,
    /// The SQL query to execute.
    pub sql: SqlQuery,
}

impl QueryExecutionParams {
    /// Extract execution parameters from a `QueryStarted` event.
    ///
    /// Returns `None` if the event is not a `QueryStarted` variant.
    #[must_use]
    pub fn from_event(event: &QuerySessionEvent) -> Option<Self> {
        match event {
            QuerySessionEvent::QueryStarted { query_id, sql, .. } => Some(Self {
                query_id: *query_id,
                sql: sql.clone(),
            }),
            _ => None,
        }
    }
}

/// The error text of a query that is kept, in characters. It repeats parts of the query.
const ERROR_MAX_LENGTH: usize = 500;

fn cut(error: String) -> String {
    match error.char_indices().nth(ERROR_MAX_LENGTH) {
        Some((end, _)) => format!("{}…", error.get(..end).unwrap_or_default()),
        None => error,
    }
}

/// The query that is being worked on, so that cancelling it also ends the work, at its
/// next pause.
#[derive(Debug, Clone, Default)]
pub struct RunningQuery(Arc<Mutex<Option<(QueryId, AbortHandle)>>>);

impl RunningQuery {
    /// Ends the work on the query before, which the session has left.
    pub(super) fn set(&self, query_id: QueryId, work: AbortHandle) {
        let mut running = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, before)) = running.replace((query_id, work)) {
            before.abort();
        }
    }

    /// Ends the work on this query. For another one it does nothing.
    pub fn stop(&self, query_id: QueryId) {
        let running = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((id, work)) = running.as_ref()
            && *id == query_id
        {
            work.abort();
        }
    }

    /// Whether the last query is still being worked on.
    #[must_use]
    pub fn is_working(&self) -> bool {
        let running = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        running
            .as_ref()
            .is_some_and(|(_, work)| !work.is_finished())
    }
}

/// Spawn a background task for query execution.
///
/// This function implements the spawn-after-persist pattern:
/// - Called after `QueryStarted` event is persisted
/// - Spawns a `tokio::spawn` task that issues commands back through the Decider
/// - Returns a `JoinHandle` for optional abort capability
///
/// The spawned task:
/// 1. Issues `BeginExecution` → Decider persists `ExecutionBegan`
/// 2. Runs the SQL query on the tables
/// 3. On success: issues `CompleteQuery` → Decider persists `QueryCompleted`
/// 4. On failure: issues `FailQuery` → Decider persists `QueryFailed`
///
/// # Arguments
///
/// * `event_repository` - Shared SQLite event repository for command handling
/// * `event_bus` - Optional Zenoh event bus for post-persist notification
/// * `tables` - The tables the query reads
/// * `params` - Query parameters extracted from the `QueryStarted` event
pub fn spawn_query_execution(
    event_repository: Arc<SqliteEventRepository<QuerySessionCommand, QuerySessionEvent>>,
    event_bus: Option<Arc<ZenohEventBus>>,
    tables: Tables,
    params: QueryExecutionParams,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let query_id = params.query_id;
        let sql = params.sql;

        // Step 1: Issue BeginExecution command
        let begin_cmd = QuerySessionCommand::BeginExecution {
            query_id,
            began_at: Utc::now(),
        };

        let bus_ref = event_bus.as_deref();
        if let Err(e) =
            handle_query_session_command_zenoh(Arc::clone(&event_repository), bus_ref, begin_cmd)
                .await
        {
            tracing::error!(
                query_id = %query_id,
                error = %e,
                "Failed to issue BeginExecution command"
            );
            return;
        }

        tracing::info!(query_id = %query_id, "Query execution began");

        // Step 2: Run the query
        let start_time = std::time::Instant::now();
        let query_result = tables.count(sql.as_str()).await;
        let duration_ms = u64::try_from(start_time.elapsed().as_millis()).unwrap_or(0);

        // Step 3: Issue completion or failure command
        match query_result {
            Ok(row_count) => {
                let complete_cmd = QuerySessionCommand::CompleteQuery {
                    query_id,
                    row_count,
                    duration_ms,
                    completed_at: Utc::now(),
                };

                if let Err(e) = handle_query_session_command_zenoh(
                    Arc::clone(&event_repository),
                    bus_ref,
                    complete_cmd,
                )
                .await
                {
                    tracing::error!(
                        query_id = %query_id,
                        error = %e,
                        "Failed to issue CompleteQuery command"
                    );
                    return;
                }

                tracing::info!(
                    query_id = %query_id,
                    row_count,
                    duration_ms,
                    "Query completed successfully"
                );
            }
            Err(e) => {
                let fail_cmd = QuerySessionCommand::FailQuery {
                    query_id,
                    error: cut(e.to_string()),
                    failed_at: Utc::now(),
                };

                if let Err(cmd_err) = handle_query_session_command_zenoh(
                    Arc::clone(&event_repository),
                    bus_ref,
                    fail_cmd,
                )
                .await
                {
                    tracing::error!(
                        query_id = %query_id,
                        original_error = %e,
                        command_error = %cmd_err,
                        "Failed to issue FailQuery command after query execution failure"
                    );
                    return;
                }

                tracing::warn!(
                    query_id = %query_id,
                    error = %e,
                    "Query execution failed"
                );
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_error_is_cut_between_two_characters() {
        let long = cut("é".repeat(9000));
        assert_eq!(long, format!("{}…", "é".repeat(ERROR_MAX_LENGTH)));
        assert_eq!(cut("no such table".to_owned()), "no such table");
    }

    #[tokio::test]
    async fn the_next_query_ends_the_work_on_the_one_before() {
        let running = RunningQuery::default();
        let first = tokio::spawn(std::future::pending::<()>());
        running.set(QueryId::new(), first.abort_handle());
        let id = QueryId::new();
        let second = tokio::spawn(std::future::pending::<()>());
        running.set(id, second.abort_handle());
        let first = tokio::time::timeout(std::time::Duration::from_secs(5), first).await;
        assert!(first.is_ok_and(|ended| ended.is_err_and(|e| e.is_cancelled())));

        running.stop(QueryId::new());
        assert!(running.is_working());
        running.stop(id);
        assert!(second.await.is_err_and(|e| e.is_cancelled()));
    }
}
