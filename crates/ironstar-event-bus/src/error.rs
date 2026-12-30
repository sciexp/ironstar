//! Event bus error types.
//!
//! Crate-specific errors for event bus operations.
//! The binary crate's `InfrastructureError` provides `From<EventBusError>`
//! for unified error handling at the composition root.

use std::fmt;

use ironstar_core::ErrorCode;

/// Event bus errors from Zenoh publish/subscribe operations.
#[derive(Debug)]
pub struct EventBusError {
    kind: EventBusErrorKind,
}

/// Specific event bus failure kinds.
#[derive(Debug)]
pub enum EventBusErrorKind {
    /// Event bus operation failed (zenoh error).
    EventBus(String),
    /// JSON serialization failed.
    Serialization(serde_json::Error),
}

impl EventBusError {
    /// Create a new event bus error.
    #[must_use]
    pub fn new(kind: EventBusErrorKind) -> Self {
        Self { kind }
    }

    /// Create an event bus error from a message.
    #[must_use]
    pub fn event_bus(message: impl Into<String>) -> Self {
        Self::new(EventBusErrorKind::EventBus(message.into()))
    }

    /// Get the specific error kind.
    #[must_use]
    pub fn kind(&self) -> &EventBusErrorKind {
        &self.kind
    }

    /// Map to HTTP-compatible error code.
    #[must_use]
    pub fn error_code(&self) -> ErrorCode {
        match &self.kind {
            EventBusErrorKind::EventBus(_) => ErrorCode::ServiceUnavailable,
            EventBusErrorKind::Serialization(_) => ErrorCode::InternalError,
        }
    }
}

impl fmt::Display for EventBusError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            EventBusErrorKind::EventBus(msg) => write!(f, "event bus error: {msg}"),
            EventBusErrorKind::Serialization(e) => {
                write!(f, "event bus serialization error: {e}")
            }
        }
    }
}

impl std::error::Error for EventBusError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.kind {
            EventBusErrorKind::Serialization(e) => Some(e),
            _ => None,
        }
    }
}

impl From<serde_json::Error> for EventBusError {
    fn from(e: serde_json::Error) -> Self {
        Self::new(EventBusErrorKind::Serialization(e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_code_mapping() {
        assert_eq!(
            EventBusError::event_bus("test").error_code(),
            ErrorCode::ServiceUnavailable
        );
    }

    #[test]
    fn display_formatting() {
        let err = EventBusError::event_bus("zenoh connection failed");
        assert_eq!(err.to_string(), "event bus error: zenoh connection failed");
    }
}
