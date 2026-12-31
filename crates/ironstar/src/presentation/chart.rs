//! A chart of a data set, and the values for it: a bar for each number of each row, under the
//! row's key.
//!
//! The page holds the chart; the server sends its values as signals, with an error in words
//! when there are none.
//!
//! - `GET /charts/{data}` - the page
//! - `GET /charts/api/{data}/{version}/data` - the values, one `datastar-patch-signals` event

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

use crate::application::data::{DataLog, all_rows, found_at, usable_data};
use crate::infrastructure::assets::AssetManifest;
use crate::presentation::bar_chart_transformer::BarChartTransformer;
use crate::presentation::chart_templates::chart_page;
use crate::presentation::chart_transformer::{
    ChartConfig, ChartTransformer, ChartType, QueryResult,
};
use crate::presentation::data::origin;
use crate::presentation::rights::READ;
use crate::presentation::signals::ChartSignals;
use crate::state::AppState;
use ironstar_analytics_infra::Tables;
use ironstar_database::Database;
use ironstar_door::List;
use ironstar_run::{Column, InUnit, Kind, Layout};

#[instrument(name = "handler.chart.values", skip_all)]
async fn values(
    State(tables): State<Option<Tables>>,
    State(database): State<Database>,
    Path((data, version)): Path<(String, u64)>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let option = chart_option(tables.as_ref(), &DataLog::new(database), &data, version).await;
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
    version: u64,
) -> Result<serde_json::Value, String> {
    let tables = tables.ok_or("There is no folder with tables. Set IRONSTAR_DATA_DIR to one.")?;
    let mut may = usable_data(log)
        .await
        .map_err(|e| e.to_string())?
        .into_iter();
    let asked = may.find(|(name, _)| name.data.0 == data && name.version == version);
    let (name, what) = asked.ok_or_else(|| format!("The dataset {data} is not available yet."))?;
    let table = tables.only([found_at(what.clone())].into());
    let layout = &what.description.layout;
    let (key, numbers) =
        drawn(layout).map_err(|why| format!("There is no chart of {data}: it has {why}."))?;
    let config = ChartConfig {
        chart_type: ChartType::Bar,
        title: None,
        category_column: key.clone(),
        value_columns: numbers,
    };
    let answer = table
        .called("chart")
        .rows(&all_rows(&name.data, layout))
        .await;
    let answer = answer.map_err(|e| e.to_string())?;
    let mut option = BarChartTransformer
        .transform(&QueryResult::new(answer.columns, answer.rows), &config)
        .map_err(|e| e.to_string())?;
    name_axes(&mut option, layout, &config);
    Ok(option)
}

/// Says what stands on the axes, with its unit. Columns of different units share the upright
/// axis, so it has no true name; then each says its unit beside its own name.
fn name_axes(option: &mut serde_json::Value, layout: &Layout, config: &ChartConfig) {
    let column = |name: &String| layout.columns.iter().find(|column| column.name == *name);
    let drawn: Vec<&Column> = config.value_columns.iter().filter_map(column).collect();
    if let Some(key) = column(&config.category_column) {
        say(option, "/xAxis", "name", with_unit(key).into());
        say(option, "/xAxis", "nameLocation", "middle".into());
        // Below the names of the bars, which are at 8 pixels and 12 high.
        say(option, "/xAxis", "nameGap", 30.into());
    }
    match drawn.as_slice() {
        [] => {}
        [only] => say(option, "/yAxis", "name", with_unit(only).into()),
        [first, others @ ..] if others.iter().all(|other| other.unit == first.unit) => {
            if let Some(InUnit::Unit(unit)) = &first.unit {
                say(option, "/yAxis", "name", unit.clone().into());
            }
        }
        several => {
            for (place, column) in several.iter().enumerate() {
                say(
                    option,
                    &format!("/series/{place}"),
                    "name",
                    with_unit(column).into(),
                );
            }
        }
    }
    say(
        option,
        "/yAxis",
        "nameTextStyle",
        serde_json::json!({ "align": "left" }),
    );
    // ECharts does not know this name. The page reads it for the bar that is pressed. Where the
    // units differ, the name of the series has its unit already, and is not found here.
    let units: serde_json::Map<_, _> = drawn
        .iter()
        .filter_map(|column| match &column.unit {
            Some(InUnit::Unit(unit)) => Some((column.name.clone(), unit.clone().into())),
            Some(InUnit::None) | None => None,
        })
        .collect();
    say(option, "", "units", units.into());
    // ECharts' own sentence names the place of a key as if it were a value.
    let label = serde_json::json!({ "description": in_words(option, layout, config) });
    say(option, "/aria", "label", label);
    let room = serde_json::json!({
        "left": 0, "right": 0, "top": 36, "bottom": 0,
        "outerBoundsMode": "same", "outerBoundsContain": "all"
    });
    say(option, "", "grid", room);
}

pub(super) fn say(
    option: &mut serde_json::Value,
    place: &str,
    name: &str,
    value: serde_json::Value,
) {
    if let Some(serde_json::Value::Object(there)) = option.pointer_mut(place) {
        there.insert(name.to_owned(), value);
    }
}

/// The bars for who does not see them, of the first keys only: all of it is read aloud.
fn in_words(option: &serde_json::Value, layout: &Layout, config: &ChartConfig) -> String {
    const SAID: usize = 10;
    let name = |name: &String| {
        let column = layout.columns.iter().find(|column| column.name == *name);
        column.map_or_else(|| name.clone(), with_unit)
    };
    let values = |place: &str| {
        let there = option.pointer(place).and_then(serde_json::Value::as_array);
        there.map(Vec::as_slice).unwrap_or_default()
    };
    let names: Vec<String> = config.value_columns.iter().map(name).collect();
    let drawn: Vec<_> = (0..names.len())
        .map(|one| values(&format!("/series/{one}/data")))
        .collect();
    let keys = values("/xAxis/data");
    let bars = keys.iter().enumerate().take(SAID).map(|(place, key)| {
        let said = drawn.iter().map(|one| match one.get(place) {
            None | Some(serde_json::Value::Null) => "no value".to_owned(),
            Some(value) => value.to_string(),
        });
        let said: Vec<String> = said.collect();
        format!(
            " {}: {}.",
            key.as_str().unwrap_or_default(),
            said.join(", ")
        )
    });
    let bars: String = bars.collect();
    let more = match keys.len().saturating_sub(SAID) {
        0 => String::new(),
        more => format!(" And {more} more."),
    };
    let key = name(&config.category_column);
    format!("Bar chart of {} by {key}.{bars}{more}", names.join(", "))
}

pub(super) fn with_unit(column: &Column) -> String {
    match &column.unit {
        Some(InUnit::Unit(unit)) => format!("{} ({unit})", column.name),
        Some(InUnit::None) | None => column.name.clone(),
    }
}

#[instrument(name = "handler.chart.page", skip_all)]
async fn page(
    State(manifest): State<AssetManifest>,
    State(database): State<Database>,
    Path(data): Path<String>,
) -> Result<impl IntoResponse, StatusCode> {
    // The name goes into the script of the page.
    if !Tables::is_a_name(&data) {
        return Err(StatusCode::NOT_FOUND);
    }
    let mut may = usable_data(&DataLog::new(database))
        .await
        .map_err(|error| {
            warn!(%error, "Could not read which data may be used");
            StatusCode::INTERNAL_SERVER_ERROR
        })?
        .into_iter();
    let newest = may.rfind(|(name, _)| name.data.0 == data);
    // The values are asked for in the version whose origin is shown, also when a newer one comes in
    // the meantime. No data set has a version 0, so then the answer says that there is none.
    let version = newest.as_ref().map_or(0, |(name, _)| name.version);
    let title = match version {
        0 => data.clone(),
        version => format!("{data}, version {version}"),
    };
    let values = format!("/charts/api/{data}/{version}/data");
    let from = newest.as_ref().map(|(_, what)| origin(what));
    let page = chart_page(&manifest, &title, &data, &values, from);
    Ok(Html(page.render().into_inner()))
}

/// The routes, below `/charts`.
pub fn list() -> List<AppState> {
    List::default()
        .page("/{data}", page)
        .read("/api/{data}/{version}/data", READ, values)
}

#[cfg(test)]
#[expect(clippy::expect_used, reason = "test assertions")]
mod tests {
    use super::*;
    use crate::application::data::days::{DAYS, days};
    use crate::application::data::let_be_used;
    use crate::application::data::tests::accepted;
    use ironstar_analytics_infra::{Limits, Stored, Take};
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
            .bring_up_to_date(&[ironstar_event_store::EVENTS_MIGRATION_SQL])
            .await
            .expect("its table");
        let log = DataLog::new(database);
        let none = chart_option(None, &log, DAYS, 1).await;
        let none = none.expect_err("no folder");
        assert!(none.contains("IRONSTAR_DATA_DIR"), "{none}");
        let none = chart_option(Some(&tables), &log, DAYS, 1).await;
        let none = none.expect_err("no table");
        assert!(none.contains("is not available yet"), "{none}");

        // Not in the order of the days, and one was not counted.
        let columns = [("day", Kind::WholeNumber), ("count", Kind::Decimal)];
        let set = accepted("2,\n1,0.5\n", &columns, |half| half.day, Half::read);
        let_be_used(&tables, &log, DAYS, &set)
            .await
            .expect("a table");
        let option = chart_option(Some(&tables), &log, DAYS, 1).await;
        let option = option.expect("a chart");
        assert_eq!(option["xAxis"]["data"], json!(["1", "2"]));
        assert_eq!(option["series"].as_array().map(Vec::len), Some(1));
        assert_eq!(option["series"][0]["name"], "count");
        assert_eq!(option["series"][0]["data"], json!([0.5, null]));
        let words = &option["aria"]["label"]["description"];
        assert_eq!(
            words,
            "Bar chart of count (day of the month) by day (day of the month). 1: 0.5. 2: no value."
        );
        // A corrected file. A page that shows where version 1 comes from still gets its values.
        let set = accepted("2,7\n1,0.5\n", &columns, |half| half.day, Half::read);
        let second = let_be_used(&tables, &log, DAYS, &set).await;
        assert_eq!(second.expect("a table").version, 2);
        for (version, values) in [(1, json!([0.5, null])), (2, json!([0.5, 7.0]))] {
            let option = chart_option(Some(&tables), &log, DAYS, version).await;
            assert_eq!(option.expect("a chart")["series"][0]["data"], values);
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn an_axis_says_its_unit_only_where_all_its_columns_have_it() {
        let set = days("somebody").expect("a set");
        let mut layout = set.description().layout.clone();
        let shown = |layout: &Layout, columns: &[&str]| {
            let config = ChartConfig {
                chart_type: ChartType::Bar,
                title: None,
                category_column: "day".to_owned(),
                value_columns: columns.iter().map(|name| (*name).to_owned()).collect(),
            };
            let mut option = json!({
                "xAxis": {}, "yAxis": {}, "series": [{ "name": "count" }, { "name": "more" }]
            });
            name_axes(&mut option, layout, &config);
            option
        };
        let one = shown(&layout, &["count"]);
        assert_eq!(one["xAxis"]["name"], "day (day of the month)");
        assert_eq!(one["yAxis"]["name"], "count (things)");
        assert_eq!(one["units"], json!({ "count": "things" }));

        let mut more = layout.columns[1].clone();
        more.name = "more".to_owned();
        layout.columns.push(more);
        let same = shown(&layout, &["count", "more"]);
        assert_eq!(same["yAxis"]["name"], "things");
        assert_eq!(same["series"][1]["name"], "more");

        layout.columns[2].unit = Some(InUnit::Unit("kg".to_owned()));
        let different = shown(&layout, &["count", "more"]);
        assert_eq!(different["yAxis"]["name"], serde_json::Value::Null);
        assert_eq!(different["series"][0]["name"], "count (things)");
        assert_eq!(different["series"][1]["name"], "more (kg)");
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
