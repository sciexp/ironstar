//! Event store error types.
//!
//! Crate-specific errors for event persistence operations.
//! The binary crate's `InfrastructureError` provides `From<EventStoreError>`
//! for unified error handling at the composition root.

use std::fmt;
use uuid::Uuid;

use ironstar_core::ErrorCode;
use ironstar_database::DatabaseError;

/// Event store errors from persistence operations with UUID tracking.
#[derive(Debug)]
pub struct EventStoreError {
    id: Uuid,
    kind: EventStoreErrorKind,
}

/// Specific event store failure kinds.
#[derive(Debug)]
pub enum EventStoreErrorKind {
    /// The database refused or failed.
    Database(DatabaseError),
    /// Database operation failed (message-based).
    DatabaseMessage(String),
    /// JSON serialization/deserialization failed.
    Serialization(serde_json::Error),
    /// An event has a form that this program does not know.
    UnknownForm { form: i64, known: i64 },
}

impl EventStoreError {
    /// Create a new event store error with a UUID of its own.
    #[must_use]
    pub fn new(kind: EventStoreErrorKind) -> Self {
        Self {
            id: Uuid::new_v4(),
            kind,
        }
    }

    /// Get the unique error ID for tracing correlation.
    #[must_use]
    pub fn error_id(&self) -> Uuid {
        self.id
    }

    /// Get the specific error kind.
    #[must_use]
    pub fn kind(&self) -> &EventStoreErrorKind {
        &self.kind
    }

    /// Map to HTTP-compatible error code.
    #[must_use]
    pub fn error_code(&self) -> ErrorCode {
        match &self.kind {
            EventStoreErrorKind::Database(_) | EventStoreErrorKind::DatabaseMessage(_) => {
                ErrorCode::DatabaseError
            }
            EventStoreErrorKind::Serialization(_) | EventStoreErrorKind::UnknownForm { .. } => {
                ErrorCode::InternalError
            }
        }
    }

    /// Create a database error with a message.
    #[must_use]
    pub fn database(message: impl Into<String>) -> Self {
        Self::new(EventStoreErrorKind::DatabaseMessage(message.into()))
    }
}

impl fmt::Display for EventStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            EventStoreErrorKind::Database(e) => write!(f, "event store database error: {e}"),
            EventStoreErrorKind::DatabaseMessage(msg) => {
                write!(f, "event store database error: {msg}")
            }
            EventStoreErrorKind::Serialization(e) => {
                write!(f, "event store serialization error: {e}")
            }
            EventStoreErrorKind::UnknownForm { form, known } => write!(
                f,
                "an event has the form {form}, and this program knows only {known}: is it an older release?"
            ),
        }
    }
}

impl std::error::Error for EventStoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.kind {
            EventStoreErrorKind::Database(e) => Some(e),
            EventStoreErrorKind::Serialization(e) => Some(e),
            _ => None,
        }
    }
}

impl From<DatabaseError> for EventStoreError {
    fn from(e: DatabaseError) -> Self {
        Self::new(EventStoreErrorKind::Database(e))
    }
}

impl From<serde_json::Error> for EventStoreError {
    fn from(e: serde_json::Error) -> Self {
        Self::new(EventStoreErrorKind::Serialization(e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_has_unique_id() {
        let err1 = EventStoreError::database("connection lost");
        let err2 = EventStoreError::database("connection lost");
        assert_ne!(err1.error_id(), err2.error_id());
    }

    #[test]
    fn error_code_mapping() {
        assert_eq!(
            EventStoreError::database("test").error_code(),
            ErrorCode::DatabaseError
        );
    }
}
