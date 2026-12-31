//! One computation that somebody asked for, from the request to its end.

use crate::usable::DataRef;
use ironstar_core::{Decider, DeciderType, EventType, Identifier, IsFinal};
use serde::{Deserialize, Serialize};

/// Which data a computation uses. One on simulated series uses none.
pub trait UsesData {
    /// The kind of the streams in the log that a run with this input has.
    const KIND: &'static str = "Run";

    fn uses(&self) -> Vec<DataRef>;
}

/// A question put to one version of one data set. There is no analysis without one.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Analysis<Question> {
    pub data: DataRef,
    pub question: Question,
}

impl<Question> UsesData for Analysis<Question> {
    fn uses(&self) -> Vec<DataRef> {
        vec![self.data.clone()]
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RunId(pub String);

/// How a run can end. `T` is what it came to, `F` says what kind of thing went wrong.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome<T, F> {
    Finished(T),
    Failed(F),
    Canceled,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum RunEvent<I, T, F> {
    Requested {
        run: RunId,
        input: I,
    },
    Started {
        run: RunId,
    },
    /// Somebody wants it stopped. The run goes on until the workflow answers.
    CancelAsked {
        run: RunId,
    },
    Ended {
        run: RunId,
        outcome: Outcome<T, F>,
    },
}

/// `Request` and `AskCancel` come from a page. `Start` and `Finish` come only from the
/// workflow.
#[derive(Clone, Debug, PartialEq)]
pub enum RunCommand<I, T, F> {
    Request { run: RunId, input: I },
    Start { run: RunId },
    AskCancel { run: RunId },
    Finish { run: RunId, outcome: Outcome<T, F> },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Run<I, T, F> {
    #[default]
    Absent,
    Waiting {
        input: I,
        cancel_asked: bool,
    },
    Running {
        input: I,
        cancel_asked: bool,
    },
    Ended(Outcome<T, F>),
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RunRefusal {
    /// These versions are not in the log as usable.
    #[error("these data are not available: {}", names(.0))]
    DataNotUsable(Vec<DataRef>),
    #[error("there is no such run")]
    NoSuchRun,
    #[error("there is a run of this name already")]
    ExistsAlready,
    #[error("the run has not started")]
    NotStarted,
    #[error("the run has ended")]
    HasEnded,
    #[error("nobody has asked to stop the run")]
    NotAskedToCancel,
}

fn names(data: &[DataRef]) -> String {
    data.iter()
        .map(|d| format!("{}, version {}", d.data.0, d.version))
        .collect::<Vec<_>>()
        .join("; ")
}

pub type RunDecider<'a, I, T, F> =
    Decider<'a, RunCommand<I, T, F>, Run<I, T, F>, RunEvent<I, T, F>, RunRefusal>;

/// `usable` is what the log lets be used when the run is asked for. Only a request looks at
/// it.
#[must_use]
pub fn run_decider<'a, I, T, F>(usable: Vec<DataRef>) -> RunDecider<'a, I, T, F>
where
    I: UsesData + Clone + 'a,
    T: Clone + PartialEq + 'a,
    F: Clone + PartialEq + 'a,
{
    Decider {
        decide: Box::new(move |command, run| run.decide(command, &usable)),
        evolve: Box::new(|run, event| run.clone().evolve(event)),
        initial_state: Box::new(|| Run::Absent),
    }
}

impl<I: Clone, T: Clone, F: Clone> Run<I, T, F> {
    /// An event that does not fit leaves the run as it was. So the first end counts, and a later one
    /// does not.
    #[must_use]
    pub fn evolve(self, event: &RunEvent<I, T, F>) -> Self {
        match (self, event) {
            (Self::Absent, RunEvent::Requested { input, .. }) => Self::Waiting {
                input: input.clone(),
                cancel_asked: false,
            },
            (
                Self::Waiting {
                    input,
                    cancel_asked,
                },
                RunEvent::Started { .. },
            ) => Self::Running {
                input,
                cancel_asked,
            },
            (Self::Waiting { input, .. }, RunEvent::CancelAsked { .. }) => Self::Waiting {
                input,
                cancel_asked: true,
            },
            (Self::Running { input, .. }, RunEvent::CancelAsked { .. }) => Self::Running {
                input,
                cancel_asked: true,
            },
            (Self::Running { .. }, RunEvent::Ended { outcome, .. }) => Self::Ended(outcome.clone()),
            (run, _) => run,
        }
    }

    /// # Errors
    ///
    /// When the command does not fit the run as it is.
    pub fn decide(
        &self,
        command: &RunCommand<I, T, F>,
        usable: &[DataRef],
    ) -> Result<Vec<RunEvent<I, T, F>>, RunRefusal>
    where
        I: UsesData,
        T: PartialEq,
        F: PartialEq,
    {
        use RunCommand::{AskCancel, Finish, Request, Start};
        match (command, self) {
            (Request { run, input }, Self::Absent) => {
                let mut unknown = input.uses();
                unknown.retain(|data| !usable.contains(data));
                if !unknown.is_empty() {
                    return Err(RunRefusal::DataNotUsable(unknown));
                }
                Ok(vec![RunEvent::Requested {
                    run: run.clone(),
                    input: input.clone(),
                }])
            }
            (Request { .. }, _) => Err(RunRefusal::ExistsAlready),
            (_, Self::Absent) => Err(RunRefusal::NoSuchRun),
            (Start { run }, Self::Waiting { .. }) => {
                Ok(vec![RunEvent::Started { run: run.clone() }])
            }
            (Start { .. }, Self::Running { .. }) => Ok(vec![]),
            (
                AskCancel { run },
                Self::Waiting { cancel_asked, .. } | Self::Running { cancel_asked, .. },
            ) => Ok(if *cancel_asked {
                vec![]
            } else {
                vec![RunEvent::CancelAsked { run: run.clone() }]
            }),
            (Finish { .. }, Self::Waiting { .. }) => Err(RunRefusal::NotStarted),
            (
                Finish {
                    outcome: Outcome::Canceled,
                    ..
                },
                Self::Running {
                    cancel_asked: false,
                    ..
                },
            ) => Err(RunRefusal::NotAskedToCancel),
            (Finish { run, outcome }, Self::Running { .. }) => Ok(vec![RunEvent::Ended {
                run: run.clone(),
                outcome: outcome.clone(),
            }]),
            // The same end again is a success, another end is refused.
            (Finish { outcome, .. }, Self::Ended(first)) if outcome == first => Ok(vec![]),
            (_, Self::Ended(_)) => Err(RunRefusal::HasEnded),
        }
    }

    /// Whether the workflow still has something to do.
    #[must_use]
    pub fn goes_on(&self) -> bool {
        matches!(self, Self::Waiting { .. } | Self::Running { .. })
    }
}

impl<I, T, F> Identifier for RunCommand<I, T, F> {
    fn identifier(&self) -> String {
        let (Self::Request { run, .. }
        | Self::Start { run }
        | Self::AskCancel { run }
        | Self::Finish { run, .. }) = self;
        run.0.clone()
    }
}

impl<I, T, F> Identifier for RunEvent<I, T, F> {
    fn identifier(&self) -> String {
        let (Self::Requested { run, .. }
        | Self::Started { run }
        | Self::CancelAsked { run }
        | Self::Ended { run, .. }) = self;
        run.0.clone()
    }
}

impl<I: UsesData, T, F> DeciderType for RunCommand<I, T, F> {
    fn decider_type(&self) -> String {
        I::KIND.to_owned()
    }
}

impl<I: UsesData, T, F> DeciderType for RunEvent<I, T, F> {
    fn decider_type(&self) -> String {
        I::KIND.to_owned()
    }
}

impl<I, T, F> EventType for RunEvent<I, T, F> {
    fn event_type(&self) -> String {
        match self {
            Self::Requested { .. } => "Requested",
            Self::Started { .. } => "Started",
            Self::CancelAsked { .. } => "CancelAsked",
            Self::Ended { .. } => "Ended",
        }
        .to_owned()
    }
}

/// A run ends its stream with its own end, and with nothing else.
impl<I, T, F> IsFinal for RunEvent<I, T, F> {
    fn is_final(&self) -> bool {
        matches!(self, Self::Ended { .. })
    }
}
