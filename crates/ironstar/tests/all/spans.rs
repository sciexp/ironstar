//! The span of a request says what is known of it, for every page and command that there is.

#![expect(clippy::expect_used, clippy::panic, reason = "tests")]

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::sync::{Arc, Mutex, Once};

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use ironstar::infrastructure::{AssetManifest, MIGRATIONS};
use ironstar::presentation::{app_router, list};
use ironstar::state::AppState;
use ironstar_database::Database;
use ironstar_door::Verb;
use ironstar_event_bus::{ZenohEventBus, open_embedded_session};
use serde_json::{Value, json};
use tower::ServiceExt;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::{Layer, registry};

use crate::support::at_home;

type Fields = BTreeMap<&'static str, String>;

/// Keeps the fields of the spans of requests.
#[derive(Clone, Default)]
struct Kept(Arc<Mutex<Vec<(Id, Fields)>>>);

struct Into<'a>(&'a mut Fields);

impl Visit for Into<'_> {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        self.0.insert(field.name(), format!("{value:?}"));
    }

    /// It would arrive as a text, and nobody could reckon with it.
    fn record_u64(&mut self, field: &Field, value: u64) {
        panic!("{field} is an unsigned number: {value}");
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.0.insert(field.name(), value.to_owned());
    }
}

impl<S: tracing::Subscriber> Layer<S> for Kept {
    fn on_new_span(&self, span: &Attributes<'_>, id: &Id, _: Context<'_, S>) {
        if span.metadata().name() == "request" {
            let mut fields = Fields::new();
            span.record(&mut Into(&mut fields));
            let mut kept = self.0.lock().expect("the spans");
            kept.push((id.clone(), fields));
        }
    }

    fn on_record(&self, id: &Id, new: &Record<'_>, _: Context<'_, S>) {
        let mut kept = self.0.lock().expect("the spans");
        // The registry gives the number of a span that has ended to a new one.
        if let Some((_, fields)) = kept.iter_mut().rev().find(|(of, _)| of == id) {
            new.record(&mut Into(fields));
        }
    }
}

/// `tracing` decides once for the whole program whether a span is of use to anybody.
/// While only one subscriber is registered, it asks the thread that comes by first, and
/// a test without one would answer no for all. With this second one it asks both.
fn listen_on_every_thread() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        tracing::subscriber::set_global_default(registry()).expect("the first for all threads");
    });
}

struct Asked {
    kept: Kept,
    state: AppState,
}

impl Asked {
    async fn begin() -> (Self, tracing::subscriber::DefaultGuard) {
        let database = Database::in_memory().await.expect("a log");
        let tables = database.bring_up_to_date(&MIGRATIONS).await;
        tables.expect("its tables");
        Self::on(database)
    }

    fn on(database: Database) -> (Self, tracing::subscriber::DefaultGuard) {
        listen_on_every_thread();
        let kept = Kept::default();
        let guard = tracing::subscriber::set_default(registry().with(kept.clone()));
        let state = AppState::new(database, AssetManifest::default());
        (Self { kept, state }, guard)
    }

    /// The answer, and the one span that came of the request.
    async fn ask(&self, request: Request<Body>) -> (StatusCode, Value, Fields) {
        let answer = app_router(self.state.clone(), &at_home())
            .oneshot(request)
            .await
            .expect("an answer");
        let status = answer.status();
        let id = answer.headers().get("x-request-id").cloned();
        let id = id.expect("the name of the request");
        let kept = std::mem::take(&mut *self.kept.0.lock().expect("the spans"));
        assert_eq!(kept.len(), 1, "one span for a request");
        let fields = kept.into_iter().next().expect("a span").1;
        assert_eq!(
            fields.get("request_id").map(String::as_bytes),
            Some(id.as_bytes())
        );
        assert_eq!(
            fields.get("http.response.status_code"),
            Some(&status.as_u16().to_string())
        );
        let is_stream = fields
            .get("app.answer.stream")
            .is_some_and(|is| is == "true");
        if is_stream {
            return (status, Value::Null, fields);
        }
        let body = to_bytes(answer.into_body(), usize::MAX)
            .await
            .expect("a body");
        (
            status,
            serde_json::from_slice(&body).unwrap_or(Value::Null),
            fields,
        )
    }

    async fn send(
        &self,
        verb: &str,
        path: &str,
        body: &Value,
        key: Option<&str>,
    ) -> (StatusCode, Value, Fields) {
        let mut request = Request::builder().method(verb).uri(path);
        request = request.header("content-type", "application/json");
        if let Some(key) = key {
            request = request.header("idempotency-key", key);
        }
        let request = request.body(Body::from(body.to_string()));
        self.ask(request.expect("a request")).await
    }
}

fn says<'a>(fields: &'a Fields, field: &str) -> &'a str {
    fields.get(field).map_or("", String::as_str)
}

/// A command that is added to the program is asked here too, because the program names it itself.
#[tokio::test]
async fn every_command_says_which_it_was_and_what_became_of_it() {
    let (asked, _guard) = Asked::begin().await;
    let list = list();
    let mut commands = 0;
    for command in list.commands() {
        let verb = match command.verb {
            Verb::Post => "POST",
            Verb::Put => "PUT",
            Verb::Delete => "DELETE",
        };
        let id = uuid::Uuid::new_v4().to_string();
        let path = command
            .path
            .split('/')
            .map(|part| if part.starts_with('{') { &id } else { part });
        let path = path.collect::<Vec<_>>().join("/");
        let (status, _, fields) = asked.send(verb, &path, &json!({}), None).await;
        let name = command.name;
        assert_eq!(says(&fields, "app.command"), name);
        assert_eq!(says(&fields, "app.way"), "local", "{name}");
        assert_eq!(says(&fields, "http.route"), command.path, "{name}");
        assert_eq!(
            says(&fields, "otel.name"),
            format!("{verb} {}", command.path)
        );
        let became = match status.as_u16() {
            ..400 => "done",
            400..500 => "refused",
            500.. => "failed",
        };
        assert_eq!(says(&fields, "app.outcome"), became, "{name}: {status}");
        assert!(!format!("{fields:?}").contains(&id), "{name}: {fields:?}");
        commands += 1;
    }
    assert!(commands > 0, "there are commands");
}

#[tokio::test]
async fn a_command_is_done_then_repeated_and_a_refused_one_names_the_rule() {
    let (asked, _guard) = Asked::begin().await;
    let new = json!({ "text": "SecretText" });
    let (status, first, fields) = asked.send("POST", "/todos/api", &new, Some("a key")).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(says(&fields, "app.outcome"), "done");
    assert_eq!(says(&fields, "app.events.written"), "1");
    let (_, again, fields) = asked.send("POST", "/todos/api", &new, Some("a key")).await;
    assert_eq!(first, again);
    assert_eq!(says(&fields, "app.outcome"), "repeated");
    assert_eq!(says(&fields, "app.events.written"), "");

    let empty = json!({ "text": "" });
    let (status, answer, fields) = asked.send("POST", "/todos/api", &empty, None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(says(&fields, "app.outcome"), "refused");
    assert_eq!(says(&fields, "app.refused.by"), "EmptyText");
    assert_eq!(
        says(&fields, "otel.status_code"),
        "",
        "a refusal is no error of the program"
    );
    // What a person is shown leads to the span and to the log.
    assert_eq!(answer["errorId"], says(&fields, "request_id"));
}

#[tokio::test]
async fn a_failure_is_an_error_with_a_word_for_it() {
    // Its tables are missing.
    let (asked, _guard) = Asked::on(Database::in_memory().await.expect("a log"));
    let new = json!({ "text": "SecretText" });
    let (status, answer, fields) = asked.send("POST", "/todos/api", &new, None).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(says(&fields, "app.outcome"), "failed");
    assert_eq!(says(&fields, "otel.status_code"), "ERROR");
    assert_eq!(says(&fields, "error.type"), "Database");
    assert_eq!(answer["errorId"], says(&fields, "request_id"));
}

/// No route of ironstar waits like this, so the test brings its own.
#[tokio::test]
async fn who_has_waited_in_vain_is_told_apart_unless_something_was_refused() {
    use axum::routing::get;
    use ironstar_telemetry::{measure, tell};

    let (asked, _guard) = Asked::begin().await;
    let in_vain = async || tell::nothing_came();
    let refused = async || {
        tell::refused("AlreadyExists");
        tell::nothing_came();
    };
    let routes = axum::Router::new()
        .route("/vain", get(in_vain))
        .route("/refused", get(refused));
    let routes = routes.layer(axum::middleware::from_fn(measure));
    for (path, became) in [("/vain", "nothing"), ("/refused", "refused")] {
        let request = Request::get(path).body(Body::empty()).expect("a request");
        let _ = routes.clone().oneshot(request).await.expect("an answer");
        let kept = std::mem::take(&mut *asked.kept.0.lock().expect("the spans"));
        let (_, fields) = kept.first().expect("a span");
        assert_eq!(says(fields, "app.outcome"), became);
    }
}

/// A stream has begun when its span ends. A method or a path that somebody made up is not in it.
#[tokio::test(flavor = "multi_thread")]
async fn a_stream_says_so_and_what_nobody_knows_is_not_repeated() {
    let (mut asked, _guard) = Asked::begin().await;
    let session = open_embedded_session().await.expect("a bus");
    let bus = Arc::new(ZenohEventBus::new(Arc::new(session)));
    asked.state = asked.state.with_event_bus(bus);
    let feed = asked.send("GET", "/todos/api/feed", &Value::Null, None);
    let (_, _, fields) = feed.await;
    assert_eq!(says(&fields, "app.answer.stream"), "true");
    let made_up = asked.send("SECRET", "/SecretPlace", &Value::Null, None);
    let (status, _, fields) = made_up.await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(says(&fields, "otel.name"), "_OTHER none");
    let all = format!("{fields:?}").to_lowercase();
    assert!(!all.contains("secret"), "{all}");
}

/// Whoever closes the page before the answer has begun leaves a span without an outcome.
#[tokio::test]
async fn who_has_gone_before_the_answer_leaves_a_span_without_an_outcome() {
    let (asked, _guard) = Asked::begin().await;
    // What it sends never ends.
    let sent = futures::stream::pending::<Result<Vec<u8>, std::io::Error>>();
    let request = Request::post("/todos/api").header("content-type", "application/json");
    let request = request.body(Body::from_stream(sent)).expect("a request");
    let app = app_router(asked.state.clone(), &at_home());
    {
        let answering = std::pin::pin!(app.oneshot(request));
        assert!(futures::poll!(answering).is_pending());
    }
    let kept = std::mem::take(&mut *asked.kept.0.lock().expect("the spans"));
    let (_, fields) = kept.first().expect("a span");
    assert_eq!(says(fields, "http.route"), "/todos/api");
    assert_eq!(says(fields, "app.outcome"), "");
    assert_eq!(says(fields, "http.response.status_code"), "");
}
