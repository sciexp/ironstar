//! QuerySession query handlers for View-based state computation.
//!
//! Query handlers fetch events and fold them through the QuerySessionView
//! to compute current state on demand. QuerySession is a singleton aggregate
//! ("default-session"), so queries do not require an aggregate ID parameter.

use crate::infrastructure::error::InfrastructureError;
use ironstar_analytics::query_session::QuerySessionEvent;
use ironstar_analytics::views::query_session::{
    QueryHistoryEntry, QuerySessionViewState, query_session_view,
};
use ironstar_event_store::EventRepository;

/// Query the current session state by replaying events through the View.
///
/// Returns the full `QuerySessionViewState` including current status,
/// query history, and counters. Returns the View's initial state (idle,
/// empty history) if no events exist.
pub async fn query_session_state<C>(
    repo: &EventRepository<C, QuerySessionEvent>,
) -> Result<QuerySessionViewState, InfrastructureError> {
    let events = repo
        .fetch_events_by_aggregate("QuerySession", &repo.own("default-session"))
        .await?;

    let view = query_session_view();
    let initial_state = (view.initial_state)();

    let state = events
        .iter()
        .fold(initial_state, |state, (event, _version)| {
            (view.evolve)(&state, event)
        });

    Ok(state)
}

/// Query the history of completed, failed, and canceled queries.
///
/// Convenience wrapper over `query_session_state` that extracts just the
/// history entries. Returns an empty Vec if no queries have reached a
/// terminal state.
pub async fn query_query_history<C>(
    repo: &EventRepository<C, QuerySessionEvent>,
) -> Result<Vec<QueryHistoryEntry>, InfrastructureError> {
    let state = query_session_state(repo).await?;
    Ok(state.query_history)
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use crate::application::give;
    use chrono::Utc;
    use ironstar_analytics::query_session::QuerySessionCommand;
    use ironstar_analytics::{QueryId, SqlQuery};
    use ironstar_database::Database;
    use ironstar_event_bus::ZenohEventBus;
    use std::sync::Arc;

    async fn create_test_database() -> Database {
        let database = Database::in_memory().await.expect("a database");
        let tables = database.bring_up_to_date(&[ironstar_event_store::EVENTS_MIGRATION_SQL]);
        tables.await.expect("its tables");
        database
    }

    const NO_EVENT_BUS: Option<&ZenohEventBus> = None;

    #[tokio::test]
    async fn query_empty_returns_idle() {
        let database = create_test_database().await;
        let repo: EventRepository<QuerySessionCommand, QuerySessionEvent> =
            EventRepository::new(database);

        let state = query_session_state(&repo)
            .await
            .expect("query should succeed");

        assert!(state.is_idle());
        assert!(state.query_history.is_empty());
        assert_eq!(state.total_finished(), 0);
    }

    #[tokio::test]
    async fn query_after_start_shows_pending() {
        let database = create_test_database().await;
        let repo = Arc::new(EventRepository::new(database));

        let command = QuerySessionCommand::StartQuery {
            query_id: QueryId::new(),
            sql: SqlQuery::new("SELECT 1").unwrap(),
            dataset_ref: None,
            chart_config: None,
            started_at: Utc::now(),
        };
        give(&repo, NO_EVENT_BUS, command)
            .await
            .expect("start should succeed");

        let state = query_session_state(&repo)
            .await
            .expect("query should succeed");

        assert!(state.is_in_progress());
        assert!(state.query_history.is_empty());
    }

    #[tokio::test]
    async fn query_history_empty_before_terminal() {
        let database = create_test_database().await;
        let repo = Arc::new(EventRepository::new(database));

        let command = QuerySessionCommand::StartQuery {
            query_id: QueryId::new(),
            sql: SqlQuery::new("SELECT 1").unwrap(),
            dataset_ref: None,
            chart_config: None,
            started_at: Utc::now(),
        };
        give(&repo, NO_EVENT_BUS, command)
            .await
            .expect("start should succeed");

        let history = query_query_history(&repo)
            .await
            .expect("query should succeed");

        assert!(history.is_empty());
    }

    #[tokio::test]
    async fn query_history_populated_after_completion() {
        let database = create_test_database().await;
        let repo = Arc::new(EventRepository::new(database));

        let qid = QueryId::new();

        // Start query
        let start = QuerySessionCommand::StartQuery {
            query_id: qid,
            sql: SqlQuery::new("SELECT 1").unwrap(),
            dataset_ref: None,
            chart_config: None,
            started_at: Utc::now(),
        };
        give(&repo, NO_EVENT_BUS, start)
            .await
            .expect("start should succeed");

        // Begin execution
        let began = QuerySessionCommand::BeginExecution {
            query_id: qid,
            began_at: Utc::now(),
        };
        give(&repo, NO_EVENT_BUS, began)
            .await
            .expect("began should succeed");

        // Complete query
        let complete = QuerySessionCommand::CompleteQuery {
            query_id: qid,
            row_count: 42,
            duration_ms: 150,
            completed_at: Utc::now(),
        };
        give(&repo, NO_EVENT_BUS, complete)
            .await
            .expect("complete should succeed");

        let history = query_query_history(&repo)
            .await
            .expect("query should succeed");

        assert_eq!(history.len(), 1);
        assert_eq!(history[0].query_id, qid);
    }

    #[tokio::test]
    async fn a_canceled_query_of_the_first_public_version_is_read() {
        let database = create_test_database().await;
        let stored = r#"
            INSERT INTO events (event_id, aggregate_type, aggregate_id, previous_id, event_type, payload)
            VALUES
            ('b5a4f5a2-3a5c-4be5-9f0e-3f1c6f1d0a01', 'QuerySession', 'default-session', NULL, 'QueryStarted',
             '{"type":"QueryStarted","query_id":"0d11828d-de6f-4366-9d1a-922b3c0206c6","sql":"SELECT 1","started_at":"2026-08-28T20:36:37Z"}'),
            ('b5a4f5a2-3a5c-4be5-9f0e-3f1c6f1d0a02', 'QuerySession', 'default-session',
             'b5a4f5a2-3a5c-4be5-9f0e-3f1c6f1d0a01', 'QueryCancelled',
             '{"type":"QueryCancelled","query_id":"0d11828d-de6f-4366-9d1a-922b3c0206c6","reason":"too slow","cancelled_at":"2026-08-28T20:36:38Z"}');
        "#;
        let writing = database.write().await.expect("to write");
        writing.script(stored).await.expect("its events");
        writing.commit().await.expect("kept");

        let repo = EventRepository::<QuerySessionCommand, QuerySessionEvent>::new(database);
        let state = query_session_state(&repo).await.expect("the queries");
        assert_eq!(state.canceled_count, 1);
        assert_eq!(state.query_history.len(), 1);
    }
}
