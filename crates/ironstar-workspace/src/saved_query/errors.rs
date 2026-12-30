//! Domain error types for the SavedQuery aggregate.
//!
//! Error types represent business rule violations in the saved query
//! lifecycle. Infrastructure failures belong in the application layer.

use std::fmt;

/// Domain error for the SavedQuery aggregate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedQueryError {
    kind: SavedQueryErrorKind,
}

/// Error variants for the SavedQuery decider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SavedQueryErrorKind {
    /// A saved query already exists with this ID.
    AlreadyExists,

    /// There is no saved query with this ID.
    NotFound,
}

impl SavedQueryError {
    /// Creates a new error.
    pub fn new(kind: SavedQueryErrorKind) -> Self {
        Self { kind }
    }

    /// Returns a reference to the error kind.
    pub fn kind(&self) -> &SavedQueryErrorKind {
        &self.kind
    }

    pub fn already_exists() -> Self {
        Self::new(SavedQueryErrorKind::AlreadyExists)
    }

    pub fn not_found() -> Self {
        Self::new(SavedQueryErrorKind::NotFound)
    }
}

impl fmt::Display for SavedQueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            SavedQueryErrorKind::AlreadyExists => {
                write!(f, "saved query already exists")
            }
            SavedQueryErrorKind::NotFound => {
                write!(f, "saved query not found")
            }
        }
    }
}

impl std::error::Error for SavedQueryError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_display_messages() {
        assert_eq!(
            SavedQueryError::already_exists().to_string(),
            "saved query already exists"
        );
        assert_eq!(
            SavedQueryError::not_found().to_string(),
            "saved query not found"
        );
    }

    #[test]
    fn error_kind_accessible() {
        let err = SavedQueryError::already_exists();
        assert_eq!(err.kind(), &SavedQueryErrorKind::AlreadyExists);
    }
}
