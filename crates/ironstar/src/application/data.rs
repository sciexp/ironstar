//! How data come in, and which may be used, from the log.

use std::collections::HashMap;

use ironstar_event_store::{EventRepository, EventStoreError};
use ironstar_run::{
    Allow, DataRef, DataSet, DataSetId, InUnit, Kind, Layout, MayBeUsed, allow_decider, usable,
};

use crate::infrastructure::analytics::{NewColumn, Readable, Stored, Tables, Take};

pub type DataLog = EventRepository<Allow, MayBeUsed>;

/// Makes the table of a data set and writes into the log that it may be used.
/// `examples/first_table.rs` shows the whole way from a file to here.
///
/// The table comes first and the log second. If the program ends between them, no query reads
/// the table, and the same once more finds it and goes on.
///
/// # Errors
///
/// When the rows have no values for a column or others than its description says, there is a table
/// of this name with other rows or of which something else is said, or one of the two cannot be
/// written.
pub async fn let_be_used<Row: Stored>(
    tables: &Tables,
    log: &DataLog,
    name: &str,
    set: &DataSet<Row>,
) -> Result<(), String> {
    let (about, columns) = (about(set)?, columns(set)?);
    let table = match tables.find(name).await.map_err(|e| e.to_string())? {
        Some(there) if there.about != about => {
            return Err(format!(
                "there is a table {name} already, and something else is said about it: {:?}",
                there.about
            ));
        }
        // What it says of itself does not show that it holds the rows that were accepted.
        Some(there) => {
            let same = tables.holds(name, there.version, columns).await;
            if !same.map_err(|e| e.to_string())? {
                return Err(format!(
                    "there is a table {name} already, and it has other rows"
                ));
            }
            there.version
        }
        None => {
            let made = tables.create(name, about, columns).await;
            made.map_err(|e| e.to_string())?
        }
    };
    let allow = Allow::new(DataSetId(name.to_owned()), set, table);
    log.give(&allow_decider(), name, &allow)
        .await
        .map_err(|e| format!("the table {name} is there, but not in the log: {e}"))?;
    Ok(())
}

/// What the table of a data set says of itself.
fn about<Row>(set: &DataSet<Row>) -> Result<HashMap<String, String>, String> {
    let said = serde_json::to_string(set.description()).map_err(|e| e.to_string())?;
    Ok(HashMap::from([("description".to_owned(), said)]))
}

fn columns<Row: Stored>(set: &DataSet<Row>) -> Result<Vec<NewColumn>, String> {
    let columns = set.description().layout.columns.iter().map(|column| {
        let mut about = HashMap::from([("meaning".to_owned(), column.meaning.clone())]);
        if let Some(InUnit::Unit(unit)) = &column.unit {
            about.insert("unit".to_owned(), unit.clone());
        }
        let take = Row::column(&column.name)
            .ok_or_else(|| format!("no values for the column {}", column.name))?;
        if !fits(&column.kind, &take) {
            return Err(format!(
                "the column {} is described as {:?}, and the rows give something else",
                column.name, column.kind
            ));
        }
        Ok(NewColumn {
            name: column.name.clone(),
            about,
            values: take.from(set.rows()),
        })
    });
    columns.collect()
}

/// Whole numbers can also be taken as decimal ones, because only those can be missing or below
/// zero in a table. A code is a text or a number.
fn fits<Row>(kind: &Kind, take: &Take<Row>) -> bool {
    match kind {
        Kind::WholeNumber | Kind::Decimal | Kind::Count | Kind::Estimate => {
            matches!(take, Take::Whole(_) | Take::Decimal(_))
        }
        Kind::Text => matches!(take, Take::Text(_)),
        Kind::Code(_) => matches!(take, Take::Text(_) | Take::Whole(_)),
    }
}

/// Asks for all rows of a data set, in the order of its key.
#[must_use]
pub fn all_rows(data: &DataSetId, layout: &Layout) -> String {
    let quoted = |name: &String| format!("\"{}\"", name.replace('"', "\"\""));
    let key: Vec<String> = layout.key.iter().map(quoted).collect();
    format!(
        "select * from {} order by {}",
        quoted(&data.0),
        key.join(", ")
    )
}

/// Every version that may be used, in the order in which they were let be used.
///
/// # Errors
///
/// When the log cannot be read.
pub async fn usable_data(log: &DataLog) -> Result<Vec<(DataRef, MayBeUsed)>, EventStoreError> {
    // Data belong to no person.
    let events = log.all("Data").await?;
    Ok(usable(events.into_iter().map(|(event, _)| event)))
}

/// What a query may read: of each data set the newest version that may be used. The table has
/// the name of its data set, and the log says which version of the table it is.
///
/// # Errors
///
/// When the log cannot be read.
pub async fn readable(tables: &Tables, log: &DataLog) -> Result<Readable, EventStoreError> {
    let newest = usable_data(log).await?;
    Ok(tables.only(
        newest
            .into_iter()
            .map(|(name, what)| (name.data.0, what.table))
            .collect(),
    ))
}

#[cfg(test)]
#[path = "../../tests/all/days.rs"]
pub mod days;

#[cfg(test)]
#[expect(clippy::expect_used, reason = "tests")]
pub mod tests {
    use super::days::{DAYS, days};
    use super::*;
    use crate::infrastructure::EVENTS_MIGRATION_SQL;
    use crate::infrastructure::analytics::{Limits, Values};
    use ironstar_database::Database;
    use ironstar_run::{Column, Download, Release, Shape, Unreadable, accept};

    /// Writes only into the log, for a table that need not be there.
    pub async fn write_into_log(database: &Database, name: &str, table: u64) {
        let set = days("somebody").expect("a set");
        let allow = Allow::new(DataSetId(name.to_owned()), &set, table);
        let log = DataLog::new(database.clone());
        let wrote = log.give(&allow_decider(), name, &allow).await;
        wrote.expect("the log");
    }

    struct Lines<Row> {
        layout: Layout,
        day: fn(&Row) -> u32,
        read: fn(&str) -> Option<Row>,
    }

    impl<Row> Shape for Lines<Row> {
        type Row = Row;
        type Key = u32;

        fn layout(&self) -> Layout {
            self.layout.clone()
        }

        fn key(&self, row: &Row) -> u32 {
            (self.day)(row)
        }

        fn expected(&self) -> Option<Vec<u32>> {
            None
        }

        fn read(&self, texts: &[&str]) -> Result<Vec<Row>, Unreadable> {
            let lines = (1..).zip(texts.iter().flat_map(|text| text.lines()));
            let read = |(line, text): (usize, &str)| {
                (self.read)(text).ok_or_else(|| Unreadable::Cell {
                    line,
                    text: text.to_owned(),
                })
            };
            lines.map(read).collect()
        }
    }

    /// Another file, accepted with what is known about the days, but with these columns.
    pub fn accepted<Row>(
        text: &str,
        columns: &[(&str, Kind)],
        day: fn(&Row) -> u32,
        read: fn(&str) -> Option<Row>,
    ) -> DataSet<Row> {
        let known = days("somebody").expect("a set").description().clone();
        let mut files = known.files;
        let arrived = Download::new(text.to_owned());
        for file in &mut files {
            arrived.checksum().clone_into(&mut file.checksum);
        }
        let mut layout = known.layout;
        let like = layout.columns.first().expect("a column").clone();
        let column = |(name, kind): &(&str, Kind)| Column {
            name: (*name).to_owned(),
            kind: kind.clone(),
            ..like.clone()
        };
        layout.columns = columns.iter().map(column).collect();
        let shape = Lines { layout, day, read };
        let set = accept(&shape, known.owner, files, &[arrived]);
        set.expect("a set")
    }

    /// Its columns have no values.
    struct Bare(u32);

    impl Stored for Bare {
        fn column(_: &str) -> Option<Take<Self>> {
            None
        }
    }

    #[tokio::test]
    async fn a_table_is_let_be_used_once_and_after_a_crash() {
        let folder = std::env::temp_dir().join(format!("ironstar-data-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let tables = Tables::open(&folder, Limits::default())
            .await
            .expect("tables");
        let database = Database::in_memory().await.expect("a database");
        let log = DataLog::new(database.clone());
        let may = async || {
            let usable = usable_data(&log).await.expect("the log");
            usable
                .into_iter()
                .map(|(name, what)| (name.data.0, name.version, what.table))
                .collect::<Vec<_>>()
        };

        let bare = accepted(
            "1\n",
            &[("day", Kind::WholeNumber)],
            |Bare(day)| *day,
            |line| line.parse().ok().map(Bare),
        );
        let why = let_be_used(&tables, &log, DAYS, &bare)
            .await
            .expect_err("no values");
        assert!(why.contains("no values for the column"), "{why}");
        assert!(tables.names().await.expect("names").is_empty());
        // The table is made, and the log cannot be written.
        let set = days("ada").expect("a set");
        let_be_used(&tables, &log, DAYS, &set)
            .await
            .expect_err("no log yet");
        assert_eq!(tables.names().await.expect("names"), [DAYS]);
        database
            .bring_up_to_date(&[EVENTS_MIGRATION_SQL])
            .await
            .expect("the log");
        assert!(may().await.is_empty());

        for _ in 0..2 {
            let_be_used(&tables, &log, DAYS, &set)
                .await
                .expect("the same once more");
            assert_eq!(may().await, [(DAYS.to_owned(), 1, 1)]);
        }
        // Another one answers for it than the table says.
        let other = days("bob").expect("a set");
        let why = let_be_used(&tables, &log, DAYS, &other)
            .await
            .expect_err("something else");
        assert!(why.contains("ada"), "{why}");
        assert_eq!(may().await.len(), 1);
        std::fs::remove_dir_all(&folder).expect("clean");
    }

    /// A folder without tables, and a log without data.
    async fn empty(name: &str) -> (std::path::PathBuf, Tables, DataLog) {
        let name = format!("ironstar-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&folder).expect("a folder");
        let tables = Tables::open(&folder, Limits::default())
            .await
            .expect("tables");
        let database = Database::in_memory().await.expect("a database");
        database
            .bring_up_to_date(&[EVENTS_MIGRATION_SQL])
            .await
            .expect("the log");
        (folder, tables, DataLog::new(database))
    }

    struct Noted {
        day: u32,
        count: Option<f64>,
        note: Option<String>,
    }

    impl Stored for Noted {
        fn column(name: &str) -> Option<Take<Self>> {
            match name {
                "day" => Some(Take::Whole(|row| row.day)),
                "count" => Some(Take::Decimal(|row| row.count)),
                "note" => Some(Take::Text(|row| row.note.clone())),
                _ => None,
            }
        }
    }

    /// Lines of a day, a count that can be missing, and a note, which is missing where `-` stands.
    fn noted(text: &str, [day, count, note]: [Kind; 3]) -> DataSet<Noted> {
        accepted(
            text,
            &[("day", day), ("count", count), ("note", note)],
            |row| row.day,
            |line| {
                let (day, rest) = line.split_once(',')?;
                let (count, note) = rest.split_once(',')?;
                Some(Noted {
                    day: day.parse().ok()?,
                    count: count.parse().ok(),
                    note: (note != "-").then(|| note.to_owned()),
                })
            },
        )
    }

    #[tokio::test]
    async fn a_table_with_other_rows_than_the_accepted_ones_is_not_let_be_used() {
        let (folder, tables, log) = empty("other").await;

        // It says of itself all that is true of the accepted one.
        let set = days("ada").expect("a set");
        let mut columns = columns(&set).expect("columns");
        for column in &mut columns {
            if column.name == "count" {
                column.values = Values::Whole(vec![100, 200, 301]);
            }
        }
        let about = about(&set).expect("words");
        tables.create(DAYS, about, columns).await.expect("a table");

        let why = let_be_used(&tables, &log, DAYS, &set)
            .await
            .expect_err("other rows");
        assert!(why.contains("other rows"), "{why}");
        assert!(usable_data(&log).await.expect("the log").is_empty());
        std::fs::remove_dir_all(&folder).expect("clean");
    }

    #[tokio::test]
    async fn a_table_with_missing_values_is_found_again_as_it_was_accepted() {
        let (folder, tables, log) = empty("missing").await;
        // Not in the order of the days; of the second neither count nor note is there, and an
        // empty note is one. A number that is none has to be equal to itself, too.
        let text = "3,0.1,a remark\n1,,-\n2,NaN,\n";
        let kinds = [Kind::WholeNumber, Kind::Decimal, Kind::Text];
        for _ in 0..2 {
            let_be_used(&tables, &log, DAYS, &noted(text, kinds.clone()))
                .await
                .expect("the same once more");
            assert_eq!(usable_data(&log).await.expect("the log").len(), 1);
        }
        std::fs::remove_dir_all(&folder).expect("clean");
    }

    #[test]
    fn a_column_takes_what_its_description_says() {
        use Kind::{Count, Decimal, Estimate, Text, WholeNumber};
        let code = || {
            Kind::Code(Release {
                ontology: "made up".to_owned(),
                name: "1".to_owned(),
                checksum: "0".repeat(64),
            })
        };
        // The row gives a whole number, a decimal one and a text.
        for (kinds, refused) in [
            ([WholeNumber, Decimal, Text], None),
            ([Decimal, WholeNumber, Text], None),
            ([Count, Estimate, code()], None),
            ([Estimate, Count, Text], None),
            ([code(), Decimal, Text], None),
            ([Text, Decimal, Text], Some("day")),
            ([WholeNumber, Text, Text], Some("count")),
            ([WholeNumber, code(), Text], Some("count")),
            ([WholeNumber, Decimal, Decimal], Some("note")),
            ([WholeNumber, Decimal, Count], Some("note")),
        ] {
            let set = noted("1,0.5,a remark\n", kinds);
            let why = columns(&set).err();
            let expected = refused.map(|name| format!("the column {name} is described as"));
            assert_eq!(why.is_some(), expected.is_some(), "{why:?}");
            let (why, expected) = (why.unwrap_or_default(), expected.unwrap_or_default());
            assert!(why.starts_with(&expected), "{why}");
        }
    }
}
