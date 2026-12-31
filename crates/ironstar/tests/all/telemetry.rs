//! What the program sends to a collector: how it goes, and nothing that people wrote or asked.

#![expect(clippy::expect_used, reason = "tests")]

use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use serde_json::json;

/// Ends the program, also when the test fails.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_collector_learns_nothing_that_people_wrote() {
    let got = Arc::new(Mutex::new(Vec::<u8>::new()));
    let kept = Arc::clone(&got);
    let collector = Router::new().fallback(move |body: Bytes| async move {
        kept.lock().expect("the bytes").extend_from_slice(&body);
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a port");
    let to = format!("http://{}", listener.local_addr().expect("its address"));
    tokio::spawn(async move { axum::serve(listener, collector).await });

    let folder = std::env::temp_dir().join(format!("ironstar-telemetry-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("data")).expect("a folder");
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|free| free.local_addr())
        .expect("a free port")
        .port();
    let _running = Running(
        Command::new(env!("CARGO_BIN_EXE_ironstar"))
            .arg("--local")
            .current_dir(&folder)
            .env("IRONSTAR_PORT", port.to_string())
            .env("IRONSTAR_DATA_DIR", folder.join("data"))
            .env("IRONSTAR_DATABASE", "log.db")
            .env("OTEL_EXPORTER_OTLP_ENDPOINT", &to)
            .env("OTEL_BSP_SCHEDULE_DELAY", "100")
            .env("OTEL_METRIC_EXPORT_INTERVAL", "100")
            // What it sends does not depend on what it logs.
            .env("RUST_LOG", "off")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("ironstar"),
    );
    let there = format!("http://127.0.0.1:{port}");
    let http = reqwest::Client::new();
    for tried in 0.. {
        if http.get(format!("{there}/health")).send().await.is_ok() {
            break;
        }
        assert!(tried < 600, "it does not start");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    for (place, body) in [
        ("/todos/api", json!({ "text": "SecretText" })),
        // Refused with a message that repeats it.
        (
            "/analytics/api/queries",
            json!({ "sql": "SELECT secret_column FROM secret_table" }),
        ),
        (
            "/workspace/api",
            json!({ "name": "SecretName", "visibility": "private" }),
        ),
    ] {
        let request = http.post(format!("{there}{place}")).json(&body);
        let request = request.header("cookie", "ironstar-session=SecretSession");
        let answer = request.send().await.expect("an answer");
        assert!(answer.status().is_success(), "{place} {}", answer.status());
    }
    let list: serde_json::Value = {
        let answer = http.get(format!("{there}/todos/api")).send().await;
        let body = answer.expect("an answer").text().await.expect("its text");
        serde_json::from_str(&body).expect("json")
    };
    let entry = list["todos"][0]["id"].as_str().expect("its id").to_owned();
    for place in [&format!("todos/api/{entry}"), "SecretPlace"] {
        let request = http.get(format!("{there}/{place}"));
        let request = request.header("x-request-id", "SecretRequest");
        let answer = request.send().await.expect("an answer");
        assert_ne!(answer.headers()["x-request-id"], "SecretRequest");
    }
    let _ = http
        .get(format!("{there}/health?code=SecretCode"))
        .send()
        .await;
    // Refused by a rule, not known as a method, and failed with a message that repeats it.
    let empty = http.post(format!("{there}/todos/api"));
    let _ = empty.json(&json!({ "text": "" })).send().await;
    let method = reqwest::Method::from_bytes(b"SECRETMETHOD").expect("a method");
    let _ = http.request(method, format!("{there}/health")).send().await;

    let sent = |what: &str| {
        let got = got.lock().expect("the bytes");
        got.windows(what.len()).any(|part| part == what.as_bytes())
    };
    // The query has ended, and the course of the three requests is there.
    for sign in [
        "ironstar.query.duration",
        "ironstar.events",
        "handler.todo.create",
        "GET /todos/api/{id}",
        "todo create",
        "EmptyText",
        "query_session",
    ] {
        for tried in 0.. {
            if sent(sign) {
                break;
            }
            assert!(tried < 600, "never sent: {sign}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
    // A limit between two groups of requests, as it is sent. The times are seconds.
    let limit = 0.075_f64.to_le_bytes();
    let got_limit = got
        .lock()
        .expect("the bytes")
        .windows(8)
        .any(|part| part == limit);
    assert!(got_limit, "the limits are not those for seconds");
    tokio::time::sleep(Duration::from_millis(500)).await;
    for library in ["duroxide", "lance", "datafusion", "turso"] {
        assert!(!sent(library), "a span of {library} was sent");
    }
    for secret in [
        "SecretText",
        "secret_column",
        "secret_table",
        "SecretName",
        "SecretSession",
        "SecretCode",
        "SecretPlace",
        "SECRETMETHOD",
        "SecretRequest",
        &entry,
        // A message, of the kind that each request writes into the program's own log.
        "started processing request",
    ] {
        assert!(!sent(secret), "{secret} was sent");
    }
    let _ = std::fs::remove_dir_all(&folder);
}
