//! What must be known about data before anyone uses them, and how files become a data set.
//!
//! Follows `spec/Ironstar/Data.lean`; `tests/data_cases.rs` in `ironstar-predator-prey`
//! compares the answers.

mod data_set;
mod description;
mod usable;

pub use data_set::{Cell, DataSet, Download, Refused, Shape, Unreadable, accept};
pub use description::{
    Column, Day, Description, InUnit, Kind, Lacking, Layout, Licence, Release, SourceFile,
    filled_in, is_checksum,
};
pub use usable::{Allow, DataRef, DataSetId, MayBeUsed, allow_decider, usable};
