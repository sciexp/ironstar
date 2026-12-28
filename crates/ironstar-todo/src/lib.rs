//! Todo domain implementation using fmodel-rust Decider pattern.
//!
//! The Todo decider is a pure function that embodies the state machine
//! for managing todo item lifecycles. It implements the patterns from
//! `spec/Ironstar/Todo.lean`.
//!
//! # State Machine
//!
//! ```text
//!                    ┌──────────┐
//!     Create ───────►│  Active  │◄────────┐
//!                    └────┬─────┘         │
//!                         │               │
//!                    Complete        Uncomplete
//!                         │               │
//!                         ▼               │
//!                    ┌──────────┐         │
//!                    │Completed │─────────┘
//!                    └────┬─────┘
//!                         │
//!                      Delete (also from Active)
//!                         │
//!                         ▼
//!                    ┌──────────┐
//!                    │ Deleted  │ (terminal)
//!                    └──────────┘
//! ```
//!
//! - `Active`: Initial state, can be completed or deleted
//! - `Completed`: Marked done, can be uncompleted or deleted
//! - `Deleted`: Terminal state, no further operations allowed
//!
//! `UpdateText` changes the text of a todo that is not deleted. `Clear` deletes a completed
//! one, and does nothing to an active or deleted one.
//!
//! # Idempotency
//!
//! Operations that would result in the same state return `Ok(vec![])`:
//! - Complete when already Completed
//! - Uncomplete when already Active
//! - Delete when already Deleted

pub mod commands;
pub mod decider;
pub mod errors;
pub mod events;
pub mod state;
pub mod values;
pub mod view;

// Re-export public types for ergonomic imports
pub use commands::TodoCommand;
pub use decider::{TodoDecider, todo_decider};
pub use errors::{TodoError, TodoErrorKind};
pub use events::TodoEvent;
pub use state::{TodoState, TodoStatus};
pub use values::{TODO_TEXT_MAX_LENGTH, TodoId, TodoText};
pub use view::{TodoItemView, TodoView, TodoViewState, todo_view};
