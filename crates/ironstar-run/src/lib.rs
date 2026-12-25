//! What must be known about data before anyone uses them, how files become a data set, and how
//! a computation goes from its request to its end.
//!
//! Follows `Data.lean`, `Run.lean`, `Workflow.lean` and `Path.lean` in `spec/Ironstar`.
//! `tests/run_cases.rs`, and `tests/data_cases.rs` in `ironstar-predator-prey`, compare the
//! answers.

mod data_set;
mod description;
mod plan;
mod run;
mod usable;

pub use data_set::{Cell, DataSet, Download, Refused, Shape, Unreadable, accept};
pub use description::{
    Column, Day, Description, InUnit, Kind, Lacking, Layout, Licence, Release, SourceFile,
    filled_in, is_checksum,
};
pub use plan::{Attempted, Carried, Plan, Step};
pub use run::{
    Analysis, Outcome, Run, RunCommand, RunDecider, RunEvent, RunId, RunRefusal, UsesData,
    run_decider,
};
pub use usable::{Allow, DataRef, DataSetId, MayBeUsed, allow_decider, usable};
