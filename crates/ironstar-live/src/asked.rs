//! [`DatastarRequest`] tells whether Datastar sent a request from an open page. Datastar then sets
//! the header `datastar-request: true`; a browser that loads a page does not.

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use std::convert::Infallible;

/// Header name sent by Datastar on all SSE requests.
///
/// Matches `DATASTAR_REQ_HEADER_STR` in `datastar-rust/src/consts.rs`, which
/// is `pub(crate)` and therefore unavailable outside the SDK.
const DATASTAR_REQUEST_HEADER: &str = "datastar-request";

/// Extractor that detects Datastar SSE requests via the `datastar-request: true` header.
///
/// Returns `true` when the request originates from a Datastar SSE interaction
/// (e.g., `data-on-*` attributes or programmatic `sse()` calls), `false` for
/// initial page loads via browser navigation.
///
/// This extractor is infallible: a missing or malformed header yields `false`
/// rather than a rejection, so every handler receives a usable value.
///
/// # Usage
///
/// ```rust,ignore
/// async fn handler(DatastarRequest(is_datastar): DatastarRequest) -> Response {
///     if is_datastar {
///         // Return SSE stream with HTML fragments and signal patches
///     } else {
///         // Return full HTML page with document structure
///     }
/// }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DatastarRequest(pub bool);

impl DatastarRequest {
    /// Returns `true` when the request is a Datastar SSE update.
    #[must_use]
    pub fn is_datastar(&self) -> bool {
        self.0
    }
}

impl<S> FromRequestParts<S> for DatastarRequest
where
    S: Send + Sync,
{
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let is_datastar = parts
            .headers
            .get(DATASTAR_REQUEST_HEADER)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v == "true");

        Ok(Self(is_datastar))
    }
}

#[cfg(test)]
#[expect(clippy::expect_used, reason = "tests")]
mod tests {
    use super::*;
    use axum::http::Request;

    #[tokio::test]
    async fn only_true_means_true() {
        for (value, expected) in [(Some("true"), true), (Some("false"), false), (None, false)] {
            let mut request = Request::builder();
            if let Some(value) = value {
                request = request.header("datastar-request", value);
            }
            let (mut parts, ()) = request.body(()).expect("a request").into_parts();
            let Ok(asked) = DatastarRequest::from_request_parts(&mut parts, &()).await;
            assert_eq!(asked, DatastarRequest(expected), "{value:?}");
        }
    }
}
