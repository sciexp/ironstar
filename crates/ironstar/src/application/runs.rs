//! Computations that somebody asks for on a page, and that go on when the page is closed.
//!
//! The log says of every run how far it is. What to do next follows from that and from what
//! the workflow remembers of its attempts ([`Plan::next`]). So a run can be taken up at any
//! step, by whoever looks at it, and a step that was done is not done twice.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use ironstar_database::DatabaseError;
use ironstar_event_store::{Actor, EventRepository, EventStoreError, GiveError};
use ironstar_predator_prey::{CHAINS, DRAWS, Draw, PARAMETERS, is_a_fit};
use ironstar_run::{
    Analysis, Attempted, Carried, DataRef, Plan, Run, RunCommand, RunEvent, RunId, RunRefusal,
    Step, run_decider,
};
use ironstar_workflow::{Workflows, start_in};
use serde::{Deserialize, Serialize};

use super::data::{DataLog, usable_data};
use crate::infrastructure::analytics::{
    AnalyticsInfraError, NewColumn, Readable, Tables, Values, Worker,
};
use crate::infrastructure::event_bus::{ZenohEventBus, publish_events_fire_and_forget};

/// What can be asked of a data set.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum Question {
    /// How many rows there are. It takes as long as is said, so that a run can be watched and
    /// interrupted.
    Count { seconds: u32 },
    /// The predator-prey equations, fitted to the years up to this one. The years after it do
    /// not reach the program that fits, so that they can test what it found. The same seed
    /// gives the same draws on the same kind of machine.
    Fit { until: u32, seed: u32 },
}

impl Question {
    /// How long one attempt may take.
    fn limit(&self) -> Duration {
        match self {
            Self::Count { seconds } => Duration::from_secs(u64::from(*seconds) + 60),
            Self::Fit { .. } => Duration::from_secs(15 * 60),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum Answer {
    Counted {
        rows: u64,
    },
    /// The draws are in the table [`kept_as`] names. At `wrong_steps` of them the sampler has
    /// gone wrong. Whether the fit can be used is not said here.
    Fitted {
        draws: usize,
        wrong_steps: usize,
    },
}

/// What an attempt brings, and what is kept of it.
pub enum Made {
    Counted(u64),
    Fitted(Vec<Draw>),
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
    #[error("there are too few years")]
    TooFewYears,
    #[error("the program that fits has failed")]
    WorkerFailed,
    #[error("what the program that fits has brought is no fit")]
    NoFit,
    #[error("the result could not be kept")]
    NotKept,
}

pub type Input = Analysis<Question>;
pub type Command = RunCommand<Input, Answer, Failure>;
pub type Event = RunEvent<Input, Answer, Failure>;
pub type State = Run<Input, Answer, Failure>;
pub type Memory = Carried<Answer, Failure>;

pub const LONGEST: u32 = 600;
/// Fewer cannot say much of eight parameters.
const FEWEST_YEARS: usize = 10;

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
        !matches!(failure, Failure::TooFewYears | Failure::NoFit)
    }

    fn timeout(&self) -> Failure {
        Failure::TooSlow
    }

    fn check(&self, _: &Input, made: Made) -> Result<Made, Failure> {
        match made {
            Made::Fitted(draws) if !is_a_fit(&draws) => Err(Failure::NoFit),
            made => Ok(made),
        }
    }

    fn conclude(&self, _: &Input, table: &Made) -> Answer {
        match table {
            Made::Counted(rows) => Answer::Counted { rows: *rows },
            Made::Fitted(draws) => Answer::Fitted {
                draws: draws.len(),
                wrong_steps: draws.iter().filter(|d| d.wrong_step).count(),
            },
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RunsError {
    #[error(transparent)]
    Refused(#[from] RunRefusal),
    #[error("what you came by has ended")]
    NoMore,
    #[error(transparent)]
    Log(#[from] EventStoreError),
}

/// A run as a page shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub run: RunId,
    pub input: Input,
    pub state: State,
}

/// The runs of one person. The workflow of a run works for the person who asked for it.
#[derive(Clone)]
pub struct Runs {
    pub log: EventRepository<Command, Event>,
    pub data: DataLog,
    pub tables: Option<Tables>,
    pub fit: Option<Worker>,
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

    /// Asks for a run, and gives its name.
    ///
    /// # Errors
    ///
    /// When the data may not be used, or the log cannot be written.
    pub async fn request(&self, input: Input) -> Result<RunId, RunsError> {
        let run = RunId(uuid::Uuid::new_v4().to_string());
        let usable = usable_data(&self.data).await?;
        let usable = usable.into_iter().map(|(name, _)| name).collect();
        let request = RunCommand::Request {
            run: run.clone(),
            input,
        };
        let decider = run_decider(usable);
        let unsaved = self.log.write(&decider, &run.0, &request).await;
        let unsaved = unsaved.map_err(refused)?;
        // With the request, so that nobody can ask for a run that never starts.
        let work = Asked {
            run: run.clone(),
            person: self.log.actor().name(),
        };
        start_in(&unsaved.writing, &run.0, &work)
            .await
            .map_err(EventStoreError::from)?;
        self.tell(unsaved.save().await?).await;
        Ok(run)
    }

    /// Carries on every run that has not ended, of whomever, and those that are asked for from
    /// now on.
    ///
    /// # Errors
    ///
    /// When the log cannot be written.
    pub async fn carry_on(self) -> Result<Workflows, DatabaseError> {
        let database = self.log.database().clone();
        Workflows::carry_on(database, move |place| {
            let runs = self.clone();
            async move {
                let asked: Asked = serde_json::from_value(place.work).map_err(said_so)?;
                let memory = match place.memory {
                    None => Memory::fresh(),
                    Some(memory) => serde_json::from_value(memory).map_err(said_so)?,
                };
                let runs = runs.of(asked.person.map(Actor::person).unwrap_or_default());
                let after = runs.step(&asked.run, &memory).await.map_err(said_so)?;
                after.map(serde_json::to_value).transpose().map_err(said_so)
            }
        })
        .await
    }

    /// Asks a run to stop. It does so before its next attempt.
    ///
    /// # Errors
    ///
    /// When there is no such run, it has ended, or the log cannot be written.
    pub async fn ask_cancel(&self, run: &RunId) -> Result<(), RunsError> {
        self.give(RunCommand::AskCancel { run: run.clone() }, Vec::new())
            .await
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
        let events = self.log.fetch_events_by_aggregate("Run", &run.0).await?;
        let state = events
            .iter()
            .fold(State::Absent, |state, (event, _)| state.evolve(event));
        let command = match FirstPlan.next(memory, &state) {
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
        match self.give(command, Vec::new()).await {
            // Something else was written since it was read, a wish to stop for example. The
            // next step looks again.
            Ok(()) | Err(RunsError::Refused(_)) => Ok(Some(memory.clone())),
            Err(e) => Err(e),
        }
    }

    /// One attempt. A table that is kept for this run already is taken, and nothing is
    /// computed. Otherwise what was made is checked, then kept, and the answer is drawn from
    /// what is kept.
    async fn attempt(&self, run: &RunId, input: &Input) -> Result<Answer, Failure> {
        let tables = self.tables.as_ref().ok_or(Failure::Unreadable)?;
        let made = match &input.question {
            Question::Count { seconds } => {
                tokio::time::sleep(Duration::from_secs((*seconds).into())).await;
                let sql = format!(r#"select * from "{}""#, input.data.data.0);
                let rows = self.readable(tables, &input.data).await?.count(&sql).await;
                let rows = rows.map_err(|e| said(&e, Failure::Unreadable))?;
                Made::Counted(u64::try_from(rows).unwrap_or(u64::MAX))
            }
            Question::Fit { until, seed } => {
                if let Some(kept) = kept(tables, run, input).await? {
                    kept
                } else {
                    let draws = self.draws(tables, &input.data, *until, *seed).await?;
                    let draws = FirstPlan.check(input, Made::Fitted(draws))?;
                    if let Made::Fitted(draws) = draws {
                        keep(tables, run, input, &draws).await?;
                    }
                    // Another attempt may have been the first to keep one.
                    kept(tables, run, input).await?.ok_or(Failure::NotKept)?
                }
            }
        };
        Ok(FirstPlan.conclude(input, &made))
    }

    /// Asks the program that fits.
    async fn draws(
        &self,
        tables: &Tables,
        data: &DataRef,
        until: u32,
        seed: u32,
    ) -> Result<Vec<Draw>, Failure> {
        let fit = self.fit.as_ref().ok_or(Failure::WorkerFailed)?;
        let sql = format!(
            r#"select year, hare, lynx from "{}" where year <= {until} order by year"#,
            data.data.0
        );
        let years = self.readable(tables, data).await?.columns(&sql).await;
        let years = years.map_err(|e| said(&e, Failure::Unreadable))?;
        let enough = |c: &NewColumn| match &c.values {
            Values::Whole(v) => v.len() >= FEWEST_YEARS,
            // The model has no place for a year without a count.
            Values::Decimal(v) => v.iter().flatten().count() >= FEWEST_YEARS && !v.contains(&None),
            Values::Text(_) => false,
        };
        if !years.iter().all(enough) {
            return Err(Failure::TooFewYears);
        }
        let asked = [("seed", seed), ("chains", CHAINS), ("draws", DRAWS)];
        let asked = asked.map(|(name, value)| (name.to_owned(), value.to_string()));
        let made = fit.work(HashMap::from(asked), years).await;
        let made = made.map_err(|e| said(&e, Failure::WorkerFailed))?;
        from_columns(&made).ok_or(Failure::NoFit)
    }

    async fn readable(&self, tables: &Tables, data: &DataRef) -> Result<Readable, Failure> {
        let usable = usable_data(&self.data).await;
        let usable = usable.map_err(|e| said(&e, Failure::Unreadable))?;
        let what = usable.into_iter().find(|(name, _)| name == data);
        let (name, what) = what.ok_or(Failure::Unreadable)?;
        Ok(tables.only([(name.data.0, what.table)].into()))
    }

    async fn give(&self, command: Command, usable: Vec<DataRef>) -> Result<(), RunsError> {
        let stream = ironstar_core::Identifier::identifier(&command);
        let decider = run_decider(usable);
        let events = self.log.give(&decider, &stream, &command).await;
        self.tell(events.map_err(refused)?).await;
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
struct Asked {
    run: RunId,
    person: Option<Arc<str>>,
}

fn said_so(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn refused(e: GiveError<RunRefusal>) -> RunsError {
    match e {
        GiveError::Refused(why) => RunsError::Refused(why),
        // To him it does not exist.
        GiveError::NotYours => RunsError::Refused(RunRefusal::NoSuchRun),
        GiveError::NoMore => RunsError::NoMore,
        GiveError::Store(e) => RunsError::Log(e),
    }
}

fn said(error: &dyn std::error::Error, failure: Failure) -> Failure {
    tracing::warn!(%error, "An attempt of a run failed");
    failure
}

/// The draws that are kept for this run, if there are any.
async fn kept(tables: &Tables, run: &RunId, input: &Input) -> Result<Option<Made>, Failure> {
    let name = kept_as(run);
    let failed = |e: AnalyticsInfraError| said(&e, Failure::NotKept);
    let Some(found) = tables.find(&name).await.map_err(failed)? else {
        return Ok(None);
    };
    // After an older copy of the log was put back, a run of this name could be another one.
    if found.about != about(input) {
        return Err(Failure::NotKept);
    }
    let all = tables.only([(name.clone(), found.version)].into());
    let sql = format!(r#"select * from "{name}" order by chain, draw"#);
    let columns = all.columns(&sql).await.map_err(failed)?;
    let draws = from_columns(&columns).ok_or(Failure::NotKept)?;
    Ok(Some(Made::Fitted(draws)))
}

async fn keep(tables: &Tables, run: &RunId, input: &Input, draws: &[Draw]) -> Result<(), Failure> {
    let name = kept_as(run);
    let kept = tables.keep(&name, about(input), to_columns(draws));
    kept.await.map_err(|e| said(&e, Failure::NotKept))
}

/// What a table says of itself: which data in which version it was made from, and how.
fn about(input: &Input) -> HashMap<String, String> {
    let input = serde_json::json!({ "data": input.data, "question": input.question });
    HashMap::from([("made_from".to_owned(), input.to_string())])
}

fn to_columns(draws: &[Draw]) -> Vec<NewColumn> {
    let column = |name: &str, unit: Option<&str>, values| NewColumn {
        name: name.to_owned(),
        about: unit
            .map(|unit| ("unit".to_owned(), unit.to_owned()))
            .into_iter()
            .collect(),
        values,
    };
    let whole = |of: fn(&Draw) -> u32| Values::Whole(draws.iter().map(of).collect());
    let mut columns = vec![
        column("chain", None, whole(|d| d.chain)),
        column("draw", None, whole(|d| d.draw)),
        column("wrong_step", None, whole(|d| d.wrong_step.into())),
    ];
    for (place, (name, unit)) in PARAMETERS.iter().enumerate() {
        let values = draws.iter().map(|d| d.parameters.get(place).copied());
        columns.push(column(name, Some(unit), Values::Decimal(values.collect())));
    }
    columns
}

/// Nothing when a column is missing, is one too many, or is of another kind.
fn from_columns(columns: &[NewColumn]) -> Option<Vec<Draw>> {
    if columns.len() != 3 + PARAMETERS.len() {
        return None;
    }
    let find = |name: &str| Some(&columns.iter().find(|c| c.name == name)?.values);
    let whole = |name| match find(name)? {
        Values::Whole(values) => Some(values),
        _ => None,
    };
    let (chain, draw, wrong) = (whole("chain")?, whole("draw")?, whole("wrong_step")?);
    let mut draws: Vec<Draw> = (chain.iter().zip(draw).zip(wrong))
        .map(|((&chain, &draw), &wrong)| Draw {
            chain,
            draw,
            wrong_step: wrong != 0,
            parameters: [0.0; PARAMETERS.len()],
        })
        .collect();
    for (place, (name, _)) in PARAMETERS.iter().enumerate() {
        let Values::Decimal(values) = find(name)? else {
            return None;
        };
        for (draw, value) in draws.iter_mut().zip(values) {
            *draw.parameters.get_mut(place)? = (*value)?;
        }
    }
    Some(draws)
}

#[cfg(test)]
#[expect(clippy::expect_used, reason = "tests")]
mod tests {
    use super::*;
    use crate::application::data::tests::write_into_log;
    use crate::infrastructure::EVENTS_MIGRATION_SQL;
    use crate::infrastructure::analytics::{Limits, worker};
    use ironstar_database::Database;
    use ironstar_run::{DataSetId, Outcome};
    use ironstar_workflow::WORKFLOWS_MIGRATION_SQL;

    async fn runs(tables: Option<Tables>) -> Runs {
        let database = Database::in_memory().await.expect("a database");
        database
            .bring_up_to_date(&[EVENTS_MIGRATION_SQL, WORKFLOWS_MIGRATION_SQL])
            .await
            .expect("its table");
        write_into_log(&database, "years", 1).await;
        Runs {
            log: EventRepository::new(database.clone()),
            data: DataLog::new(database),
            tables,
            fit: None,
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

        /// The years 1900 to 1920, with invented counts.
        async fn with_years(&self) -> Tables {
            let tables = Tables::open(&self.0.join("tables"), Limits::default())
                .await
                .expect("tables");
            let column = |name: &str, values| NewColumn {
                name: name.into(),
                about: HashMap::new(),
                values,
            };
            let counts =
                |by: f64| Values::Decimal((0..21).map(|y| Some(f64::from(y) + by)).collect());
            let years = vec![
                column("year", Values::Whole((1900..=1920).collect())),
                column("hare", counts(1.0)),
                column("lynx", counts(2.0)),
            ];
            tables
                .create("years", HashMap::new(), years)
                .await
                .expect("a table");
            tables
        }

        /// A program that writes down each time it is asked, and brings these draws.
        fn worker(&self, draws: &[Draw]) -> Worker {
            use std::os::unix::fs::PermissionsExt;
            let at = |name| self.0.join(name);
            let rows = worker::stream(HashMap::new(), to_columns(draws)).expect("a stream");
            std::fs::write(at("rows"), rows).expect("written");
            let text = format!(
                "#!/bin/sh\nPATH='{}'\ncat > {}\necho asked >> {}\nexec cat {}\n",
                std::env::var("PATH").expect("a path"),
                at("sent").display(),
                at("asked").display(),
                at("rows").display()
            );
            std::fs::write(at("fit"), text).expect("written");
            let run = std::fs::Permissions::from_mode(0o700);
            std::fs::set_permissions(at("fit"), run).expect("a program");
            Worker { program: at("fit") }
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

    fn some_draws() -> Vec<Draw> {
        let places = (0..CHAINS).flat_map(|chain| (0..DRAWS).map(move |draw| (chain, draw)));
        places
            .map(|(chain, draw)| Draw {
                chain,
                draw,
                wrong_step: draw == 5,
                parameters: [1.5; PARAMETERS.len()],
            })
            .collect()
    }

    fn fit(until: u32) -> Input {
        Analysis {
            question: Question::Fit { until, seed: 1 },
            ..count(1)
        }
    }

    #[tokio::test]
    async fn a_fit_is_made_once_and_gets_only_the_years_it_may_see() {
        let folder = Folder::new("fit");
        let mut runs = runs(Some(folder.with_years().await)).await;
        runs.fit = Some(folder.worker(&some_draws()));
        let run = runs.request(fit(1916)).await.expect("asked for");
        // Start and the attempt. Then it is killed, before the end is in the log.
        for _ in 0..2 {
            runs.step(&run, &Memory::fresh()).await.expect("a step");
        }
        let (state, _) = to_the_end(&runs, &run, Memory::fresh()).await;
        let fitted = Answer::Fitted {
            draws: 4000,
            wrong_steps: 4,
        };
        assert_eq!(state, State::Ended(Outcome::Finished(fitted)));
        assert_eq!(folder.asked(), 1);
        let sent = std::fs::read(folder.0.join("sent")).expect("what was sent");
        let there = |year: u32| sent.windows(4).any(|w| w == year.to_le_bytes());
        assert!(there(1900) && there(1916) && !there(1917));

        // The same name for another question, as after an older copy of the log.
        let tables = runs.tables.as_ref().expect("tables");
        let other = kept(tables, &run, &fit(1915)).await;
        assert!(matches!(other, Err(Failure::NotKept)));
    }

    #[tokio::test]
    async fn what_is_no_fit_is_not_kept() {
        let folder = Folder::new("no-fit");
        let mut runs = runs(Some(folder.with_years().await)).await;
        let mut draws = some_draws();
        draws.pop();
        runs.fit = Some(folder.worker(&draws));
        for (until, why, asked) in [(1916, Failure::NoFit, 1), (1905, Failure::TooFewYears, 1)] {
            let run = runs.request(fit(until)).await.expect("asked for");
            let (state, memory) = to_the_end(&runs, &run, Memory::fresh()).await;
            assert_eq!(state, State::Ended(Outcome::Failed(why)));
            assert_eq!((memory.tried, folder.asked()), (1, asked));
        }
        let tables = runs.tables.as_ref().expect("tables");
        assert_eq!(tables.names().await.expect("names"), ["years"]);
    }

    fn count(version: u64) -> Input {
        Analysis {
            data: DataRef {
                data: DataSetId("years".into()),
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
        let runs = runs(Some(folder.with_years().await)).await;
        for steps_before in 0..=4 {
            let run = runs.request(count(1)).await.expect("asked for");
            let mut memory = Memory::fresh();
            for _ in 0..steps_before {
                memory = match runs.step(&run, &memory).await.expect("a step") {
                    Some(next) => next,
                    None => break,
                };
            }
            // Killed: what the workflow remembers may be gone too.
            let (state, _) = to_the_end(&runs, &run, Memory::fresh()).await;
            let counted = Outcome::Finished(Answer::Counted { rows: 21 });
            assert_eq!(state, State::Ended(counted), "{steps_before}");
            let written = runs.log.fetch_events_by_aggregate("Run", &run.0).await;
            assert_eq!(written.expect("the log").len(), 3, "{steps_before}");
        }
    }

    #[tokio::test]
    async fn what_cannot_be_read_is_tried_three_times() {
        let runs = runs(None).await;
        let run = runs.request(count(1)).await.expect("asked for");
        let (state, memory) = to_the_end(&runs, &run, Memory::fresh()).await;
        assert_eq!(state, State::Ended(Outcome::Failed(Failure::Unreadable)));
        assert_eq!(memory.tried, 3);
    }

    #[tokio::test]
    async fn a_run_that_is_stopped_before_it_began_does_nothing() {
        let runs = runs(None).await;
        let run = runs.request(count(1)).await.expect("asked for");
        runs.ask_cancel(&run).await.expect("asked to stop");
        let (state, memory) = to_the_end(&runs, &run, Memory::fresh()).await;
        assert_eq!(state, State::Ended(Outcome::Cancelled));
        assert_eq!(memory.tried, 0);
        let again = runs.ask_cancel(&run).await;
        assert!(matches!(
            again,
            Err(RunsError::Refused(RunRefusal::HasEnded))
        ));
    }

    #[tokio::test]
    async fn a_run_needs_data_that_may_be_used_and_belongs_to_whoever_asked() {
        let runs = runs(None).await;
        let unknown = runs.request(count(2)).await;
        assert!(matches!(
            unknown,
            Err(RunsError::Refused(RunRefusal::DataNotUsable(_)))
        ));
        let (ada, bob) = (
            runs.clone().of(Actor::person("ada")),
            runs.of(Actor::person("bob")),
        );
        let hers = ada.request(count(1)).await.expect("asked for");
        assert_eq!(ada.all().await.expect("hers").0.len(), 1);
        assert!(bob.all().await.expect("his").0.is_empty());
        let not_his = bob.ask_cancel(&hers).await;
        assert!(matches!(
            not_his,
            Err(RunsError::Refused(RunRefusal::NoSuchRun))
        ));
    }
}
