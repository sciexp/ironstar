//! Computations that somebody asks for on a page, and that go on when the page is closed.
//!
//! The log says of every run how far it is. What to do next follows from that and from what
//! the workflow remembers of its attempts ([`Plan::next`]). So a run can be taken up at any
//! step, by whoever looks at it, and a step that was done is not done twice.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use ironstar_event_store::{Actor, EventRepository, EventStoreError, GiveError, Sent};
use ironstar_run::{
    Analysis, Attempted, Carried, DataRef, Outcome, Plan, Run, RunCommand, RunEvent, RunId,
    RunRefusal, Step, filled_in, run_decider,
};
use ironstar_telemetry::tell;
use ironstar_workflow::start_in;
use serde::{Deserialize, Serialize};

use super::checksum_of;
use super::data::{DataLog, all_rows, found_at, usable_data};
use ironstar_analytics_infra::{Named, NewColumn, Readable, Rows, Tables, Worker};
use ironstar_event_bus::{ZenohEventBus, publish_events_fire_and_forget};

/// What can be asked of a data set.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum Question {
    /// How many rows there are. It takes as long as is said, so that a run can be watched and
    /// interrupted.
    Count { seconds: u32 },
    /// Whatever the worker computes from all the rows. What it is and what it means, only the
    /// worker knows.
    Compute,
}

impl Question {
    /// How long one attempt may take.
    fn limit(&self) -> Duration {
        match self {
            Self::Count { seconds } => Duration::from_secs(u64::from(*seconds) + 60),
            Self::Compute => Duration::from_secs(15 * 60),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum Answer {
    Counted {
        rows: u64,
    },
    /// What the worker has brought is in the table [`kept_as`] names, as it brought it.
    Computed {
        rows: u64,
        by: By,
    },
}

/// Which worker has made a table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct By {
    /// SHA-256 of the file that was started, as 64 hexadecimal digits. It does not cover what that
    /// program loads.
    pub checksum: String,
    /// Nothing when it has not said its name.
    pub says: Option<Says>,
}

/// What a worker says of itself. Nobody has checked it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Says {
    pub name: String,
    pub version: Option<String>,
}

impl Says {
    /// Of each word at most this many characters are kept, since they go into the log.
    const MOST: usize = 200;

    fn from(about: &HashMap<String, String>) -> Option<Self> {
        let word = |key| {
            let said: &String = about.get(key)?;
            filled_in(said).then(|| said.trim().chars().take(Self::MOST).collect::<String>())
        };
        Some(Self {
            name: word("worker")?,
            version: word("worker_version"),
        })
    }
}

/// What an attempt brings, and what is kept of it.
pub enum Made {
    Counted(u64),
    Table { columns: Vec<NewColumn>, by: By },
}

/// The table of a run that makes one. It is written once and never changed.
#[must_use]
pub fn kept_as(run: &RunId) -> String {
    format!("run-{}", run.0)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum Failure {
    #[error("it took too long")]
    TooSlow,
    #[error("the data cannot be read")]
    Unreadable,
    #[error("no worker is configured")]
    NoWorker,
    #[error("the worker has failed")]
    WorkerFailed,
    #[error("what the worker has brought is no table")]
    NoTable,
    #[error("the result could not be kept")]
    NotKept,
    #[error("it could not be carried on; ask for it again")]
    BrokenOff,
}

pub type Input = Analysis<Question>;
pub type Command = RunCommand<Input, Answer, Failure>;
pub type Event = RunEvent<Input, Answer, Failure>;
pub type State = Run<Input, Answer, Failure>;
pub type Memory = Carried<Answer, Failure>;

pub const LONGEST: u32 = 600;
/// How many rows of a computed table are shown at most.
pub const MOST_SHOWN: usize = 100;

pub struct FirstPlan;

impl Plan for FirstPlan {
    type Input = Input;
    type Made = Made;
    type Table = Made;
    type Result = Answer;
    type Failure = Failure;

    fn retries(&self) -> u32 {
        2
    }

    /// The others would end the same way again.
    fn again(&self, failure: &Failure) -> bool {
        !matches!(failure, Failure::NoWorker | Failure::NoTable)
    }

    fn timeout(&self) -> Failure {
        Failure::TooSlow
    }

    fn check(&self, _: &Input, made: Made) -> Result<Made, Failure> {
        match made {
            Made::Table { columns, .. } if !is_a_table(&columns) => Err(Failure::NoTable),
            made => Ok(made),
        }
    }

    fn conclude(&self, _: &Input, table: &Made) -> Answer {
        match table {
            Made::Counted(rows) => Answer::Counted { rows: *rows },
            Made::Table { columns, by } => {
                let rows = columns.first().map_or(0, |column| column.values.rows());
                let rows = u64::try_from(rows).unwrap_or(u64::MAX);
                Answer::Computed {
                    rows,
                    by: by.clone(),
                }
            }
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RunsError {
    #[error(transparent)]
    Refused(#[from] RunRefusal),
    #[error("your session or key has ended")]
    NoMore,
    #[error("no worker is configured")]
    NoWorker,
    #[error("this idempotency key was used before, for another request, and that one was stored")]
    KeyReused,
    #[error(transparent)]
    Log(#[from] EventStoreError),
}

impl RunsError {
    /// Tells the span of the request which rule it was, or that the log failed.
    pub(crate) fn told(&self) {
        match self {
            Self::Refused(rule) => tell::refused(match rule {
                RunRefusal::DataNotUsable(_) => "DataNotUsable",
                RunRefusal::NoSuchRun => "NoSuchRun",
                RunRefusal::ExistsAlready => "ExistsAlready",
                RunRefusal::NotStarted => "NotStarted",
                RunRefusal::HasEnded => "HasEnded",
                RunRefusal::NotAskedToCancel => "NotAskedToCancel",
            }),
            Self::NoMore => tell::refused("NoMore"),
            Self::NoWorker => tell::refused("NoWorker"),
            Self::KeyReused => tell::refused("KeyReused"),
            Self::Log(_) => tell::failed("Database"),
        }
    }
}

/// A run as a page shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub run: RunId,
    pub input: Input,
    pub state: State,
}

/// What a run has computed.
#[derive(Clone, Debug, PartialEq)]
pub struct Computed {
    pub input: Input,
    /// How many the table has.
    pub rows: u64,
    pub by: By,
    /// At most [`MOST_SHOWN`] of them, in no promised order, or nothing when the table cannot be
    /// read.
    pub some: Option<Rows>,
    /// By the name of the column, where the worker has said one.
    pub units: HashMap<String, String>,
}

/// The runs of one person. The workflow of a run works for the person who asked for it.
#[derive(Clone)]
pub struct Runs {
    pub log: EventRepository<Command, Event>,
    pub data: DataLog,
    pub tables: Option<Tables>,
    pub worker: Option<Worker>,
    pub event_bus: Option<Arc<ZenohEventBus>>,
}

impl Runs {
    #[must_use]
    pub fn of(self, actor: Actor) -> Self {
        Self {
            log: self.log.of(actor),
            ..self
        }
    }

    /// Asks for a run, and gives its name. A request that came before under its idempotency key
    /// asks for nothing new, and gives the name of the run of the first time.
    ///
    /// # Errors
    ///
    /// When the data may not be used, there is no worker for it, or the log cannot be written.
    pub async fn request(&self, input: Input, sent: Option<&Sent>) -> Result<RunId, RunsError> {
        // Sent again under its idempotency key, it is the run of the first time, whatever has
        // become of the worker and of the data since.
        if let Some(sent) = sent
            && let Some((first, _)) = self.log.before("Run", sent).await.map_err(refused)?
        {
            tell::repeated();
            return Ok(RunId(first));
        }
        if input.question == Question::Compute && self.worker.is_none() {
            return Err(RunsError::NoWorker);
        }
        let run = RunId(uuid::Uuid::new_v4().to_string());
        let usable = usable_data(&self.data).await?;
        let usable = usable.into_iter().map(|(name, _)| name).collect();
        let request = RunCommand::Request {
            run: run.clone(),
            input,
        };
        let decider = run_decider(usable);
        let unsaved = self.log.write_once(&decider, &run.0, &request, sent);
        let unsaved = unsaved.await;
        let unsaved = unsaved.map_err(refused)?;
        // Sent again under its idempotency key: it is the run of the first time, which has its
        // workflow.
        if let Some(first) = unsaved.before.clone() {
            unsaved.save().await?;
            tell::repeated();
            return Ok(RunId(first));
        }
        // With the request, so that nobody can ask for a run that never starts.
        let work = Asked {
            run: run.clone(),
            person: self.log.actor().name(),
        };
        start_in(&unsaved.writing, &run.0, &work)
            .await
            .map_err(EventStoreError::from)?;
        let events = unsaved.save().await?;
        tell::wrote(events.len());
        self.tell(events).await;
        Ok(run)
    }

    /// Asks a run to stop. It does so before its next attempt.
    ///
    /// # Errors
    ///
    /// When there is no such run, it has ended, or the log cannot be written.
    pub async fn ask_cancel(&self, run: &RunId, sent: Option<&Sent>) -> Result<(), RunsError> {
        let command = RunCommand::AskCancel { run: run.clone() };
        self.give(command, Vec::new(), sent).await
    }

    /// All runs, in the order in which they were asked for, and the place in the log of the
    /// last thing that happened to one.
    ///
    /// # Errors
    ///
    /// When the log cannot be read.
    pub async fn all(&self) -> Result<(Vec<Shown>, i64), RunsError> {
        let events = self.log.fetch_since(&["Run"], 0).await?;
        let last = events.last().map_or(0, |e| e.sequence);
        let mut all: Vec<Shown> = Vec::new();
        for stored in events {
            if let RunEvent::Requested { run, input } = &stored.event {
                all.push(Shown {
                    run: run.clone(),
                    input: input.clone(),
                    state: State::Absent.evolve(&stored.event),
                });
            } else if let Some(shown) = all.iter_mut().find(|r| r.run.0 == stored.aggregate_id) {
                shown.state = std::mem::take(&mut shown.state).evolve(&stored.event);
            }
        }
        Ok((all, last))
    }

    /// Does the next step of a run, and gives what its workflow has to remember from then on,
    /// or nothing when the run has ended.
    ///
    /// # Errors
    ///
    /// When the log cannot be read or written. The step can be done again.
    pub async fn step(&self, run: &RunId, memory: &Memory) -> Result<Option<Memory>, RunsError> {
        let command = match FirstPlan.next(memory, &self.state(run).await?) {
            Step::Done => return Ok(None),
            Step::Work { input, .. } => {
                let attempt = self.attempt(run, &input);
                let attempted = tokio::time::timeout(input.question.limit(), attempt).await;
                return Ok(Some(memory.after(match attempted {
                    Err(_) => Attempted::TimedOut,
                    Ok(Ok(answer)) => Attempted::Made(answer),
                    Ok(Err(why)) => Attempted::Failed(why),
                })));
            }
            Step::Start => RunCommand::Start { run: run.clone() },
            Step::Finish(outcome) => RunCommand::Finish {
                run: run.clone(),
                outcome,
            },
        };
        match self.give(command, Vec::new(), None).await {
            // Something else was written since it was read, a wish to stop for example. The
            // next step looks again.
            Ok(()) | Err(RunsError::Refused(_)) => Ok(Some(memory.clone())),
            Err(e) => Err(e),
        }
    }

    /// The run that a workflow was asked for, and the runs of who asked for it.
    pub(super) fn whose(self, asked: Asked) -> (Self, RunId) {
        let person = asked.person.map(Actor::person).unwrap_or_default();
        (self.of(person), asked.run)
    }

    /// Ends a run whose workflow goes on no more. One that waited is begun first.
    ///
    /// # Errors
    ///
    /// When the log cannot be read or written. It refuses where something else was written since the
    /// run was read; who carries the workflows asks again then.
    pub async fn broken_off(&self, run: &RunId) -> Result<(), RunsError> {
        loop {
            let command = match self.state(run).await?.broken_off(Failure::BrokenOff) {
                Step::Start => RunCommand::Start { run: run.clone() },
                Step::Finish(outcome) => RunCommand::Finish {
                    run: run.clone(),
                    outcome,
                },
                Step::Work { .. } | Step::Done => return Ok(()),
            };
            self.give(command, Vec::new(), None).await?;
        }
    }

    async fn state(&self, run: &RunId) -> Result<State, RunsError> {
        let events = self.log.fetch_events_by_aggregate("Run", &run.0).await?;
        Ok(events
            .iter()
            .fold(State::Absent, |state, (event, _)| state.evolve(event)))
    }

    /// One attempt. A table that is kept for this run already is taken, and nothing is
    /// computed. Otherwise what was made is checked, then kept, and the answer is drawn from
    /// what is kept.
    async fn attempt(&self, run: &RunId, input: &Input) -> Result<Answer, Failure> {
        let tables = self.tables.as_ref().ok_or(Failure::Unreadable)?;
        match &input.question {
            Question::Count { seconds } => {
                tokio::time::sleep(Duration::from_secs((*seconds).into())).await;
                let (data, all) = self.readable(tables, &input.data).await?;
                let rows = data.called("run.count").count(&all).await;
                let rows = rows.map_err(|e| said(&e, Failure::Unreadable))?;
                let rows = u64::try_from(rows).unwrap_or(u64::MAX);
                Ok(FirstPlan.conclude(input, &Made::Counted(rows)))
            }
            Question::Compute => {
                let (there, by) = match kept(tables, run, input).await? {
                    Some(there) => {
                        // Whoever made it can have ended before the disk had it.
                        let flushed = tables.flush(&kept_as(run)).await;
                        flushed.map_err(|e| said(&e, Failure::NotKept))?;
                        there
                    }
                    None => {
                        let made = self.compute(tables, &input.data).await?;
                        if let Made::Table { columns, by } = FirstPlan.check(input, made)? {
                            let mut about = about(input);
                            let by = serde_json::to_string(&by);
                            about.insert(
                                MADE_BY.into(),
                                by.map_err(|e| said(&e, Failure::NotKept))?,
                            );
                            let kept = tables.keep(&kept_as(run), about, columns).await;
                            kept.map_err(|e| said(&e, Failure::NotKept))?;
                        }
                        // Another attempt may have been the first to keep one.
                        kept(tables, run, input).await?.ok_or(Failure::NotKept)?
                    }
                };
                let rows = there.called("run.kept").count(&rows_of(run)).await;
                let rows = rows.map_err(|e| said(&e, Failure::NotKept))?;
                let rows = u64::try_from(rows).unwrap_or(u64::MAX);
                // From the table: after a crash the worker of now may be another one.
                Ok(Answer::Computed { rows, by })
            }
        }
    }

    /// Gives the worker all rows of the data, and takes what it brings.
    async fn compute(&self, tables: &Tables, data: &DataRef) -> Result<Made, Failure> {
        let worker = self.worker.as_ref().ok_or(Failure::NoWorker)?;
        let (data, all) = self.readable(tables, data).await?;
        let rows = data.called("run.input").columns(&all).await;
        let rows = rows.map_err(|e| said(&e, Failure::Unreadable))?;
        let checksum = worker_checksum(worker).await?;
        // With nothing said of the whole, so that a worker that gives back what it got says nothing.
        let made = worker.work(HashMap::new(), rows).await;
        let made = made.map_err(|e| said(&e, Failure::WorkerFailed))?;
        if worker_checksum(worker).await? != checksum {
            tracing::warn!("The worker's file was changed while it computed");
            return Err(Failure::WorkerFailed);
        }
        Ok(Made::Table {
            by: By {
                checksum,
                says: Says::from(&made.about),
            },
            columns: made.columns,
        })
    }

    /// What a run has computed, or nothing when it has not, or not for this person.
    ///
    /// # Errors
    ///
    /// When the log cannot be read.
    pub async fn computed(&self, run: &RunId) -> Result<Option<Computed>, RunsError> {
        let events = self.log.fetch_events_by_aggregate("Run", &run.0).await?;
        let input = events.iter().find_map(|(event, _)| match event {
            RunEvent::Requested { input, .. } => Some(input.clone()),
            _ => None,
        });
        let state = events
            .iter()
            .fold(State::Absent, |state, (event, _)| state.evolve(event));
        let (Some(input), State::Ended(Outcome::Finished(Answer::Computed { rows, by }))) =
            (input, state)
        else {
            return Ok(None);
        };
        let some = match &self.tables {
            Some(tables) => some_rows(tables, run, &input).await.ok().flatten(),
            None => None,
        };
        // Without rows it is not known whether the table there is that of this run.
        let units = match self.tables.as_ref().filter(|_| some.is_some()) {
            Some(tables) => tables.find(&kept_as(run)).await.ok().flatten(),
            None => None,
        };
        let columns = units.map(|found| found.columns).unwrap_or_default();
        let units = columns
            .into_iter()
            .filter_map(|(name, mut about)| Some((name, about.remove("unit")?)))
            .collect();
        Ok(Some(Computed {
            input,
            rows,
            by,
            some,
            units,
        }))
    }

    /// The data, and the query for all their rows.
    async fn readable(
        &self,
        tables: &Tables,
        data: &DataRef,
    ) -> Result<(Readable, String), Failure> {
        let usable = usable_data(&self.data).await;
        let usable = usable.map_err(|e| said(&e, Failure::Unreadable))?;
        let what = usable.into_iter().find(|(name, _)| name == data);
        let (name, what) = what.ok_or(Failure::Unreadable)?;
        let all = all_rows(&name.data, &what.description.layout);
        Ok((tables.only([found_at(what)].into()), all))
    }

    async fn give(
        &self,
        command: Command,
        usable: Vec<DataRef>,
        sent: Option<&Sent>,
    ) -> Result<(), RunsError> {
        let stream = ironstar_core::Identifier::identifier(&command);
        let decider = run_decider(usable);
        let unsaved = self.log.write_once(&decider, &stream, &command, sent);
        let unsaved = unsaved.await.map_err(refused)?;
        let before = unsaved.before.is_some();
        let events = unsaved.save().await?;
        // Of a repetition the pages were told the first time.
        if before {
            tell::repeated();
        } else {
            tell::wrote(events.len());
            self.tell(events).await;
        }
        Ok(())
    }

    async fn tell(&self, events: Vec<(Event, String)>) {
        if let Some(bus) = self.event_bus.as_deref() {
            publish_events_fire_and_forget(bus, &events).await;
        }
    }
}

/// What the workflow of a run is given.
#[derive(Serialize, Deserialize)]
pub(super) struct Asked {
    run: RunId,
    person: Option<Arc<str>>,
}

fn refused(e: GiveError<RunRefusal>) -> RunsError {
    match e {
        GiveError::Refused(why) => RunsError::Refused(why),
        // To him it does not exist.
        GiveError::NotYours => RunsError::Refused(RunRefusal::NoSuchRun),
        GiveError::NoMore => RunsError::NoMore,
        GiveError::Another => RunsError::KeyReused,
        GiveError::Store(e) => RunsError::Log(e),
    }
}

fn said(error: &dyn std::error::Error, failure: Failure) -> Failure {
    tracing::warn!(%error, "An attempt of a run failed");
    failure
}

async fn worker_checksum(worker: &Worker) -> Result<String, Failure> {
    let checksum = checksum_of(worker.program.clone()).await;
    checksum.map_err(|e| said(&e, Failure::WorkerFailed))
}

/// The table that is kept for this run, if there is one, and which worker has made it.
async fn kept(
    tables: &Tables,
    run: &RunId,
    input: &Input,
) -> Result<Option<(Readable, By)>, Failure> {
    let name = kept_as(run);
    let found = tables.find(&name).await;
    let Some(found) = found.map_err(|e| said(&e, Failure::NotKept))? else {
        return Ok(None);
    };
    // After an older copy of the log was put back, a run of this name could be another one.
    if found.about.get(MADE_FROM) != about(input).get(MADE_FROM) {
        return Err(Failure::NotKept);
    }
    let by = found.about.get(MADE_BY).ok_or(Failure::NotKept)?;
    let by = serde_json::from_str(by).map_err(|e| said(&e, Failure::NotKept))?;
    Ok(Some((
        tables.only([(name.clone(), Named::known(name, found.version))].into()),
        by,
    )))
}

/// The names under which a computed table says what it was made from, and by which worker.
const MADE_FROM: &str = "made_from";
const MADE_BY: &str = "made_by";

/// What a table says of itself: which data in which version it was made from, and how.
fn about(input: &Input) -> HashMap<String, String> {
    let input = serde_json::json!({ "data": input.data, "question": input.question });
    HashMap::from([(MADE_FROM.to_owned(), input.to_string())])
}

fn rows_of(run: &RunId) -> String {
    format!(r#"select * from "{}""#, kept_as(run))
}

async fn some_rows(tables: &Tables, run: &RunId, input: &Input) -> Result<Option<Rows>, Failure> {
    let Some((there, _)) = kept(tables, run, input).await? else {
        return Ok(None);
    };
    let some = format!("{} limit {MOST_SHOWN}", rows_of(run));
    let some = there.called("run.computed").rows(&some).await;
    some.map(Some).map_err(|e| said(&e, Failure::Unreadable))
}

/// Whether it can be kept: it has columns, each with a name of its own.
fn is_a_table(columns: &[NewColumn]) -> bool {
    let names: HashSet<_> = columns.iter().map(|column| &column.name).collect();
    !columns.is_empty() && names.len() == columns.len()
}

#[cfg(test)]
#[expect(clippy::expect_used, reason = "tests")]
mod tests {
    use super::*;
    use crate::application::data::days::{DAYS, days};
    use crate::application::data::let_be_used;
    use crate::application::data::tests::{accepted, write_into_log};
    use ironstar_analytics_infra::{Limits, Stored, Take, Values, worker};
    use ironstar_database::Database;
    use ironstar_event_store::EVENTS_MIGRATION_SQL;
    use ironstar_run::{DataSetId, Kind};
    use ironstar_workflow::WORKFLOWS_MIGRATION_SQL;
    use serde_json::json;

    /// With the table of three days in the folder, or only in the log.
    async fn runs(folder: Option<&Folder>) -> Runs {
        let database = Database::in_memory().await.expect("a database");
        database
            .bring_up_to_date(&[EVENTS_MIGRATION_SQL, WORKFLOWS_MIGRATION_SQL])
            .await
            .expect("its table");
        let data = DataLog::new(database.clone());
        let mut tables = None;
        if let Some(folder) = folder {
            let opened = Tables::open(&folder.0.join("tables"), Limits::default()).await;
            let opened = opened.expect("tables");
            let set = days("somebody").expect("a set");
            let allowed = let_be_used(&opened, &data, DAYS, &set).await;
            assert_eq!(allowed.expect("a table").version, 1);
            tables = Some(opened);
        } else {
            write_into_log(&database, DAYS, 1).await;
        }
        Runs {
            log: EventRepository::new(database),
            data,
            tables,
            worker: None,
            event_bus: None,
        }
    }

    struct Folder(std::path::PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let name = format!("ironstar-runs-{name}-{}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(folder.join("tables")).expect("a folder");
            Self(folder)
        }

        /// A program that writes down each time it is asked, and then does this.
        fn worker(&self, does: &str) -> Worker {
            use std::os::unix::fs::PermissionsExt;
            let text = format!(
                "#!/bin/sh\nPATH='{}'\ncd {}\necho asked >> asked\n{does}\n",
                std::env::var("PATH").expect("a path"),
                self.0.display(),
            );
            let program = self.0.join("worker");
            std::fs::write(&program, text).expect("written");
            let run = std::fs::Permissions::from_mode(0o700);
            std::fs::set_permissions(&program, run).expect("a program");
            Worker { program }
        }

        fn asked(&self) -> usize {
            std::fs::read_to_string(self.0.join("asked")).map_or(0, |t| t.lines().count())
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn compute(version: u64) -> Input {
        Analysis {
            question: Question::Compute,
            ..count(version)
        }
    }

    #[tokio::test]
    async fn the_worker_is_asked_once_and_its_table_is_kept_as_it_is() {
        let folder = Folder::new("compute");
        let mut runs = runs(Some(&folder)).await;
        // It brings back what it got.
        runs.worker = Some(folder.worker("exec cat"));
        let run = runs.request(compute(1), None).await.expect("asked for");
        assert!(runs.computed(&run).await.expect("the log").is_none());
        // Start and the attempt. Then it is killed, before the end is in the log.
        for _ in 0..2 {
            runs.step(&run, &Memory::fresh()).await.expect("a step");
        }
        let (state, _) = to_the_end(&runs, &run, Memory::fresh()).await;
        assert_eq!(folder.asked(), 1);
        let computed = runs.computed(&run).await.expect("the log");
        let computed = computed.expect("a result");
        let by = computed.by.clone();
        assert_eq!((by.checksum.len(), by.says), (64, None));
        let by = computed.by.clone();
        let answer = Answer::Computed { rows: 3, by };
        assert_eq!(state, State::Ended(Outcome::Finished(answer)));
        assert_eq!((computed.input, computed.rows), (compute(1), 3));
        // What is known of the columns has reached it, too.
        assert_eq!(computed.units["count"], "things");
        let tables = runs.tables.as_ref().expect("tables");
        let there = tables.find(&kept_as(&run)).await.expect("the folder");
        let (_, day) = &there.expect("its table").columns[0];
        assert_eq!(day["meaning"], "the day that was counted on");
        let some = computed.some.expect("its table");
        assert_eq!(some.columns, ["day", "count"]);
        let rows = [[1, 100], [2, 200], [3, 300]].map(|row| row.map(|cell| json!(cell)).to_vec());
        assert_eq!(some.rows, rows);

        let bob = runs.clone().of(Actor::person("bob"));
        assert!(bob.computed(&run).await.expect("the log").is_none());
        // The same name for another question, as after an older copy of the log.
        let tables = runs.tables.as_ref().expect("tables");
        let other = kept(tables, &run, &compute(2)).await;
        assert!(matches!(other, Err(Failure::NotKept)));
    }

    #[tokio::test]
    async fn a_table_names_the_worker_that_made_it_and_not_the_one_of_today() {
        let folder = Folder::new("by");
        let mut runs = runs(Some(&folder)).await;
        let saying = |words: &[(&str, &str)]| {
            let column = NewColumn {
                name: "twice".into(),
                about: HashMap::new(),
                values: Values::Whole(vec![1]),
            };
            let words = words.iter().map(|(k, v)| ((*k).into(), (*v).into()));
            let rows = worker::stream(words.collect(), vec![column]);
            std::fs::write(folder.0.join("rows"), rows.expect("a stream")).expect("written");
        };
        let does = "cat > /dev/null; exec cat rows";
        let long = "x".repeat(300);
        let mut runs_made = 0;
        for (words, name, version) in [
            (
                vec![("worker", " mean "), ("worker_version", "1.4")],
                Some("mean"),
                Some("1.4"),
            ),
            (
                vec![("worker", "mean"), ("worker_version", " ")],
                Some("mean"),
                None,
            ),
            (vec![("worker", " "), ("worker_version", "1.4")], None, None),
            (vec![("worker", &long)], long.get(..200), None),
        ] {
            saying(&words);
            runs.worker = Some(folder.worker(does));
            let run = runs.request(compute(1), None).await.expect("asked for");
            for _ in 0..2 {
                runs.step(&run, &Memory::fresh()).await.expect("a step");
            }
            let first = worker_checksum(runs.worker.as_ref().expect("one")).await;
            // Its table is kept. Before the log says so, the program is killed, and starts again
            // with another worker.
            saying(&[("worker", "another")]);
            runs.worker = Some(folder.worker(&format!("{does} # another")));
            to_the_end(&runs, &run, Memory::fresh()).await;
            let computed = runs.computed(&run).await.expect("the log");
            let by = computed.expect("a result").by;
            assert_eq!(Ok(&by.checksum), first.as_ref());
            let says = by.says.as_ref().map(|says| says.name.as_str());
            assert_eq!(says, name);
            assert_eq!(by.says.and_then(|says| says.version).as_deref(), version);
            runs_made += 1;
            assert_eq!(folder.asked(), runs_made);
        }
    }

    /// A file is read by a corrected program, and says something else from then on.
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

    #[tokio::test]
    async fn a_run_on_an_older_version_reads_its_rows_also_after_the_reading_was_corrected() {
        let folder = Folder::new("corrected");
        let mut runs = runs(Some(&folder)).await;
        runs.worker = Some(folder.worker("exec cat"));
        let columns = [("day", Kind::WholeNumber), ("count", Kind::WholeNumber)];
        let wrong: fn(&str) -> Option<Half> = |line| Some(Half(line.parse().ok()?, 0));
        let right: fn(&str) -> Option<Half> = |line| Some(Half(line.parse().ok()?, 7));
        let tables = runs.tables.clone().expect("tables");
        // The same text and the same description, both times. Version 1 is another data set.
        let mut described = Vec::new();
        for (read, version) in [(wrong, 2), (right, 3)] {
            let set = accepted("1\n", &columns, |half| half.0, read);
            described.push(set.description().clone());
            let made = let_be_used(&tables, &runs.data, DAYS, &set).await;
            assert_eq!(made.expect("a table").version, version);
        }
        assert_eq!(described.first(), described.last());
        let computed = async |version| {
            let run = runs
                .request(compute(version), None)
                .await
                .expect("asked for");
            let (state, _) = to_the_end(&runs, &run, Memory::fresh()).await;
            let computed = runs.computed(&run).await.expect("the log");
            (state, computed.and_then(|c| c.some).map(|some| some.rows))
        };
        assert_eq!(computed(1).await.1.expect("rows").len(), 3);
        assert_eq!(computed(2).await.1, Some(vec![vec![json!(1), json!(0)]]));
        assert_eq!(computed(3).await.1, Some(vec![vec![json!(1), json!(7)]]));
        // Removed by hand, it is gone. No other rows take its place.
        let place = tables.place("days-2").await.expect("the list");
        std::fs::remove_dir_all(place.expect("a folder")).expect("removed");
        let failed = State::Ended(Outcome::Failed(Failure::Unreadable));
        assert_eq!(computed(2).await, (failed, None));
    }

    #[tokio::test]
    async fn a_worker_whose_file_changes_while_it_computes_makes_no_table() {
        let folder = Folder::new("changes");
        let mut runs = runs(Some(&folder)).await;
        runs.worker = Some(folder.worker("echo >> worker; exec cat"));
        let run = runs.request(compute(1), None).await.expect("asked for");
        let failed = Outcome::Failed(Failure::WorkerFailed);
        let (state, _) = to_the_end(&runs, &run, Memory::fresh()).await;
        assert_eq!((state, folder.asked()), (State::Ended(failed), 3));
        let tables = runs.tables.as_ref().expect("tables");
        assert_eq!(tables.names().await.expect("names"), ["days-1"]);
    }

    /// The first one was stored, and its answer was lost. What is looked at before a run is asked
    /// for can have changed since: here the worker is gone.
    #[tokio::test]
    async fn a_request_that_was_stored_is_answered_though_it_would_be_refused_now() {
        let folder = Folder::new("stored");
        let mut runs = runs(Some(&folder)).await;
        runs.worker = Some(folder.worker("exec cat"));
        let sent = Sent::new("form/0", "compute");
        let first = runs.request(compute(1), sent.as_ref()).await;
        let run = first.expect("asked for");

        runs.worker = None;
        let again = runs.request(compute(1), sent.as_ref()).await;
        assert_eq!(again.expect("known"), run);
        let new = runs.request(compute(1), None).await;
        assert!(matches!(new, Err(RunsError::NoWorker)));
    }

    #[tokio::test]
    async fn what_is_no_table_is_not_kept_and_a_worker_that_fails_is_asked_again() {
        let folder = Folder::new("no-table");
        let mut runs = runs(Some(&folder)).await;
        let column = || NewColumn {
            name: "twice".into(),
            about: HashMap::new(),
            values: Values::Whole(vec![1]),
        };
        let rows = worker::stream(HashMap::new(), vec![column(), column()]);
        std::fs::write(folder.0.join("rows"), rows.expect("a stream")).expect("written");
        for (does, why, tried) in [
            ("cat > /dev/null; exec cat rows", Failure::NoTable, 1),
            ("cat > /dev/null; exit 1", Failure::WorkerFailed, 3),
        ] {
            let before = folder.asked();
            runs.worker = Some(folder.worker(does));
            let run = runs.request(compute(1), None).await.expect("asked for");
            let (state, memory) = to_the_end(&runs, &run, Memory::fresh()).await;
            assert_eq!(state, State::Ended(Outcome::Failed(why)));
            assert_eq!(memory.tried, tried);
            assert_eq!(u32::try_from(folder.asked() - before), Ok(tried));
        }
        let tables = runs.tables.as_ref().expect("tables");
        assert_eq!(tables.names().await.expect("names"), ["days-1"]);
    }

    #[tokio::test]
    async fn without_a_worker_nothing_starts() {
        let folder = Folder::new("no-worker");
        let mut runs = runs(Some(&folder)).await;
        let refused = runs.request(compute(1), None).await;
        assert!(matches!(refused, Err(RunsError::NoWorker)));
        assert!(runs.all().await.expect("the runs").0.is_empty());

        // Asked for while there was one, and the program is started again without.
        runs.worker = Some(folder.worker("exec cat"));
        let run = runs.request(compute(1), None).await.expect("asked for");
        runs.worker = None;
        let (state, memory) = to_the_end(&runs, &run, Memory::fresh()).await;
        assert_eq!(state, State::Ended(Outcome::Failed(Failure::NoWorker)));
        assert_eq!((memory.tried, folder.asked()), (1, 0));
    }

    fn count(version: u64) -> Input {
        Analysis {
            data: DataRef {
                data: DataSetId(DAYS.into()),
                version,
            },
            question: Question::Count { seconds: 0 },
        }
    }

    async fn to_the_end(runs: &Runs, run: &RunId, mut memory: Memory) -> (State, Memory) {
        while let Some(next) = runs.step(run, &memory).await.expect("a step") {
            memory = next;
        }
        let (all, _) = runs.all().await.expect("the runs");
        let shown = all.into_iter().find(|r| r.run == *run).expect("it");
        (shown.state, memory)
    }

    #[tokio::test]
    async fn a_run_has_one_result_also_when_the_program_is_killed_at_any_step() {
        let folder = Folder::new("count");
        let runs = runs(Some(&folder)).await;
        for steps_before in 0..=4 {
            let run = runs.request(count(1), None).await.expect("asked for");
            let mut memory = Memory::fresh();
            for _ in 0..steps_before {
                memory = match runs.step(&run, &memory).await.expect("a step") {
                    Some(next) => next,
                    None => break,
                };
            }
            // Killed: what the workflow remembers may be gone too.
            let (state, _) = to_the_end(&runs, &run, Memory::fresh()).await;
            let counted = Outcome::Finished(Answer::Counted { rows: 3 });
            assert_eq!(state, State::Ended(counted), "{steps_before}");
            let written = runs.log.fetch_events_by_aggregate("Run", &run.0).await;
            assert_eq!(written.expect("the log").len(), 3, "{steps_before}");
        }
    }

    #[tokio::test]
    async fn what_cannot_be_read_is_tried_three_times() {
        let runs = runs(None).await;
        let run = runs.request(count(1), None).await.expect("asked for");
        let (state, memory) = to_the_end(&runs, &run, Memory::fresh()).await;
        assert_eq!(state, State::Ended(Outcome::Failed(Failure::Unreadable)));
        assert_eq!(memory.tried, 3);
    }

    #[tokio::test]
    async fn a_run_that_is_stopped_before_it_began_does_nothing() {
        let runs = runs(None).await;
        let run = runs.request(count(1), None).await.expect("asked for");
        runs.ask_cancel(&run, None).await.expect("asked to stop");
        let (state, memory) = to_the_end(&runs, &run, Memory::fresh()).await;
        assert_eq!(state, State::Ended(Outcome::Canceled));
        assert_eq!(memory.tried, 0);
        let again = runs.ask_cancel(&run, None).await;
        assert!(matches!(
            again,
            Err(RunsError::Refused(RunRefusal::HasEnded))
        ));
    }

    /// Its answer was lost, and it comes again under its idempotency key.
    #[tokio::test]
    async fn a_request_that_comes_again_asks_for_one_run_and_starts_one_workflow() {
        let runs = runs(None).await;
        let sent = |request: &str| Sent::new("form/0", request);
        let first = runs.request(count(1), sent("count").as_ref()).await;
        let run = first.expect("asked for");
        let again = runs.request(count(1), sent("count").as_ref()).await;
        let again = again.expect("known");
        assert_eq!(again, run);
        assert_eq!(runs.all().await.expect("all").0.len(), 1);
        let started = "SELECT instance_id FROM orchestrator_queue";
        let started = runs.log.database().rows(started, ()).await;
        assert_eq!(started.expect("the queue").len(), 1);

        let other = runs
            .request(count(1), sent("something else").as_ref())
            .await;
        assert!(matches!(other, Err(RunsError::KeyReused)));
        assert_eq!(runs.all().await.expect("all").0.len(), 1);
    }

    #[tokio::test]
    async fn a_run_needs_data_that_may_be_used_and_belongs_to_whoever_asked() {
        let runs = runs(None).await;
        let unknown = runs.request(count(2), None).await;
        assert!(matches!(
            unknown,
            Err(RunsError::Refused(RunRefusal::DataNotUsable(_)))
        ));
        let (ada, bob) = (
            runs.clone().of(Actor::person("ada")),
            runs.of(Actor::person("bob")),
        );
        let hers = ada.request(count(1), None).await.expect("asked for");
        assert_eq!(ada.all().await.expect("hers").0.len(), 1);
        assert!(bob.all().await.expect("his").0.is_empty());
        let not_his = bob.ask_cancel(&hers, None).await;
        assert!(matches!(
            not_his,
            Err(RunsError::Refused(RunRefusal::NoSuchRun))
        ));
    }
}
