//! Request correlation middleware for HTTP request tracing.
//!
//! Provides a UUID v7 request ID generator for `tower-http`'s request ID
//! middleware. Each incoming request receives a time-ordered unique identifier
//! that is:
//!
//! 1. Set in the `x-request-id` request header
//! 2. Propagated to the `x-request-id` response header
//! 3. Available in request extensions as `tower_http::request_id::RequestId`
//! 4. Included in the tracing span context for structured logging
//!
//! # Request ID precedence
//!
//! If the incoming request already carries an `x-request-id` header (e.g.,
//! from an upstream proxy or gateway), the existing value is preserved and
//! propagated. New IDs are generated only when the header is absent.
//!
//! # UUID v7
//!
//! UUID v7 is used instead of v4 because its time-ordered prefix enables
//! natural chronological sorting of request IDs in log analysis tools.

use std::net::IpAddr;

use axum::extract::{Request, State};
use axum::http::header::{HOST, ORIGIN};
use axum::http::uri::Authority;
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use tower_http::request_id::MakeRequestId;
use uuid::Uuid;

/// Generates UUID v7 request identifiers.
///
/// Implements `tower_http::request_id::MakeRequestId` to integrate with
/// `SetRequestIdLayer`. UUID v7 provides time-ordered identifiers that
/// sort chronologically, making log analysis and correlation easier.
#[derive(Clone, Copy, Debug, Default)]
pub struct MakeRequestUuidV7;

impl MakeRequestId for MakeRequestUuidV7 {
    fn make_request_id<B>(
        &mut self,
        _request: &http::Request<B>,
    ) -> Option<tower_http::request_id::RequestId> {
        let id = Uuid::now_v7();
        let header_value = http::HeaderValue::from_str(&id.to_string()).ok()?;
        Some(tower_http::request_id::RequestId::new(header_value))
    }
}

/// Refuses what a page of another site asks for.
///
/// A browser sends some requests from any page to any address, also to a program on the
/// same machine, and names in `Origin` the site of the page. For a change that has to be
/// the address the request went to. A program that is no browser sends no `Origin`.
///
/// With `only_local` the address itself has to be one of this machine, for reading too: a
/// site can let its own name point here. For the browser the page and this program are
/// then one site, and the page may read every answer.
pub async fn own_pages_only(
    State(only_local): State<bool>,
    request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let headers = request.headers();
    let host = headers.get(HOST).and_then(|h| h.to_str().ok());
    let here = !only_local || host.is_some_and(is_local);
    let own = request.method().is_safe() || host.is_some_and(|host| is_own(headers, host));
    if !(here && own) {
        tracing::warn!(?host, origin = ?headers.get(ORIGIN), "Refused a request from another site");
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(next.run(request).await)
}

fn is_own(headers: &HeaderMap, host: &str) -> bool {
    headers.get(ORIGIN).is_none_or(|origin| {
        origin
            .to_str()
            .ok()
            .and_then(|o| o.split_once("://"))
            .is_some_and(|(_, address)| address.eq_ignore_ascii_case(host))
    })
}

fn is_local(host: &str) -> bool {
    let Ok(authority) = host.parse::<Authority>() else {
        return false;
    };
    let name = authority.host().trim_matches(['[', ']']);
    name.eq_ignore_ascii_case("localhost")
        || name.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::panic)]
mod tests {
    use axum::Router;
    use axum::body::Body;
    use axum::http::Method;
    use axum::middleware::from_fn_with_state;
    use axum::routing::get;
    use tower::ServiceExt;

    use super::*;
    use tower_http::request_id::MakeRequestId;

    #[test]
    fn generates_valid_uuid_v7() {
        let mut maker = MakeRequestUuidV7;
        let request = http::Request::builder().body(()).expect("test request");

        let id = maker.make_request_id(&request);
        assert!(id.is_some());

        let header = id.expect("id is some").header_value().clone();
        let parsed = Uuid::parse_str(header.to_str().expect("valid str"));
        assert!(parsed.is_ok());

        let uuid = parsed.expect("valid uuid");
        assert_eq!(uuid.get_version(), Some(uuid::Version::SortRand));
    }

    #[test]
    fn generates_unique_ids() {
        let mut maker = MakeRequestUuidV7;
        let request = http::Request::builder().body(()).expect("test request");

        let id1 = maker
            .make_request_id(&request)
            .expect("id1")
            .header_value()
            .clone();
        let id2 = maker
            .make_request_id(&request)
            .expect("id2")
            .header_value()
            .clone();

        assert_ne!(id1, id2);
    }

    #[tokio::test]
    async fn pages_of_other_sites_are_refused() {
        let ask = |only_local: bool, method: Method, headers: &[(&str, &str)]| {
            let app = Router::new()
                .route("/", get(|| async {}).post(|| async {}).delete(|| async {}))
                .layer(from_fn_with_state(only_local, own_pages_only));
            let mut request = Request::builder().method(method);
            for (name, value) in headers {
                request = request.header(*name, *value);
            }
            let request = request.body(Body::empty()).unwrap();
            async move { app.oneshot(request).await.unwrap().status() == StatusCode::OK }
        };
        let here = ("host", "localhost:3000");
        for method in [Method::POST, Method::DELETE] {
            // The own page, and a program that is no browser.
            assert!(
                ask(
                    true,
                    method.clone(),
                    &[here, ("origin", "http://localhost:3000")]
                )
                .await
            );
            assert!(ask(true, method.clone(), &[here]).await);
            assert!(ask(true, method.clone(), &[("host", "127.0.0.1:3000")]).await);
            assert!(ask(true, method.clone(), &[("host", "[::1]:3000")]).await);
            // A page of another site, of another program here, and of a file.
            for origin in ["https://example.org", "http://localhost:8080", "null"] {
                assert!(
                    !ask(true, method.clone(), &[here, ("origin", origin)]).await,
                    "{origin}"
                );
            }
            // Another site whose name points here.
            let theirs = [
                ("host", "example.org:3000"),
                ("origin", "http://example.org:3000"),
            ];
            assert!(!ask(true, method.clone(), &theirs).await);
            // The same names are right when the program is open to other machines.
            assert!(ask(false, method.clone(), &theirs).await);
            assert!(
                !ask(
                    false,
                    method.clone(),
                    &[theirs[0], ("origin", "https://example.net")]
                )
                .await
            );
        }
        // Another site cannot read what it asks for under this address, so that is let through.
        assert!(
            ask(
                true,
                Method::GET,
                &[here, ("origin", "https://example.org")]
            )
            .await
        );
        // It could under its own name, which a browser sends without an `Origin`.
        assert!(!ask(true, Method::GET, &[("host", "example.org:3000")]).await);
        assert!(ask(false, Method::GET, &[("host", "example.org:3000")]).await);
    }
}
