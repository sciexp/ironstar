//! Domain error types for the Session aggregate.
//!
//! Error types in the domain layer represent business rule violations, not
//! infrastructure failures. They are pure data (no side effects) and should
//! be informative enough for the presentation layer to render user-friendly
//! messages.
//!
//! # Design principles
//!
//! - **Specific over generic**: Each aggregate has its own error enum rather
//!   than a catch-all `DomainError`, so that a `match` on it can be exhaustive.
//! - **No infrastructure concerns**: Infrastructure failures, such as those of the
//!   database or the network, belong in the application or infrastructure layer.

use std::fmt;

/// Domain error for the Session aggregate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionError {
    kind: SessionErrorKind,
}

/// Error variants for the Session decider.
///
/// These represent precondition failures when processing commands.
/// Each variant maps to a specific business rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionErrorKind {
    /// Session already exists in an active state.
    AlreadyActive,

    /// There is no active session to perform the operation on.
    NoActiveSession,

    /// Session has expired and cannot be operated on.
    SessionExpired,

    /// Session has been invalidated and cannot be operated on.
    SessionInvalidated,
}

impl SessionError {
    /// Creates a new `SessionError`.
    pub fn new(kind: SessionErrorKind) -> Self {
        Self { kind }
    }

    /// Returns a reference to the error kind.
    pub fn kind(&self) -> &SessionErrorKind {
        &self.kind
    }

    // Convenience constructors for common error variants

    /// Creates an `AlreadyActive` error.
    pub fn already_active() -> Self {
        Self::new(SessionErrorKind::AlreadyActive)
    }

    /// Creates a `NoActiveSession` error.
    pub fn no_active_session() -> Self {
        Self::new(SessionErrorKind::NoActiveSession)
    }

    /// Creates a `SessionExpired` error.
    pub fn session_expired() -> Self {
        Self::new(SessionErrorKind::SessionExpired)
    }

    /// Creates a `SessionInvalidated` error.
    pub fn session_invalidated() -> Self {
        Self::new(SessionErrorKind::SessionInvalidated)
    }
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            SessionErrorKind::AlreadyActive => {
                write!(f, "session is already active")
            }
            SessionErrorKind::NoActiveSession => {
                write!(f, "no active session exists")
            }
            SessionErrorKind::SessionExpired => {
                write!(f, "session has expired")
            }
            SessionErrorKind::SessionInvalidated => {
                write!(f, "session has been invalidated")
            }
        }
    }
}

impl std::error::Error for SessionError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_display_messages() {
        assert_eq!(
            SessionError::already_active().to_string(),
            "session is already active"
        );
        assert_eq!(
            SessionError::no_active_session().to_string(),
            "no active session exists"
        );
        assert_eq!(
            SessionError::session_expired().to_string(),
            "session has expired"
        );
        assert_eq!(
            SessionError::session_invalidated().to_string(),
            "session has been invalidated"
        );
    }

    #[test]
    fn error_kind_accessible() {
        let err = SessionError::session_expired();
        assert_eq!(err.kind(), &SessionErrorKind::SessionExpired);
    }

    #[test]
    fn errors_with_same_kind_are_equal() {
        let err1 = SessionError::no_active_session();
        let err2 = SessionError::no_active_session();
        assert_eq!(err1, err2);
    }

    #[test]
    fn errors_with_different_kinds_are_not_equal() {
        let err1 = SessionError::already_active();
        let err2 = SessionError::session_expired();
        assert_ne!(err1, err2);
    }
}
