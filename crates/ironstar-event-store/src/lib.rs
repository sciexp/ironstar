//! The log of ironstar.
//!
//! This crate provides event persistence via `EventRepository` implementing
//! fmodel-rust's `EventRepository` trait.

pub mod error;
pub mod event_store;

pub use error::{EventStoreError, EventStoreErrorKind};
pub use event_store::{
    Actor, CameBy, EVENTS_MIGRATION_SQL, EventRepository, GiveError, Noted, StoredEvent, Unsaved,
    event_from,
};
