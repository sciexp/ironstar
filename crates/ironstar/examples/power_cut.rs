//! What `modules/database/power-cut.nix` asks of the tables. It publishes versions of a dataset, or
//! says whether each version that the log names has its rows:
//!
//! ```sh
//! cargo run --example power_cut publish <how many> [<command> …]
//! cargo run --example power_cut check
//! ```
//!
//! After version 3 is published, the command is run with `version-3` as its last word, and only when
//! it has ended does the next version begin. Both take the settings of ironstar.

use std::collections::BTreeSet;
use std::process::{Command, ExitCode};
use std::time::Instant;

use ironstar::application::data::{Accepted, DataLog, let_be_used, readable, usable_data};
use ironstar::application::ingestion::BUNDLED;
use ironstar::config::Config;
use ironstar::infrastructure::MIGRATIONS;
use ironstar_analytics_infra::{Limits, Stored, Tables, Take};
use ironstar_database::Database;
use ironstar_run::{
    Column, DataSet, Day, Download, InUnit, Kind, Layout, License, Shape, SourceFile, Unreadable,
    accept,
};

const NUMBERS: &str = "numbers";

/// So many in each version. The rows are then larger than what a file system keeps beside a name.
const ROWS: u32 = 2_000;

struct Number {
    place: u32,
    number: u32,
}

impl Stored for Number {
    fn column(name: &str) -> Option<Take<Self>> {
        match name {
            "place" => Some(Take::Whole(|row| row.place)),
            "number" => Some(Take::Whole(|row| row.number)),
            _ => None,
        }
    }
}

/// The version stands in the file, and the numbers follow from it.
struct Numbers;

impl Shape for Numbers {
    type Row = Number;
    type Key = u32;

    fn layout(&self) -> Layout {
        let column = |name: &str, meaning: &str| Column {
            name: name.to_owned(),
            kind: Kind::WholeNumber,
            unit: Some(InUnit::None),
            meaning: meaning.to_owned(),
        };
        Layout {
            version: 1,
            columns: vec![
                column("place", "the place in the series"),
                column("number", "what stands there"),
            ],
            key: vec!["place".to_owned()],
        }
    }

    fn key(&self, row: &Number) -> u32 {
        row.place
    }

    fn expected(&self) -> Option<Vec<u32>> {
        None
    }

    fn read(&self, texts: &[&str]) -> Result<Vec<Number>, Unreadable> {
        let unreadable = |text: &str| Unreadable::Cell {
            line: 1,
            text: text.to_owned(),
        };
        let text = texts.first().ok_or_else(|| unreadable(""))?;
        let version: u32 = text.parse().map_err(|_| unreadable(text))?;
        // Different in every version and every place, and not in the order of the places.
        let number = |place: u32| (place ^ version.rotate_left(16)).wrapping_mul(2_654_435_761);
        let rows = (0..ROWS + version).map(|place| Number {
            place,
            number: number(place),
        });
        Ok(rows.collect())
    }
}

fn numbers(version: u64) -> Result<DataSet<Number>, String> {
    let file = Download::new(version.to_string());
    let source = SourceFile {
        origin: "made up for ironstar".to_owned(),
        checksum: file.checksum().to_owned(),
        license: Some(License::Stated("CC0".to_owned())),
        downloaded: Some(Day {
            year: 2026,
            month: 12,
            day: 31,
        }),
    };
    accept(&Numbers, "nobody".to_owned(), vec![source], &[file]).map_err(|e| e.to_string())
}

#[tokio::main]
#[expect(clippy::print_stderr, reason = "for whoever reads the test")]
async fn main() -> ExitCode {
    match work().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(wrong) => {
            eprintln!("{wrong}");
            ExitCode::FAILURE
        }
    }
}

async fn work() -> Result<(), Box<dyn std::error::Error>> {
    let config = Config::from_env();
    let folder = config.data_dir.ok_or("IRONSTAR_DATA_DIR is not set")?;
    let database = Database::open(&config.database).await?;
    database.bring_up_to_date(&MIGRATIONS).await?;
    let tables = Tables::open(&folder, Limits::default()).await;
    let tables = tables.map_err(|e| format!("lost: the tables cannot be opened: {e}"))?;
    let log = DataLog::new(database);
    let words: Vec<String> = std::env::args().skip(1).collect();
    match words
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["publish", many, command @ ..] => publish(&tables, &log, many.parse()?, command).await,
        ["check"] => check(&tables, &log).await,
        _ => Err("publish <how many> [<command> …], or check".into()),
    }
}

#[expect(clippy::print_stdout, reason = "this is what it is for")]
async fn publish(
    tables: &Tables,
    log: &DataLog,
    many: u64,
    command: &[&str],
) -> Result<(), Box<dyn std::error::Error>> {
    for version in 1..=many {
        let set = numbers(version)?;
        let begun = Instant::now();
        let made = let_be_used(tables, log, NUMBERS, &set).await?.version;
        println!("version {made} after {} ms", begun.elapsed().as_millis());
        if made != version {
            return Err(format!("{made} in place of {version}").into());
        }
        if let [program, words @ ..] = command {
            let mark = format!("version-{version}");
            let ended = Command::new(program).args(words).arg(mark).status()?;
            if !ended.success() {
                return Err(format!("{program}: {ended}").into());
            }
        }
    }
    Ok(())
}

/// Reads what the log names, as a query does, and compares each table with what was accepted.
#[expect(clippy::print_stdout, reason = "this is what it is for")]
async fn check(tables: &Tables, log: &DataLog) -> Result<(), Box<dyn std::error::Error>> {
    let (mut wrong, mut published) = (Vec::new(), 0);
    let named = usable_data(log).await?;
    for (data, what) in &named {
        let set: Box<dyn Accepted> = if data.data.0 == NUMBERS {
            published += 1;
            Box::new(numbers(data.version)?)
        } else {
            let source = BUNDLED.iter().find(|source| source.name == data.data.0);
            (source.ok_or("a dataset that nobody knows")?.read)()?
        };
        let (name, version) = (&what.table.name, what.table.version);
        match tables.holds(name, version, set.columns()?).await {
            Ok(true) => {}
            Ok(false) => wrong.push(format!("{name} is gone or has other rows")),
            Err(e) => wrong.push(format!("{name} cannot be read: {e}")),
        }
    }
    let readable = readable(tables, log).await?;
    let names: BTreeSet<_> = named.iter().map(|(data, _)| &data.data.0).collect();
    for name in names {
        let all = format!("select * from {name}");
        if let Err(e) = readable.called("check").count(&all).await {
            wrong.push(format!("a query on {name}: {e}"));
        }
    }
    println!("{published} versions, {} others", named.len() - published);
    if wrong.is_empty() {
        return Ok(());
    }
    Err(format!("lost: {}", wrong.join("; ")).into())
}
