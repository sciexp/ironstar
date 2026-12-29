//! Base layout template with Datastar initialization.
//!
//! Provides the HTML document structure for all pages, including:
//! - DOCTYPE and html element with lang attribute
//! - Head with charset, viewport, and asset links
//! - Body with optional hot reload div (debug builds only)
//! - Content slot for page-specific markup

use std::sync::OnceLock;

use axum::http::header::CACHE_CONTROL;
use axum::response::{Html, IntoResponse, Response};
use hypertext::prelude::*;
use ironstar_door::Look;

use crate::infrastructure::assets::AssetManifest;

static ON_TOP: OnceLock<String> = OnceLock::new();

/// From now on every page says this on top. Only the first call counts.
pub fn say_on_every_page(text: String) {
    let _ = ON_TOP.set(text);
}

/// Renders the base HTML layout with Datastar initialization.
///
/// This function produces a complete HTML document structure suitable for
/// server-side rendering. The layout includes:
///
/// - `<!DOCTYPE html>` declaration
/// - `<html lang="en">` root element
/// - Head section with charset, viewport meta, CSS bundle link, and Datastar script
/// - Body section with content slot
///
/// In debug builds, the body includes a hot reload div that polls `/reload`
/// for development workflow support.
///
/// # Arguments
///
/// * `manifest` - Asset manifest for resolving hashed filenames
/// * `title` - What this page is, for the tab, the history and whoever hears the page read
/// * `content` - The page content to render inside the body
///
/// # Example
///
/// ```no_run
/// use hypertext::prelude::*;
/// use ironstar::presentation::layout::base_layout;
/// use ironstar::infrastructure::assets::AssetManifest;
///
/// let manifest = AssetManifest::load();
/// let page_content = maud! {
///     main {
///         h1 { "Welcome" }
///     }
/// };
/// let html = base_layout(&manifest, "Welcome", page_content);
/// let rendered = html.render();
/// ```
pub fn base_layout(
    manifest: &AssetManifest,
    title: &str,
    content: impl Renderable,
) -> impl Renderable {
    let css_href = format!("/static/{}", manifest.resolve("bundle.css"));
    let datastar_src = format!("/static/{}", manifest.resolve("datastar.js"));
    let icon = |name: &str| format!("/static/{}", manifest.resolve(name));

    maud! {
        !DOCTYPE
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="color-scheme" content="light dark";
                title { (title) @if title != "ironstar" { " · ironstar" } }
                // A browser that can draw the second takes it.
                link rel="icon" href=(icon("favicon.ico")) sizes="32x32";
                link rel="icon" href=(icon("icon.svg")) type="image/svg+xml";
                link rel="apple-touch-icon" href=(icon("apple-touch-icon.png"));
                link rel="stylesheet" href=(css_href);
                script defer type="module" src=(datastar_src) {}
            }
            body {
                @if cfg!(debug_assertions) {
                    div "data-init"="@get('/reload', {retryMaxCount: 1000, retryInterval:20, retryMaxWait:200})" {}
                }
                @if let Some(text) = ON_TOP.get() { p class="on-top" { (text) } }
                nav class="cluster" { a href="/" { "ironstar" } }
                (notice())
                (content)
            }
        }
    }
}

/// Opens the feed of a page, for the `data-init` of an element, and asks for it again however it
/// ends and as often as it ends: after 1 second, then after twice as long each time, up to 30.
///
/// Datastar's `retry: 'always'` does not stop at a refusal either, so [`notice`] stops it, with
/// the controller that the element keeps here.
pub(super) fn keep(feed: &str) -> String {
    format!(
        "@get('{feed}',{{requestCancellation:(el.feed=new AbortController()),retry:'always',retryMaxCount:Infinity}})"
    )
}

/// Says on every page when a request fails, whichever control sent it.
///
/// Datastar reports the course of every request as an event on the document. A request
/// that the server answers with an error is not repeated; one that it does not answer is.
/// The event has the status of the answer and not its words.
///
/// A feed opened with [`keep`] is asked for again after an error in the server too, and the
/// page is told of its return by the first thing it brings. A refusal ends it. Datastar sets
/// the timer for the next attempt after it has told of the refusal, so the end has to come later.
fn notice() -> impl Renderable {
    let on_fetch = "\
        evt.detail.type === 'started' ? ($_refused = '') \
        : evt.detail.el.feed && (evt.detail.type === 'retrying' || evt.detail.argsRaw.status >= '500') ? ($_cut = true) \
        : evt.detail.el.feed && evt.detail.type !== 'error' ? ($_cut = false) \
        : evt.detail.type === 'error' ? (setTimeout(() => evt.detail.el.feed?.abort()), $_lost = false, $_refused = \
            evt.detail.argsRaw.status === '401' ? 'You are signed out. Load the page again.' \
            : evt.detail.argsRaw.status < '500' ? 'The server refused this, and nothing was changed. Look at what you have entered, or load the page again.' \
            : 'This did not work: there was an error in the server. Load the page again to see what was done.') \
        : evt.detail.type === 'retrying' ? ($_lost = true) \
        : evt.detail.type === 'retries-failed' ? ($_refused = 'The server does not answer. Load the page again to see what was done.') \
        : ($_lost = false)";
    maud! {
        div
            role="alert"
            class="notice"
            style="display: none;"
            "data-signals"="{_refused: '', _lost: false, _cut: false}"
            "data-on:datastar-fetch"=(on_fetch)
            "data-show"="$_refused || $_lost || $_cut"
            "data-text"="$_lost || $_cut ? 'The server does not answer. Trying again.' : $_refused"
        {}
    }
}

/// A page of ironstar, which nobody else gets from the browser's memory.
pub(super) fn page(assets: &AssetManifest, title: &str, content: impl Renderable) -> Response {
    let html = base_layout(assets, title, content).render().into_inner();
    ([(CACHE_CONTROL, "no-store")], Html(html)).into_response()
}

/// How the pages of the door look.
pub fn look(assets: AssetManifest) -> Look {
    Box::new(move |title, content| base_layout(&assets.current(), title, content).render())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_layout_renders_doctype() {
        let manifest = AssetManifest::default();
        let content = maud! { main { "test" } };
        let html = base_layout(&manifest, "A page", content).render();
        let body = html.as_inner();

        assert!(body.starts_with("<!DOCTYPE html>"));
    }

    #[test]
    fn a_page_says_in_its_title_what_it_is() {
        let manifest = AssetManifest::default();
        let of = |title| {
            base_layout(&manifest, title, maud! { "test" })
                .render()
                .into_inner()
        };

        assert!(of("Runs").contains("<title>Runs · ironstar</title>"));
        assert!(of("ironstar").contains("<title>ironstar</title>"));
        assert!(!of("</title><script>").contains("</title><script>"));
    }

    #[test]
    fn base_layout_renders_html_lang() {
        let manifest = AssetManifest::default();
        let content = maud! { main { "test" } };
        let html = base_layout(&manifest, "A page", content).render();
        let body = html.as_inner();

        assert!(body.contains(r#"<html lang="en">"#));
    }

    #[test]
    fn base_layout_renders_meta_charset() {
        let manifest = AssetManifest::default();
        let content = maud! { main { "test" } };
        let html = base_layout(&manifest, "A page", content).render();
        let body = html.as_inner();

        assert!(body.contains(r#"<meta charset="utf-8">"#));
    }

    #[test]
    fn base_layout_renders_viewport() {
        let manifest = AssetManifest::default();
        let content = maud! { main { "test" } };
        let html = base_layout(&manifest, "A page", content).render();
        let body = html.as_inner();

        assert!(body.contains(r#"name="viewport""#));
        assert!(body.contains(r#"content="width=device-width, initial-scale=1""#));
    }

    #[test]
    fn base_layout_renders_color_scheme() {
        let manifest = AssetManifest::default();
        let content = maud! { main { "test" } };
        let html = base_layout(&manifest, "A page", content).render();
        let body = html.as_inner();

        assert!(body.contains(r#"name="color-scheme""#));
        assert!(body.contains(r#"content="light dark""#));
    }

    #[test]
    fn base_layout_renders_css_link() {
        let manifest = AssetManifest::default();
        let content = maud! { main { "test" } };
        let html = base_layout(&manifest, "A page", content).render();
        let body = html.as_inner();

        // Default manifest returns input unchanged, so should have bundle.css
        assert!(body.contains("bundle.css"));
        assert!(body.contains(r#"rel="stylesheet""#));
    }

    #[test]
    fn base_layout_renders_datastar_script() {
        let manifest = AssetManifest::default();
        let content = maud! { main { "test" } };
        let html = base_layout(&manifest, "A page", content).render();
        let body = html.as_inner();

        assert!(body.contains("datastar.js"));
        assert!(body.contains(r#"type="module""#));
        assert!(body.contains("defer"));
    }

    #[test]
    fn base_layout_renders_content() {
        let manifest = AssetManifest::default();
        let content = maud! { main { "Hello World" } };
        let html = base_layout(&manifest, "A page", content).render();
        let body = html.as_inner();

        assert!(body.contains("<main>Hello World</main>"));
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn base_layout_uses_manifest_resolved_css() {
        let json = r#"{"bundle.css": "bundle-abc12345.css"}"#;
        let manifest = AssetManifest::from_json(json).expect("valid JSON");
        let content = maud! { main { "test" } };
        let html = base_layout(&manifest, "A page", content).render();
        let body = html.as_inner();

        assert!(body.contains("bundle-abc12345.css"));
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn base_layout_uses_manifest_resolved_datastar() {
        let json = r#"{"datastar.js": "datastar-def67890.js"}"#;
        let manifest = AssetManifest::from_json(json).expect("valid JSON");
        let content = maud! { main { "test" } };
        let html = base_layout(&manifest, "A page", content).render();
        let body = html.as_inner();

        assert!(body.contains("datastar-def67890.js"));
    }
}
