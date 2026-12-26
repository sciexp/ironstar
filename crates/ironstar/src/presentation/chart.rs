//! A chart of a data set, and the values for it: a bar for each number of each row, under the
//! row's key.
//!
//! The page holds the chart; the server sends its values as signals, with an error in words
//! when there are none.
//!
//! - `GET /charts/{data}` - the page
//! - `GET /charts/api/{data}/data` - the values, one `datastar-patch-signals` event

use std::convert::Infallible;

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::sse::{Event, Sse},
    response::{Html, IntoResponse},
};
use datastar::prelude::PatchSignals;
use futures::stream::{self, Stream};
use hypertext::Renderable;
use tracing::{instrument, warn};

use crate::application::data::{DataLog, all_rows, usable_data};
use crate::domain::signals::ChartSignals;
use crate::infrastructure::analytics::Tables;
use crate::infrastructure::assets::AssetManifest;
use crate::presentation::bar_chart_transformer::BarChartTransformer;
use crate::presentation::chart_templates::chart_page;
use crate::presentation::chart_transformer::{
    ChartConfig, ChartTransformer, ChartType, QueryResult,
};
use crate::presentation::rights::READ;
use crate::state::AppState;
use ironstar_database::Database;
use ironstar_door::List;
use ironstar_run::{Kind, Layout};

#[instrument(name = "handler.chart.values", skip_all)]
async fn values(
    State(tables): State<Option<Tables>>,
    State(database): State<Database>,
    Path(data): Path<String>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let option = chart_option(tables.as_ref(), &DataLog::new(database), &data).await;
    let (chart_option, error) = match option {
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

/// The column that names the bars and those that are drawn, or what is in the way of a chart.
pub(super) fn drawn(layout: &Layout) -> Result<(&String, Vec<String>), &'static str> {
    let [key] = layout.key.as_slice() else {
        return Err("a key of several columns");
    };
    let numbers = layout.columns.iter().filter(|column| match column.kind {
        Kind::WholeNumber | Kind::Decimal | Kind::Count | Kind::Estimate => column.name != *key,
        Kind::Text | Kind::Code(_) => false,
    });
    let numbers: Vec<String> = numbers.map(|column| column.name.clone()).collect();
    if numbers.is_empty() {
        return Err("no column of numbers beside its key");
    }
    Ok((key, numbers))
}

async fn chart_option(
    tables: Option<&Tables>,
    log: &DataLog,
    data: &str,
) -> Result<serde_json::Value, String> {
    let tables = tables.ok_or("There is no folder with tables: IRONSTAR_DATA_DIR names it.")?;
    let mut may = usable_data(log)
        .await
        .map_err(|e| e.to_string())?
        .into_iter();
    let newest = may.rfind(|(name, _)| name.data.0 == data);
    let (name, what) = newest.ok_or_else(|| format!("The data {data} may not be used yet."))?;
    let layout = &what.description.layout;
    let (key, numbers) =
        drawn(layout).map_err(|why| format!("There is no chart of {data}: it has {why}."))?;
    let config = ChartConfig {
        chart_type: ChartType::Bar,
        title: None,
        category_column: key.clone(),
        value_columns: numbers,
    };
    let table = tables.only([(data.to_owned(), what.table)].into());
    let answer = table.rows(&all_rows(&name.data, layout)).await;
    let answer = answer.map_err(|e| e.to_string())?;
    BarChartTransformer
        .transform(&QueryResult::new(answer.columns, answer.rows), &config)
        .map_err(|e| e.to_string())
}

#[instrument(name = "handler.chart.page", skip_all)]
async fn page(
    State(manifest): State<AssetManifest>,
    Path(data): Path<String>,
) -> Result<impl IntoResponse, StatusCode> {
    // The name goes into the script of the page.
    if !Tables::is_a_name(&data) {
        return Err(StatusCode::NOT_FOUND);
    }
    let values = format!("/charts/api/{data}/data");
    let page = chart_page(&manifest, &data, &data, &values);
    Ok(Html(page.render().into_inner()))
}

/// The routes, below `/charts`.
pub fn list() -> List<AppState> {
    List::default()
        .page("/{data}", page)
        .read("/api/{data}/data", READ, values)
}

#[cfg(test)]
#[expect(clippy::expect_used, reason = "test assertions")]
mod tests {
    use super::*;
    use crate::application::data::days::{DAYS, days};
    use crate::application::data::let_be_used;
    use crate::application::data::tests::accepted;
    use crate::infrastructure::analytics::{Limits, Stored, Take};
    use serde_json::json;

    struct Half {
        day: u32,
        count: Option<f64>,
    }

    impl Half {
        fn read(line: &str) -> Option<Self> {
            let (day, count) = line.split_once(',')?;
            Some(Self {
                day: day.parse().ok()?,
                count: count.parse().ok(),
            })
        }
    }

    impl Stored for Half {
        fn column(name: &str) -> Option<Take<Self>> {
            match name {
                "day" => Some(Take::Whole(|half| half.day)),
                "count" => Some(Take::Decimal(|half| half.count)),
                _ => None,
            }
        }
    }

    #[tokio::test]
    async fn the_chart_shows_the_table_or_says_what_is_missing() {
        let folder = std::env::temp_dir().join(format!("ironstar-chart-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let tables = Tables::open(&folder, Limits::default())
            .await
            .expect("tables");

        let database = Database::in_memory().await.expect("a database");
        database
            .bring_up_to_date(&[crate::infrastructure::EVENTS_MIGRATION_SQL])
            .await
            .expect("its table");
        let log = DataLog::new(database);
        let none = chart_option(None, &log, DAYS).await;
        let none = none.expect_err("no folder");
        assert!(none.contains("IRONSTAR_DATA_DIR"), "{none}");
        let none = chart_option(Some(&tables), &log, DAYS).await;
        let none = none.expect_err("no table");
        assert!(none.contains("may not be used"), "{none}");

        // Not in the order of the days, and one was not counted.
        let columns = [("day", Kind::WholeNumber), ("count", Kind::Decimal)];
        let set = accepted("2,\n1,0.5\n", &columns, |half| half.day, Half::read);
        let_be_used(&tables, &log, DAYS, &set)
            .await
            .expect("a table");
        let option = chart_option(Some(&tables), &log, DAYS).await;
        let option = option.expect("a chart");
        assert_eq!(option["xAxis"]["data"], json!(["1", "2"]));
        assert_eq!(option["series"].as_array().map(Vec::len), Some(1));
        assert_eq!(option["series"][0]["name"], "count");
        assert_eq!(option["series"][0]["data"], json!([0.5, null]));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn without_a_column_of_numbers_it_says_so() {
        let set = days("somebody").expect("a set");
        let mut layout = set.description().layout.clone();
        assert_eq!(
            drawn(&layout),
            Ok((&"day".to_owned(), vec!["count".to_owned()]))
        );
        for column in layout.columns.iter_mut().filter(|c| c.name != "day") {
            column.kind = Kind::Text;
        }
        assert_eq!(drawn(&layout), Err("no column of numbers beside its key"));
        layout.key.push("count".to_owned());
        assert_eq!(drawn(&layout), Err("a key of several columns"));
    }
}
