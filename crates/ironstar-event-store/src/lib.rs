//! SQLite event store and SSE stream composition for ironstar.
//!
//! This crate provides event persistence via `SqliteEventRepository` implementing
//! fmodel-rust's `EventRepository` trait, and the stream of an open page, built from the log.

pub mod error;
pub mod event_store;
pub mod sse_stream;

pub use error::{EventStoreError, EventStoreErrorKind};
pub use event_store::{EVENTS_MIGRATION_SQL, GiveError, SqliteEventRepository, StoredEvent};
pub use sse_stream::{follow, notices};
