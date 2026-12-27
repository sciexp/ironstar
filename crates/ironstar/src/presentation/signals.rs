//! What the browser and the server tell each other about a chart, as signals of Datastar.
//!
//! Signals are values that the page keeps in the browser. The server changes them through the
//! stream of the page, and the browser sends them along when it asks for something.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// ECharts selection event data.
///
/// Captures the data point selected by user interaction with a chart.
/// Populated from ECharts click/select events and sent to server
/// for coordinated updates (e.g., filtering related data).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "signals/")]
pub struct ChartSelection {
    /// Name of the series containing the selected data point.
    pub series_name: String,

    /// Index of the data point within the series.
    pub data_index: usize,

    /// Name/label of the selected data point (e.g., category name).
    pub name: String,

    /// Value of the selected data point.
    ///
    /// Uses `serde_json::Value` to accommodate ECharts' flexible data types
    /// (numbers, arrays, objects depending on chart type).
    #[ts(type = "unknown")]
    pub value: serde_json::Value,
}

/// Datastar signals for ECharts integration.
///
/// Represents the client-side state for chart components:
/// - Chart configuration (ECharts option object)
/// - Currently selected data point (if any)
/// - Loading indicator
///
/// This struct is used both for:
/// - Server → Browser: Chart updates via SSE `datastar-merge-signals`
/// - Browser → Server: Selection events via `ReadSignals<ChartSignals>`
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "signals/")]
pub struct ChartSignals {
    /// ECharts option configuration.
    ///
    /// Uses `serde_json::Value` to pass through the complete ECharts option
    /// object without requiring Rust types for all ECharts options.
    #[ts(type = "unknown")]
    pub chart_option: serde_json::Value,

    /// Currently selected data point, if any.
    ///
    /// Populated when user clicks/selects a chart element.
    /// None when no selection is active.
    #[ts(optional)]
    pub selected: Option<ChartSelection>,

    /// Loading indicator state.
    ///
    /// True while chart data is being fetched, enabling loading UI.
    #[serde(default)]
    pub loading: bool,

    /// Error message when chart loading fails.
    ///
    /// Set via SSE signal update when query fails. None when no error.
    #[ts(optional)]
    #[serde(default)]
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chart_selection_roundtrip() {
        let selection = ChartSelection {
            series_name: "Sales".to_string(),
            data_index: 3,
            name: "Q4".to_string(),
            value: serde_json::json!(1250.50),
        };

        let json = serde_json::to_string(&selection).unwrap();
        let parsed: ChartSelection = serde_json::from_str(&json).unwrap();

        assert_eq!(parsed.series_name, selection.series_name);
        assert_eq!(parsed.data_index, selection.data_index);
        assert_eq!(parsed.name, selection.name);
        assert_eq!(parsed.value, selection.value);
    }

    #[test]
    fn chart_selection_uses_camel_case() {
        let selection = ChartSelection {
            series_name: "Revenue".to_string(),
            data_index: 0,
            name: "January".to_string(),
            value: serde_json::json!([100, 200]),
        };

        let json = serde_json::to_string(&selection).unwrap();
        // series_name should serialize as seriesName
        assert!(json.contains("\"seriesName\""));
        assert!(!json.contains("\"series_name\""));
        // data_index should serialize as dataIndex
        assert!(json.contains("\"dataIndex\""));
        assert!(!json.contains("\"data_index\""));
    }

    #[test]
    fn chart_signals_roundtrip() {
        let signals = ChartSignals {
            chart_option: serde_json::json!({
                "xAxis": {"type": "category"},
                "yAxis": {"type": "value"},
                "series": [{"type": "bar", "data": [10, 20, 30]}]
            }),
            selected: Some(ChartSelection {
                series_name: "Series1".to_string(),
                data_index: 1,
                name: "B".to_string(),
                value: serde_json::json!(20),
            }),
            loading: false,
            error: None,
        };

        let json = serde_json::to_string(&signals).unwrap();
        let parsed: ChartSignals = serde_json::from_str(&json).unwrap();

        assert_eq!(parsed.chart_option, signals.chart_option);
        assert_eq!(parsed.selected, signals.selected);
        assert_eq!(parsed.loading, signals.loading);
        assert_eq!(parsed.error, signals.error);
    }

    #[test]
    fn chart_signals_uses_camel_case() {
        let signals = ChartSignals {
            chart_option: serde_json::json!({}),
            selected: None,
            loading: true,
            error: None,
        };

        let json = serde_json::to_string(&signals).unwrap();
        // chart_option should serialize as chartOption
        assert!(json.contains("\"chartOption\""));
        assert!(!json.contains("\"chart_option\""));
    }

    #[test]
    fn chart_signals_optional_selected() {
        // Deserialize with missing optional selected field
        let json = r#"{"chartOption": {}, "loading": false}"#;
        let signals: ChartSignals = serde_json::from_str(json).unwrap();

        assert_eq!(signals.selected, None);
        assert!(!signals.loading);
    }

    #[test]
    fn chart_signals_default_loading() {
        // loading defaults to false when omitted
        let json = r#"{"chartOption": {}}"#;
        let signals: ChartSignals = serde_json::from_str(json).unwrap();

        assert!(!signals.loading);
    }

    #[test]
    fn chart_signals_error_roundtrip() {
        // Error field should serialize and deserialize correctly
        let signals = ChartSignals {
            chart_option: serde_json::json!({}),
            selected: None,
            loading: false,
            error: Some("Query timeout after 30s".to_string()),
        };

        let json = serde_json::to_string(&signals).unwrap();
        let parsed: ChartSignals = serde_json::from_str(&json).unwrap();

        assert_eq!(parsed.error, Some("Query timeout after 30s".to_string()));
    }

    #[test]
    fn chart_signals_error_defaults_to_none() {
        // Error should default to None when omitted from JSON
        let json = r#"{"chartOption": {}}"#;
        let signals: ChartSignals = serde_json::from_str(json).unwrap();

        assert_eq!(signals.error, None);
    }

    #[test]
    fn chart_selection_complex_value() {
        // ECharts can have complex value types (arrays, objects)
        let selection = ChartSelection {
            series_name: "scatter".to_string(),
            data_index: 0,
            name: "Point A".to_string(),
            value: serde_json::json!({"x": 10, "y": 20, "size": 5}),
        };

        let json = serde_json::to_string(&selection).unwrap();
        let parsed: ChartSelection = serde_json::from_str(&json).unwrap();

        assert_eq!(parsed.value["x"], 10);
        assert_eq!(parsed.value["y"], 20);
        assert_eq!(parsed.value["size"], 5);
    }
}
