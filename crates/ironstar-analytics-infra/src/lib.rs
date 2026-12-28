//! The tables that ironstar keeps, in Lance, queries on them, by DataFusion, and the program
//! that computes new ones, as a child process.
//!
//! These libraries are used here only; what goes in and out are types of this crate.

pub mod error;
pub mod tables;
pub mod worker;

pub use error::{AnalyticsInfraError, AnalyticsInfraErrorKind};
pub use tables::{Found, Limits, Named, NewColumn, Readable, Rows, Stored, Tables, Take, Values};
pub use worker::{Brought, Worker};
