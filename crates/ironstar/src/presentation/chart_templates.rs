//! ECharts hypertext templates for Datastar-driven chart UI.
//!
//! These templates render HTML fragments for the ds-echarts Lit web component,
//! integrating Apache ECharts with Datastar's signal-driven architecture.
//!
//! # Design principles
//!
//! ds-echarts forms a Moore machine coalgebra where the Lit `updated()` lifecycle
//! implements the transition function and `render()` produces output. The
//! `data-ignore-morph` attribute ensures bisimulation equivalence by preventing
//! Datastar from morphing ECharts' internal DOM state.
//!
//! # Datastar integration
//!
//! Chart state flows through Datastar signals:
//! - `$chartOption`: ECharts configuration object (server → browser)
//! - `$selected`: Currently selected data point (browser → server)
//! - `$loading`: Loading indicator state
//! - `$error`: Error message when chart operations fail
//!
//! # Example
//!
//! ```rust,ignore
//! use ironstar::presentation::chart_templates::echarts_chart_with_feedback;
//! use ironstar::presentation::signals::ChartSignals;
//!
//! let signals = ChartSignals {
//!     chart_option: serde_json::json!({
//!         "xAxis": {"type": "category", "data": ["A", "B", "C"]},
//!         "yAxis": {"type": "value"},
//!         "series": [{"type": "bar", "data": [10, 20, 30]}]
//!     }),
//!     selected: None,
//!     loading: false,
//!     error: None,
//! };
//!
//! let html = echarts_chart_with_feedback("my-chart", &signals, "400px").render();
//! ```

use hypertext::Raw;
use hypertext::prelude::*;

use crate::infrastructure::assets::AssetManifest;
use crate::presentation::components::loading_spinner;
use crate::presentation::layout::base_layout;
use crate::presentation::signals::ChartSignals;

/// Renders the ds-echarts custom element with Datastar attributes.
///
/// Custom elements with hyphens in their names cannot be expressed directly
/// in maud syntax, so we construct the element as raw HTML. The height
/// parameter must be pre-escaped by the caller.
fn ds_echarts_element(height: &str) -> Raw<String> {
    // XSS SAFETY: height is interpolated into a style attribute; callers must
    // ensure it contains only safe CSS values. The other attributes are static.
    let html = format!(
        r#"<ds-echarts data-ignore-morph="true" data-attr:option="JSON.stringify($chartOption)" data-on:chart-ready="console.log('Chart ready:', evt.detail)" data-on:chart-click="$selected = evt.detail" data-on:chart-error="$error = evt.detail.message" style="height: {height}; width: 100%; display: block;"></ds-echarts>"#
    );
    Raw::dangerously_create(html)
}

/// Renders a chart page with SSE connection for data streaming.
///
/// This template provides the outer page structure for chart-focused views,
/// establishing the SSE connection that will deliver chart data via signal
/// updates.
///
/// # Arguments
///
/// * `manifest` - Asset manifest for CSS/JS paths
/// * `title` - Page title displayed as h1
/// * `chart_id` - ID for the chart container (used in DOM targeting)
/// * `sse_endpoint` - SSE endpoint path (e.g., "/charts/api/days/1/data")
/// * `origin` - Where the data come from, if they are known here
///
/// # SSE initialization
///
/// The `data-init` directive triggers a GET request to the SSE endpoint
/// when the page loads. The server responds with signal updates containing
/// the chart configuration.
pub fn chart_page(
    manifest: &AssetManifest,
    title: &str,
    chart_id: &str,
    sse_endpoint: &str,
    origin: Option<impl Renderable>,
) -> impl Renderable {
    let on_load = format!(
        "@get('{}',{{requestCancellation:'disabled'}})",
        sse_endpoint
    );
    let container_id = format!("{}-container", chart_id);
    let signals = ChartSignals {
        chart_option: serde_json::json!({}),
        selected: None,
        loading: true,
        error: None,
    };
    let components_src = format!("/static/{}", manifest.resolve("bundle.js"));

    let content = maud! {
        main
            class="center stack"
            "data-init"=(on_load)
        {
            h1 { (title) }
            (echarts_chart_with_feedback(&container_id, &signals, "400px"))
            @if let Some(origin) = &origin {
                section class="stack" {
                    h2 { "Where the data come from" }
                    (origin)
                }
            }
        }
        script defer type="module" src=(components_src) {}
    };

    base_layout(manifest, title, content)
}

/// Renders a chart with selection feedback section.
///
/// The chart with a reactive display showing the
/// currently selected data point. Useful for demonstrating chart interaction
/// and for dashboards where selection drives other UI updates.
///
/// # Arguments
///
/// * `id` - Unique element ID for the chart container
/// * `signals` - Initial chart signals
/// * `height` - CSS height value
///
/// # Selection feedback
///
/// When a user clicks a chart element, the `$selected` signal updates and
/// the feedback section displays the selected item's name and value.
pub fn echarts_chart_with_feedback(
    id: &str,
    signals: &ChartSignals,
    height: &str,
) -> impl Renderable {
    let signals_json = serde_json::to_string(signals).unwrap_or_else(|_| "{}".to_string());

    maud! {
        div
            id=(id)
            class="stack"
            "data-signals"=(signals_json)
        {
            div
                class="chart-loading"
                style="display: none;"
                "data-show"="$loading"
            {
                (loading_spinner("loading"))
                " Loading"
            }
            div
                class="chart-error failed"
                style="display: none;"
                "data-show"="$error"
            {
                span "data-text"="$error" {}
            }
            (ds_echarts_element(height))
            div
                class="selection-feedback"
                "data-show"="$selected"
            {
                p {
                    strong { "Selected: " }
                    span "data-text"="$selected ? $selected.name + ': ' + ($chartOption.series?.length > 1 ? $selected.seriesName + ' ' : '') + $selected.value + ' ' + ($chartOption.units?.[$selected.seriesName] ?? '') : ''" {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hypertext::Renderable;

    fn sample_signals() -> ChartSignals {
        ChartSignals {
            chart_option: serde_json::json!({
                "xAxis": {"type": "category", "data": ["A", "B", "C"]},
                "yAxis": {"type": "value"},
                "series": [{"type": "bar", "data": [10, 20, 30]}]
            }),
            selected: None,
            loading: false,
            error: None,
        }
    }

    #[test]
    fn chart_renders_with_data_signals() {
        let signals = sample_signals();
        let raw = echarts_chart_with_feedback("test-chart", &signals, "400px");
        let html = raw.render();
        let body = html.as_inner();

        assert!(body.contains("data-signals="));
        assert!(body.contains("chartOption"));
    }

    #[test]
    fn chart_has_data_ignore_morph() {
        let signals = sample_signals();
        let raw = echarts_chart_with_feedback("test-chart", &signals, "400px");
        let html = raw.render();
        let body = html.as_inner();

        assert!(body.contains(r#"data-ignore-morph="true""#));
    }

    #[test]
    fn chart_renders_container_id() {
        let signals = sample_signals();
        let raw = echarts_chart_with_feedback("my-unique-chart", &signals, "300px");
        let html = raw.render();
        let body = html.as_inner();

        assert!(body.contains(r#"id="my-unique-chart""#));
    }

    #[test]
    fn chart_renders_height_style() {
        let signals = sample_signals();
        let raw = echarts_chart_with_feedback("test-chart", &signals, "500px");
        let html = raw.render();
        let body = html.as_inner();

        assert!(body.contains("height: 500px"));
    }

    #[test]
    fn chart_has_loading_indicator() {
        let signals = sample_signals();
        let raw = echarts_chart_with_feedback("test-chart", &signals, "400px");
        let html = raw.render();
        let body = html.as_inner();

        assert!(body.contains(r#"data-show="$loading""#));
        assert!(body.contains("chart-loading"));
    }

    #[test]
    fn chart_has_error_display() {
        let signals = sample_signals();
        let raw = echarts_chart_with_feedback("test-chart", &signals, "400px");
        let html = raw.render();
        let body = html.as_inner();

        assert!(body.contains(r#"data-show="$error""#));
        assert!(body.contains(r#"data-text="$error""#));
    }

    #[test]
    fn chart_has_event_handlers() {
        let signals = sample_signals();
        let raw = echarts_chart_with_feedback("test-chart", &signals, "400px");
        let html = raw.render();
        let body = html.as_inner();

        assert!(body.contains("data-on:chart-ready"));
        assert!(body.contains("data-on:chart-click"));
        assert!(body.contains("data-on:chart-error"));
    }

    #[test]
    fn chart_escapes_xss_in_id() {
        let signals = sample_signals();
        let raw = echarts_chart_with_feedback("<script>alert(1)</script>", &signals, "400px");
        let html = raw.render();
        let body = html.as_inner();

        // Script tag should be escaped in the id attribute
        assert!(!body.contains("<script>"));
        assert!(body.contains("&lt;script&gt;"));
    }

    fn test_manifest() -> AssetManifest {
        AssetManifest::default()
    }

    #[test]
    fn chart_page_renders_with_sse_endpoint() {
        let manifest = test_manifest();
        let raw = chart_page(
            &manifest,
            "Test Chart",
            "days",
            "/charts/api/days/1/data",
            None::<&str>,
        );
        let html = raw.render();
        let body = html.as_inner();

        assert!(
            body.contains(r#"@get('/charts/api/days/1/data',{requestCancellation:'disabled'})"#)
        );
        assert!(body.contains("data-init"));
    }

    #[test]
    fn chart_page_renders_title() {
        let manifest = test_manifest();
        let raw = chart_page(
            &manifest,
            "Counts of days",
            "days",
            "/api/data",
            None::<&str>,
        );
        let html = raw.render();
        let body = html.as_inner();

        assert!(body.contains("<h1>"));
        assert!(body.contains("Counts of days"));
    }

    #[test]
    fn chart_page_renders_container_with_id() {
        let manifest = test_manifest();
        let raw = chart_page(&manifest, "Test", "my-chart", "/api/data", None::<&str>);
        let html = raw.render();
        let body = html.as_inner();

        assert!(body.contains(r#"id="my-chart-container""#));
    }

    #[test]
    fn chart_page_escapes_xss_in_title() {
        let manifest = test_manifest();
        let raw = chart_page(
            &manifest,
            "<script>alert(1)</script>",
            "test",
            "/api/data",
            None::<&str>,
        );
        let html = raw.render();
        let body = html.as_inner();

        // Script tag should be escaped in the title
        assert!(!body.contains("<script>alert(1)</script>"));
        assert!(body.contains("&lt;script&gt;"));
    }

    #[test]
    fn chart_page_renders_full_html_document() {
        let manifest = test_manifest();
        let raw = chart_page(&manifest, "Test Chart", "test", "/api/data", None::<&str>);
        let html = raw.render();
        let body = html.as_inner();

        // Should have full HTML document structure from base_layout
        assert!(body.starts_with("<!DOCTYPE html>"));
        assert!(body.contains("<html"));
        assert!(body.contains("<head>"));
        assert!(body.contains("<body>"));
    }

    #[test]
    fn echarts_chart_with_feedback_renders_selection_section() {
        let signals = sample_signals();
        let raw = echarts_chart_with_feedback("test-chart", &signals, "400px");
        let html = raw.render();
        let body = html.as_inner();

        assert!(body.contains("selection-feedback"));
        assert!(body.contains(r#"data-show="$selected""#));
        assert!(body.contains("Selected:"));
    }

    #[test]
    fn echarts_chart_with_feedback_has_data_text_binding() {
        let signals = sample_signals();
        let raw = echarts_chart_with_feedback("test-chart", &signals, "400px");
        let html = raw.render();
        let body = html.as_inner();

        assert!(body.contains(r#"data-text="$selected ? $selected.name"#));
    }

    #[test]
    fn data_signals_attribute_escapes_html_in_json() {
        // Verify that HTML characters in signal values are escaped
        // when rendered in the data-signals attribute
        let signals = ChartSignals {
            chart_option: serde_json::json!({
                "title": "<script>alert('xss')</script>"
            }),
            selected: None,
            loading: false,
            error: Some("Error with <html> tags".to_string()),
        };

        let raw = echarts_chart_with_feedback("test", &signals, "400px");
        let html = raw.render();
        let body = html.as_inner();

        // The output HTML should not contain unescaped script tags
        assert!(!body.contains("<script>alert"));
        // The angle brackets should be escaped as HTML entities
        assert!(body.contains("&lt;script&gt;"));
    }
}
