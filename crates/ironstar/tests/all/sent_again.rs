//! A command that comes again under its idempotency key is stored once, and answered as the
//! first time.

#![expect(clippy::expect_used, reason = "tests")]

use crate::support::at_home;
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use ironstar::infrastructure::{AssetManifest, MIGRATIONS};
use ironstar::presentation::{todo, workspace};
use ironstar::state::AppState;
use ironstar_database::Database;
use ironstar_door::List;
use serde_json::{Value, json};
use tower::ServiceExt;

async fn todos(database: Database) -> Router {
    database
        .bring_up_to_date(&MIGRATIONS)
        .await
        .expect("its tables");
    let state = AppState::new(database, AssetManifest::default());
    List::default()
        .below("/todos", todo::list())
        .below("/workspace", workspace::list())
        .router(&at_home())
        .with_state(state)
}

async fn in_memory() -> Router {
    todos(Database::in_memory().await.expect("a log")).await
}

struct Folder(std::path::PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("ironstar-sent-again-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("a folder");
        Self(folder)
    }

    async fn app(&self) -> Router {
        let database = Database::open(&self.0.join("log.db")).await;
        todos(database.expect("a log")).await
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn ask(app: &Router, request: Request<Body>) -> (StatusCode, Value) {
    let answer = app.clone().oneshot(request).await.expect("an answer");
    let status = answer.status();
    let body = to_bytes(answer.into_body(), usize::MAX).await;
    let body = body.expect("a body");
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

/// Adds an entry, under a key if there is one.
async fn add(app: &Router, key: Option<&str>, text: &str) -> (StatusCode, Value) {
    let mut request = Request::post("/todos/api").header("content-type", "application/json");
    if let Some(key) = key {
        request = request.header("idempotency-key", key);
    }
    let body = Body::from(json!({ "text": text }).to_string());
    ask(app, request.body(body).expect("a request")).await
}

async fn texts(app: &Router) -> Vec<String> {
    let request = Request::get("/todos/api").body(Body::empty());
    let (_, list) = ask(app, request.expect("a request")).await;
    let todos = list.get("todos").and_then(Value::as_array);
    let todos = todos.expect("a list");
    let text = |todo: &Value| todo["text"].as_str().expect("a text").to_owned();
    todos.iter().map(text).collect()
}

#[tokio::test]
async fn an_entry_that_is_sent_again_is_added_once_and_answered_as_before() {
    let app = in_memory().await;
    let first = add(&app, Some("form/0"), "Bread").await;
    assert_eq!(first.0, StatusCode::ACCEPTED);
    assert_eq!(first.1["eventsCount"], 1);

    let again = add(&app, Some("form/0"), "Bread").await;
    assert_eq!(again, first);
    assert_eq!(texts(&app).await, ["Bread"]);

    // Without a key, and under the next one, it is a new entry.
    assert_ne!(add(&app, None, "Bread").await.1["id"], first.1["id"]);
    assert_ne!(
        add(&app, Some("form/1"), "Bread").await.1["id"],
        first.1["id"]
    );
    assert_eq!(texts(&app).await, ["Bread", "Bread", "Bread"]);
}

#[tokio::test]
async fn another_entry_under_a_key_that_was_used_is_refused_with_a_status_of_its_own() {
    let app = in_memory().await;
    add(&app, Some("form/0"), "Bread").await;

    let (status, said) = add(&app, Some("form/0"), "Bread and milk").await;
    assert_eq!(status, StatusCode::PRECONDITION_FAILED);
    assert_eq!(said["code"], "IDEMPOTENCY_KEY_REUSED");
    assert_eq!(texts(&app).await, ["Bread"]);
}

/// What was refused left nothing, so the key serves for the text that was mended.
#[tokio::test]
async fn the_key_of_a_refused_entry_serves_again() {
    let app = in_memory().await;
    assert_eq!(
        add(&app, Some("form/0"), "  ").await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        add(&app, Some("form/0"), "Bread").await.0,
        StatusCode::ACCEPTED
    );
    assert_eq!(texts(&app).await, ["Bread"]);
}

#[tokio::test]
async fn a_key_that_is_empty_or_too_long_is_refused_and_nothing_is_added() {
    let app = in_memory().await;
    for key in [String::new(), "k".repeat(201), "ä".to_owned()] {
        let request = Request::post("/todos/api")
            .header("content-type", "application/json")
            .header("idempotency-key", key.as_bytes())
            .body(Body::from(json!({ "text": "Bread" }).to_string()));
        let (status, _) = ask(&app, request.expect("a request")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{key}");
    }
    assert_eq!(
        add(&app, Some(&"k".repeat(200)), "Bread").await.0,
        StatusCode::ACCEPTED
    );
    assert_eq!(texts(&app).await, ["Bread"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_same_entry_twenty_times_at_once_is_added_once() {
    let folder = Folder::new("at-once");
    let app = folder.app().await;
    let answers = (0..20).map(|_| add(&app, Some("form/0"), "Bread"));
    let answers = futures::future::join_all(answers).await;
    assert_eq!(answers[0].0, StatusCode::ACCEPTED);
    assert!(answers.iter().all(|answer| *answer == answers[0]));
    assert_eq!(texts(&app).await, ["Bread"]);
}

#[tokio::test]
async fn an_entry_is_known_again_after_the_program_was_stopped_and_started() {
    let folder = Folder::new("started-again");
    let first = add(&folder.app().await, Some("form/0"), "Bread").await;
    let app = folder.app().await;
    assert_eq!(add(&app, Some("form/0"), "Bread").await, first);
    assert_eq!(texts(&app).await, ["Bread"]);
}

/// The route belongs to the request: the same key and body for another command is something else.
#[tokio::test]
async fn a_key_stands_for_one_route() {
    let app = in_memory().await;
    let (_, entry) = add(&app, Some("form/0"), "Bread").await;
    let id = entry["id"].as_str().expect("its id");
    let complete = Request::post(format!("/todos/api/{id}/complete"))
        .header("content-type", "application/json")
        .header("idempotency-key", "form/0")
        .body(Body::from(json!({ "text": "Bread" }).to_string()));
    let (status, _) = ask(&app, complete.expect("a request")).await;
    assert_eq!(status, StatusCode::PRECONDITION_FAILED);
}

/// A workspace, and a dashboard and a query in it: what begins something answers with the id of
/// the first time.
#[tokio::test]
async fn what_begins_something_begins_it_once() {
    let app = in_memory().await;
    let begin = |place: String, key: &'static str, body: Value| {
        let request = Request::post(place)
            .header("content-type", "application/json")
            .header("idempotency-key", key)
            .body(Body::from(body.to_string()));
        let app = app.clone();
        async move { ask(&app, request.expect("a request")).await }
    };
    let named = json!({ "name": "Ours", "visibility": "private" });
    let workspace = begin("/workspace/api".to_owned(), "new/0", named.clone()).await;
    assert_eq!(workspace.0, StatusCode::ACCEPTED);
    let again = begin("/workspace/api".to_owned(), "new/0", named.clone()).await;
    assert_eq!(again, workspace);
    let next = begin("/workspace/api".to_owned(), "new/1", named).await;
    assert_ne!(next.1["id"], workspace.1["id"]);

    let id = workspace.1["id"].as_str().expect("its id");
    let dashboards = format!("/workspace/api/{id}/dashboard");
    let dashboard = begin(dashboards.clone(), "board/0", json!({ "name": "First" })).await;
    assert_eq!(dashboard.0, StatusCode::ACCEPTED);
    let again = begin(dashboards, "board/0", json!({ "name": "First" })).await;
    assert_eq!(again, dashboard);

    let queries = format!("/workspace/api/{id}/query");
    let kept = json!({ "name": "All", "sql": "select 1", "datasetRef": "./days"  });
    let query = begin(queries.clone(), "query/0", kept.clone()).await;
    assert_eq!(query.0, StatusCode::ACCEPTED);
    assert_eq!(begin(queries, "query/0", kept).await, query);
}
