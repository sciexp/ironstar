//! Domain error types for the UserPreferences aggregate.
//!
//! Error types represent business rule violations in the user preferences
//! lifecycle. Infrastructure failures belong in the application layer.

use std::fmt;

/// Domain error for the UserPreferences aggregate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserPreferencesError {
    kind: UserPreferencesErrorKind,
}

/// Error variants for the UserPreferences decider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UserPreferencesErrorKind {
    /// Preferences not yet initialized (must initialize first).
    NotInitialized,
}

impl UserPreferencesError {
    /// Creates a new error.
    pub fn new(kind: UserPreferencesErrorKind) -> Self {
        Self { kind }
    }

    /// Returns a reference to the error kind.
    pub fn kind(&self) -> &UserPreferencesErrorKind {
        &self.kind
    }

    pub fn not_initialized() -> Self {
        Self::new(UserPreferencesErrorKind::NotInitialized)
    }
}

impl fmt::Display for UserPreferencesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            UserPreferencesErrorKind::NotInitialized => {
                write!(f, "user preferences not initialized")
            }
        }
    }
}

impl std::error::Error for UserPreferencesError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_display_messages() {
        assert_eq!(
            UserPreferencesError::not_initialized().to_string(),
            "user preferences not initialized"
        );
    }

    #[test]
    fn error_kind_accessible() {
        let err = UserPreferencesError::not_initialized();
        assert_eq!(err.kind(), &UserPreferencesErrorKind::NotInitialized);
    }
}
