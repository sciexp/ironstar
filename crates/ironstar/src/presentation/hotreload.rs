//! Dev-only hot reload SSE endpoint.
//!
//! Provides a `GET /reload` endpoint that enables browser hot-reload during
//! development. This module is gated behind `#[cfg(debug_assertions)]` so it
//! only exists in dev builds.
//!
//! # Mechanism
//!
//! The layout template (`layout.rs`) injects a Datastar `@get('/reload', ...)`
//! directive in debug builds. Datastar opens an SSE connection to `/reload`.
//!
//! On the initial page load, the endpoint sends a keep-alive event with an
//! `id` field and holds the connection open. When `cargo-watch` rebuilds and
//! restarts the server, the SSE connection drops. Datastar's retry logic
//! reconnects to `/reload` with `Last-Event-ID` from the previous connection.
//! The id names the running server, so a new server sees that the page came from another and
//! sends a `datastar-patch-elements` event with a script that calls `window.location.reload()`.
//! The same server must not send it: Firefox ends the stream when a link is clicked, Datastar
//! asks again at once, and a reload would then cancel the way to the next page.
//!
//! # Routes
//!
//! - `GET /reload` - SSE endpoint for dev hot reload

use std::convert::Infallible;
use std::sync::LazyLock;

use axum::http::HeaderMap;
use axum::{
    Router,
    response::sse::{Event, Sse},
    routing::get,
};
use datastar::prelude::ExecuteScript;
use futures::stream::{self, Stream, StreamExt};
use std::time::Duration;

/// Names this start of the server.
static SERVER: LazyLock<String> = LazyLock::new(|| uuid::Uuid::new_v4().to_string());

/// SSE endpoint that triggers a browser page reload after a restart of the server.
///
/// To a page of this server, or one that asks for the first time, sends a keep-alive event with
/// an `id` field and holds the connection open via periodic heartbeats.
///
/// To a page of another server (`Last-Event-ID`), sends a script that calls `window.location.reload()`,
/// as a `datastar-patch-elements` event. This triggers after cargo-watch restarts
/// the server: the old connection drops, Datastar reconnects with the stored
/// event ID, and the new server sends the reload command.
pub async fn reload_handler(
    headers: HeaderMap,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let of_another = headers
        .get("Last-Event-ID")
        .is_some_and(|id| id.as_bytes() != SERVER.as_bytes());

    let initial_event = if of_another {
        ExecuteScript::new("window.location.reload()").into()
    } else {
        Event::default().id(SERVER.as_str()).comment("connected")
    };

    let initial = stream::once(async move { Ok(initial_event) });

    let heartbeats = stream::unfold((), |()| async {
        tokio::time::sleep(Duration::from_secs(15)).await;
        Some((Ok(Event::default().comment("keepalive")), ()))
    });

    Sse::new(initial.chain(heartbeats))
}

/// Creates the hot reload router.
///
/// # Routes
///
/// - `GET /reload` - SSE endpoint for dev hot reload
pub fn routes() -> Router {
    Router::new().route("/reload", get(reload_handler))
}

#[cfg(test)]
mod tests {
    use axum::response::IntoResponse;

    use super::*;

    #[test]
    fn execute_script_produces_valid_event() {
        let event: Event = ExecuteScript::new("window.location.reload()").into();
        // Conversion succeeds without panic, confirming the SDK integration
        // produces a well-formed axum SSE event.
        drop(event);
    }

    #[tokio::test]
    async fn only_a_page_of_another_server_is_loaded_again() {
        for (last, again) in [
            (None, false),
            (Some(SERVER.as_str()), false),
            (Some("1"), true),
        ] {
            let mut headers = HeaderMap::new();
            if let Some(last) = last {
                headers.insert("Last-Event-ID", last.parse().unwrap());
            }
            let answer = reload_handler(headers).await.into_response();
            let first = answer.into_body().into_data_stream().next().await;
            let first = first.unwrap().unwrap();
            let text = std::str::from_utf8(&first).unwrap();
            assert_eq!(text.contains("window.location.reload()"), again, "{last:?}");
            assert_eq!(text.contains(&format!("id: {}", *SERVER)), !again, "{text}");
        }
    }
}
