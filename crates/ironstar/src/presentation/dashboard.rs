//! `GET /dashboard`: figures and a table of the dataset that comes with ironstar.
//!
//! Each is the answer of an SQL query on the dataset's table, asked when the page is opened. The
//! figures stand whole in the page, because the version of a dataset never changes.

use std::collections::HashMap;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use hypertext::Raw;
use hypertext::prelude::*;
use ironstar_analytics_infra::{Readable, Tables};
use ironstar_database::Database;
use ironstar_door::List;
use ironstar_run::{InUnit, Layout, MayBeUsed};

use super::chart::with_unit;
use super::chart_transformer::{ChartConfig, ChartTransformer, ChartType, QueryResult};
use super::components::escaped;
use super::data::{columns, origin};
use super::layout::page;
use super::plot::{Lines, Points, common_ends};
use super::runs::table;
use crate::application::chemostat::{CHEMOSTAT, experiments};
use crate::application::data::{DataLog, readable, usable_data};
use crate::infrastructure::assets::AssetManifest;
use crate::state::AppState;

/// The experiment that is also drawn large: the longest.
const LARGE: &str = "C1";

const SUMMARY: &str = "\
select experiment, count(*) as samples, max(day) as day,
       round(avg(algae), 2) as algae, round(avg(rotifers), 1) as rotifers,
       min(nitrogen) as least_nitrogen, max(nitrogen) as most_nitrogen
from chemostat
group by experiment
order by length(experiment), experiment";

pub fn list() -> List<AppState> {
    List::default().page("/", dashboard)
}

async fn dashboard(
    State(tables): State<Option<Tables>>,
    State(database): State<Database>,
    State(assets): State<AssetManifest>,
) -> Result<Response, StatusCode> {
    let log = DataLog::new(database);
    let failed = |error| {
        tracing::error!(%error, "Could not read which data may be used");
        StatusCode::INTERNAL_SERVER_ERROR
    };
    let mut usable = usable_data(&log).await.map_err(failed)?.into_iter();
    let newest = usable.rfind(|(name, _)| name.data.0 == CHEMOSTAT);
    let (Some(tables), Some((_, what))) = (tables, newest) else {
        return Ok(page(&assets, "Dashboard", nothing()));
    };
    let may = readable(&tables, &log).await.map_err(failed)?;
    let content = match drawn(&may, &what).await {
        Ok(drawn) => drawn,
        Err(why) => {
            tracing::error!(error = %why, "Could not draw the dashboard");
            return Err(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };
    let components = format!("/static/{}", assets.resolve("bundle.js"));
    let content = maud! {
        main class="center stack broad" { (content) }
        script defer type="module" src=(components) {}
    };
    Ok(page(&assets, "Dashboard", content))
}

fn nothing() -> impl Renderable {
    maud! {
        main class="center stack" {
            h1 { "Dashboard" }
            p { "The dataset of this page is not there. " code { "ironstar --local" } " brings it in when it starts." }
        }
    }
}

struct Figure {
    title: String,
    sql: String,
    option: serde_json::Value,
}

/// The experiment with the nitrogen in the medium it was fed with.
fn supplied(experiment: &str, answer: &QueryResult, layout: &Layout) -> String {
    let place = answer.column_index("nitrogen");
    let named = layout
        .columns
        .iter()
        .find(|column| column.name == "nitrogen");
    let named = named.map(with_unit).unwrap_or_default();
    let values = || {
        let rows = answer.rows.iter();
        rows.filter_map(|row| row.get(place?)?.as_f64())
    };
    match (values().reduce(f64::min), values().reduce(f64::max)) {
        (Some(least), Some(most)) if least < most => {
            format!("{experiment}, {named}: {least} to {most}")
        }
        (Some(only), _) => format!("{experiment}, {named}: {only}"),
        _ => experiment.to_owned(),
    }
}

async fn drawn(may: &Readable, what: &MayBeUsed) -> Result<Raw<String>, String> {
    let layout = &what.description.layout;
    let mut asked = Vec::new();
    for experiment in experiments() {
        let sql = format!(
            "select day, algae, rotifers, nitrogen\nfrom {CHEMOSTAT}\nwhere experiment = '{experiment}'\norder by day"
        );
        let rows = may.rows(&sql).await.map_err(|e| e.to_string())?;
        asked.push((experiment, sql, QueryResult::new(rows.columns, rows.rows)));
    }
    let ends = common_ends(asked.iter().map(|(.., answer)| answer));
    let figures = |chart: &dyn ChartTransformer, config: &ChartConfig| {
        let figures = asked.iter().map(|(title, sql, answer)| {
            let option = chart.transform(answer, config).map_err(|e| e.to_string())?;
            Ok(Figure {
                title: supplied(title, answer, layout),
                sql: sql.clone(),
                option,
            })
        });
        figures.collect::<Result<Vec<_>, String>>()
    };
    let config = |chart_type, x: &str, ys: &[&str]| ChartConfig {
        chart_type,
        title: None,
        category_column: x.to_owned(),
        value_columns: ys.iter().map(|y| (*y).to_owned()).collect(),
    };
    let (layout, ends) = (layout, &ends);
    let over_time_config = config(ChartType::Line, "day", &["algae", "rotifers"]);
    let over_time = figures(&Lines { layout, ends }, &over_time_config)?;
    let large = asked.iter().find(|(name, ..)| *name == LARGE);
    let (_, sql, answer) = large.ok_or("the large figure has no experiment")?;
    let own = common_ends([answer]);
    let lines = Lines { layout, ends: &own };
    let large = Figure {
        title: supplied(LARGE, answer, layout),
        sql: sql.clone(),
        option: lines
            .transform(answer, &over_time_config)
            .map_err(|e| e.to_string())?,
    };
    let against = config(ChartType::Scatter, "algae", &["rotifers"]);
    let against = figures(&Points { layout, ends }, &against)?;

    let summary = may.rows(SUMMARY).await.map_err(|e| e.to_string())?;
    let units = layout.columns.iter().filter_map(|column| {
        let Some(InUnit::Unit(unit)) = &column.unit else {
            return None;
        };
        Some((column.name.clone(), unit.clone()))
    });
    let mut units: HashMap<String, String> = units.collect();
    if let Some(unit) = units.get("nitrogen").cloned() {
        for name in ["least_nitrogen", "most_nitrogen"] {
            units.insert(name.to_owned(), unit.clone());
        }
    }
    let content = maud! {
        h1 { "Predator and prey in ten chemostats" }
        p { "Rotifers eat algae. Both were counted about once a day, for 85 to 374 days." }
        section class="stack" {
            h2 { "The longest experiment" }
            (figure(&large, "26rem"))
        }
        section class="stack" {
            h2 { "All ten, on one scale" }
            p { "C6 and C7 were fed with twice the nitrogen of most others; C8 and C9 got it in turns with none." }
            (beside(&over_time, "22rem"))
        }
        section class="stack" {
            h2 { "Rotifers against algae" }
            p { "Each point is one sample." }
            (beside(&against, "18rem"))
        }
        section class="stack" {
            h2 { "Each experiment in numbers" }
            p { "How many samples there are, the day of the last one, the means of both densities, and the least and the most nitrogen in the medium." }
            (table(&summary, &units))
            (query(SUMMARY))
        }
        section class="stack" {
            h2 { "What the columns mean" }
            (columns(layout))
        }
        section class="stack" {
            h2 { "Where the data come from" }
            (origin(what))
        }
    };
    Ok(Raw::dangerously_create(content.render().into_inner()))
}

fn beside(figures: &[Figure], height: &str) -> impl Renderable {
    maud! {
        div class="figures" { @for one in figures { (figure(one, height)) } }
    }
}

fn figure(Figure { title, sql, option }: &Figure, height: &str) -> impl Renderable {
    maud! {
        figure class="stack" {
            figcaption { (title) }
            (chart(option, height))
            (query(sql))
        }
    }
}

fn query(sql: &str) -> impl Renderable {
    maud! {
        details { summary { "SQL" } pre { code { (sql) } } }
    }
}

/// `maud!` has no name with a hyphen for an element, so this is written as text.
fn chart(option: &serde_json::Value, height: &str) -> Raw<String> {
    let option = escaped(&option.to_string());
    Raw::dangerously_create(format!(
        r#"<ds-echarts option="{option}" style="height: {height}; width: 100%; display: block;"></ds-echarts>"#
    ))
}

#[cfg(test)]
#[expect(clippy::expect_used, reason = "tests")]
mod tests {
    use super::*;
    use crate::application::chemostat::bring_in;
    use ironstar_analytics_infra::Limits;

    #[tokio::test]
    async fn the_dataset_that_comes_with_ironstar_is_brought_in_once_and_drawn() {
        let folder = std::env::temp_dir().join(format!("ironstar-board-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let tables = Tables::open(&folder, Limits::default()).await;
        let tables = tables.expect("tables");
        let database = Database::in_memory().await.expect("a database");
        let events = [ironstar_event_store::EVENTS_MIGRATION_SQL];
        database.bring_up_to_date(&events).await.expect("its table");
        let log = DataLog::new(database);
        for _ in ["the first start", "the next one"] {
            let name = bring_in(&tables, &log).await.expect("the dataset");
            assert_eq!(name.version, 1);
        }
        let usable = usable_data(&log).await.expect("the log");
        assert_eq!(usable.len(), 1);
        let (_, what) = usable.first().expect("one version");
        let may = readable(&tables, &log).await.expect("what may be read");
        let all = may.rows("select * from chemostat").await.expect("rows");
        assert_eq!(all.rows.len(), 1953);
        // The file has `0.00,1.50,NaN,NaN,NaN,NaN,80.00`.
        let first = "select algae, rotifers from chemostat where experiment = 'C1' and day = 0";
        let first = may.rows(first).await.expect("the first sample");
        assert_eq!(
            first.rows,
            [[serde_json::json!(1.5), serde_json::Value::Null]]
        );

        let page = drawn(&may, what).await.expect("a page").render();
        let page = page.as_inner();
        assert_eq!(page.matches("<ds-echarts ").count(), 21);
        assert_eq!(
            page.matches("&quot;max&quot;:250.0").count(),
            21,
            "one scale"
        );
        assert!(page.contains("rotifers (animals/ml)"), "{page}");
        assert!(page.contains("CC BY 4.0"), "{page}");
        let _ = std::fs::remove_dir_all(&folder);
    }
}
