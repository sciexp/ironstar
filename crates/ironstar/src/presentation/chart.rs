//! The page with the chart of the pelts, and the values for it.
//!
//! The page holds the chart; the server sends its values as signals, with an error in words
//! when there are none.
//!
//! - `GET /charts/pelts` - the page
//! - `GET /charts/api/pelts/data` - the values, one `datastar-patch-signals` event

use std::convert::Infallible;

use axum::{
    Router,
    extract::State,
    response::sse::{Event, Sse},
    response::{Html, IntoResponse},
    routing::get,
};
use datastar::prelude::PatchSignals;
use futures::stream::{self, Stream};
use hypertext::Renderable;
use tracing::{instrument, warn};

use crate::application::data::{DataLog, readable, usable_data};
use crate::domain::signals::ChartSignals;
use crate::infrastructure::analytics::Tables;
use crate::infrastructure::assets::AssetManifest;
use crate::presentation::bar_chart_transformer::BarChartTransformer;
use crate::presentation::chart_templates::chart_page;
use crate::presentation::chart_transformer::{
    ChartConfig, ChartTransformer, ChartType, QueryResult,
};
use crate::state::AppState;
use sqlx::SqlitePool;

/// The table that the chart shows.
pub const PELTS: &str = "pelts-1900-1920";

#[instrument(name = "handler.chart.pelts_data", skip_all)]
pub async fn pelts_data(
    State(tables): State<Option<Tables>>,
    State(pool): State<SqlitePool>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let (chart_option, error) = match pelts_option(tables.as_ref(), &DataLog::new(pool)).await {
        Ok(option) => (option, None),
        Err(e) => (serde_json::json!({}), Some(e)),
    };
    let signals = ChartSignals {
        chart_option,
        selected: None,
        loading: false,
        error,
    };
    let signals = serde_json::to_string(&signals).unwrap_or_else(|e| {
        warn!(error = %e, "Failed to serialize ChartSignals");
        r#"{"chartOption":{},"loading":false,"error":"Serialization error"}"#.to_string()
    });
    let event: Event = PatchSignals::new(signals).into();
    Sse::new(stream::once(async move { Ok(event) }))
}

async fn pelts_option(tables: Option<&Tables>, log: &DataLog) -> Result<serde_json::Value, String> {
    let tables = tables.ok_or("There is no folder with tables: IRONSTAR_DATA_DIR names it.")?;
    let may = usable_data(log).await.map_err(|e| e.to_string())?;
    if !may.iter().any(|(name, _)| name.data.0 == PELTS) {
        return Err(format!(
            "The data {PELTS} may not be used yet: the command `ironstar pelts` brings them in."
        ));
    }
    let tables = readable(tables, log).await.map_err(|e| e.to_string())?;
    let answer = tables
        .rows(&format!(
            r#"select year, hare, lynx from "{PELTS}" order by year"#
        ))
        .await
        .map_err(|e| e.to_string())?;
    let config = ChartConfig {
        chart_type: ChartType::Bar,
        title: Some("Thousands of pelts in a year".to_string()),
        category_column: "year".to_string(),
        value_columns: vec!["hare".to_string(), "lynx".to_string()],
    };
    BarChartTransformer
        .transform(&QueryResult::new(answer.columns, answer.rows), &config)
        .map_err(|e| e.to_string())
}

#[instrument(name = "handler.chart.pelts_page", skip(manifest))]
pub async fn pelts_page(State(manifest): State<AssetManifest>) -> impl IntoResponse {
    let page = chart_page(
        &manifest,
        "Pelts of hare and lynx",
        "pelts",
        "/charts/api/pelts/data",
    );
    Html(page.render().into_inner())
}

/// The routes, below `/charts`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/pelts", get(pelts_page))
        .route("/api/pelts/data", get(pelts_data))
}

#[cfg(test)]
#[expect(clippy::expect_used, reason = "test assertions")]
mod tests {
    use super::*;
    use crate::infrastructure::analytics::{Limits, NewColumn, Values};
    use ironstar_predator_prey::{pelt_layout, years_21_file};
    use serde_json::json;
    use std::collections::HashMap;

    #[tokio::test]
    async fn the_chart_shows_the_table_or_says_what_is_missing() {
        let folder = std::env::temp_dir().join(format!("ironstar-chart-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let tables = Tables::open(&folder, Limits::default())
            .await
            .expect("tables");

        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("a log");
        sqlx::raw_sql(crate::infrastructure::EVENTS_MIGRATION_SQL)
            .execute(&pool)
            .await
            .expect("its table");
        let log = DataLog::new(pool.clone());
        let none = pelts_option(None, &log).await.expect_err("no folder");
        assert!(none.contains("IRONSTAR_DATA_DIR"), "{none}");
        let none = pelts_option(Some(&tables), &log)
            .await
            .expect_err("no table");
        assert!(none.contains("ironstar pelts"), "{none}");

        let column = |name: &str, values| NewColumn {
            name: name.to_owned(),
            about: HashMap::new(),
            values,
        };
        let columns = vec![
            column("year", Values::Whole(vec![1901, 1900])),
            column("hare", Values::Decimal(vec![None, Some(0.5)])),
            column("lynx", Values::Decimal(vec![Some(2.0), Some(4.0)])),
        ];
        let made = tables.create(PELTS, HashMap::new(), columns).await;
        made.expect("invented numbers");
        let none = pelts_option(Some(&tables), &log).await;
        none.expect_err("a table that nobody has let be used");
        // As the command writes it.
        sqlx::query(
            "INSERT INTO events (event_id, aggregate_type, aggregate_id, event_type, payload)
             VALUES (?, 'Data', ?, 'MayBeUsed', ?)",
        )
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(PELTS)
        .bind(
            json!({
                "type": "MayBeUsed", "data": PELTS, "table": 1,
                "description": {
                    "owner": "somebody",
                    "files": [years_21_file()],
                    "layout": pelt_layout(),
                },
            })
            .to_string(),
        )
        .execute(&pool)
        .await
        .expect("the log");
        let option = pelts_option(Some(&tables), &log).await.expect("a chart");
        assert_eq!(option["xAxis"]["data"], json!(["1900", "1901"]));
        assert_eq!(option["series"][0]["name"], "hare");
        assert_eq!(option["series"][0]["data"], json!([0.5, null]));
        assert_eq!(option["series"][1]["data"], json!([4.0, 2.0]));
        let _ = std::fs::remove_dir_all(&folder);
    }
}
