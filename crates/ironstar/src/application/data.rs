//! How the table of a dataset is made and let be used, and which data may be used, from the log.

use std::collections::HashMap;
use std::sync::Arc;

use ironstar_event_store::{EventRepository, EventStoreError};
use ironstar_run::{
    Allow, Column, DataRef, DataSet, DataSetId, Description, InUnit, Kind, Layout, MayBeUsed,
    TableRef, allow_decider, usable,
};
use tokio::sync::OnceCell;

use super::checksum_of;
use ironstar_analytics_infra::{Named, NewColumn, Readable, Stored, Tables, Take};

pub type DataLog = EventRepository<Allow, MayBeUsed>;

/// The names under which the table of a data set says what is known of it, and which program read
/// its files.
const DESCRIPTION: &str = "description";
const READ_BY: &str = "read_by";

/// Makes the table of a data set and writes into the log that it may be used. Answers with the
/// version by which it is known from then on.
///
/// `examples/first_table.rs` shows the whole way from a file to here.
///
/// Every version has a table of its own, so an older one and what was made from it stay as they
/// are. When the newest version has this description and these rows, it is the answer, and nothing
/// is written.
///
/// The table comes first and the log second. If the program ends between them, no query reads
/// the table, and the same once more finds it and goes on.
///
/// The table gets the columns that the description names. Others that the rows have values for
/// are left out without an error.
///
/// # Errors
///
/// When the rows have no values for a column or others than its description says, there is a table
/// that no version uses with something else in it, or one of the two cannot be written.
pub async fn let_be_used(
    tables: &Tables,
    log: &DataLog,
    name: &str,
    set: &dyn Accepted,
) -> Result<DataRef, String> {
    let read_by = this_program().await?;
    let (next, allow) = match table_for(tables, log, name, set, &read_by).await? {
        TableFor::Newest(version) => return Ok(version),
        TableFor::Next(version, allow) => (version, allow),
        TableFor::InTheWay(table) => {
            let place = tables.place(&table).await.map_err(|e| e.to_string())?;
            return Err(format!(
                "there is a table {table} with something else in it, and no version of {name} \
                 uses it: move the folder {} away and try again",
                place.unwrap_or_default().display()
            ));
        }
    };
    log.give(&allow_decider(), name, &allow)
        .await
        .map_err(|e| format!("the table of {name} is there, but not in the log: {e}"))?;
    Ok(next)
}

/// Rows that were accepted, whatever their type.
pub trait Accepted: Send + Sync {
    fn description(&self) -> &Description;
    /// # Errors
    ///
    /// When the rows have no values for a column, or others than its description says.
    fn columns(&self) -> Result<Vec<NewColumn>, String>;
    fn allow(&self, data: DataSetId, table: TableRef, read_by: String) -> Allow;
}

impl<Row: Stored + Send + Sync> Accepted for DataSet<Row> {
    fn description(&self) -> &Description {
        self.description()
    }

    fn columns(&self) -> Result<Vec<NewColumn>, String> {
        columns(self)
    }

    fn allow(&self, data: DataSetId, table: TableRef, read_by: String) -> Allow {
        Allow::new(data, self, table, read_by)
    }
}

/// The table with the rows of a dataset.
pub(super) enum TableFor {
    /// That of the newest version, which has this description and these rows.
    Newest(DataRef),
    /// One for a new version, and what lets it be used.
    Next(DataRef, Allow),
    /// The table that the new version needs is there with something else in it, and no version
    /// uses it.
    InTheWay(String),
}

/// Finds the table for these rows, or makes it. The log does not change. `read_by` is the program that
/// has read them.
pub(super) async fn table_for(
    tables: &Tables,
    log: &DataLog,
    name: &str,
    set: &dyn Accepted,
    read_by: &str,
) -> Result<TableFor, String> {
    let events = log.fetch_events_by_aggregate("Data", name).await;
    let events = events.map_err(|e| e.to_string())?;
    let many = u64::try_from(events.len()).map_err(|e| e.to_string())?;
    let named = |version| DataRef {
        data: DataSetId(name.to_owned()),
        version,
    };
    if let Some((newest, _)) = events.last()
        && newest.description == *set.description()
        && holds(tables, &newest.table.name, set).await?.is_some()
    {
        return Ok(TableFor::Newest(named(many)));
    }
    let next = named(many + 1);
    let table = next.table_name();
    let found = tables.find(&table).await.map_err(|e| e.to_string())?;
    let place = tables.place(&table).await.map_err(|e| e.to_string())?;
    let (version, read_by) = if found.is_some() {
        // By then this program may be another one than the one that made it.
        match holds(tables, &table, set).await? {
            Some(there) => there,
            None => return Ok(TableFor::InTheWay(table)),
        }
    } else if place.is_some_and(|folder| folder.exists()) {
        // Of a folder that has lost a part, Lance says that there is no table.
        return Ok(TableFor::InTheWay(table));
    } else {
        let about = about(set, read_by)?;
        let made = tables.create(&table, about, set.columns()?).await;
        (made.map_err(|e| e.to_string())?, read_by.to_owned())
    };
    let table = TableRef {
        name: table,
        version,
    };
    let allow = set.allow(next.data.clone(), table, read_by);
    Ok(TableFor::Next(next, allow))
}

/// The version of a table and the program that read its rows, if it is there and has the
/// description and the rows of this set. The disk has it then, so the log may name it.
pub(super) async fn holds(
    tables: &Tables,
    table: &str,
    set: &dyn Accepted,
) -> Result<Option<(u64, String)>, String> {
    let Some(there) = tables.find(table).await.map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let Some(read_by) = there.about.get(READ_BY) else {
        return Ok(None);
    };
    if !describes(&there.about, set.description()) {
        return Ok(None);
    }
    // What it says of itself does not show that it holds the rows that were accepted.
    let same = tables.holds(table, there.version, set.columns()?).await;
    let same = same.map_err(|e| e.to_string())?;
    if !same {
        return Ok(None);
    }
    tables.flush(table).await.map_err(|e| e.to_string())?;
    Ok(Some((there.version, read_by.clone())))
}

/// Whether a table says of itself what is known of the data.
fn describes(about: &HashMap<String, String>, description: &Description) -> bool {
    let said = about
        .get(DESCRIPTION)
        .map(|said| serde_json::from_str(said));
    said.is_some_and(|said| said.is_ok_and(|said: Description| said == *description))
}

/// The checksum of the program that runs now. Its file does not change while it runs.
///
/// # Errors
///
/// When its file cannot be read.
pub async fn this_program() -> Result<String, String> {
    static CHECKSUM: OnceCell<String> = OnceCell::const_new();
    let read = CHECKSUM.get_or_try_init(async || checksum_of(std::env::current_exe()?).await);
    let checksum = read
        .await
        .map_err(|e| format!("cannot read this program's own file: {e}"))?;
    Ok(checksum.clone())
}

/// What the table of a data set says of itself.
fn about(set: &dyn Accepted, read_by: &str) -> Result<HashMap<String, String>, String> {
    let said = serde_json::to_string(set.description()).map_err(|e| e.to_string())?;
    Ok(HashMap::from([
        (DESCRIPTION.to_owned(), said),
        (READ_BY.to_owned(), read_by.to_owned()),
    ]))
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

/// What the description says of one column. Without a unit it states that there is none.
#[must_use]
pub fn column(name: &str, kind: Kind, unit: Option<&str>, meaning: &str) -> Column {
    Column {
        name: name.to_owned(),
        kind,
        unit: Some(unit.map_or(InUnit::None, |unit| InUnit::Unit(unit.to_owned()))),
        meaning: meaning.to_owned(),
    }
}

/// What a query may read: of each data set the newest version that may be used, under the name of
/// the data set.
///
/// # Errors
///
/// When the log cannot be read.
pub async fn readable(tables: &Tables, log: &DataLog) -> Result<Readable, EventStoreError> {
    let newest = usable_data(log).await?;
    Ok(tables.only(newest.into_iter().map(|(_, what)| found_at(what)).collect()))
}

/// Under which name a query reads this version, and where.
#[must_use]
pub fn found_at(what: MayBeUsed) -> (String, Named) {
    let MayBeUsed {
        data,
        description,
        table,
        ..
    } = what;
    let named = Named {
        table: table.name,
        version: table.version,
        is_meant: Arc::new(move |about| describes(about, &description)),
    };
    (data.0, named)
}

#[cfg(test)]
#[path = "../../tests/all/days.rs"]
pub mod days;

#[cfg(test)]
#[expect(clippy::expect_used, reason = "tests")]
pub mod tests {
    use super::days::{DAYS, days};
    use std::time::Duration;

    use super::*;
    use ironstar_analytics_infra::{Limits, Values};
    use ironstar_database::Database;
    use ironstar_event_store::EVENTS_MIGRATION_SQL;
    use ironstar_run::{Download, Release, Shape, Unreadable, accept};

    /// Writes only into the log, for a table that need not be there.
    pub async fn write_into_log(database: &Database, name: &str, version: u64) {
        let set = days("somebody").expect("a set");
        let data = DataSetId(name.to_owned());
        let table = TableRef {
            name: format!("{name}-1"),
            version,
        };
        let allow = Allow::new(data, &set, table, "nobody".to_owned());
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
        let (folder, tables, log) = empty("data").await;
        let may = async || {
            let usable = usable_data(&log).await.expect("the log");
            usable
                .into_iter()
                .map(|(name, what)| (name.version, what.table.name, what.table.version))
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
        // The table is made, and the program ends before the log says so.
        let set = days("ada").expect("a set");
        let made = about(&set, "a program").expect("words");
        let made = tables.create("days-1", made, columns(&set).expect("columns"));
        made.await.expect("a table");
        assert!(may().await.is_empty());

        // Whoever comes with something else first is told what is in the way. The same data are
        // taken up where they were left.
        let other = days("bob").expect("a set");
        let why = let_be_used(&tables, &log, DAYS, &other).await;
        let why = why.expect_err("something else");
        let place = async |name: &str| {
            let place = tables.place(name).await.expect("the list");
            place.expect("a folder")
        };
        let way = format!("move the folder {} away", place("days-1").await.display());
        assert!(why.contains(&way), "{why}");
        assert!(may().await.is_empty());
        for _ in 0..2 {
            let version = let_be_used(&tables, &log, DAYS, &set).await;
            assert_eq!(version.expect("the same once more").version, 1);
            assert_eq!(may().await, [(1, "days-1".to_owned(), 1)]);
        }
        // Another one answers for it.
        let version = let_be_used(&tables, &log, DAYS, &other).await;
        assert_eq!(version.expect("a new version").version, 2);
        assert_eq!(may().await.len(), 2);

        // A table that somebody removed does not come back under its name.
        std::fs::remove_dir_all(place("days-2").await).expect("removed");
        let version = let_be_used(&tables, &log, DAYS, &other).await;
        assert_eq!(version.expect("a new version").version, 3);
        assert!(tables.find("days-2").await.expect("the list").is_none());
        std::fs::remove_dir_all(&folder).expect("clean");
    }

    /// The program can end at any moment, and then nothing that the log names is missing.
    #[tokio::test]
    async fn the_log_comes_after_the_table() {
        let (folder, tables, log) = empty("order").await;
        for (round, whom) in ["ada", "bob", "cy", "dan"].into_iter().enumerate() {
            let (tables_too, log_too) = (tables.clone(), log.clone());
            let made = tokio::spawn(async move {
                let set = days(whom).expect("a set");
                let_be_used(&tables_too, &log_too, DAYS, &set).await
            });
            let newest = async {
                loop {
                    let usable = usable_data(&log).await.expect("the log");
                    if usable.len() > round {
                        break usable.last().expect("one").1.table.name.clone();
                    }
                    tokio::task::yield_now().await;
                }
            };
            let newest = tokio::time::timeout(Duration::from_secs(30), newest);
            let newest = newest.await.expect("in the log");
            let there = tables.find(&newest).await.expect("the list");
            assert!(there.is_some(), "{newest}");
            made.await.expect("it ends").expect("a version");
        }
        std::fs::remove_dir_all(&folder).expect("clean");
    }

    #[tokio::test]
    async fn after_a_crash_the_program_that_wrote_the_table_has_read_it() {
        let (folder, tables, log) = empty("read-by").await;
        let set = days("ada").expect("a set");
        let made = about(&set, "the program before");
        let columns = columns(&set).expect("columns");
        let table = tables.create("days-1", made.expect("words"), columns);
        table.await.expect("a table");
        for by in ["the program before", &this_program().await.expect("a file")] {
            let whom = if by.len() == 64 { "bob" } else { "ada" };
            let set = days(whom).expect("a set");
            let version = let_be_used(&tables, &log, DAYS, &set).await;
            version.expect("a version");
            let usable = usable_data(&log).await.expect("the log");
            assert_eq!(usable.last().expect("one").1.read_by, by);
        }
        std::fs::remove_dir_all(&folder).expect("clean");
    }

    #[tokio::test]
    async fn a_table_that_was_put_in_the_place_of_another_is_not_read() {
        let (folder, tables, log) = empty("exchanged").await;
        for whom in ["ada", "bob"] {
            let set = days(whom).expect("a set");
            let version = let_be_used(&tables, &log, DAYS, &set).await;
            version.expect("a version");
        }
        let count = async || {
            let readable = readable(&tables, &log).await.expect("the log");
            readable.called("test").count("select * from days").await
        };
        assert_eq!(count().await.expect("its rows"), 3);
        let place = async |name: &str| {
            let place = tables.place(name).await.expect("the list");
            place.expect("a folder")
        };
        let (first, second) = (place("days-1").await, place("days-2").await);
        std::fs::remove_dir_all(&second).expect("removed");
        std::fs::rename(first, second).expect("renamed");
        let why = count().await.expect_err("another table");
        assert!(why.to_string().contains("days-2 is not the one"), "{why}");
        std::fs::remove_dir_all(&folder).expect("clean");
    }

    /// Whoever made it ended before the disk had it. A folder that may be written and not read stands
    /// for a disk that does not take what is in it.
    #[tokio::test]
    async fn a_table_that_was_found_is_let_be_used_only_when_the_disk_has_it() {
        use std::os::unix::fs::PermissionsExt;
        let (folder, tables, log) = empty("found").await;
        let set = days("ada").expect("a set");
        let made = about(&set, "the program before").expect("words");
        let made = tables.create("days-1", made, columns(&set).expect("columns"));
        made.await.expect("a table");
        let place = tables.place("days-1").await.expect("the list");
        let rows = place.expect("a folder").join("data");
        for (mode, versions) in [(0o300, 0), (0o755, 1)] {
            let may = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(&rows, may).expect("set");
            let used = let_be_used(&tables, &log, DAYS, &set).await;
            assert_eq!(used.is_ok(), versions == 1, "{used:?}");
            assert_eq!(usable_data(&log).await.expect("the log").len(), versions);
        }
        std::fs::remove_dir_all(&folder).expect("clean");
    }

    /// A folder without tables, and a log without data.
    pub async fn empty(name: &str) -> (std::path::PathBuf, Tables, DataLog) {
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
        let about = about(&set, "somebody's program").expect("words");
        let made = tables.create("days-1", about, columns).await;
        made.expect("a table");

        let why = let_be_used(&tables, &log, DAYS, &set)
            .await
            .expect_err("other rows");
        assert!(why.contains("something else in it"), "{why}");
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
