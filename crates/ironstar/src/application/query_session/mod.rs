//! QuerySession aggregate application layer.
//!
//! This module wires the QuerySession Decider to the SQLite event repository,
//! providing command handling for the analytics query lifecycle.
//!
//! # Command handling
//!
//! The `handle_query_session_command` function wires the Decider to the event
//! repository, creating an EventSourcedAggregate that processes commands and
//! persists events.
//!
//! # Spawn-after-persist
//!
//! Unlike Todo (synchronous end-to-end), QuerySession uses the spawn-after-persist
//! pattern: after `QueryStarted` is persisted, background DuckDB execution is
//! spawned and completion/failure commands are issued back through the Decider.
//! See the `spawn` module for the async execution pattern.

mod handlers;
pub mod queries;
mod spawn;

pub use handlers::{
    end_interrupted_query, handle_query_session_command, handle_query_session_command_with_spawn,
    handle_query_session_command_zenoh,
};
pub use queries::{query_query_history, query_session_state};
pub use spawn::{QueryExecutionParams, spawn_query_execution};
