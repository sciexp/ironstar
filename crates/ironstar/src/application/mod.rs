//! Application layer - command handlers and query handlers.
//!
//! This layer orchestrates interactions between the pure domain logic and
//! effectful infrastructure services. It is the **effect boundary** where
//! async I/O meets sync computation.
//!
//! # Async/sync boundary
//!
//! The application layer is where asynchronous infrastructure calls
//! (database reads, event publishing) wrap synchronous
//! domain logic (aggregate decisions, state transitions, validations).
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────────────┐
//! │  Presentation Layer (async HTTP handlers)                       │
//! │      │                                                          │
//! │      ▼                                                          │
//! │  ┌─────────────────────────────────────────────────────────────┐│
//! │  │  Application Layer (async orchestration)                    ││
//! │  │      │                                                      ││
//! │  │      ├── Load state from infrastructure (async)             ││
//! │  │      ├── Call domain logic (SYNC - pure functions)          ││
//! │  │      └── Persist results via infrastructure (async)         ││
//! │  └─────────────────────────────────────────────────────────────┘│
//! │      │                     │                                    │
//! │      ▼                     ▼                                    │
//! │  Domain crates         Infrastructure                           │
//! │  (sync, pure)          (async, effectful)                       │
//! └─────────────────────────────────────────────────────────────────┘
//! ```
//!
//! # Design principle
//!
//! Functions in this module are `async` because they coordinate I/O, but
//! the core business logic they invoke is synchronous. This separation:
//!
//! - Keeps domain logic testable without async runtimes or mocks
//! - Makes effects explicit in type signatures (`async fn` = performs I/O)
//! - Enables local reasoning about pure functions in the domain crates
//!
//! # Commands
//!
//! Every command goes through [`give`](give::give): in one transaction it reads what was
//! written before, lets the area decide, and saves what follows; then it tells the open pages.
//!
//! # Query handler pattern
//!
//! Each query reads the events from the log and computes the state from them, as
//! [`query_all_todos`] does through a view. The state is computed anew each time, and not stored.
//!
//! # What belongs here
//!
//! - Command handlers that orchestrate domain operations
//! - Query handlers that compute state from events
//! - Application-level error types that map domain/infrastructure errors
//!
//! # What does NOT belong here
//!
//! - Domain logic (belongs in the crate of its area, such as [`ironstar_todo`])
//! - Access to the database or to the files of the tables (belongs in the crates for them, such
//!   as [`ironstar_event_store`] and [`ironstar_analytics_infra`])
//! - HTTP routing or request parsing (belongs in [`crate::presentation`])
//! - Async primitives in domain types (domain must remain sync)

pub mod algae_pairs;
pub mod catalog;
mod checksum;
pub mod chemostat;
pub mod data;
pub mod disturbances;
pub mod error;
pub mod give;
pub mod ingestion;
pub mod query_session;
pub mod runs;
pub mod todo;
pub mod workflows;
pub mod workspace;

use checksum::checksum_of;

pub use catalog::{query_catalog_metadata, query_catalog_state};
pub use error::{AggregateError, CommandPipelineError};
pub use give::{Command, Given, came_before, give, given};
pub use query_session::{
    QueryExecutionParams, query_query_history, query_session_state, spawn_query_execution,
    start_query,
};
pub use todo::{query_all_todos, query_todo_state};
pub use workspace::{
    query_dashboard_layout, query_saved_query_list, query_user_preferences,
    query_visible_workspaces, query_workspace_list,
};
