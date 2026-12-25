//! Many requests at the same moment are decided one after the other. When a command is
//! decided in one transaction and saved in another, this test finds the event twenty times.

#![expect(clippy::expect_used, reason = "tests")]

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::Request;
use ironstar::infrastructure::event_store::EVENTS_MIGRATION_SQL;
use ironstar::infrastructure::{AssetManifest, test_prometheus_handle};
use ironstar::presentation::todo;
use ironstar::state::AppState;
use serde_json::{Value, json};
use sqlx::sqlite::SqlitePoolOptions;
use tower::ServiceExt;

async fn post(app: &Router, uri: &str, body: Value) -> Value {
    let request = Request::post(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .expect("a request");
    let answer = app.clone().oneshot(request).await.expect("an answer");
    let status = answer.status();
    let body = to_bytes(answer.into_body(), usize::MAX)
        .await
        .expect("a body");
    assert!(
        status.is_success(),
        "{uri}: {status} {}",
        String::from_utf8_lossy(&body)
    );
    serde_json::from_slice(&body).expect("json")
}

#[tokio::test(flavor = "multi_thread")]
async fn the_same_wish_twenty_times_is_written_once() {
    let folder = std::env::temp_dir().join(format!("ironstar-at-once-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder");
    let database = format!("sqlite:{}?mode=rwc", folder.join("log.db").display());
    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect(&database)
        .await
        .expect("a log");
    sqlx::raw_sql(EVENTS_MIGRATION_SQL)
        .execute(&pool)
        .await
        .expect("its table");
    let state = AppState::new(pool, AssetManifest::default(), test_prometheus_handle());
    let app = Router::new()
        .nest("/todos", todo::routes())
        .layer(axum::Extension(ironstar::presentation::Guest::local()))
        .with_state(state);

    let mut written = Vec::new();
    for round in 0..5 {
        let entry = post(&app, "/todos/api", json!({ "text": "Bread" })).await;
        let id = entry["id"].as_str().expect("its id").to_owned();
        let complete = format!("/todos/api/{id}/complete");
        let answers = (0..20).map(|_| post(&app, &complete, json!({})));
        let answers = futures::future::join_all(answers).await;
        let events: i64 = answers
            .iter()
            .filter_map(|a| a["eventsCount"].as_i64())
            .sum();
        written.push((round, events));
    }
    let _ = std::fs::remove_dir_all(&folder);
    assert_eq!(written, [(0, 1), (1, 1), (2, 1), (3, 1), (4, 1)]);
}
