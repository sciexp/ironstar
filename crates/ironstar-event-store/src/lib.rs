//! The append-only event store of ironstar, in one table of its database.
//!
//! [`EventRepository::give`] loads a stream, folds it into the decider's state, decides the command and
//! appends the resulting events in a single write transaction. Only one write transaction is open at a
//! time, so commands are serialized and a caller has no version conflict to retry.
//!
//! [`EventRepository`] does not implement the trait of that name in fmodel-rust, whose `fetch_events`
//! and `save` are separate calls and leave room for another writer between them.

pub mod error;
pub mod event_store;

pub use error::{EventStoreError, EventStoreErrorKind};
pub use event_store::{
    Actor, COMMAND_IDS_MIGRATION_SQL, CameBy, EVENTS_MIGRATION_SQL, EventRepository, GiveError,
    NO_REPLACE_MIGRATION_SQL, Noted, Sent, StoredEvent, Unsaved, event_from,
};
