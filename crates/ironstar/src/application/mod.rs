//! Application layer - command handlers, query handlers, projections.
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
//! │  Domain Layer          Infrastructure Layer                     │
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
//! - Enables local reasoning about pure functions in the domain layer
//!
//! # Commands
//!
//! Every command goes through [`give`](give::give): in one transaction it reads what was
//! written before, lets the area decide, and saves what follows; then it tells the open pages.
//!
//! # Query handler pattern
//!
//! Query handlers read from projections (optimized read models) rather
//! than reconstructing state from events:
//!
//! ```rust,ignore
//! pub async fn get_todo_list<S: HasProjectionStore>(
//!     services: &S,
//!     filter: TodoFilter,
//! ) -> Result<Vec<TodoItemView>, AppError> {
//!     // Read from projection (async - infrastructure I/O)
//!     services.projection_store().query_todos(filter).await
//! }
//! ```
//!
//! # What belongs here
//!
//! - Command handlers that orchestrate domain operations
//! - Query handlers that read from projections
//! - Projection updaters that subscribe to events and update read models
//! - Application-level error types that map domain/infrastructure errors
//!
//! # What does NOT belong here
//!
//! - Domain logic (belongs in [`crate::domain`])
//! - Database queries or HTTP calls (belongs in [`crate::infrastructure`])
//! - HTTP routing or request parsing (belongs in [`crate::presentation`])
//! - Async primitives in domain types (domain must remain sync)

pub mod catalog;
pub mod data;
pub mod error;
pub mod give;
pub mod people;
pub mod query_session;
pub mod runs;
pub mod todo;
pub mod workspace;

pub use catalog::{query_catalog_metadata, query_catalog_state};
pub use error::{AggregateError, CommandPipelineError};
pub use give::{Command, give};
pub use people::People;
pub use query_session::{
    QueryExecutionParams, query_query_history, query_session_state, spawn_query_execution,
    start_query,
};
pub use todo::{query_all_todos, query_todo_state};
pub use workspace::{
    query_dashboard_layout, query_saved_query_list, query_user_preferences,
    query_visible_workspaces, query_workspace_list,
};
