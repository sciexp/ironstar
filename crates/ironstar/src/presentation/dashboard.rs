//! `GET /dashboard`: figures and a table of the first dataset that comes with ironstar. The pages
//! of the two others are in `pairs.rs` and `disturbed.rs`.
//!
//! The rows come from SQL queries on the dataset's table, run when the page is opened. The figures
//! are part of the page's HTML, because the version of a dataset never changes.

use std::collections::HashMap;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use hypertext::Raw;
use hypertext::prelude::*;
use ironstar_door::List;
use ironstar_run::{InUnit, Layout};

use super::chart::with_unit;
use super::chart_transformer::{ChartConfig, ChartTransformer, ChartType, QueryResult};
use super::data::{columns, origin};
use super::figures::{There, board, brought_in, chart, feed, others, query};
use super::plot::{Lines, Points, common_ends};
use super::rights::READ;
use super::runs::table;
use super::{disturbed, pairs};
use crate::application::chemostat::{CHEMOSTAT, experiments};
use crate::application::ingestion::Ingestions;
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

/// The columns of the figures, for the query that loads the rows and for those that the page shows.
const COLUMNS: &str = "day, algae, rotifers, nitrogen";

/// The query for the rows of all experiments, so that the table is read once for all figures.
fn all_experiments_sql() -> String {
    format!("select experiment, {COLUMNS} from {CHEMOSTAT} order by day")
}

/// The query shown below the figure of one experiment. It returns the rows of that figure.
fn experiment_sql(experiment: &str) -> String {
    format!("select {COLUMNS}\nfrom {CHEMOSTAT}\nwhere experiment = '{experiment}'\norder by day")
}

/// Selects the rows of one experiment from the result of `all_experiments_sql`, without the column
/// `experiment`. Must equal the result of `experiment_sql`.
fn experiment_rows(experiment: &str, all: &QueryResult) -> QueryResult {
    let rows = all.rows.iter().filter_map(|row| {
        let (name, values) = row.split_first()?;
        (name == experiment).then(|| values.to_vec())
    });
    QueryResult::new(
        all.columns.iter().skip(1).cloned().collect(),
        rows.collect(),
    )
}

pub fn list() -> List<AppState> {
    List::default()
        .page("/", dashboard)
        .page("/pairs", pairs::pairs)
        .page("/disturbed", disturbed::disturbed)
        .read("/arriving/{data}/{version}", READ, feed)
}

async fn dashboard(
    State(ingestions): State<Ingestions>,
    State(assets): State<AssetManifest>,
) -> Result<Response, StatusCode> {
    let words = [
        CHEMOSTAT,
        "Dashboard",
        "Predator and prey in ten chemostats",
    ];
    board(&assets, &ingestions, words, drawn).await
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

async fn drawn(there: There) -> Result<Raw<String>, String> {
    let There { may, what, at, .. } = &there;
    let layout = &what.description.layout;
    let rows = may
        .called("dashboard.experiments")
        .rows(&all_experiments_sql())
        .await
        .map_err(|e| e.to_string())?;
    let all = QueryResult::new(rows.columns, rows.rows);
    let asked: Vec<_> = experiments()
        .map(|name| (name, experiment_sql(name), experiment_rows(name, &all)))
        .collect();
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

    let summary = may
        .called("dashboard.summary")
        .rows(SUMMARY)
        .await
        .map_err(|e| e.to_string())?;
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
        p { "Rotifers eat algae. Both were counted about once a day, for 85 to 374 days." }
        (others("/dashboard"))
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
            (brought_in(*at))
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

#[cfg(test)]
#[expect(clippy::expect_used, reason = "tests")]
mod tests {
    use super::*;
    use crate::application::chemostat::SOURCE;
    use crate::application::data::DataLog;
    use crate::application::ingestion::tests::{brought, looking};
    use crate::presentation::figures::newest;
    use ironstar_analytics_infra::{Limits, Tables};
    use ironstar_database::Database;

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
            assert_eq!(brought(&tables, &log, &SOURCE).await, 1);
        }
        let there = newest(&looking(&tables, &log), CHEMOSTAT).await;
        let there = there.expect("the log").expect("the dataset");
        assert_eq!(there.version, 1);
        let may = &there.may;
        let all = may
            .called("test")
            .rows("select * from chemostat")
            .await
            .expect("rows");
        assert_eq!(all.rows.len(), 1953);
        // The file has `0.00,1.50,NaN,NaN,NaN,NaN,80.00`.
        let first = "select algae, rotifers from chemostat where experiment = 'C1' and day = 0";
        let first = may
            .called("test")
            .rows(first)
            .await
            .expect("the first sample");
        assert_eq!(
            first.rows,
            [[serde_json::json!(1.5), serde_json::Value::Null]]
        );

        // The query shown below each figure returns the rows that the figure is drawn from.
        let rows = may.called("test").rows(&all_experiments_sql()).await;
        let rows = rows.expect("the rows of all experiments");
        let all = QueryResult::new(rows.columns, rows.rows);
        let mut count = 0;
        for name in experiments() {
            let shown = may.called("test").rows(&experiment_sql(name)).await;
            let shown = shown.expect(name);
            let drawn = experiment_rows(name, &all);
            count += drawn.rows.len();
            assert_eq!(
                (drawn.columns, drawn.rows),
                (shown.columns, shown.rows),
                "{name}"
            );
        }
        assert_eq!(count, 1953);

        let page = drawn(there).await.expect("a page").render();
        let page = page.as_inner();
        assert_eq!(page.matches("<ds-echarts ").count(), 21);
        assert_eq!(
            page.matches("&quot;max&quot;:250.0").count(),
            21,
            "one scale"
        );
        assert!(page.contains("rotifers (animals/ml)"), "{page}");
        assert!(page.contains("CC BY 4.0"), "{page}");
        assert!(page.contains("Brought in: 20"), "{page}");
        let _ = std::fs::remove_dir_all(&folder);
    }
}
