//! What an open page gets, whatever else is in the log and whenever it looks.

#![expect(clippy::expect_used, reason = "tests")]

use crate::support::at_home;
use ironstar_door::List;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::Utc;
use futures::StreamExt;
use ironstar::application::{give, given};
use ironstar::infrastructure::AssetManifest;
use ironstar::presentation::{analytics, todo};
use ironstar::state::AppState;
use ironstar_analytics::query_session::QuerySessionCommand;
use ironstar_analytics::{QueryId, SqlQuery};
use ironstar_database::Database;
use ironstar_event_bus::{EventBus, ZenohEventBus, open_embedded_session};
use ironstar_event_store::{EVENTS_MIGRATION_SQL, EventRepository, Sent};
use ironstar_todo::{TodoCommand, TodoEvent, TodoId};
use tower::ServiceExt;

struct Program {
    app: Router,
    database: Database,
    bus: Arc<ZenohEventBus>,
}

impl Program {
    async fn start() -> Self {
        let database = Database::in_memory().await.expect("a database");
        database
            .bring_up_to_date(&[EVENTS_MIGRATION_SQL])
            .await
            .expect("its table");
        let session = open_embedded_session().await.expect("a bus");
        let bus = Arc::new(ZenohEventBus::new(Arc::new(session)));
        let state = AppState::new(database.clone(), AssetManifest::default())
            .with_event_bus(Arc::clone(&bus));
        let app = List::default()
            .below("/todos", todo::list())
            .below("/analytics", analytics::list())
            .router(&at_home())
            .with_state(state);
        Self { app, database, bus }
    }

    async fn add(&self, text: &str) {
        give(
            &EventRepository::new(self.database.clone()),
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
        give(
            &EventRepository::new(self.database.clone()),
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

/// What comes until nothing has come for a while. The first of it may take longer
/// on a machine that is fully loaded.
async fn until_quiet(body: Body) -> String {
    let mut body = body.into_data_stream();
    let mut text = String::new();
    let mut wait = Duration::from_secs(4);
    while let Ok(Some(Ok(chunk))) = tokio::time::timeout(wait, body.next()).await {
        text.push_str(&String::from_utf8_lossy(&chunk));
        wait = Duration::from_millis(700);
    }
    text
}

/// The list as it stands on the page in the end.
fn last_list(text: &str) -> &str {
    text.rsplit("event: datastar-patch-elements")
        .find(|patch| patch.contains(r#"id="todo-list""#))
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
        // The only connection to the log is held, so the feed has to wait before it can read.
        let held = program.database.write().await.expect("the connection");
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
            let insert = "INSERT INTO events (event_id, aggregate_type, aggregate_id, event_type, payload) VALUES ('8b5bd4a4-6f4f-4a7e-9a83-0d6d1f6a2c12', ?, 'x', ?, ?)";
            held.change(insert, [kind, name, payload])
                .await
                .expect("the event");
            if feed == TODOS {
                let event: TodoEvent = serde_json::from_str(payload).expect("an event");
                program.bus.publish(&event).await.expect("a notice");
            } else {
                told.put(payload).await.expect("a notice");
            }
            held.commit().await.expect("saved");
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

/// The pages are told when something was stored, and a repetition stores nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_command_that_comes_again_tells_the_pages_nothing() {
    let program = Program::start().await;
    let mut notices = program.bus.notices(&["Todo"]).await.expect("a listener");
    let log = EventRepository::new(program.database.clone());
    let sent = Sent::new("form/0", "bread");
    let add = || {
        let command = TodoCommand::Create {
            id: TodoId::new(),
            text: "Bread".to_owned(),
            created_at: Utc::now(),
        };
        given(&log, Some(&*program.bus), command, sent.as_ref())
    };
    assert!(!add().await.expect("an entry").before);
    let heard = tokio::time::timeout(Duration::from_secs(5), notices.next()).await;
    assert_eq!(heard.expect("a notice"), Some(()));

    assert!(add().await.expect("known").before);
    let heard = tokio::time::timeout(Duration::from_millis(500), notices.next()).await;
    assert!(heard.is_err(), "the pages were told of a repetition");
}
