//! `GET /dashboard/disturbed`: the third dataset that comes with ironstar, bacteria and their
//! predator undisturbed and under two disturbances, a figure for each.
//!
//! One SQL query answers for all three, and the page shows it once. The numbers in the table below
//! them come from a query too.

use std::collections::HashMap;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use hypertext::Raw;
use hypertext::prelude::*;
use ironstar_analytics_infra::{Readable, Tables};
use ironstar_database::Database;
use ironstar_run::MayBeUsed;

use super::chart_transformer::{ChartConfig, ChartTransformer, ChartType, QueryResult};
use super::data::{columns, origin};
use super::figures::{chart, names, newest, nothing, others, query, range, whole};
use super::layout::page;
use super::plot::{Bundles, Shaded, common_ends, decades, grouped};
use super::runs::table;
use crate::application::disturbances::DISTURBANCES;
use crate::infrastructure::assets::AssetManifest;

const TITLE: &str = "Bacteria and their predator under disturbance";

/// The treatments in the order of the figures.
const TREATMENTS: [&str; 3] = ["control", "press", "pulse"];

/// The dilution that every flask gets on an undisturbed day.
const USUAL: f64 = 10.0;

const COUNTS: &str = "\
select treatment, level, replicate, day, dilution, cells,
       median(cells) filter (where treatment = 'control')
         over (partition by level, day) as control
from disturbances
order by treatment, level desc, replicate, day";

const LEVELS: &str = "\
select treatment, level, replicate,
       median(cells) filter (where day between 27 and 31) as days_27_to_31,
       max(cells) filter (where day = 15) as day_15,
       max(cells) filter (where day = 16) as day_16,
       max(cells) filter (where day = 18) as day_18
from disturbances
group by treatment, level, replicate
order by treatment, level, replicate";

const MISSING: &str = "\
select treatment as \"Treatment\", level as \"Level\", replicate as \"Replicate\", day as \"Day\"
from disturbances
where cells is null
order by treatment, level, replicate, day";

pub(super) async fn disturbed(
    State(tables): State<Option<Tables>>,
    State(database): State<Database>,
    State(assets): State<AssetManifest>,
) -> Result<Response, StatusCode> {
    let newest = newest(tables, database, DISTURBANCES).await?;
    let Some((may, what)) = newest else {
        return Ok(page(&assets, TITLE, nothing(TITLE)));
    };
    whole(&assets, TITLE, drawn(&may, &what).await)
}

/// The rows of one treatment.
fn of(answer: &QueryResult, treatment: &str) -> Option<QueryResult> {
    let place = answer.column_index("treatment")?;
    let rows = answer.rows.iter();
    let rows = rows.filter(|row| row.get(place).is_some_and(|cell| cell == treatment));
    Some(QueryResult::new(
        answer.columns.clone(),
        rows.cloned().collect(),
    ))
}

/// The days on which the flasks were diluted more strongly than usual.
fn shaded(rows: &QueryResult) -> Option<Shaded> {
    let (day, dilution) = (rows.column_index("day")?, rows.column_index("dilution")?);
    let strong = rows.rows.iter().filter_map(|row| {
        let dilution = row.get(dilution)?.as_f64()?;
        Some((row.get(day)?.as_f64()?, dilution)).filter(|(_, dilution)| *dilution > USUAL)
    });
    let (_, strength) = strong.clone().next()?;
    let days = strong.map(|(day, _)| day);
    Some(Shaded {
        from: days.clone().reduce(f64::min)?,
        to: days.reduce(f64::max)?,
        words: format!("{}-fold", grouped(strength)),
    })
}

/// What stands above a figure: what was done, and when.
fn heading(shaded: Option<&Shaded>) -> String {
    match shaded {
        None => format!("Diluted {}-fold every day", grouped(USUAL)),
        Some(Shaded { from, to, words }) if from < to => {
            format!("Diluted {words} on days {from} to {to}")
        }
        Some(Shaded { from, words, .. }) => format!("Diluted {words} on day {from}"),
    }
}

/// What is to be seen in the figures, from the lowest to the highest of the three flasks.
fn numbers(levels: &QueryResult) -> Option<Raw<String>> {
    let cells = |treatment: &str, level: &str, column: &str| {
        let of = of(levels, treatment)?;
        let (place, column) = (of.column_index("level")?, of.column_index(column)?);
        let rows = of.rows.iter();
        let rows = rows.filter(|row| row.get(place).is_some_and(|cell| cell == level));
        range(rows.filter_map(|row| row.get(column)?.as_f64()))
    };
    let both = |what, treatment, column| {
        let predators = cells(treatment, "predator", column)?;
        Some((what, predators, cells(treatment, "prey", column)?))
    };
    let rows = [
        both("Undisturbed, days 27 to 31", "control", "days_27_to_31")?,
        both("Press, days 27 to 31", "press", "days_27_to_31")?,
        both("Before the pulse, day 15", "pulse", "day_15")?,
        both("The day after it, day 16", "pulse", "day_16")?,
        both("Three days after it, day 18", "pulse", "day_18")?,
    ];
    let words = maud! {
        table {
            thead {
                tr {
                    th { "Flasks and days" }
                    th class="number" { "Predators per ml" }
                    th class="number" { "Bacteria per ml" }
                }
            }
            tbody {
                @for (what, predators, bacteria) in &rows {
                    tr {
                        td { (what) }
                        td class="number" { (predators) }
                        td class="number" { (bacteria) }
                    }
                }
            }
        }
    };
    Some(Raw::dangerously_create(words.render().into_inner()))
}

async fn drawn(may: &Readable, what: &MayBeUsed) -> Result<Raw<String>, String> {
    let layout = &what.description.layout;
    let answer = may.rows(COUNTS).await.map_err(|e| e.to_string())?;
    let answer = QueryResult::new(answer.columns, answer.rows);
    let config = ChartConfig {
        chart_type: ChartType::Line,
        title: None,
        category_column: "day".to_owned(),
        value_columns: vec!["cells".to_owned()],
    };
    let ends = common_ends([&answer]);
    let decades = decades(&answer, "cells").ok_or("nothing was counted")?;
    let mut figures = Vec::new();
    for treatment in TREATMENTS {
        let rows = of(&answer, treatment).ok_or("no column treatment")?;
        let shaded = shaded(&rows);
        let bundles = Bundles {
            layout,
            ends: &ends,
            decades,
            kind: "level",
            each: "replicate",
            beside: (treatment == "press").then_some("control"),
            names: Some(["Day", "Cells per ml"]),
            step: 10.0,
            shaded: shaded.as_ref(),
        };
        let option = bundles.transform(&rows, &config);
        figures.push((
            treatment,
            heading(shaded.as_ref()),
            option.map_err(|e| e.to_string())?,
        ));
    }
    let levels = may.rows(LEVELS).await.map_err(|e| e.to_string())?;
    let numbers = numbers(&QueryResult::new(levels.columns, levels.rows));
    let numbers = numbers.ok_or("a treatment has no counts on the days that are compared")?;
    let missing = may.rows(MISSING).await.map_err(|e| e.to_string())?;
    let content = maud! {
        h1 { (TITLE) }
        p {
            "The bacterium " i { "Escherichia coli" } " grew in flasks together with " i { "Tetrahymena pyriformis" } ", a single-celled animal that eats it. "
            "Every day a tenth of each culture was moved into fresh medium. "
            "The authors asked how the two recover from a disturbance, which here is a stronger dilution: a single one, called a pulse, or one that lasts, called a press."
        }
        p { "Both disturbances leave few predators, and then the bacteria become many." }
        section class="stack" {
            h2 { "Three treatments, on one scale" }
            p {
                "Each line is one flask, three for each treatment. The heading says how strongly the cultures were diluted, and the days of a stronger dilution are shaded. "
                "In the figure of the press, the pale lines without points show the undisturbed flasks: the median of the three on each day. "
                "The upright scale is logarithmic: each rule stands for ten times the density of the rule below. "
                "A short upright stroke at the foot marks a day on which one flask or more has no count, in the color of what was not counted."
            }
            div class="figures" {
                @for (treatment, heading, option) in &figures {
                    figure class="stack" {
                        figcaption { (heading) " (" (treatment) ")" }
                        div class="cluster" { (names("prey", "predator")) }
                        (chart(option, "24rem"))
                    }
                }
            }
            p {
                "Up to day 22 the press has the same counts as the control, because its flasks were filled from the undisturbed ones only then. "
                "The flasks of the pulse began with about a tenth of the cells and have no undisturbed ones of their own in this file, so compare the days after the pulse with the days before it."
            }
            (query(COUNTS))
        }
        section class="stack" {
            h2 { "In numbers" }
            p {
                "The lowest and the highest of the three flasks. On the days 27 to 31, the last five of the stronger daily dilution, each flask counts with its median."
            }
            (numbers)
            (query(LEVELS))
            p {
                "The authors found that the predator suffered for longer than its prey, although a dilution takes the same share of both, and that the bacteria were many for a while because fewer predators ate them, during the disturbance and after it. "
                "In their model, a longer or stronger disturbance made the predator recover more slowly."
            }
        }
        section class="stack" {
            h2 { "What was corrected" }
            p {
                "In the group pulse two flasks have the same label, r2, on the days 0 to 8, so there the label does not say which flask a count is from, and ironstar refuses the file as published. "
                "One of the two is read as r3 here. This is the correction: the samples P5B and P5P are replicate 3 on all days."
            }
            p {
                "The file itself gives the reason. Each count also has the name of its sample. P5B and P5P are r3 from day 9 on, P3B and P3P are r2 on every day, and on the days 0 to 8 nothing else is r3. "
                "The counts alone would not decide it: both ways, the lines go on from day 8 to day 9 without an unusual step. "
                "No count was changed."
            }
        }
        section class="stack" {
            h2 { "What is missing" }
            p { "In 9 places the file has NA instead of a count, and gives no reason:" }
            (table(&missing, &HashMap::new()))
            (query(MISSING))
        }
        section class="stack" {
            h2 { "What is uncertain" }
            p {
                "From day 22 on, the file has the same or almost the same bacteria counts for the first two flasks of the pulse, so their lines lie on each other and count as one. "
                "The numbers above use earlier days of the pulse. The notes beside the file list this and a few other numbers that occur twice."
            }
            p {
                "The file has the 40-fold dilution on the days 23 to 31; the paper says day 22 to 32, for 10 days. The shaded days are those of the file. "
                "The count of day 15 is still high in the flasks of the pulse, so it seems to be from before the dilution of that day."
            }
            p { "Three flasks of each treatment are too few to say how often a recovery takes this course." }
        }
        section class="stack" {
            h2 { "What the columns mean" }
            (columns(layout))
        }
        section class="stack" {
            h2 { "Where the data come from" }
            (origin(what))
        }
        (others("/dashboard/disturbed"))
    };
    Ok(Raw::dangerously_create(content.render().into_inner()))
}

#[cfg(test)]
#[expect(clippy::expect_used, reason = "tests")]
mod tests {
    use super::*;
    use crate::application::data::tests::empty;
    use crate::application::data::{readable, usable_data};
    use crate::application::disturbances::bring_in;
    use ironstar_run::InUnit;

    #[tokio::test]
    async fn the_corrected_dataset_is_brought_in_once_and_drawn() {
        let (folder, tables, log) = empty("disturbed").await;
        for _ in ["the first start", "the next one"] {
            let name = bring_in(&tables, &log).await.expect("the dataset");
            assert_eq!(name.version, 1);
        }
        let usable = usable_data(&log).await.expect("the log");
        let (_, what) = usable.first().expect("one version");
        let may = readable(&tables, &log).await.expect("what may be read");
        let missing = may.rows(MISSING).await.expect("rows");
        assert_eq!(missing.rows.len(), 9);

        let page = drawn(&may, what).await.expect("a page").render();
        let page = page.as_inner();
        assert_eq!(page.matches("<ds-echarts ").count(), 3);
        let one_scale = "&quot;max&quot;:1000000000.0,&quot;min&quot;:100.0";
        assert_eq!(page.matches(one_scale).count(), 3);
        // Computed apart from this program, from the file. By flask on the days 27 to 31, in the
        // press: predators 1460, 3300, 2200, prey 430, 436, 445 million; undisturbed: 61600,
        // 60344.83, 54285.71 and 2.17, 2.9, 4 million. In the pulse on day 16: 714, 380, 1146.
        let row = |cells: [&str; 3]| {
            let [what, predators, bacteria] = cells;
            format!(
                "<td>{what}</td><td class=\"number\">{predators}</td>\
                 <td class=\"number\">{bacteria}</td>"
            )
        };
        for cells in [
            [
                "Undisturbed, days 27 to 31",
                "54,000 to 62,000",
                "2.2 to 4.0 million",
            ],
            [
                "Press, days 27 to 31",
                "1,500 to 3,300",
                "430 to 450 million",
            ],
            [
                "Before the pulse, day 15",
                "41,000 to 65,000",
                "1.2 to 1.5 million",
            ],
            [
                "The day after it, day 16",
                "380 to 1,100",
                "0.63 to 5.9 million",
            ],
            [
                "Three days after it, day 18",
                "10,000 to 18,000",
                "69 to 230 million",
            ],
        ] {
            assert!(page.contains(&row(cells)), "{cells:?}: {page}");
        }
        for words in [
            "Shaded from 23 to 31: 40-fold.",
            "Shaded from 15 to 15: 2,500-fold.",
            "Diluted 10-fold every day (control)",
            "Diluted 40-fold on days 23 to 31 (press)",
            "Diluted 2,500-fold on day 15 (pulse)",
        ] {
            assert_eq!(page.matches(words).count(), 1, "{words}");
        }
        assert_eq!(page.matches("pale ones (control)").count(), 1);
        assert!(page.contains("P5B and P5P are replicate 3 on all days"));
        assert!(page.contains("CC0 1.0"), "{page}");
        // The figures name their axes in words, and the description has the units.
        for (name, unit) in [("cells", "cells/ml"), ("day", "days")] {
            let mut columns = what.description.layout.columns.iter();
            let column = columns.find(|column| column.name == name).expect(name);
            assert_eq!(column.unit, Some(InUnit::Unit(unit.to_owned())));
        }
        std::fs::remove_dir_all(&folder).expect("clean");
    }
}
