# Loading data

ironstar has no upload page.
A *dataset* is a set of rows with a name and a description. Each version of it is stored as one [Lance](https://github.com/lance-format/lance) *table*.
*Ingesting* (or loading) a dataset means parsing its files, validating them and storing the rows.
The last step *publishes* the new version: an event makes it readable.
A dataset is ingested by a Rust program that describes it: the row type, the unit and meaning of every column, the primary key, the parser of the source file, and the origin of the file.
ironstar ingests the dataset only if the description is complete and the checksum of the file matches the stated one.
From then on the version is immutable and is listed on the page `/data`.
In SQL, the name of the dataset stands for its newest version.
If the key is a single column and another column is numeric, the dataset also has a chart.
Every result computed from the version records it.

This guide first ingests the example dataset, shows its page and chart, and starts a run on it that resumes after a restart of the server.
Then it ingests a dataset of your own, daily readings of one weather station.
It assumes the clone, the development shell and the built CSS and JavaScript bundles from [Getting started](getting-started.md).

## Loading the example table

The dataset `days` has three rows, each a day of the month and a count.
`crates/ironstar/tests/all/days.rs` describes it, and `crates/ironstar/examples/first_table.rs` ingests it.

```sh
export IRONSTAR_DATA_DIR=data/tables
cargo run --example first_table you@example.org
```

```
days, version 1, may be used
```

`IRONSTAR_DATA_DIR` is the path of the directory that contains the tables; the server and every program that ingests a dataset read this variable.
The argument is the contact for questions about the data.
The program opens the database file directly, and only one process at a time can open it, so stop the server before you ingest a dataset.
`data/` now contains the database file `ironstar.db`, whose event log records that version 1 of `days` is published, and the Lance table `days-1` with the rows, in its own subdirectory of `tables/`.

Start the server with `just rust serve` and open <http://127.0.0.1:3000/data>.

![The page /data for the table days, version 1: its origin, its download date, its license, the SHA-256 of the source file, the contact, the SHA-256 of the program that parsed it, and the unit and meaning of both columns.](../images/data.png)

All but one of the entries on this page were stated in the description of the dataset, and the dataset would have been rejected without them; the exception is the SHA-256 of the program that parsed the file, which that program computes itself.
**Chart of days** at the bottom opens <http://127.0.0.1:3000/charts/days>: a bar chart with one bar per day and the unit of `count` on the y-axis.

### Resuming a run after a restart

Open <http://127.0.0.1:3000/runs>.
The form starts a run that counts the rows of a dataset and is artificially delayed by a number of seconds, so that there is time to interrupt it.

1. Choose `days, version 1`, leave the 20 seconds and press **Start**. The list below the form shows `days, version 1` and `runs`.
2. In the terminal, stop the server with Ctrl-C.
3. Start it again with `just rust serve`.

The open page reconnects automatically.
The run is still listed with the status `runs`; some 20 seconds after the restart its status is `3 rows`.

The run is a durable workflow stored in the same database file as the event log, and started in the same transaction as the event that requested it.
The new process finds the workflow and restarts the interrupted attempt from the beginning, whether the previous process was stopped or killed.

## Loading your own table

The program is `crates/ironstar/examples/weather.rs`, about 170 lines, which is already in the clone; the five Rust blocks below, in this order, are its complete source.

### The source file

The file has four days of readings, one of them without a temperature:

```sh
printf 'date,temperature,precipitation\n2026-07-01,18.4,0.0\n2026-07-02,21.9,0.0\n2026-07-03,,12.6\n2026-07-04,16.2,3.1\n' > weather.csv
shasum -a 256 weather.csv
```

```
fb541637547bfa740b6a19d3c8ba01cb2f02136a0b52301bf339cbe13a57e944  weather.csv
```

On Linux, `sha256sum` prints the same.
The checksum goes into the program below: it binds the description to exactly this file.

### 1. The row

```rust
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
```

A stored column is a non-nullable `u32`, an `Option<f64>` or an `Option<String>`.
A date is stored as text, and a negative integer as `f64`.
The name of the dataset may contain only lowercase letters, digits, `_` and `-`; prefer `_`, because a name with `-` must be in double quotes in SQL.

### 2. Columns, key and parser

```rust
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
```

`Shape` is the schema of a dataset, together with its parser.

- `layout` returns the `Layout` of the dataset, its columns and key. It gives every column a `Kind` (`WholeNumber`, `Decimal`, `Text`, `Count`, `Estimate`, or `Code`, a term code from a stated release of an ontology), a unit and a meaning. A column without a unit must declare `InUnit::None`; a dataset with an unstated unit is rejected.
- `key` returns the primary key of a row, and `Layout::key` names its columns. A dataset with a single-column key and a numeric column gets a chart.
- `expected` returns the complete list of keys if it is known beforehand, such as every day of a month; the dataset is then rejected if a day is missing or unexpected.
- `read` is the parser, which you write: it receives the text of every source file and returns rows, or the line it cannot parse. The parser decides whether an empty cell is a missing value.

### 3. How a row is stored

```rust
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
```

For each column name of the layout, `Stored` returns the function that extracts the value from a row: `Take::Whole`, `Take::Decimal` or `Take::Text`.

### 4. Provenance

```rust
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
```

A `SourceFile` states the origin from which the file can be downloaded again, its SHA-256, its license (`License::NoneStated` if the source gives none) and the download date.
`Download::new` computes the checksum of the text it receives, and `accept` compares it with the stated one.
`accept` is the only way to construct a `DataSet`, so every ingested dataset has passed all the validation checks below.

### 5. Ingestion

```rust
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
    let folder = config.data_dir.ok_or("IRONSTAR_DATA_DIR is not set")?;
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
```

`let_be_used` writes the rows as the Lance table `station_days-1` and then appends the event that publishes version 1.

### Load and view the table

Stop the server, then:

```sh
cargo run --example weather weather.csv you@example.org
```

```
station_days, version 1, may be used
```

```sh
just rust serve
```

<http://127.0.0.1:3000/data> now lists `station_days, version 1` with its origin, license, both checksums, and the three columns with `°C` and `mm`.
<http://127.0.0.1:3000/charts/station_days> plots temperature and precipitation for each date, with a gap where the temperature is missing.
<http://127.0.0.1:3000/runs> lists this dataset version as an input for a run.

## Validation errors

If the data or their description are invalid, the program prints one of these errors and ingests nothing.

| Error message | Cause |
|---|---|
| `not known: license of file 0, unit of temperature` | Required metadata is missing. All missing items are listed at once: the contact (printed as `owner`), a file's origin, checksum, license or download date, the key, a column's unit or meaning. |
| `the files differ from the description in number, order or checksum` | The program received a different number of files than there are `SourceFile` entries, received them in a different order, or the SHA-256 of a text differs from the one stated there. |
| `cannot be read, line 4: 2026-07-03,n/a,12.6` | Your parser rejected a line. |
| `there twice: 2026-07-04` | Duplicate key: two rows have the same key. |
| `left out: 2026-07-05` | Missing key: `expected` contains a key that no row has. |
| `not expected: 2026-08-01` | Unexpected key: a row has a key that `expected` does not contain. |

To see one, add a second line for `2026-07-04` to `weather.csv` and run the program: it prints `the files differ from the description in number, order or checksum`, because the file no longer matches the checksum stated in the program.

Because of these checks, you can rely on the page `/data`.
A dataset with an unstated unit, a silently edited file or a duplicated day is never published as a version, nor is a series with a gap if `expected` lists its keys, so no run can use such data as input, and downstream code does not have to repeat these checks.
ironstar checks that this metadata is stated and consistent; whether the stated unit is correct remains your responsibility.

## Versions

A published version never changes.
If you ingest a dataset again, its content decides what happens:

- If the description and the rows are unchanged, nothing happens, and the program prints `version 1` again.
- If anything has changed (a corrected file with its new checksum, a reworded meaning, another contact), a new version is published as `station_days, version 2`, stored as the table `station_days-2`.

Version 1 remains stored, with every result that was computed from it.
SQL queries and the chart read the newest version under the name `station_days`; `/data` lists every version, and a run is requested on one specific version and records it.

## Limitations

- An [analysis program](analysis-programs.md) receives at most 10,000 rows. A larger dataset can be ingested and its rows can be counted; a run that passes it to a program fails with "the data cannot be read". Its chart page shows an error, because a chart also reads at most 10,000 rows.
- Source files are read into memory whole, as UTF-8 text. Convert a Parquet or Excel file to CSV first.
- A dataset with a composite key can be ingested but has no chart.

## Next steps

- [Analysis programs](analysis-programs.md): compute a new table from this one.
- [`crates/ironstar-run/README.md`](../../crates/ironstar-run/README.md#describing-a-table-of-your-own): every type and every rule of `accept`, and what it does not check.
- [Depending on individual crates](your-own-application.md#depending-on-individual-crates): put the description in a program of your own that depends on ironstar's crates, outside a clone.
- [Settings and limits](../running/settings-and-limits.md#tables-analysis-programs-and-sql): loading datasets into an installed server.
