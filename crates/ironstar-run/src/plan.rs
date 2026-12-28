//! What the workflow of a run does next.

use crate::run::{Outcome, Run};
use serde::{Deserialize, Serialize};

/// What one attempt came to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Attempted<T, F> {
    Made(T),
    Failed(F),
    TimedOut,
}

/// What an application says about its runs. `Made` is what a worker brings, `Table` the same
/// once it is checked. The run ends with `Result`.
pub trait Plan {
    type Input: Clone;
    type Made;
    type Table;
    type Result: Clone;
    type Failure: Clone;

    /// How many attempts may follow the first.
    fn retries(&self) -> u32;
    /// Whether to try again after this failure, as long as attempts are left.
    fn again(&self, failure: &Self::Failure) -> bool;
    /// The failure that stands for "too slow".
    fn timeout(&self) -> Self::Failure;
    /// Checks what the worker brought. What is refused here is never kept.
    ///
    /// # Errors
    ///
    /// When it cannot be used.
    fn check(&self, input: &Self::Input, made: Self::Made) -> Result<Self::Table, Self::Failure>;
    /// Always possible: what could prevent it is found by `check`.
    fn conclude(&self, input: &Self::Input, table: &Self::Table) -> Self::Result;

    /// What to do next, from the run as the log has it now and from what the workflow
    /// remembers. The run is read again before every step, so a cancel is seen, and a step
    /// that was done before a kill is not done twice.
    fn next(
        &self,
        carried: &Carried<Self::Result, Self::Failure>,
        run: &Run<Self::Input, Self::Result, Self::Failure>,
    ) -> Step<Self::Input, Self::Result, Self::Failure> {
        let (input, asked) = match run {
            Run::Absent | Run::Ended(_) => return Step::Done,
            Run::Waiting { .. } => return Step::Start,
            Run::Running {
                input,
                cancel_asked,
            } => (input, *cancel_asked),
        };
        let left = (self.retries() + 1).saturating_sub(carried.tried);
        let not_made = |failure: Self::Failure| {
            if asked {
                Some(Outcome::Canceled)
            } else if self.again(&failure) && left != 0 {
                None
            } else {
                Some(Outcome::Failed(failure))
            }
        };
        let ends = match &carried.last {
            // A cancel that was asked for before the run began ends it without any work.
            None => asked.then_some(Outcome::Canceled),
            // A table that was made counts, also when a cancel was asked for meanwhile.
            Some(Attempted::Made(result)) => Some(Outcome::Finished(result.clone())),
            Some(Attempted::Failed(failure)) => not_made(failure.clone()),
            Some(Attempted::TimedOut) => not_made(self.timeout()),
        };
        match ends {
            Some(outcome) => Step::Finish(outcome),
            None => Step::Work {
                input: input.clone(),
                attempt: carried.tried + 1,
            },
        }
    }

    /// What an attempt comes to. Rows that do not pass the check are a failed attempt.
    fn concluded(
        &self,
        input: &Self::Input,
        answer: Attempted<Self::Made, Self::Failure>,
    ) -> Attempted<Self::Result, Self::Failure> {
        match answer {
            Attempted::Made(rows) => match self.check(input, rows) {
                Ok(table) => Attempted::Made(self.conclude(input, &table)),
                Err(failure) => Attempted::Failed(failure),
            },
            Attempted::Failed(failure) => Attempted::Failed(failure),
            Attempted::TimedOut => Attempted::TimedOut,
        }
    }
}

impl<I: Clone, T, F> Run<I, T, F> {
    /// What is left to do for a run whose workflow goes on no more. duroxide gives one up whose
    /// step brought the program down again and again. A run that only waited is begun first,
    /// since only a run that has begun can end.
    #[must_use]
    pub fn broken_off(&self, failure: F) -> Step<I, T, F> {
        match self {
            Self::Absent | Self::Ended(_) => Step::Done,
            Self::Waiting { .. } => Step::Start,
            Self::Running {
                cancel_asked: true, ..
            } => Step::Finish(Outcome::Canceled),
            Self::Running { .. } => Step::Finish(Outcome::Failed(failure)),
        }
    }
}

/// What the workflow itself remembers. It is saved with the workflow, so it is
/// still known after the program was killed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Carried<T, F> {
    pub tried: u32,
    pub last: Option<Attempted<T, F>>,
}

impl<T, F> Carried<T, F> {
    #[must_use]
    pub fn fresh() -> Self {
        Self {
            tried: 0,
            last: None,
        }
    }

    #[must_use]
    pub fn after(&self, attempted: Attempted<T, F>) -> Self {
        Self {
            tried: self.tried + 1,
            last: Some(attempted),
        }
    }
}

/// One step of a workflow.
#[derive(Clone, Debug, PartialEq)]
pub enum Step<I, T, F> {
    Start,
    Work { input: I, attempt: u32 },
    Finish(Outcome<T, F>),
    Done,
}
