//! Bringing in a dataset. A request for it is a run, with two conditions that look beyond its own
//! stream.

use crate::description::Description;
use crate::run::{Outcome, Run, RunCommand, RunEvent, RunId, RunRefusal, UsesData};
use crate::usable::{DataRef, DataSetId, MayBeUsed};
use serde::{Deserialize, Serialize};

/// What is asked for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ingest {
    pub data: DataSetId,
    pub description: Description,
    /// SHA-256 of the program that asks and reads the files, as 64 hexadecimal digits.
    pub read_by: String,
}

/// It makes data, and uses none.
impl UsesData for Ingest {
    const KIND: &'static str = "Ingestion";

    fn uses(&self) -> Vec<DataRef> {
        Vec::new()
    }
}

/// Why a dataset was not brought in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
pub enum NotIngested {
    /// The files have a fault, and this names it.
    #[error("{0}")]
    Refused(String),
    #[error("another version of the program has asked for it")]
    OtherProgram,
    #[error("its table or the event log could not be written; the server's log says why")]
    NotKept,
    #[error("the program ended in the middle of it again and again")]
    BrokenOff,
}

impl NotIngested {
    /// Whether another attempt can end in another way.
    #[must_use]
    pub fn again(&self) -> bool {
        match self {
            Self::NotKept => true,
            Self::Refused(_) | Self::OtherProgram | Self::BrokenOff => false,
        }
    }
}

pub type Ingestion = Run<Ingest, DataRef, NotIngested>;
pub type IngestionEvent = RunEvent<Ingest, DataRef, NotIngested>;
pub type IngestionCommand = RunCommand<Ingest, DataRef, NotIngested>;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum IngestionRefusal {
    #[error("the request {} for this dataset has no end yet", .0.0)]
    Another(RunId),
    #[error("this dataset version is not available, or it is not what was asked for")]
    OtherVersion,
    #[error(transparent)]
    Run(#[from] RunRefusal),
}

/// A request as the log has it.
#[derive(Clone, Debug, PartialEq)]
pub struct Requested {
    pub run: RunId,
    pub input: Ingest,
    pub state: Ingestion,
}

/// The part of the log on which a command about bringing in data is decided. It is read in the
/// transaction that saves what follows.
#[derive(Clone, Debug, Default)]
pub struct Books {
    /// In the order in which they were made.
    pub requests: Vec<Requested>,
    /// As [`crate::usable`] gives them.
    pub usable: Vec<(DataRef, MayBeUsed)>,
}

impl Books {
    #[must_use]
    pub fn new(
        happened: impl IntoIterator<Item = IngestionEvent>,
        usable: Vec<(DataRef, MayBeUsed)>,
    ) -> Self {
        let mut requests: Vec<Requested> = Vec::new();
        for event in happened {
            match &event {
                RunEvent::Requested { run, input } => requests.push(Requested {
                    run: run.clone(),
                    input: input.clone(),
                    state: Run::Absent.evolve(&event),
                }),
                RunEvent::Started { run }
                | RunEvent::CancelAsked { run }
                | RunEvent::Ended { run, .. } => {
                    if let Some(request) = requests.iter_mut().find(|r| r.run == *run) {
                        request.state = std::mem::take(&mut request.state).evolve(&event);
                    }
                }
            }
        }
        Self { requests, usable }
    }

    #[must_use]
    pub fn request(&self, run: &RunId) -> Option<&Requested> {
        self.requests.iter().find(|request| request.run == *run)
    }

    /// The rules of a run, and two conditions: one request at a time for each dataset, and no end
    /// with a version that is not what was asked for.
    ///
    /// # Errors
    ///
    /// When the command breaks one of them.
    pub fn decide(
        &self,
        command: &IngestionCommand,
    ) -> Result<Vec<IngestionEvent>, IngestionRefusal> {
        let (RunCommand::Request { run, .. }
        | RunCommand::Start { run }
        | RunCommand::AskCancel { run }
        | RunCommand::Finish { run, .. }) = command;
        let state = self
            .request(run)
            .map_or(&Run::Absent, |request| &request.state);
        match (command, state) {
            (RunCommand::Request { input, .. }, Run::Absent) => {
                let mut going_on = self.requests.iter().filter(|r| r.state.goes_on());
                if let Some(other) = going_on.find(|r| r.input.data == input.data) {
                    return Err(IngestionRefusal::Another(other.run.clone()));
                }
            }
            (
                RunCommand::Finish {
                    outcome: Outcome::Finished(version),
                    ..
                },
                Run::Running { input, .. },
            ) => {
                let is_it = |(name, what): &(DataRef, MayBeUsed)| {
                    name == version && what.description == input.description
                };
                if version.data != input.data || !self.usable.iter().any(is_it) {
                    return Err(IngestionRefusal::OtherVersion);
                }
            }
            _ => {}
        }
        Ok(state.decide(command, &[])?)
    }

    /// The newest version of a dataset, if a request of this program has finished with it. Then the
    /// program does not ask for the dataset at its start, as long as the table is there.
    #[must_use]
    pub fn settled(&self, data: &DataSetId, program: &str) -> Option<&(DataRef, MayBeUsed)> {
        let mut usable = self.usable.iter();
        let newest = usable.rfind(|(name, _)| name.data == *data)?;
        let finished = Run::Ended(Outcome::Finished(newest.0.clone()));
        let its = |r: &Requested| {
            r.input.data == *data && r.input.read_by == program && r.state == finished
        };
        self.requests.iter().any(its).then_some(newest)
    }
}
