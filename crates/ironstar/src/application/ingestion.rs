//! Brings in the datasets that come with the program, each by a workflow of its own.
//!
//! At its start the program asks for those that it has not brought in yet ([`Ingestions::ask`]).
//! A request is a run whose result is a version of the dataset. Its workflow reads the files, makes
//! the table, and saves in one transaction that the version may be used and that the request has
//! finished with it. `spec/Ironstar/Ingestion.lean` has the rules, and [`Books::decide`] applies them.

use std::collections::HashMap;
use std::fmt::{Debug, Display};
use std::hash::Hash;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use chrono::{DateTime, Utc};
use ironstar_analytics_infra::{Stored, Tables};
use ironstar_core::{DeciderType, EventType, Identifier, IsFinal};
use ironstar_database::{Database, DatabaseError, Row, Writing, get};
use ironstar_event_bus::{ZenohEventBus, publish_events_fire_and_forget};
use ironstar_event_store::{EventRepository, EventStoreError, GiveError, event_from};
use ironstar_run::{
    Allow, AllowRefusal, Attempted, Books, Carried, DataRef, DataSet, DataSetId, Description,
    Ingest, IngestionCommand, IngestionEvent, IngestionRefusal, MayBeUsed, NotIngested, Outcome,
    Plan, Refused, Run, RunCommand, RunEvent, RunId, Step, UsesData, allow_decider, usable,
};
use ironstar_workflow::start_in;
use serde::{Deserialize, Serialize};

use super::data::{Accepted, DataLog, TableFor, holds, table_for};
use super::{algae_pairs, chemostat, disturbances};

/// The datasets that come with the program.
pub static BUNDLED: [Source; 3] = [chemostat::SOURCE, algae_pairs::SOURCE, disturbances::SOURCE];

/// A dataset that the program can read by itself.
pub struct Source {
    /// The name of the dataset, and of its table in SQL.
    pub name: &'static str,
    /// What a request for it says, before anything is read.
    pub description: fn() -> Description,
    pub read: fn() -> Result<Box<dyn Accepted>, String>,
}

/// For [`Source::read`]: the rows, or in a few words why they were refused.
///
/// # Errors
///
/// When they were refused.
pub fn accepted<Row, Key>(
    came: Result<DataSet<Row>, Refused<Key>>,
) -> Result<Box<dyn Accepted>, String>
where
    Row: Stored + Send + Sync + 'static,
    Key: Clone + Eq + Hash + Display + Debug,
{
    // The keys of a large file would fill the log and the page, so only the first is named.
    let some = |what: &str, keys: &[Key]| {
        let first = keys.first().map(ToString::to_string).unwrap_or_default();
        match keys.len() {
            1 => format!("{what}: {first}"),
            many => format!("{what}, in {many} places, the first: {first}"),
        }
    };
    match came {
        Ok(set) => Ok(Box::new(set)),
        Err(Refused::Twice(keys)) => Err(some("the same key twice", &keys)),
        Err(Refused::LeftOut(keys)) => Err(some("a row is left out", &keys)),
        Err(Refused::NotExpected(keys)) => Err(some("a row is not expected", &keys)),
        Err(why) => Err(why.to_string()),
    }
}

pub type Memory = Carried<DataRef, NotIngested>;

/// How many attempts a request has in all.
pub const ATTEMPTS: u32 = 3;
/// How long one attempt may take.
const LIMIT: Duration = Duration::from_secs(15 * 60);
/// How long until the next attempt. Whatever was in the way can be gone then.
const PAUSE: Duration = Duration::from_millis(if cfg!(test) { 1 } else { 3000 });

struct IngestionPlan;

impl Plan for IngestionPlan {
    type Input = Ingest;
    type Made = DataRef;
    type Table = DataRef;
    type Result = DataRef;
    type Failure = NotIngested;

    fn retries(&self) -> u32 {
        ATTEMPTS - 1
    }

    fn again(&self, failure: &NotIngested) -> bool {
        failure.again()
    }

    fn timeout(&self) -> NotIngested {
        NotIngested::NotKept
    }

    fn check(&self, _: &Ingest, made: DataRef) -> Result<DataRef, NotIngested> {
        Ok(made)
    }

    fn conclude(&self, _: &Ingest, table: &DataRef) -> DataRef {
        table.clone()
    }
}

/// Which attempt a request is at. The log does not say it, and it is known only while this program
/// makes the attempt.
#[derive(Clone, Default)]
pub struct Underway(Arc<Mutex<HashMap<String, u32>>>);

impl Underway {
    fn begins(&self, run: &RunId, attempt: u32) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.insert(run.0.clone(), attempt);
    }

    fn of(&self, run: &RunId) -> Option<u32> {
        let all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.get(&run.0).copied()
    }
}

/// What the workflow of a request is given.
#[derive(Serialize, Deserialize)]
pub(super) struct Asked {
    pub ingestion: RunId,
}

#[derive(Debug, thiserror::Error)]
pub enum IngestionError {
    #[error(transparent)]
    Refused(#[from] IngestionRefusal),
    #[error(transparent)]
    Version(#[from] AllowRefusal),
    #[error("the event stream of a dataset was created by a user, but it must have no owner")]
    Owned,
    #[error("the program cannot read its own file, so its checksum is not known")]
    NoProgram,
    #[error(transparent)]
    Log(#[from] EventStoreError),
}

impl From<DatabaseError> for IngestionError {
    fn from(e: DatabaseError) -> Self {
        Self::Log(e.into())
    }
}

impl From<GiveError<AllowRefusal>> for IngestionError {
    fn from(e: GiveError<AllowRefusal>) -> Self {
        match e {
            GiveError::Refused(why) => Self::Version(why),
            GiveError::Store(e) => Self::Log(e),
            GiveError::NotYours | GiveError::NoMore | GiveError::Another => Self::Owned,
        }
    }
}

/// What a page says of the newest request for a dataset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Arrival {
    /// It has no end yet.
    GoesOn {
        attempt: Option<u32>,
        since: DateTime<Utc>,
    },
    Failed {
        why: NotIngested,
        at: DateTime<Utc>,
    },
}

/// The requests to bring in datasets. They belong to nobody, as the datasets do.
#[derive(Clone)]
pub struct Ingestions {
    pub data: DataLog,
    pub tables: Option<Tables>,
    pub sources: &'static [Source],
    /// SHA-256 of the program that runs now. Without it nothing is asked for or done.
    pub program: Option<String>,
    pub underway: Underway,
    pub event_bus: Option<Arc<ZenohEventBus>>,
}

impl Ingestions {
    fn database(&self) -> &Database {
        self.data.database()
    }

    fn program(&self) -> Result<&str, IngestionError> {
        self.program.as_deref().ok_or(IngestionError::NoProgram)
    }

    /// # Errors
    ///
    /// When the log cannot be read.
    pub async fn books(&self) -> Result<Books, IngestionError> {
        Ok(books(&self.database().rows(BOOKS, ()).await?)?.0)
    }

    /// Asks for every dataset that this program has not brought in yet, or whose table is gone.
    /// Requests of another program end first: it may read the files in another way.
    ///
    /// Whatever cannot be asked for is named in the log of the program, and keeps no other out.
    pub async fn ask(&self) {
        for source in self.sources {
            match self.ask_for(source).await {
                Ok(Some(_)) => tracing::info!(data = source.name, "Asked for"),
                Ok(None) => {}
                Err(error) => {
                    tracing::warn!(data = source.name, %error, "Could not ask for a dataset");
                }
            }
        }
    }

    async fn ask_for(&self, source: &Source) -> Result<Option<RunId>, IngestionError> {
        let program = self.program()?;
        let data = DataSetId(source.name.to_owned());
        let books = self.books().await?;
        let its = books.requests.iter().filter(|r| r.input.data == data);
        for request in its.filter(|r| r.state.goes_on()) {
            if request.input.read_by == program {
                return Ok(None);
            }
            self.end(&request.run, &NotIngested::OtherProgram).await?;
        }
        if let (Some((_, what)), Some(tables)) = (books.settled(&data, program), &self.tables)
            && matches!(tables.find(&what.table.name).await, Ok(Some(_)))
        {
            return Ok(None);
        }
        let run = RunId(uuid::Uuid::new_v4().to_string());
        let input = Ingest {
            data,
            description: (source.description)(),
            read_by: program.to_owned(),
        };
        let request = RunCommand::Request {
            run: run.clone(),
            input,
        };
        self.save(&request, None).await?;
        Ok(Some(run))
    }

    /// Does the next step of a request, and gives what its workflow has to remember from then on,
    /// or nothing when the request has ended.
    ///
    /// # Errors
    ///
    /// When the log cannot be read or written. The step can be done again.
    pub async fn step(
        &self,
        run: &RunId,
        memory: &Memory,
    ) -> Result<Option<Memory>, IngestionError> {
        let program = self.program()?;
        let books = self.books().await?;
        let Some(request) = books.request(run) else {
            return Ok(None);
        };
        let step = if request.input.read_by == program {
            IngestionPlan.next(memory, &request.state)
        } else {
            request.state.broken_off(NotIngested::OtherProgram)
        };
        let command = match step {
            Step::Done => return Ok(None),
            Step::Work { input, attempt } => {
                self.underway.begins(run, attempt);
                // The number of the attempt is no event, and an open page shows it.
                self.tell(&[RunEvent::Started { run: run.clone() }]).await;
                if attempt > 1 {
                    tokio::time::sleep(PAUSE).await;
                }
                let brought = tokio::time::timeout(LIMIT, self.bring_in(run, &input)).await;
                return Ok(Some(memory.after(match brought {
                    Err(_) => {
                        tracing::warn!(data = input.data.0, "An attempt took too long");
                        Attempted::TimedOut
                    }
                    Ok(Ok(version)) => Attempted::Made(version),
                    Ok(Err(why)) => Attempted::Failed(why),
                })));
            }
            Step::Start => RunCommand::Start { run: run.clone() },
            Step::Finish(outcome) => RunCommand::Finish {
                run: run.clone(),
                outcome,
            },
        };
        match self.save(&command, None).await {
            // It was started or ended since it was read. The next step looks again.
            Ok(()) | Err(IngestionError::Refused(IngestionRefusal::Run(_))) => {
                Ok(Some(memory.clone()))
            }
            Err(e) => Err(e),
        }
    }

    /// Ends a request with a failure, unless it has ended. One that waited is begun first.
    ///
    /// # Errors
    ///
    /// When the log cannot be read or written.
    pub async fn end(&self, run: &RunId, why: &NotIngested) -> Result<(), IngestionError> {
        loop {
            let books = self.books().await?;
            let Some(request) = books.request(run) else {
                return Ok(());
            };
            let command = match request.state.broken_off(why.clone()) {
                Step::Start => RunCommand::Start { run: run.clone() },
                Step::Finish(outcome) => RunCommand::Finish {
                    run: run.clone(),
                    outcome,
                },
                Step::Work { .. } | Step::Done => return Ok(()),
            };
            self.save(&command, None).await?;
        }
    }

    /// One attempt, from the files to the end of the request.
    async fn bring_in(&self, run: &RunId, input: &Ingest) -> Result<DataRef, NotIngested> {
        let name = input.data.0.as_str();
        let source = self.sources.iter().find(|source| source.name == name);
        let source = source.ok_or(NotIngested::OtherProgram)?;
        // A large file must not hold up the pages.
        let set = tokio::task::spawn_blocking(source.read).await;
        let set = set
            .map_err(|e| not_kept(name, &e))?
            .map_err(NotIngested::Refused)?;
        // It would be found out later as well, but then it would be tried again.
        set.columns().map_err(NotIngested::Refused)?;
        let tables = self.tables.as_ref();
        let tables = tables.ok_or_else(|| not_kept(name, &"there is no folder for tables"))?;
        let (version, allow) = loop {
            let table = table_for(tables, &self.data, name, set.as_ref(), &input.read_by);
            match table.await.map_err(|e| not_kept(name, &e))? {
                TableFor::Newest(version) => break (version, None),
                TableFor::Next(version, allow) => break (version, Some(allow)),
                TableFor::InTheWay(table) => {
                    let put = self.put_aside(run, tables, &table, set.as_ref()).await;
                    if !put.map_err(|e| not_kept(name, &e))? {
                        return Err(not_kept(name, &format!("a table {table} exists already")));
                    }
                }
            }
        };
        let finish = RunCommand::Finish {
            run: run.clone(),
            outcome: Outcome::Finished(version.clone()),
        };
        match self.save(&finish, allow.as_ref()).await {
            Ok(()) => tracing::info!(data = name, version = version.version, "May be used"),
            // It has ended meanwhile, and nothing was written. The next step sees that.
            Err(IngestionError::Refused(IngestionRefusal::Run(_))) => {}
            Err(e) => return Err(not_kept(name, &e)),
        }
        Ok(version)
    }

    /// Moves a table aside that no version names, unless it has this set in it. It says whether the way is free: nothing is moved for
    /// a request that has ended, or when a version names the table by now.
    async fn put_aside(
        &self,
        run: &RunId,
        tables: &Tables,
        table: &str,
        set: &dyn Accepted,
    ) -> Result<bool, Box<dyn std::error::Error + Send + Sync>> {
        // Until this is dropped nobody else can let the table be used.
        let writing = self.database().write().await?;
        let (books, named) = books(&writing.rows(BOOKS, ()).await?)?;
        let goes_on = books.request(run).is_some_and(|r| r.state.goes_on());
        if !goes_on || named.contains(table) {
            return Ok(false);
        }
        // Another worker can have made the right one since this one was looked at.
        if holds(tables, table, set).await?.is_some() {
            writing.undo().await;
            return Ok(true);
        }
        if let Some(place) = tables.put_aside(table).await? {
            tracing::warn!(
                table,
                place = %place.display(),
                "There was a table with something else in it that no version uses. It is kept aside"
            );
        }
        writing.undo().await;
        Ok(true)
    }

    /// Decides a command on the log as it is when it is written, and saves what follows. `allow` is the
    /// version with which the command ends its request: both are saved, or neither. A new request is
    /// saved with the start of its workflow.
    async fn save(
        &self,
        command: &IngestionCommand,
        allow: Option<&Allow>,
    ) -> Result<(), IngestionError> {
        let writing = match allow {
            Some(allow) => {
                let (decider, data) = (allow_decider(), allow.identifier());
                self.data.write(&decider, &data, allow).await?.writing
            }
            None => self.database().write().await?,
        };
        let (books, _) = books(&writing.rows(BOOKS, ()).await?)?;
        let events = books.decide(command)?;
        if events.is_empty() {
            // The request had this end already, so it has nothing more to say about versions.
            writing.undo().await;
            return Ok(());
        }
        for event in &events {
            append(&writing, event).await?;
        }
        if let RunCommand::Request { run, .. } = command {
            let ingestion = run.clone();
            start_in(&writing, &run.0, &Asked { ingestion }).await?;
        }
        writing.commit().await?;
        self.tell(&events).await;
        Ok(())
    }

    async fn tell(&self, events: &[IngestionEvent]) {
        if let Some(bus) = self.event_bus.as_deref() {
            let events: Vec<_> = events.iter().map(|e| (e.clone(), String::new())).collect();
            publish_events_fire_and_forget(bus, &events).await;
        }
    }

    /// What is to be said of a dataset beside its figures, and a number that is another one whenever
    /// that has changed. Nothing is said when its newest request has finished, or when only another
    /// program has asked.
    ///
    /// # Errors
    ///
    /// When the log cannot be read.
    pub async fn arrival(&self, data: &str) -> Result<(i64, Option<Arrival>), IngestionError> {
        let log = EventRepository::<IngestionCommand, IngestionEvent>::new(self.database().clone());
        let last = log.fetch_since(&[Ingest::KIND], 0).await?;
        let last = last.last().map_or(0, |event| event.sequence);
        let books = self.books().await?;
        let mut requests = books.requests.iter();
        let Some(request) = requests.rfind(|r| r.input.data.0 == data) else {
            return Ok((0, None));
        };
        let noted = log.noted(Ingest::KIND, &request.run.0).await?;
        let (Some(first), Some(end)) = (noted.first(), noted.last()) else {
            return Ok((0, None));
        };
        let attempt = self.underway.of(&request.run);
        let arrival = match &request.state {
            Run::Waiting { .. } | Run::Running { .. } => Some(Arrival::GoesOn {
                attempt,
                since: first.at,
            }),
            Run::Ended(Outcome::Failed(NotIngested::OtherProgram)) => None,
            Run::Ended(Outcome::Failed(why)) => Some(Arrival::Failed {
                why: why.clone(),
                at: end.at,
            }),
            Run::Absent | Run::Ended(Outcome::Finished(_) | Outcome::Canceled) => None,
        };
        let states = i64::from(ATTEMPTS) + 1;
        Ok((last * states + attempt.map_or(0, i64::from), arrival))
    }
}

fn not_kept(data: &str, error: &dyn Display) -> NotIngested {
    tracing::warn!(data, %error, "An attempt to bring in a dataset failed");
    NotIngested::NotKept
}

/// What [`books`] reads, in one question, so that it is one moment of the log.
const BOOKS: &str = "
    SELECT aggregate_type, payload, schema_version FROM events
    WHERE aggregate_type IN ('Ingestion', 'Data') ORDER BY id
";

/// The requests and the versions that may be used, and the names of the tables of all versions.
fn books(rows: &[Row]) -> Result<(Books, std::collections::HashSet<String>), EventStoreError> {
    let (mut happened, mut versions) = (Vec::new(), Vec::new());
    for row in rows {
        let (kind, payload, form): (String, String, i64) =
            (get(row, 0)?, get(row, 1)?, get(row, 2)?);
        if kind == Ingest::KIND {
            happened.push(event_from::<IngestionEvent>(&payload, form)?);
        } else {
            versions.push(event_from::<MayBeUsed>(&payload, form)?);
        }
    }
    let tables = versions.iter().map(|v| v.table.name.clone()).collect();
    Ok((Books::new(happened, usable(versions)), tables))
}

/// Writes an event in a transaction that has begun. [`EventRepository`] begins one for each stream,
/// and the version and the end of its request are in two.
async fn append(writing: &Writing<'_>, event: &IngestionEvent) -> Result<(), EventStoreError> {
    let id = uuid::Uuid::new_v4().to_string();
    let payload = serde_json::to_string(event)?;
    let with = (
        id,
        event.decider_type(),
        event.identifier(),
        event.event_type(),
        payload,
        i64::from(event.is_final()),
        IngestionEvent::FORM,
    );
    let insert = "
        INSERT INTO events (
            event_id, aggregate_type, aggregate_id, event_type, payload, final, schema_version,
            previous_id
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, (
            SELECT event_id FROM events WHERE aggregate_type = ?2 AND aggregate_id = ?3
            ORDER BY id DESC LIMIT 1
        ))
    ";
    writing.change(insert, with).await?;
    Ok(())
}

#[cfg(test)]
#[expect(clippy::expect_used, reason = "tests")]
pub mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::application::data::days::{DAYS, days};
    use crate::application::data::{let_be_used, readable, tests as other, usable_data};
    use crate::infrastructure::MIGRATIONS;
    use ironstar_analytics_infra::{Limits, Take};
    use ironstar_run::{Kind, TableRef};

    /// Only to look, as the pages do.
    pub fn looking(tables: &Tables, data: &DataLog) -> Ingestions {
        Ingestions {
            data: data.clone(),
            tables: Some(tables.clone()),
            sources: &[],
            program: None,
            underway: Underway::default(),
            event_bus: None,
        }
    }

    /// Lets a dataset that comes with the program be used, without a request.
    pub async fn brought(tables: &Tables, data: &DataLog, source: &Source) -> u64 {
        let set = (source.read)().expect("accepted");
        let version = let_be_used(tables, data, source.name, set.as_ref()).await;
        version.expect("a version").version
    }

    /// One number for one day.
    struct Half(u32, u32);

    impl Stored for Half {
        fn column(name: &str) -> Option<Take<Self>> {
            match name {
                "day" => Some(Take::Whole(|half| half.0)),
                "count" => Some(Take::Whole(|half| half.1)),
                _ => None,
            }
        }
    }

    /// The same file with the same description, read in one way or another.
    fn read_as(read: fn(&str) -> Option<Half>) -> DataSet<Half> {
        let columns = [("day", Kind::WholeNumber), ("count", Kind::WholeNumber)];
        other::accepted("1\n", &columns, |half| half.0, read)
    }

    fn first() -> DataSet<Half> {
        read_as(|line| Some(Half(line.parse().ok()?, 1)))
    }

    fn second() -> DataSet<Half> {
        read_as(|line| Some(Half(line.parse().ok()?, 2)))
    }

    /// Two programs that read one file in different ways: the count is 1 or 2.
    static FIRST: [Source; 1] = [Source {
        name: DAYS,
        description: || first().description().clone(),
        read: || accepted(Ok::<_, Refused<u32>>(first())),
    }];
    static SECOND: [Source; 1] = [Source {
        name: DAYS,
        description: || second().description().clone(),
        read: || accepted(Ok::<_, Refused<u32>>(second())),
    }];
    /// As published, the file has a fault. It stands beside one without.
    static WITH_A_FAULT: [Source; 2] = [
        Source {
            name: "published",
            description: disturbances::SOURCE.description,
            read: || accepted(disturbances::as_published()),
        },
        Source {
            name: DAYS,
            description: || first().description().clone(),
            read: || accepted(Ok::<_, Refused<u32>>(first())),
        },
    ];

    /// What lasts when a program ends: the database and the folder of tables.
    struct Disk {
        folder: PathBuf,
        data: DataLog,
    }

    impl Drop for Disk {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }

    async fn log() -> DataLog {
        let database = Database::in_memory().await.expect("a database");
        let done = database.bring_up_to_date(&MIGRATIONS).await;
        done.expect("its tables");
        DataLog::new(database)
    }

    impl Disk {
        async fn new() -> Self {
            let name = format!("ironstar-ingestion-{}", uuid::Uuid::new_v4());
            let folder = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&folder).expect("a folder");
            let data = log().await;
            Self { folder, data }
        }

        /// A program begins. Nothing is remembered of the one before.
        async fn program(&self, name: &str, sources: &'static [Source]) -> Ingestions {
            let tables = Tables::open(&self.folder, Limits::default()).await;
            Ingestions {
                sources,
                program: Some(name.to_owned()),
                ..looking(&tables.expect("tables"), &self.data)
            }
        }

        async fn first(&self) -> Ingestions {
            self.program("P1", &FIRST).await
        }

        async fn second(&self) -> Ingestions {
            self.program("P2", &SECOND).await
        }

        /// What each request has written, the older first.
        async fn requests(&self) -> Vec<Vec<String>> {
            let sql = "SELECT aggregate_id, event_type FROM events
                 WHERE aggregate_type = 'Ingestion' ORDER BY id";
            let mut all: Vec<(String, Vec<String>)> = Vec::new();
            for row in self.data.database().rows(sql, ()).await.expect("events") {
                let (id, kind): (String, String) =
                    (get(&row, 0).expect("a name"), get(&row, 1).expect("a kind"));
                match all.iter_mut().find(|(of, _)| *of == id) {
                    Some((_, kinds)) => kinds.push(kind),
                    None => all.push((id, vec![kind])),
                }
            }
            all.into_iter().map(|(_, kinds)| kinds).collect()
        }

        /// The count in the newest version, and how many versions there are.
        async fn newest(&self) -> (serde_json::Value, usize) {
            let tables = Tables::open(&self.folder, Limits::default()).await;
            let may = readable(&tables.expect("tables"), &self.data).await;
            let rows = may
                .expect("the log")
                .called("test")
                .rows("select count from days")
                .await;
            let rows = rows.expect("the newest version").rows;
            let versions = usable_data(&self.data).await.expect("the log").len();
            let first = rows.first().and_then(|row| row.first());
            (first.expect("a count").clone(), versions)
        }

        fn aside(&self) -> usize {
            let all = std::fs::read_dir(&self.folder).expect("the folder");
            let names = all.filter_map(|entry| entry.ok()?.file_name().into_string().ok());
            names.filter(|name| name.ends_with(".aside")).count()
        }
    }

    const WHOLE: [&str; 3] = ["Requested", "Started", "Ended"];

    async fn states(ingestions: &Ingestions) -> Vec<ironstar_run::Requested> {
        ingestions.books().await.expect("the log").requests
    }

    async fn newest_run(ingestions: &Ingestions) -> RunId {
        let all = states(ingestions).await;
        all.last().expect("a request").run.clone()
    }

    /// As the workflow does it, and how many attempts it took.
    async fn to_the_end(ingestions: &Ingestions, run: &RunId) -> u32 {
        let mut memory = Memory::fresh();
        while let Some(next) = ingestions.step(run, &memory).await.expect("a step") {
            memory = next;
        }
        memory.tried
    }

    /// The program begins and does everything that is to be done.
    async fn starts(ingestions: &Ingestions) {
        ingestions.ask().await;
        for request in states(ingestions).await {
            to_the_end(ingestions, &request.run).await;
        }
    }

    fn finished(version: u64) -> ironstar_run::Ingestion {
        let data = DataSetId(DAYS.to_owned());
        Run::Ended(Outcome::Finished(DataRef { data, version }))
    }

    /// `kills` steps are done, the program ends, and the workflow forgets what it had not saved.
    #[tokio::test]
    async fn after_a_stop_at_any_step_there_is_one_version_one_table_and_one_end() {
        for steps_before in 0..=4 {
            let disk = Disk::new().await;
            let before = disk.first().await;
            before.ask().await;
            let run = newest_run(&before).await;
            for _ in 0..steps_before {
                let done = before.step(&run, &Memory::fresh()).await;
                done.expect("a step");
            }
            let after = disk.first().await;
            starts(&after).await;
            assert_eq!(disk.requests().await, [WHOLE], "{steps_before}");
            assert_eq!(disk.newest().await, (1.into(), 1), "{steps_before}");
            let tables = after.tables.as_ref().expect("tables");
            assert_eq!(tables.names().await.expect("names"), ["days-1"]);
            assert_eq!(states(&after).await[0].state, finished(1));
        }
    }

    /// Makes the table, and is killed before the log says anything of it.
    async fn makes_only_the_table(ingestions: &Ingestions) {
        let source = ingestions.sources.first().expect("a dataset");
        let set = (source.read)().expect("accepted");
        let tables = ingestions.tables.as_ref().expect("tables");
        let program = ingestions.program().expect("its name");
        let made = table_for(tables, &ingestions.data, DAYS, set.as_ref(), program).await;
        assert!(matches!(made, Ok(TableFor::Next(..))));
    }

    #[tokio::test]
    async fn a_table_that_was_made_before_a_kill_is_taken() {
        let disk = Disk::new().await;
        let before = disk.first().await;
        before.ask().await;
        makes_only_the_table(&before).await;
        starts(&disk.first().await).await;
        assert_eq!(disk.requests().await, [WHOLE]);
        assert_eq!(disk.newest().await, (1.into(), 1));
        assert_eq!(disk.aside(), 0);
    }

    /// The first program makes table 1, is killed, and the second one reads the file in another way.
    #[tokio::test]
    async fn a_table_of_another_program_that_no_version_uses_is_moved_aside() {
        let disk = Disk::new().await;
        let before = disk.first().await;
        before.ask().await;
        makes_only_the_table(&before).await;
        let after = disk.second().await;
        starts(&after).await;
        assert_eq!(disk.newest().await, (2.into(), 1));
        assert_eq!(disk.aside(), 1);
        let states: Vec<_> = states(&after).await.into_iter().map(|r| r.state).collect();
        let other = Run::Ended(Outcome::Failed(NotIngested::OtherProgram));
        assert_eq!(states, [other, finished(1)]);

        // One that a version uses stays, whoever asks.
        let run = newest_run(&after).await;
        let tables = after.tables.as_ref().expect("tables");
        let set = (SECOND[0].read)().expect("accepted");
        let moved = after.put_aside(&run, tables, "days-1", set.as_ref()).await;
        assert!(!moved.expect("the log"));
        assert_eq!((disk.newest().await, disk.aside()), ((2.into(), 1), 1));
    }

    /// Two workers at one request have seen the wrong table. When the second one comes to move it, the
    /// first one has made the right one in its place.
    #[tokio::test]
    async fn the_right_table_is_not_moved_aside_by_a_second_worker() {
        let disk = Disk::new().await;
        makes_only_the_table(&disk.first().await).await;
        let program = disk.second().await;
        program.ask().await;
        let run = newest_run(&program).await;
        program.step(&run, &Memory::fresh()).await.expect("begun");
        let tables = program.tables.as_ref().expect("tables");
        let set = (SECOND[0].read)().expect("accepted");
        let moves = async || {
            let free = program
                .put_aside(&run, tables, "days-1", set.as_ref())
                .await;
            assert!(free.expect("the log"));
        };
        moves().await;
        let made = table_for(tables, &disk.data, DAYS, set.as_ref(), "P2").await;
        let Ok(TableFor::Next(version, allow)) = made else {
            unreachable!("the way is free");
        };
        moves().await;
        let finish = RunCommand::Finish {
            run: run.clone(),
            outcome: Outcome::Finished(version),
        };
        let saved = program.save(&finish, Some(&allow)).await;
        saved.expect("the version and the end");
        assert_eq!((disk.newest().await, disk.aside()), ((2.into(), 1), 1));
    }

    /// The program is killed while it moves the table: after the rename, and before the new one.
    #[tokio::test]
    async fn after_a_kill_behind_the_rename_the_table_is_made() {
        let disk = Disk::new().await;
        makes_only_the_table(&disk.first().await).await;
        let after = disk.second().await;
        let tables = after.tables.as_ref().expect("tables");
        let moved = tables.put_aside("days-1").await.expect("the list");
        assert!(moved.expect("a folder").exists());
        assert_eq!(tables.put_aside("days-1").await.expect("the list"), None);
        starts(&disk.second().await).await;
        assert_eq!((disk.newest().await, disk.aside()), ((2.into(), 1), 1));
    }

    /// The workflow of the first program wakes up in the second one before that has looked for requests.
    #[tokio::test]
    async fn a_step_does_nothing_for_a_request_of_another_program() {
        let disk = Disk::new().await;
        disk.first().await.ask().await;
        let after = disk.second().await;
        let run = newest_run(&after).await;
        assert_eq!(to_the_end(&after, &run).await, 0);
        assert_eq!(disk.requests().await, [WHOLE]);
        assert!(usable_data(&disk.data).await.expect("the log").is_empty());
        let tables = after.tables.as_ref().expect("tables");
        assert!(tables.names().await.expect("names").is_empty());
        starts(&after).await;
        assert_eq!(disk.newest().await, (2.into(), 1));
    }

    /// An attempt of a request that was ended meanwhile: its table is made, and the log stays.
    #[tokio::test]
    async fn an_attempt_that_comes_after_the_end_saves_nothing() {
        let disk = Disk::new().await;
        let late = disk.first().await;
        late.ask().await;
        let request = states(&late).await.remove(0);
        let other = disk.second().await;
        let ended = other.end(&request.run, &NotIngested::OtherProgram).await;
        ended.expect("the log");
        let came = late.bring_in(&request.run, &request.input).await;
        assert!(came.is_ok(), "the next step sees the end");
        assert!(usable_data(&disk.data).await.expect("the log").is_empty());
        assert_eq!(disk.requests().await, [WHOLE]);
    }

    /// Of the older request, that of the first program, nothing may come after the newer one.
    #[tokio::test]
    async fn a_dataset_has_one_open_request_at_a_time() {
        let disk = Disk::new().await;
        let one = disk.first().await;
        one.ask().await;
        one.ask().await;
        assert_eq!(disk.requests().await.len(), 1);
        let run = newest_run(&one).await;
        let input = states(&one).await.remove(0).input;
        let second = RunCommand::Request {
            run: RunId("another".to_owned()),
            input,
        };
        let refused = one.save(&second, None).await;
        assert!(
            matches!(&refused, Err(IngestionError::Refused(IngestionRefusal::Another(open))) if *open == run),
            "{refused:?}"
        );
        // Neither the request nor a workflow for it was saved.
        let started = "SELECT instance_id FROM orchestrator_queue";
        let started = disk.data.database().rows(started, ()).await;
        assert_eq!(started.expect("the queue").len(), 1);
    }

    #[tokio::test]
    async fn after_going_back_to_an_older_program_its_data_are_the_newest_again() {
        let disk = Disk::new().await;
        starts(&disk.first().await).await;
        starts(&disk.second().await).await;
        assert_eq!(disk.newest().await, (2.into(), 2));
        starts(&disk.first().await).await;
        assert_eq!(disk.newest().await, (1.into(), 3));
        assert_eq!(disk.requests().await, [WHOLE; 3]);
    }

    #[tokio::test]
    async fn a_program_asks_once_unless_the_table_is_gone() {
        let disk = Disk::new().await;
        for _ in ["the first start", "the next one"] {
            starts(&disk.first().await).await;
            assert_eq!(disk.requests().await, [WHOLE]);
        }
        let program = disk.first().await;
        let tables = program.tables.as_ref().expect("tables");
        let place = tables.place("days-1").await.expect("the list");
        std::fs::remove_dir_all(place.expect("a folder")).expect("removed");
        starts(&program).await;
        assert_eq!(disk.newest().await, (1.into(), 2));
        assert_eq!(disk.requests().await, [WHOLE; 2]);
    }

    /// An ironstar without requests has let the data be used.
    #[tokio::test]
    async fn an_older_installation_is_asked_for_once_and_keeps_its_version() {
        let disk = Disk::new().await;
        let program = disk.first().await;
        let tables = program.tables.as_ref().expect("tables");
        assert_eq!(brought(tables, &disk.data, &FIRST[0]).await, 1);
        for _ in ["the first start", "the next one"] {
            starts(&disk.first().await).await;
            assert_eq!(disk.newest().await, (1.into(), 1));
            assert_eq!(disk.requests().await, [WHOLE]);
        }
        assert_eq!(states(&program).await[0].state, finished(1));
    }

    #[tokio::test]
    async fn two_workers_at_the_same_step_save_one_version_and_one_end() {
        let disk = Disk::new().await;
        let program = disk.first().await;
        program.ask().await;
        let run = newest_run(&program).await;
        tokio::join!(to_the_end(&program, &run), to_the_end(&program, &run));
        assert_eq!(disk.requests().await, [WHOLE]);
        assert_eq!(disk.newest().await, (1.into(), 1));
        assert_eq!(disk.aside(), 0);
    }

    #[tokio::test]
    async fn a_file_with_a_fault_is_read_once_and_keeps_no_other_out() {
        let disk = Disk::new().await;
        let program = disk.program("P1", &WITH_A_FAULT).await;
        program.ask().await;
        let requests = states(&program).await;
        assert_eq!(to_the_end(&program, &requests[0].run).await, 1);
        assert_eq!(to_the_end(&program, &requests[1].run).await, 1);
        let (_, arrival) = program.arrival("published").await.expect("the log");
        let Some(Arrival::Failed { why, .. }) = arrival else {
            return assert_eq!(arrival, None, "it has failed");
        };
        let words = "the same key twice, in 18 places, the first: pulse ";
        assert!(why.to_string().starts_with(words), "{why}");
        assert_eq!(disk.newest().await, (1.into(), 1));
        assert_eq!(program.arrival(DAYS).await.expect("the log").1, None);
    }

    #[tokio::test]
    async fn a_folder_that_cannot_be_written_is_tried_three_times() {
        use std::os::unix::fs::PermissionsExt;
        let disk = Disk::new().await;
        let program = disk.first().await;
        let rights = |mode| {
            let rights = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(&disk.folder, rights).expect("its owner may");
        };
        program.ask().await;
        let run = newest_run(&program).await;
        rights(0o500);
        let tried = to_the_end(&program, &run).await;
        rights(0o700);
        assert_eq!(tried, 3);
        let (_, arrival) = program.arrival(DAYS).await.expect("the log");
        assert!(
            matches!(&arrival, Some(Arrival::Failed { why, .. }) if *why == NotIngested::NotKept),
            "{arrival:?}"
        );
        assert!(usable_data(&disk.data).await.expect("the log").is_empty());
        // The next start tries it again.
        starts(&disk.first().await).await;
        assert_eq!(disk.newest().await, (1.into(), 1));
    }

    /// Does what a word of a case says, as `Does` in `spec/Ironstar/IngestionTried.lean`.
    async fn does(ingestions: &Ingestions, words: &str) -> Result<(), IngestionError> {
        let words: Vec<&str> = words.split(' ').collect();
        let of = |id: &str| RunId(id.to_owned());
        let version = |number: &str| DataRef {
            data: DataSetId(DAYS.to_owned()),
            version: number.parse().expect("a number"),
        };
        let allow = |owner: &str, number: &str| {
            let table = TableRef {
                name: version(number).table_name(),
                version: 1,
            };
            let set = days(owner).expect("a set");
            Allow::new(DataSetId(DAYS.to_owned()), &set, table, "a program".into())
        };
        let finish = |run, outcome| RunCommand::Finish { run, outcome };
        let command = match words.as_slice() {
            ["request", id, data, owner, program] => RunCommand::Request {
                run: of(id),
                input: Ingest {
                    data: DataSetId((*data).to_owned()),
                    description: days(owner).expect("a set").description().clone(),
                    read_by: (*program).to_owned(),
                },
            },
            ["start", id] => RunCommand::Start { run: of(id) },
            ["cancel", id] => RunCommand::AskCancel { run: of(id) },
            ["fail", id] => finish(of(id), Outcome::Failed(NotIngested::NotKept)),
            ["finish", id, number] => finish(of(id), Outcome::Finished(version(number))),
            ["bring", id, owner, number] => {
                let finish = finish(of(id), Outcome::Finished(version(number)));
                return ingestions.save(&finish, Some(&allow(owner, number))).await;
            }
            ["allow", owner, number] => {
                let (decider, allow) = (allow_decider(), allow(owner, number));
                ingestions.data.give(&decider, DAYS, &allow).await?;
                return Ok(());
            }
            _ => unreachable!("no such word: {words:?}"),
        };
        ingestions.save(&command, None).await
    }

    fn state(books: &Books, id: &str) -> String {
        let request = books.request(&RunId(id.to_owned()));
        match request.map_or(&Run::Absent, |request| &request.state) {
            Run::Absent => "absent".into(),
            Run::Waiting { cancel_asked, .. } => format!("waiting {cancel_asked}"),
            Run::Running { cancel_asked, .. } => format!("running {cancel_asked}"),
            Run::Ended(Outcome::Finished(version)) => format!("finished {}", version.version),
            Run::Ended(Outcome::Failed(_)) => "failed".into(),
            Run::Ended(Outcome::Canceled) => "canceled".into(),
        }
    }

    #[derive(Deserialize)]
    struct Case {
        does: Vec<String>,
        answers: Vec<String>,
        states: Vec<String>,
        versions: Vec<String>,
        settled: Vec<u64>,
    }

    async fn compare(line: &str) {
        let case: Case = serde_json::from_str(line).expect("a case");
        let ingestions = Ingestions {
            data: log().await,
            tables: None,
            sources: &[],
            program: None,
            underway: Underway::default(),
            event_bus: None,
        };
        let many = async || {
            let count = "SELECT count(*) FROM events";
            let count = ingestions.database().row(count, ()).await;
            get::<i64>(&count.expect("the log").expect("a row"), 0).expect("a number")
        };
        for (words, expected) in case.does.iter().zip(&case.answers) {
            let before = many().await;
            let answer = match does(&ingestions, words).await {
                Ok(()) if many().await > before => "saved".to_owned(),
                Ok(()) => "nothing".to_owned(),
                Err(IngestionError::Refused(IngestionRefusal::Another(open))) => {
                    format!("another {}", open.0)
                }
                Err(IngestionError::Refused(IngestionRefusal::OtherVersion)) => {
                    "otherVersion".to_owned()
                }
                Err(IngestionError::Refused(IngestionRefusal::Run(why))) => {
                    let name = format!("{why:?}");
                    name[..1].to_lowercase() + &name[1..]
                }
                Err(IngestionError::Version(_)) => "nothing".to_owned(),
                Err(e) => unreachable!("{e}: {line}"),
            };
            // The Lean says of a version and its end only whether they were saved.
            let refused = answer != "saved" && words.starts_with("bring");
            let answer = if refused { "nothing" } else { answer.as_str() };
            assert_eq!(answer, expected, "{words} in {line}");
            assert!(answer == "saved" || many().await == before, "{line}");
        }
        let books = ingestions.books().await.expect("the log");
        assert_eq!(
            ["r1", "r2"].map(|id| state(&books, id)),
            *case.states,
            "{line}"
        );
        let versions = books.usable.iter();
        let versions =
            versions.map(|(name, what)| format!("{} {}", name.version, what.description.owner));
        assert_eq!(versions.collect::<Vec<_>>(), case.versions, "{line}");
        let data = DataSetId(DAYS.to_owned());
        let settled = ["P1", "P2"].map(|program| {
            let settled = books.settled(&data, program);
            settled.map_or(0, |(name, _)| name.version)
        });
        assert_eq!(settled, *case.settled, "{line}");
    }

    /// What `spec/Ironstar/Ingestion.lean` says of each case, the program does on a real log.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_log_answers_as_the_lean_does() {
        let cases = include_str!("../../tests/ingestion-cases.jsonl");
        let lines: Vec<&str> = cases.lines().collect();
        assert!(lines.len() > 1000, "only {} cases", lines.len());
        // Each has a database of its own, so they can go beside each other.
        let parts = lines.chunks(50).map(|part| {
            let part = part.to_vec();
            tokio::spawn(async move {
                for line in part {
                    compare(line).await;
                }
            })
        });
        for part in parts.collect::<Vec<_>>() {
            part.await.expect("no case differs");
        }
    }
}
