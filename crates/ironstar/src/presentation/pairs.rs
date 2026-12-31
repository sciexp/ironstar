//! `GET /dashboard/pairs`: the second dataset that comes with ironstar, a small figure for each pair
//! of eight algae.
//!
//! One SQL query answers for all of them, and the page shows it once. The numbers in the text below
//! them come from a query too.

use std::collections::HashMap;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use hypertext::Raw;
use hypertext::prelude::*;

use super::chart_transformer::{ChartConfig, ChartTransformer, ChartType, QueryResult};
use super::data::{columns, origin};
use super::figures::{There, board, brought_in, chart, names, others, query, range};
use super::plot::{Bundles, common_ends, decades};
use super::runs::table;
use crate::application::algae_pairs::{ALGAE_PAIRS, species};
use crate::application::ingestion::Ingestions;
use crate::infrastructure::assets::AssetManifest;

const TITLE: &str = "Eight green algae, alone and in pairs";

/// The pair that is also drawn large.
const LARGE: (&str, &str) = ("Chlorella", "Pandorina");

/// Beside this one two of the three bottles with Chlorella were still growing on the last day, so
/// their late density is no level that they had reached.
const SLOW: &str = "Staurastrum";

const COUNTS: &str = "\
select species, partner, bottle, day, cells,
       median(cells) filter (where partner is null)
         over (partition by species, day) as alone
from algae_pairs
order by species, bottle, day";

/// The days are the last four on which the pairs were counted. The species alone were counted on
/// day 42 too, which would compare them at another time.
const LEVELS: &str = "\
select species, partner, bottle, median(cells) as cells
from algae_pairs
where day in (30, 34, 38, 46)
group by species, partner, bottle
order by species, partner, bottle";

const MISSING: &str = "\
select bottle as \"Bottle\", species as \"Species\",
       count(*) as \"Missing counts\",
       min(day) as \"First day\", max(day) as \"Last day\"
from algae_pairs
where cells is null
group by bottle, species
order by bottle, species";

pub(super) async fn pairs(
    State(ingestions): State<Ingestions>,
    State(assets): State<AssetManifest>,
) -> Result<Response, StatusCode> {
    board(&assets, &ingestions, [ALGAE_PAIRS, TITLE, TITLE], drawn).await
}

/// One figure of the triangle: `second` is its row and `first` its column. On the diagonal they
/// are the same alga, which grew alone.
struct Figure {
    row: usize,
    column: usize,
    first: &'static str,
    second: &'static str,
    option: serde_json::Value,
}

/// The rows of each pair under its two names in the order of the alphabet, and those of an alga
/// that grew alone under its name twice.
fn by_pair(answer: QueryResult) -> Result<HashMap<(String, String), QueryResult>, String> {
    let place = |name| answer.column_index(name).ok_or(format!("no column {name}"));
    let (species, partner) = (place("species")?, place("partner")?);
    let name = |cell: Option<&serde_json::Value>| Some(cell?.as_str()?.to_owned());
    let mut pairs = HashMap::new();
    for row in answer.rows {
        let one = name(row.get(species)).ok_or("a row without a species")?;
        let other = name(row.get(partner)).unwrap_or_else(|| one.clone());
        let pair = if one <= other {
            (one, other)
        } else {
            (other, one)
        };
        let rows = pairs
            .entry(pair)
            .or_insert_with(|| QueryResult::new(answer.columns.clone(), Vec::new()));
        rows.rows.push(row);
    }
    Ok(pairs)
}

/// The densities of one species late in the experiment, by bottle: alone, and for each partner.
struct Level {
    alone: Vec<f64>,
    beside: Vec<(String, Vec<f64>)>,
}

fn level(levels: &QueryResult, species: &str) -> Option<Level> {
    let place = |name| levels.column_index(name);
    let (of, partner, cells) = (place("species")?, place("partner")?, place("cells")?);
    let mut level = Level {
        alone: Vec::new(),
        beside: Vec::new(),
    };
    for row in &levels.rows {
        if row.get(of)?.as_str() != Some(species) {
            continue;
        }
        let cells = row.get(cells)?.as_f64()?;
        let Some(partner) = row.get(partner)?.as_str() else {
            level.alone.push(cells);
            continue;
        };
        match level.beside.iter_mut().find(|(name, _)| name == partner) {
            Some((_, bottles)) => bottles.push(cells),
            None => level.beside.push((partner.to_owned(), vec![cells])),
        }
    }
    Some(level)
}

/// The one in the middle. The number of bottles is odd.
fn middle(bottles: &[f64]) -> Option<f64> {
    let mut sorted = bottles.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted.get(sorted.len() / 2).copied()
}

/// What is to be seen in the figures.
fn seen(levels: &QueryResult) -> Option<Raw<String>> {
    let mut cosmarium = level(levels, "Cosmarium")?;
    let chlorella = level(levels, "Chlorella")?;
    let by_middle = |(_, bottles): &(String, Vec<f64>)| middle(bottles).unwrap_or(f64::INFINITY);
    cosmarium
        .beside
        .sort_by(|one, other| by_middle(one).total_cmp(&by_middle(other)));
    let bottles = |partners: &[(String, Vec<f64>)]| {
        range(
            partners
                .iter()
                .flat_map(|(_, bottles)| bottles.iter().copied()),
        )
    };
    let (scarce, rest) = cosmarium.beside.split_at_checked(5)?;
    let [(one, _), (other, _)] = rest else {
        return None;
    };
    let (scarce, rest) = (bottles(scarce)?, bottles(rest)?);
    let cosmarium = range(cosmarium.alone.iter().copied())?;
    let others = chlorella.beside.iter().filter(|(name, _)| name != SLOW);
    let others = range(others.filter_map(|(_, bottles)| middle(bottles)))?;
    let chlorella = range(chlorella.alone.iter().copied())?;
    let words = maud! {
        p {
            "Late in the experiment " i { "Cosmarium" } " has " (cosmarium) " cells per ml in its three bottles alone, and " (scarce) " in all fifteen bottles beside five of the seven others; beside " i { (one) } " and " i { (other) } " it has " (rest) ". "
            i { "Chlorella" } " stays closer to its density alone, which is " (chlorella) " by bottle: beside six of the others its medians are " (others) ", and beside " i { (SLOW) } " it grew more slowly at first. "
            "Each bottle counts with its median of the days 30, 34, 38 and 46, the last four on which the pairs were counted."
        }
    };
    Some(Raw::dangerously_create(words.render().into_inner()))
}

async fn drawn(there: There) -> Result<Raw<String>, String> {
    let There { may, what, at, .. } = &there;
    let layout = &what.description.layout;
    let answer = may
        .called("pairs.counts")
        .rows(COUNTS)
        .await
        .map_err(|e| e.to_string())?;
    let answer = QueryResult::new(answer.columns, answer.rows);
    let small = Bundles {
        layout,
        ends: &common_ends([&answer]),
        decades: decades(&answer, "cells").ok_or("nothing was counted")?,
        kind: "species",
        each: "bottle",
        beside: Some("alone"),
        names: None,
        step: 25.0,
        shaded: None,
    };
    let config = ChartConfig {
        chart_type: ChartType::Line,
        title: None,
        category_column: "day".to_owned(),
        value_columns: vec!["cells".to_owned()],
    };
    let pairs = by_pair(answer)?;
    let option = |bundles: &Bundles<'_>, first: &str, second: &str| {
        let rows = pairs.get(&(first.to_owned(), second.to_owned()));
        let rows = rows.ok_or_else(|| format!("no counts of {first} with {second}"))?;
        let bundles = Bundles {
            beside: bundles.beside.filter(|_| first != second),
            ..*bundles
        };
        bundles.transform(rows, &config).map_err(|e| e.to_string())
    };
    let mut figures = Vec::new();
    for (row, second) in (1..).zip(species()) {
        for (column, first) in (1..=row).zip(species()) {
            figures.push(Figure {
                row,
                column,
                first,
                second,
                option: option(&small, first, second)?,
            });
        }
    }
    let named = Bundles {
        beside: Some("alone"),
        names: Some(["Day", "Cells per ml"]),
        step: 10.0,
        ..small
    };
    let large = option(&named, LARGE.0, LARGE.1)?;

    let missing = may
        .called("pairs.missing")
        .rows(MISSING)
        .await
        .map_err(|e| e.to_string())?;
    let levels = may
        .called("pairs.levels")
        .rows(LEVELS)
        .await
        .map_err(|e| e.to_string())?;
    let levels = QueryResult::new(levels.columns, levels.rows);
    let seen = seen(&levels).ok_or("a species has no density alone or beside the others")?;
    let content = maud! {
        p {
            "Each species grew alone in three bottles, and with each of the seven others in three more: 108 bottles, over 46 days. "
            "Every two days a tenth of the medium was replaced. "
            "The authors asked how similarity in gene expression, the extent to which each gene is used, goes together with competition and coexistence."
        }
        p {
            "How a species fares beside another differs from species to species: "
            i { "Cosmarium" } " is much scarcer beside five of the others than alone, while " i { "Chlorella" } " stays closer to its density alone."
        }
        div class="triangle" {
            div class="stack" {
                h2 { "How to read the figures" }
                p {
                    "Each small figure is one pair, and each line in it one bottle. "
                    "The gray figures show a species alone. "
                    "In a wide window they form a triangle: to the left of a gray figure and below it, the same species has company. "
                    "Green and solid is the species of the column, orange and dashed that of the row."
                }
                p {
                    "The scales are the same everywhere. The upright one is logarithmic: each rule stands for ten times the density of the rule below. "
                    "A short upright stroke at the foot stands for what has no place on this scale: in a pair, that none was found in one bottle or more on that day; in a gray figure, that a count is missing."
                }
                p {
                    "In a pair, the pale lines without points show how each species grew alone: the median of its three bottles, or of those with a count on that day."
                }
                p { "One of the pairs, larger: " i { (LARGE.0) } " with " i { (LARGE.1) } "." }
                figure class="stack" {
                    figcaption { (names(LARGE.0, LARGE.1)) }
                    (chart(&large, "15rem"))
                }
                p { "On day 46 no " i { "Pandorina" } " was found in the samples of any of the three bottles." }
            }
            @for Figure { row, column, first, second, option } in &figures {
                figure style=(format!("--row: {row}; --column: {column}")) {
                    figcaption { (names(first, second)) }
                    (chart(option, "8.5rem"))
                }
            }
        }
        (query(COUNTS))
        section class="stack" {
            h2 { "In numbers" }
            (seen)
            (query(LEVELS))
            p {
                "The authors found that species with more similar gene expression competed less or helped each other more, and were more likely to coexist. "
                "They had predicted the opposite. They judged competition by models fitted to these counts; the gene expression is not in this dataset."
            }
        }
        section class="stack" {
            h2 { "What is missing, and what is zero" }
            p {
                "The table of single species has 6 empty places without a reason, and here they are missing values. The table of pairs has none."
            }
            (table(&missing, &HashMap::new()))
            (query(MISSING))
            p {
                "In 27 places the table of pairs has a 1, which is a 0 here: none was found in the sample. That does not say that none was in the bottle. "
                "It is inferred that these are not missing counts: each time the partner in the same bottle was counted on that day, 8,346 cells per ml or more, so somebody had looked at the sample. "
                "Five of the 27 are on day 46, and the authors took them as zero when they computed yields."
            }
        }
        section class="stack" {
            h2 { "What is uncertain" }
            p {
                "Three species alone are a poor measure of how they grow alone. "
                "The authors note that all bottles of " i { "Tetraedron" } " alone were contaminated in the end, and name a fungus. "
                "They left one bottle of " i { "Closteriopsis" } " (6) and one of " i { "Staurastrum" } " (20) out of their models."
            }
            p {
                "The table of pairs has every number one too high; here the one is taken off. "
                "No text in the archive says so. It follows from the 308 counts that stand in both tables, and from the yields on day 46, which the authors computed for all 168 series in pairs."
            }
            p {
                "The files do not number the bottles, and shorten the names to three letters. "
                "The names, and the bottles of the pairs, were worked out from the order of the columns and from the authors' sheets of parameters; the bottles 1 to 24 from the order and a comment in a script. "
                "For " i { "Scenedesmus" } " these sheets disagree: one says "
                i { "S. acuminatus" } ", as the page of the data does, and two say " i { "S. bijugatus" } "."
            }
            p { "Three bottles show how far bottles that were set up alike can part. They are too few to say how often." }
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
        (others("/dashboard/pairs"))
    };
    Ok(Raw::dangerously_create(content.render().into_inner()))
}

#[cfg(test)]
#[expect(clippy::expect_used, reason = "tests")]
mod tests {
    use super::super::plot::stroke;
    use super::*;
    use crate::application::data::{DataLog, readable, usable_data};
    use crate::application::ingestion::tests::{brought, looking};
    use crate::application::{algae_pairs, chemostat};
    use crate::presentation::figures::newest;
    use ironstar_analytics_infra::{Limits, Tables};
    use ironstar_database::Database;
    use ironstar_run::InUnit;
    use serde_json::{Value, json};

    #[tokio::test]
    async fn the_second_dataset_joins_the_first_and_is_drawn() {
        let folder = std::env::temp_dir().join(format!("ironstar-pairs-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let tables = Tables::open(&folder, Limits::default()).await;
        let tables = tables.expect("tables");
        let database = Database::in_memory().await.expect("a database");
        let events = [ironstar_event_store::EVENTS_MIGRATION_SQL];
        database.bring_up_to_date(&events).await.expect("its table");
        let log = DataLog::new(database);
        // A folder and a log that an earlier program left with the first dataset only.
        brought(&tables, &log, &chemostat::SOURCE).await;
        let ingestions = looking(&tables, &log);
        let without = newest(&ingestions, ALGAE_PAIRS).await;
        assert!(without.expect("the log").is_none());
        for _ in ["the first start", "the next one"] {
            let version = brought(&tables, &log, &algae_pairs::SOURCE).await;
            assert_eq!(version, 1);
        }
        assert_eq!(usable_data(&log).await.expect("the log").len(), 2);

        let may = readable(&tables, &log).await.expect("what may be read");
        // The second file has `7000,256` on day 4, and a 1 for Pandorina on day 46.
        let sql = "select species, day, cells from algae_pairs \
                   where (bottle = 25 and day = 4) or (bottle = 31 and day = 46) \
                   order by bottle, species";
        let rows = may.called("test").rows(sql).await.expect("rows");
        assert_eq!(rows.rows[0], [json!("Chlorella"), json!(4), json!(6999.0)]);
        assert_eq!(
            rows.rows[1],
            [json!("Closteriopsis"), json!(4), json!(255.0)]
        );
        assert_eq!(rows.rows[3], [json!("Pandorina"), json!(46), json!(0.0)]);
        let missing = may.called("test").rows(MISSING).await.expect("rows");
        let place = missing
            .columns
            .iter()
            .position(|name| name == "Missing counts");
        let place = place.expect("the column");
        let sum = missing.rows.iter().filter_map(|row| row[place].as_u64());
        assert_eq!(sum.sum::<u64>(), 6);

        // Chlorella grows more slowly beside Staurastrum: on each
        // day from 10 to 26 its median there is below that beside any other, and alone.
        let slow = "select day, partner from ( \
                      select day, partner, row_number() over \
                        (partition by day order by median(cells)) as place \
                      from algae_pairs where species = 'Chlorella' and day in (10, 14, 18, 22, 26) \
                      group by day, partner) \
                    where place = 1 order by day";
        let slow = may.called("test").rows(slow).await.expect("rows");
        assert_eq!(slow.rows.len(), 5);
        assert!(
            slow.rows.iter().all(|row| row[1] == SLOW),
            "{:?}",
            slow.rows
        );

        let there = newest(&ingestions, ALGAE_PAIRS).await;
        let there = there.expect("the log").expect("the dataset");
        let what = there.what.clone();
        let page = drawn(there).await.expect("a page").render();
        let page = page.as_inner();
        // 28 pairs, 8 species alone, and one pair once more.
        assert_eq!(page.matches("<ds-echarts ").count(), 37);
        let one_scale = "&quot;max&quot;:10000000.0,&quot;min&quot;:10.0";
        assert_eq!(page.matches(one_scale).count(), 37);
        assert_eq!(page.matches("cells (cells/ml) from").count(), 37);
        assert!(page.contains(
            "Chlorella and Closteriopsis, 6 lines and 2 pale ones (alone) of cells by day, 78 rows"
        ));
        assert!(page.contains("Tetraedron, 3 lines of cells by day, 54 rows"));
        assert!(page.contains("CC0 1.0"), "{page}");

        // Computed apart from this program, from the two files. Cosmarium: 2789.5 to 4560 alone,
        // 94 to 957.5 in the fifteen bottles, 1752 to 5472.5 in the other six. Chlorella: 896814 to
        // 2059100.5 alone, and medians of 781260.5 beside Scenedesmus to 2986454.5 beside Tetraedron.
        for words in [
            "has 2,800 to 4,600 cells per ml in its three bottles alone, and 94 to 960 in all fifteen",
            "; beside <i>Pandorina</i> and <i>Tetraedron</i> it has 1,800 to 5,500. ",
            "which is 0.90 to 2.1 million by bottle: beside six of the others its medians are \
             0.78 to 3.0 million, and beside <i>Staurastrum</i> it grew more slowly at first",
        ] {
            assert!(page.contains(words), "{words}: {page}");
        }
        // The large figure names its axes in words, and the description has the units.
        let unit = |name: &str| {
            let mut columns = what.description.layout.columns.iter();
            columns.find(|column| column.name == name)?.unit.clone()
        };
        assert_eq!(unit("cells"), Some(InUnit::Unit("cells/ml".to_owned())));
        assert_eq!(unit("day"), Some(InUnit::Unit("days".to_owned())));
        // On day 4 the three bottles of Chlorella alone have 20431, 44840 and 12394.
        let alone = "&quot;data&quot;:[[4.0,20431.0,";
        assert!(page.matches(alone).count() >= 8, "{page}");

        // Green is the species of the column and orange that of the row, in every pair.
        let names: Vec<_> = species().collect();
        let (mut pairs, mut greens) = (0, 0);
        for figure in page.split("--row: ").skip(1) {
            let (row, rest) = figure.split_once("; --column: ").expect("a place");
            let (column, rest) = rest.split_once('"').expect("its end");
            let place = |number: &str| number.parse::<usize>().expect("a number") - 1;
            let (row, column) = (place(row), place(column));
            if row == column {
                continue;
            }
            pairs += 1;
            let rest = rest.replace("&quot;", "\"");
            let (_, option) = rest.split_once("option=\"").expect("an option");
            let (option, _) = option.split_once("\" style=").expect("its end");
            let option: Value = serde_json::from_str(option).expect("JSON");
            for line in option["series"].as_array().expect("series") {
                let is_green = line["color"] == stroke(Some(0)).0;
                greens += usize::from(is_green);
                let of = names[if is_green { column } else { row }];
                let name = line["name"].as_str().expect("a name");
                assert!(name.starts_with(of), "{name} in {row}, {column}");
            }
        }
        assert_eq!(pairs, 28);
        assert_eq!(greens % 28, 0);
        assert!(greens >= 84);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
