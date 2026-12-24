//! What an open page gets, whatever else is in the log and whenever it looks.

#![expect(clippy::expect_used, reason = "tests")]

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::Utc;
use futures::StreamExt;
use ironstar::application::query_session::handle_query_session_command;
use ironstar::application::todo::handle_todo_command;
use ironstar::domain::QuerySessionCommand;
use ironstar::domain::todo::commands::TodoCommand;
use ironstar::domain::todo::events::TodoEvent;
use ironstar::domain::todo::values::TodoId;
use ironstar::infrastructure::event_bus::EventBus;
use ironstar::infrastructure::event_store::{EVENTS_MIGRATION_SQL, SqliteEventRepository};
use ironstar::infrastructure::{
    AssetManifest, ZenohEventBus, open_embedded_session, test_prometheus_handle,
};
use ironstar::presentation::{analytics, todo};
use ironstar::state::AppState;
use ironstar_analytics::{QueryId, SqlQuery};
use sqlx::SqlitePool;
use sqlx::sqlite::SqlitePoolOptions;
use tower::ServiceExt;

struct Program {
    app: Router,
    pool: SqlitePool,
    bus: Arc<ZenohEventBus>,
}

impl Program {
    async fn start() -> Self {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("a log");
        sqlx::raw_sql(EVENTS_MIGRATION_SQL)
            .execute(&pool)
            .await
            .expect("its table");
        let session = open_embedded_session().await.expect("a bus");
        let bus = Arc::new(ZenohEventBus::new(Arc::new(session)));
        let state = AppState::new(
            pool.clone(),
            AssetManifest::default(),
            test_prometheus_handle(),
        )
        .with_event_bus(Arc::clone(&bus));
        let app = Router::new()
            .nest("/todos", todo::routes())
            .nest("/analytics", analytics::routes())
            .with_state(state);
        Self { app, pool, bus }
    }

    async fn add(&self, text: &str) {
        handle_todo_command(
            Arc::new(SqliteEventRepository::new(self.pool.clone())),
            Some(&*self.bus),
            TodoCommand::Create {
                id: TodoId::new(),
                text: text.to_owned(),
                created_at: Utc::now(),
            },
        )
        .await
        .expect("an entry");
    }

    async fn ask_a_query(&self) {
        handle_query_session_command(
            Arc::new(SqliteEventRepository::new(self.pool.clone())),
            Some(&*self.bus),
            QuerySessionCommand::StartQuery {
                query_id: QueryId::new(),
                sql: SqlQuery::new("select 1").expect("a query"),
                dataset_ref: None,
                chart_config: None,
                started_at: Utc::now(),
            },
        )
        .await
        .expect("a query");
    }

    async fn look(&self, feed: &str, last_event_id: Option<&str>) -> Body {
        let mut request = Request::builder().uri(feed);
        if let Some(id) = last_event_id {
            request = request.header("last-event-id", id);
        }
        let request = request.body(Body::empty()).expect("a request");
        let answer = self.app.clone().oneshot(request).await.expect("an answer");
        assert_eq!(answer.status(), StatusCode::OK, "{feed}");
        answer.into_body()
    }
}

/// What comes until nothing has come for a while.
async fn until_quiet(body: Body) -> String {
    let mut body = body.into_data_stream();
    let mut text = String::new();
    while let Ok(Some(Ok(chunk))) =
        tokio::time::timeout(Duration::from_millis(700), body.next()).await
    {
        text.push_str(&String::from_utf8_lossy(&chunk));
    }
    text
}

/// The list as it stands on the page in the end.
fn last_list(text: &str) -> &str {
    text.rsplit("event: datastar-patch-elements")
        .find(|patch| patch.contains("selector #todo-list"))
        .expect("a list")
}

const TODOS: &str = "/todos/api/feed";
const QUERIES: &str = "/analytics/api/feed";

#[tokio::test(flavor = "multi_thread")]
async fn a_log_holds_events_of_many_kinds() {
    let program = Program::start().await;
    program.add("Bread").await;
    program.ask_a_query().await;

    let todos = until_quiet(program.look(TODOS, None).await).await;
    assert!(last_list(&todos).contains("Bread"), "{todos}");
    let queries = until_quiet(program.look(QUERIES, None).await).await;
    assert!(queries.contains("event: QueryStarted"), "{queries}");
    assert!(!queries.contains("Bread"), "{queries}");
}

#[tokio::test(flavor = "multi_thread")]
async fn after_a_lost_connection_the_list_is_whole() {
    let program = Program::start().await;
    program.add("Bread").await;
    program.add("Milk").await;
    for last_seen in ["1", "2", "7", "nonsense"] {
        let text = until_quiet(program.look(TODOS, Some(last_seen)).await).await;
        let list = last_list(&text);
        assert!(
            list.contains("Bread") && list.contains("Milk"),
            "after {last_seen}: {text}"
        );
    }
    // The queries are sent one by one: only what is new.
    program.ask_a_query().await;
    assert!(
        !until_quiet(program.look(QUERIES, Some("3")).await)
            .await
            .contains("QueryStarted")
    );
    assert!(
        until_quiet(program.look(QUERIES, Some("2")).await)
            .await
            .contains("QueryStarted")
    );
}

/// The feed listens first and then reads the log. What is written in between it finds in the
/// log, and it hears of it too.
#[tokio::test(flavor = "multi_thread")]
async fn an_event_between_listening_and_reading_counts_once() {
    for feed in [TODOS, QUERIES] {
        let program = Program::start().await;
        // The only connection to the log is held, so the feed waits where it wants to read.
        let mut held = program.pool.acquire().await.expect("the connection");
        let look = program.look(feed, None);
        let write = async {
            let kind = if feed == TODOS {
                "Todo"
            } else {
                "QuerySession"
            };
            let told = program
                .bus
                .session()
                .declare_publisher(format!("events/{kind}/x"))
                .await
                .expect("a publisher");
            while !told.matching_status().await.expect("a status").matching() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            let (payload, name) = if feed == TODOS {
                let bread = r#"{"type":"Created","id":"8b5bd4a4-6f4f-4a7e-9a83-0d6d1f6a2c11","text":"Bread","created_at":"2026-01-01T00:00:00Z"}"#;
                (bread, "Created")
            } else {
                let query = r#"{"type":"QueryStarted","query_id":"8b5bd4a4-6f4f-4a7e-9a83-0d6d1f6a2c11","sql":"select 1","dataset_ref":null,"chart_config":null,"started_at":"2026-01-01T00:00:00Z"}"#;
                (query, "QueryStarted")
            };
            sqlx::query("INSERT INTO events (event_id, aggregate_type, aggregate_id, event_type, payload) VALUES ('8b5bd4a4-6f4f-4a7e-9a83-0d6d1f6a2c12', ?, 'x', ?, ?)")
                .bind(kind)
                .bind(name)
                .bind(payload)
                .execute(&mut *held)
                .await
                .expect("the event");
            if feed == TODOS {
                let event: TodoEvent = serde_json::from_str(payload).expect("an event");
                program.bus.publish(&event).await.expect("a notice");
            } else {
                told.put(payload).await.expect("a notice");
            }
            drop(held);
        };
        let (body, ()) = tokio::join!(look, write);
        let text = until_quiet(body).await;
        if feed == TODOS {
            let list = last_list(&text);
            assert_eq!(list.matches("Bread").count(), 1, "{text}");
        } else {
            assert_eq!(text.matches("event: QueryStarted").count(), 1, "{text}");
        }
    }
}
