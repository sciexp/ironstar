//! QuerySession aggregate application layer.
//!
//! What a person asks of the tables.
//!
//! # Spawn-after-persist
//!
//! Unlike Todo (synchronous end-to-end), QuerySession uses the spawn-after-persist
//! pattern: after `QueryStarted` is persisted, the query is
//! spawned and completion/failure commands are issued back through the Decider.
//! See the `spawn` module for the async execution pattern.

mod handlers;
pub mod queries;
mod spawn;

pub use handlers::{end_interrupted_query, start_query};
pub use queries::{query_query_history, query_session_state};
pub use spawn::{QueryExecutionParams, RunningQuery, spawn_query_execution};
