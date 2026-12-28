//! Daily readings of one weather station, described and admitted.

use std::process::ExitCode;

use ironstar::application::data::{DataLog, let_be_used};
use ironstar::config::Config;
use ironstar::infrastructure::MIGRATIONS;
use ironstar_analytics_infra::{Limits, Stored, Tables, Take};
use ironstar_database::Database;
use ironstar_run::{
    Column, DataSet, Day, Download, InUnit, Kind, Layout, License, Refused, Shape, SourceFile,
    Unreadable, accept,
};

/// The name of the dataset, and of its table in SQL.
const NAME: &str = "station_days";

const HEADER: &str = "date,temperature,precipitation";

/// One row. A reading that the station did not take is `None`.
struct Reading {
    date: String,
    temperature: Option<f64>,
    precipitation: Option<f64>,
}
struct StationDays;

impl Shape for StationDays {
    type Row = Reading;
    type Key = String;

    fn layout(&self) -> Layout {
        let column = |name: &str, kind: Kind, unit: InUnit, meaning: &str| Column {
            name: name.to_owned(),
            kind,
            unit: Some(unit),
            meaning: meaning.to_owned(),
        };
        let unit = |unit: &str| InUnit::Unit(unit.to_owned());
        Layout {
            version: 1,
            columns: vec![
                column(
                    "date",
                    Kind::Text,
                    InUnit::None,
                    "calendar day of the reading, ISO 8601, in the station's local time",
                ),
                column(
                    "temperature",
                    Kind::Decimal,
                    unit("°C"),
                    "mean air temperature of the day, 2 m above ground",
                ),
                column(
                    "precipitation",
                    Kind::Decimal,
                    unit("mm"),
                    "precipitation summed over the day",
                ),
            ],
            key: vec!["date".to_owned()],
        }
    }

    fn key(&self, row: &Reading) -> String {
        row.date.clone()
    }

    /// The days are not known beforehand, so no key is required or forbidden.
    fn expected(&self) -> Option<Vec<String>> {
        None
    }

    fn read(&self, texts: &[&str]) -> Result<Vec<Reading>, Unreadable> {
        let no_names = || Unreadable::NoColumn(HEADER.to_owned());
        let [text] = texts else {
            return Err(no_names());
        };
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) {
            return Err(no_names());
        }
        let read = |(line, text): (usize, &str)| {
            reading(text).ok_or_else(|| Unreadable::Cell {
                line,
                text: text.to_owned(),
            })
        };
        (2..).zip(lines).map(read).collect()
    }
}

fn reading(line: &str) -> Option<Reading> {
    let mut cells = line.split(',');
    let date = cells.next().filter(|date| !date.is_empty())?.to_owned();
    let temperature = number(cells.next()?)?;
    let precipitation = number(cells.next()?)?;
    cells.next().is_none().then_some(Reading {
        date,
        temperature,
        precipitation,
    })
}

/// An empty cell is a missing value; anything else must be a number.
fn number(cell: &str) -> Option<Option<f64>> {
    if cell.is_empty() {
        Some(None)
    } else {
        cell.parse().ok().map(Some)
    }
}
impl Stored for Reading {
    fn column(name: &str) -> Option<Take<Self>> {
        match name {
            "date" => Some(Take::Text(|row| Some(row.date.clone()))),
            "temperature" => Some(Take::Decimal(|row| row.temperature)),
            "precipitation" => Some(Take::Decimal(|row| row.precipitation)),
            _ => None,
        }
    }
}
/// `text` is the file as it was read, `whom` the person to ask about the data.
fn station_days(text: String, whom: &str) -> Result<DataSet<Reading>, Refused<String>> {
    let source = SourceFile {
        origin: "https://weather.example.org/stations/hilltop/2026-07.csv".to_owned(),
        checksum: "fb541637547bfa740b6a19d3c8ba01cb2f02136a0b52301bf339cbe13a57e944".to_owned(),
        license: Some(License::Stated("CC BY 4.0".to_owned())),
        downloaded: Some(Day {
            year: 2026,
            month: 8,
            day: 3,
        }),
    };
    let arrived = [Download::new(text)];
    accept(&StationDays, whom.to_owned(), vec![source], &arrived)
}
#[tokio::main]
#[expect(clippy::print_stderr, reason = "a refusal is a sentence for a person")]
async fn main() -> ExitCode {
    match admit().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(refused) => {
            eprintln!("{refused}");
            ExitCode::FAILURE
        }
    }
}

#[expect(clippy::print_stdout, reason = "this is what it is for")]
async fn admit() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let file = arguments.next().ok_or("name the CSV file")?;
    let whom = arguments
        .next()
        .ok_or("name somebody to ask about the data")?;
    let config = Config::from_env();
    let folder = config.data_dir.ok_or("IRONSTAR_DATA_DIR names no folder")?;
    std::fs::create_dir_all(&folder)?;
    if let Some(beside) = config.database.parent() {
        std::fs::create_dir_all(beside)?;
    }
    let database = Database::open(&config.database).await?;
    database.bring_up_to_date(&MIGRATIONS).await?;
    let tables = Tables::open(&folder, Limits::default()).await?;

    let set = station_days(std::fs::read_to_string(file)?, &whom)?;
    let log = DataLog::new(database);
    let version = let_be_used(&tables, &log, NAME, &set).await?.version;
    println!("{NAME}, version {version}, may be used");
    Ok(())
}
