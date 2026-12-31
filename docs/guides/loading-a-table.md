# Loading a table

There is no page to upload a file.
A table enters ironstar through a Rust program that states what the table is: the type of a row, the unit and meaning of every column, the key, the parser of the source file, and where the file comes from.
ironstar admits the table only when all of that is stated and the file is the one described.
From then on the version is an immutable [Lance](https://github.com/lance-format/lance) table with a page and a name in SQL, with a chart if one column is its key, and every result computed from it names that version.

This guide first admits the ready example table, shows its page and chart, and starts a run on it that survives a stop of the server.
Then it admits a table of your own, daily readings of one weather station.
It assumes the clone, the development shell and the built pages of [Getting started](getting-started.md).

## Loading the example table

The table `days` has three rows, each a day of the month and a count.
`crates/ironstar/tests/all/days.rs` describes it, and `crates/ironstar/examples/first_table.rs` admits it.

```sh
export IRONSTAR_DATA_DIR=data/tables
cargo run --example first_table you@example.org
```

```
days, version 1, may be used
```

`IRONSTAR_DATA_DIR` names the folder that holds the tables; the server and every program that admits a table read it.
The argument names the person to ask about the data.
The program opens the database file itself, and only one process can, so the server is stopped while a table is admitted.
ironstar now holds two things under `data/`: the database file `ironstar.db`, whose event log records that version 1 of `days` is published, and the Lance table `days-1` with the rows, in a folder of its own under `tables/`.

Start the server with `just rust serve` and open <http://127.0.0.1:3000/data>.

![The page /data for the table days, version 1: its origin, the day it was fetched, its license, the SHA-256 of the source file, whom to ask, the SHA-256 of the program that read it, and the unit and meaning of both columns.](../images/data.png)

All but one line of this page was stated when the table was admitted, and the table would have been refused without it; the SHA-256 of the program that read the file is computed by that program.
**Chart of days** at the bottom opens <http://127.0.0.1:3000/charts/days>: a bar for each day, with the unit of `count` at the y-axis.

### Resuming a run after a restart

Open <http://127.0.0.1:3000/runs>.
The form counts the rows of a dataset and takes a number of seconds to do it, so that there is time to interrupt.

1. Choose `days, version 1`, leave the 20 seconds and press **Start**. The list below the form shows `days, version 1` and `runs`.
2. In the terminal, stop the server with Ctrl-C.
3. Start it again with `just rust serve`.

The open page reconnects by itself.
The run is still there and still says `runs`; some 20 seconds after the restart it says `3 rows`.

The run is a durable workflow stored in the same database file as the event log, and started in the same transaction as the event that requested it.
The new process finds it and makes the interrupted attempt again from its beginning, after a kill of the process as after a stop.

## Loading your own table

The program is one new file of about 170 lines, `crates/ironstar/examples/weather.rs`; the five Rust blocks below, in their order, are the whole of it.

### The source file

Four days of readings, one of them without a temperature:

```sh
printf 'date,temperature,precipitation\n2026-07-01,18.4,0.0\n2026-07-02,21.9,0.0\n2026-07-03,,12.6\n2026-07-04,16.2,3.1\n' > weather.csv
shasum -a 256 weather.csv
```

```
fb541637547bfa740b6a19d3c8ba01cb2f02136a0b52301bf339cbe13a57e944  weather.csv
```

On Linux, `sha256sum` prints the same.
The checksum goes into the program below: it ties the description to this file and to no other.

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

A stored column is a `u32`, which is never missing, an `Option<f64>` or an `Option<String>`.
A date is stored as text, and a negative whole number as `f64`.
The name of the dataset has lowercase letters, digits and `_`.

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

`Shape` is the schema of one kind of table.

- `layout` gives every column a `Kind` (`WholeNumber`, `Decimal`, `Text`, `Count`, `Estimate`, or `Code` of a release of an ontology), a unit and a meaning. A column without a unit says so with `InUnit::None`; leaving the unit out is refused.
- `key` returns the primary key of a row, and `Layout::key` names its columns. A table with a key of one column and a column of numbers gets a chart.
- `expected` returns the complete list of keys where it is known beforehand, such as every day of a month; the table is then refused when a day is missing or an extra one is there.
- `read` is the parser, and it is yours: it receives the text of every source file and returns rows, or the line it cannot read. Whether an empty cell is a missing value is decided here.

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

For each column name of the layout, `Stored` gives the function that takes the value from a row: `Take::Whole`, `Take::Decimal` or `Take::Text`.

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

A `SourceFile` states where the file can be fetched again, its SHA-256, its license (`License::NoneStated` where the source gives none) and the day it was downloaded.
`Download::new` computes the checksum of the text it is given, and `accept` compares the two.
`accept` is the only way to construct a `DataSet`, so a table that reaches the store has passed every check below.

### 5. Admission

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
<http://127.0.0.1:3000/charts/station_days> draws temperature and precipitation for each date, with a gap where the temperature is missing.
<http://127.0.0.1:3000/runs> offers the table for a run.

## Validation errors

When the data or their description are at fault, the program prints one of these and admits nothing.

| It prints | Because |
|---|---|
| `not known: license of file 0, unit of temperature` | A fact is missing. All missing facts are listed at once: the person to ask, a file's origin, checksum, license or download day, the key, a column's unit or meaning. |
| `the files differ from the description in number, order or checksum` | The program got another number of files than `SourceFile` entries, got them in another order, or the SHA-256 of a text differs from the one stated there. |
| `cannot be read, line 4: 2026-07-03,n/a,12.6` | Your parser rejected a line. |
| `there twice: 2026-07-04` | Two rows have the same key. |
| `left out: 2026-07-05` | `expected` names a key that no row has. |
| `not expected: 2026-08-01` | A row has a key that `expected` does not name. |

To see one, add a second line for `2026-07-04` to `weather.csv` and run the program: it prints `the files differ from the description in number, order or checksum`, because the file is no longer the one whose checksum the program states.

These refusals are why the page `/data` can be relied on.
A table with an unnamed unit, a silently edited file or a duplicated day never gets a version, nor does a series with a gap where `expected` names its keys, so no run can be computed from one, and nobody has to check for them again downstream.
ironstar checks that these facts are stated and consistent; that the stated unit is the true one remains with you.

## Versions

A published version never changes.
Admitting again decides by content:

- With the same description and the same rows, nothing happens, and the program prints `version 1` again.
- With anything changed (a corrected file with its new checksum, a reworded meaning, another person to ask), the table becomes `station_days, version 2`, stored as the table `station_days-2`.

Version 1 stays, with every result that was computed from it.
SQL and the chart read the newest version under the name `station_days`; `/data` lists every version, and a run is requested on one version and records it.

## Limitations

- An [analysis program](analysis-programs.md) is given at most 10,000 rows. A larger table is admitted and can be counted; a run that gives it to a program fails with "the data cannot be read".
- Source files are read into memory whole, as UTF-8 text. Write a Parquet or Excel file out as CSV first.
- A table with a key of several columns is admitted and has no chart.

## Next steps

- [Analysis programs](analysis-programs.md): compute a new table from this one.
- [`crates/ironstar-run/README.md`](../../crates/ironstar-run/README.md#describing-a-table-of-your-own): every type and every rule of `accept`, and what it leaves unchecked.
- [Building on single crates](your-own-application.md#building-on-single-crates): keep the description in a program of your own that depends on ironstar's crates, outside a clone.
- [Settings and limits](../running/settings-and-limits.md#tables-analysis-programs-and-sql): loading tables into an installed server.
