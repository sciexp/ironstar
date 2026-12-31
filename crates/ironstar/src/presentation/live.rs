//! The stream that an open page of ours gets.

use std::error::Error;
use std::future::Future;

use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::response::sse::Event;
use ironstar_door::Principal;

use ironstar_event_bus::ZenohEventBus;

/// Looks whenever something of these kinds was published. `look` is given the place in the log up to
/// which the page knows it, and says the new place and what to send.
///
/// Without a bus nobody would tell the page when to look, so the answer is 503 then.
pub async fn live<L, F, E>(
    principal: Principal,
    bus: Option<&ZenohEventBus>,
    kinds: &[&str],
    known: i64,
    look: L,
) -> Result<impl IntoResponse + use<L, F, E>, StatusCode>
where
    L: Fn(i64) -> F + Send + 'static,
    F: Future<Output = Result<(i64, Vec<Event>), E>> + Send + 'static,
    E: Error + Send + 'static,
{
    let bus = bus.ok_or_else(|| {
        tracing::warn!(
            ?kinds,
            "An open page gets no updates: there is no event bus"
        );
        StatusCode::SERVICE_UNAVAILABLE
    })?;
    let notices = bus.notices(kinds).await.map_err(|error| {
        tracing::warn!(%error, ?kinds, "Could not subscribe to the event bus for an open page");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    ironstar_live::feed(principal, notices, known, look)
        .await
        .map_err(|error| {
            tracing::warn!(%error, ?kinds, "Could not read the event log for an open page");
            StatusCode::INTERNAL_SERVER_ERROR
        })
}
