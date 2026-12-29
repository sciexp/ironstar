//! What must be known about data before anyone uses them, how files become a data set, and how
//! a computation goes from its request to its end.
//!
//! Follows `Data.lean`, `Run.lean`, `Path.lean` and `Ingestion.lean` in `spec/Ironstar`, and of
//! `Workflow.lean` what an attempt comes to and what follows from it.
//! `tests/run_cases.rs` and `tests/data_cases.rs` compare the answers, and for `Ingestion.lean` a test
//! in `ironstar`, which has the log that its rules need.

mod data_set;
mod description;
mod ingestion;
mod plan;
mod run;
mod usable;

pub use data_set::{Cell, DataSet, Download, Refused, Shape, Unreadable, accept};
pub use description::{
    Column, Day, Description, InUnit, Kind, Lacking, Layout, License, Release, SourceFile,
    filled_in, is_checksum,
};
pub use ingestion::{
    Books, Ingest, Ingestion, IngestionCommand, IngestionEvent, IngestionRefusal, NotIngested,
    Requested,
};
pub use plan::{Attempted, Carried, Plan, Step};
pub use run::{
    Analysis, Outcome, Run, RunCommand, RunDecider, RunEvent, RunId, RunRefusal, UsesData,
    run_decider,
};
pub use usable::{
    Allow, AllowRefusal, DataRef, DataSetId, MayBeUsed, TableRef, allow_decider, usable,
};
