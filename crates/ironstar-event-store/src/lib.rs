//! Event store and SSE stream composition for ironstar.
//!
//! This crate provides event persistence via `EventRepository` implementing
//! fmodel-rust's `EventRepository` trait, and the stream of an open page, built from the log.

pub mod error;
pub mod event_store;
pub mod sse_stream;

pub use error::{EventStoreError, EventStoreErrorKind};
pub use event_store::{
    Actor, CameBy, EVENTS_MIGRATION_SQL, EventRepository, GiveError, Noted, StoredEvent, Unsaved,
};
pub use sse_stream::{follow, notices};
