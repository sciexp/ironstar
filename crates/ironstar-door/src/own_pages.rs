//! What a page of another site asks for in his name.

use std::net::IpAddr;
use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::header::{CONTENT_SECURITY_POLICY, HOST, HeaderValue, ORIGIN};
use axum::http::uri::Authority;
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

/// Refuses what a page of another site asks for.
///
/// A browser sends some requests from any page to any address, also to a program on the
/// same machine, and names in `Origin` the site of the page. If the request changes something,
/// that site has to be the address the request went to. A program that is not a browser leaves
/// `Origin` out, and this check lets it through. Browsers of today also say in
/// `Sec-Fetch-Site` where the page stands, and then only the own site may change something,
/// not a neighbor under the same domain.
///
/// No page of any site may show this program in a frame, where it could lead a click onto a
/// button of it. Every answer says so, a refusal too.
///
/// The address itself has to be one of this machine, or the one in the settings, for reading
/// too: a site can let its own name point here. For the browser the page and this program are
/// then one site, and the page may read every answer. Whether it is well is told under any
/// name: who looks after a program asks it by its number.
///
/// Without an address in the settings nobody is asked who he is, and only this machine is meant
/// to reach the program. A request that says it came through a proxy is refused then.
pub async fn own_pages_only(
    State(own_name): State<Option<Arc<str>>>,
    request: Request,
    next: Next,
) -> Response {
    let mut answer = match refused(own_name.as_deref(), &request) {
        Some(refusal) => refusal.into_response(),
        None => next.run(request).await,
    };
    answer.headers_mut().append(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("frame-ancestors 'none'"),
    );
    answer
}

fn refused(own_name: Option<&str>, request: &Request) -> Option<StatusCode> {
    let headers = request.headers();
    let host = headers.get(HOST).and_then(|h| h.to_str().ok());
    let named = |host: &str| own_name.is_some_and(|own| host.eq_ignore_ascii_case(own));
    let here = host.is_some_and(|host| is_local(host) || named(host))
        || request.uri().path().starts_with("/health");
    let proxied = own_name.is_none() && THROUGH_A_PROXY.iter().any(|h| headers.contains_key(*h));
    if proxied && !request.uri().path().starts_with("/health") {
        tracing::warn!(
            ?host,
            "Refused a request that came through a proxy: this program runs without signing in"
        );
        return Some(StatusCode::FORBIDDEN);
    }
    let own = request.method().is_safe() || host.is_some_and(|host| is_own(headers, host));
    if !(here && own) {
        tracing::warn!(
            ?host,
            origin = ?headers.get(ORIGIN),
            site = ?headers.get("sec-fetch-site"),
            "Refused a request: its Host, Origin or Sec-Fetch-Site is not that of this server's own pages"
        );
        return Some(StatusCode::FORBIDDEN);
    }
    None
}

const THROUGH_A_PROXY: [&str; 3] = ["forwarded", "x-forwarded-for", "x-forwarded-host"];

fn is_own(headers: &HeaderMap, host: &str) -> bool {
    let from_here = headers
        .get("sec-fetch-site")
        .is_none_or(|site| site == "same-origin");
    from_here
        && headers.get(ORIGIN).is_none_or(|origin| {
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
mod tests {
    use axum::Router;
    use axum::body::Body;
    use axum::http::Method;
    use axum::middleware::from_fn_with_state;
    use axum::routing::get;
    use tower::ServiceExt;

    use super::*;

    #[tokio::test]
    async fn pages_of_other_sites_are_refused() {
        let asks =
            |path: &str, own_name: Option<&str>, method: Method, headers: &[(&str, &str)]| {
                let app = Router::new()
                    .route("/", get(|| async {}).post(|| async {}).delete(|| async {}))
                    .route("/health/ready", get(|| async {}))
                    .layer(from_fn_with_state(
                        own_name.map(Arc::<str>::from),
                        own_pages_only,
                    ));
                let mut request = Request::builder().method(method).uri(path);
                for (name, value) in headers {
                    request = request.header(*name, *value);
                }
                let request = request.body(Body::empty()).unwrap();
                async move { app.oneshot(request).await.unwrap().status() == StatusCode::OK }
            };
        let ask = |own_name: Option<&str>, method, headers: &[(&str, &str)]| {
            asks("/", own_name, method, headers)
        };
        let here = ("host", "localhost:3000");
        for method in [Method::POST, Method::DELETE] {
            // The own page, and a program that is no browser.
            assert!(
                ask(
                    None,
                    method.clone(),
                    &[here, ("origin", "http://localhost:3000")]
                )
                .await
            );
            assert!(ask(None, method.clone(), &[here]).await);
            assert!(ask(None, method.clone(), &[("host", "127.0.0.1:3000")]).await);
            assert!(ask(None, method.clone(), &[("host", "[::1]:3000")]).await);
            // A page of another site, of another program here, and of a file.
            for origin in ["https://example.org", "http://localhost:8080", "null"] {
                assert!(
                    !ask(None, method.clone(), &[here, ("origin", origin)]).await,
                    "{origin}"
                );
            }
            // Another site whose name points here.
            let theirs = [
                ("host", "example.org:3000"),
                ("origin", "http://example.org:3000"),
            ];
            assert!(!ask(None, method.clone(), &theirs).await);
            // What the browser says of the page, also where it leaves `Origin` out.
            for (site, own) in [
                ("same-origin", true),
                ("same-site", false),
                ("cross-site", false),
            ] {
                assert_eq!(
                    ask(None, method.clone(), &[here, ("sec-fetch-site", site)]).await,
                    own,
                    "{site}"
                );
            }
            // The same names are right when the settings say that they are its own.
            assert!(ask(Some("example.org:3000"), method.clone(), &theirs).await);
            assert!(
                !ask(
                    Some("example.org:3000"),
                    method.clone(),
                    &[theirs[0], ("origin", "https://example.net")]
                )
                .await
            );
        }
        // Through a proxy only where people sign in.
        for proxy in THROUGH_A_PROXY {
            let through = [here, (proxy, "192.0.2.7")];
            assert!(!ask(None, Method::GET, &through).await, "{proxy}");
            assert!(ask(Some("localhost:3000"), Method::GET, &through).await);
            // Whether it is well may be asked through one.
            assert!(asks("/health/ready", None, Method::GET, &through).await);
        }
        // Another site cannot read what it asks for under this address, so that is let through.
        assert!(
            ask(
                None,
                Method::GET,
                &[here, ("origin", "https://example.org")]
            )
            .await
        );
        // It could under its own name, which a browser sends without an `Origin`.
        assert!(!ask(None, Method::GET, &[("host", "example.org:3000")]).await);
        assert!(
            ask(
                Some("example.org:3000"),
                Method::GET,
                &[("host", "example.org:3000")]
            )
            .await
        );
    }
}
