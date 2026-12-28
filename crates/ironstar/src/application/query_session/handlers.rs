//! Starting a query, and ending one that was cut off.

use crate::application::error::CommandPipelineError;
use crate::application::give::{Given, give, given};
use ironstar_analytics::query_session::{
    QuerySessionCommand, QuerySessionEvent, query_session_decider,
};
use ironstar_analytics_infra::Readable;
use ironstar_event_bus::ZenohEventBus;
use ironstar_event_store::{EventRepository, Sent};
use std::sync::Arc;

use super::spawn::{QueryExecutionParams, RunningQuery, spawn_query_execution};

/// Gives a command to the query session, and runs the query that it starts.
///
/// [`given`] saves the events and publishes them. For each `QueryStarted` among them, this
/// function then spawns a task that runs the query. A command that came before under its
/// idempotency key starts nothing: its query was started then. That task gives the commands that follow
/// (`BeginExecution`, then `CompleteQuery` or `FailQuery`) with [`give`] itself, which does not
/// spawn anything. So a handler has to give `StartQuery` here: with [`give`] alone the query
/// would be in the log and never run.
pub async fn start_query(
    event_repository: Arc<EventRepository<QuerySessionCommand, QuerySessionEvent>>,
    event_bus: Option<Arc<ZenohEventBus>>,
    tables: Readable,
    running_query: &RunningQuery,
    command: QuerySessionCommand,
    sent: Option<&Sent>,
) -> Result<Vec<(QuerySessionEvent, String)>, CommandPipelineError> {
    let bus_ref = event_bus.as_deref();
    let Given {
        events: saved_events,
        before,
    } = given(&event_repository, bus_ref, command, sent).await?;
    if before {
        return Ok(saved_events);
    }

    // A query is run only after its `QueryStarted` is in the log.
    for (event, _version) in &saved_events {
        if let Some(params) = QueryExecutionParams::from_event(event) {
            let query_id = params.query_id;
            let work = spawn_query_execution(
                Arc::new(event_repository.of(event_repository.actor().himself())),
                event_bus.clone(),
                tables.clone(),
                params,
            );
            running_query.set(
                event_repository.actor().name(),
                query_id,
                work.abort_handle(),
            );
        }
    }

    Ok(saved_events)
}

/// Ends a query that was cut off when the program stopped. To be called once at the
/// start, before anybody can ask.
pub async fn end_interrupted_query(
    log: Arc<EventRepository<QuerySessionCommand, QuerySessionEvent>>,
) -> Result<bool, CommandPipelineError> {
    let decider = query_session_decider();
    let mut ended = false;
    for actor in log.owners("QuerySession").await? {
        let log = log.of(actor);
        let events = log
            .fetch_events_by_aggregate("QuerySession", &log.own("default-session"))
            .await?;
        let session = events
            .iter()
            .fold((decider.initial_state)(), |s, (event, _)| {
                (decider.evolve)(&s, event)
            });
        if let Some(command) = session.on_start(chrono::Utc::now()) {
            give(&log, None, command).await?;
            ended = true;
        }
    }
    Ok(ended)
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use chrono::Utc;
    use ironstar_analytics::query_session::{QuerySessionErrorKind, QuerySessionEvent};
    use ironstar_analytics::{QueryId, SqlQuery};
    use ironstar_database::Database;
    use ironstar_event_bus::ZenohEventBus;

    async fn create_test_database() -> Database {
        let database = Database::in_memory().await.expect("a database");
        let tables = database.bring_up_to_date(&[ironstar_event_store::EVENTS_MIGRATION_SQL]);
        tables.await.expect("its tables");
        database
    }

    // Type alias for None event bus to satisfy generic constraint
    const NO_EVENT_BUS: Option<&ZenohEventBus> = None;

    fn sample_query_id() -> QueryId {
        QueryId::new()
    }

    fn sample_sql() -> SqlQuery {
        SqlQuery::try_from("SELECT 1".to_string()).expect("valid SQL")
    }

    #[tokio::test]
    async fn start_query_succeeds() {
        let database = create_test_database().await;
        let repo = Arc::new(EventRepository::new(database));

        let command = QuerySessionCommand::StartQuery {
            query_id: sample_query_id(),
            sql: sample_sql(),
            dataset_ref: None,
            chart_config: None,
            started_at: Utc::now(),
        };

        let result = give(&repo, NO_EVENT_BUS, command).await;
        assert!(result.is_ok());
        let events = result.expect("command should succeed");
        assert_eq!(events.len(), 1);
        assert!(matches!(
            events[0].0,
            QuerySessionEvent::QueryStarted { .. }
        ));
    }

    #[tokio::test]
    async fn duplicate_start_fails() {
        let database = create_test_database().await;
        let repo = Arc::new(EventRepository::new(database));

        let now = Utc::now();

        // First start succeeds
        let command1 = QuerySessionCommand::StartQuery {
            query_id: sample_query_id(),
            sql: sample_sql(),
            dataset_ref: None,
            chart_config: None,
            started_at: now,
        };
        let _ = give(&repo, NO_EVENT_BUS, command1)
            .await
            .expect("first start should succeed");

        // Second start fails with QueryAlreadyInProgress
        let command2 = QuerySessionCommand::StartQuery {
            query_id: sample_query_id(),
            sql: sample_sql(),
            dataset_ref: None,
            chart_config: None,
            started_at: now,
        };
        let result = give(&repo, NO_EVENT_BUS, command2).await;
        assert!(result.is_err());

        match result.expect_err("duplicate start should fail") {
            CommandPipelineError::QuerySession(ref e)
                if *e.kind() == QuerySessionErrorKind::QueryAlreadyInProgress => {}
            other => panic!("Expected QueryAlreadyInProgress, got: {other:?}"),
        }
    }

    #[tokio::test]
    async fn full_query_lifecycle() {
        let database = create_test_database().await;
        let repo = Arc::new(EventRepository::new(database));

        let query_id = sample_query_id();
        let now = Utc::now();

        // Start query
        let start = QuerySessionCommand::StartQuery {
            query_id,
            sql: sample_sql(),
            dataset_ref: None,
            chart_config: None,
            started_at: now,
        };
        let _ = give(&repo, NO_EVENT_BUS, start)
            .await
            .expect("start should succeed");

        // Begin execution
        let begin = QuerySessionCommand::BeginExecution {
            query_id,
            began_at: now,
        };
        let events = give(&repo, NO_EVENT_BUS, begin)
            .await
            .expect("begin execution should succeed");
        assert_eq!(events.len(), 1);

        // Complete query
        let complete = QuerySessionCommand::CompleteQuery {
            query_id,
            row_count: 42,
            duration_ms: 150,
            completed_at: now,
        };
        let events = give(&repo, NO_EVENT_BUS, complete)
            .await
            .expect("complete should succeed");
        assert_eq!(events.len(), 1);

        // The next query follows at once
        let next = QuerySessionCommand::StartQuery {
            query_id: QueryId::new(),
            sql: sample_sql(),
            dataset_ref: None,
            chart_config: None,
            started_at: now,
        };
        let events = give(&repo, NO_EVENT_BUS, next)
            .await
            .expect("the next query should start");
        assert_eq!(events.len(), 1);
    }

    #[tokio::test]
    async fn a_query_that_was_cut_off_is_ended_at_the_start() {
        for begun in [false, true] {
            let repo = Arc::new(EventRepository::new(create_test_database().await));
            let start = |query_id| QuerySessionCommand::StartQuery {
                query_id,
                sql: sample_sql(),
                dataset_ref: None,
                chart_config: None,
                started_at: Utc::now(),
            };
            let give = |command| give(&repo, NO_EVENT_BUS, command);
            let query_id = QueryId::new();
            give(start(query_id)).await.expect("start");
            if begun {
                give(QuerySessionCommand::BeginExecution {
                    query_id,
                    began_at: Utc::now(),
                })
                .await
                .expect("begin");
            }
            assert!(give(start(QueryId::new())).await.is_err());

            assert!(
                end_interrupted_query(Arc::clone(&repo))
                    .await
                    .expect("the start")
            );
            assert!(
                !end_interrupted_query(Arc::clone(&repo))
                    .await
                    .expect("another start")
            );
            give(start(QueryId::new())).await.expect("the next query");
        }
    }
}
