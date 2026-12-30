//! Domain errors for the Catalog aggregate.
//!
//! These represent business rule violations during command processing.
//!
//! # Design principles
//!
//! - **Kind enum for pattern matching**: The `CatalogErrorKind` enum enables
//!   exhaustive matching

use std::fmt;

/// Domain error for the Catalog aggregate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogError {
    kind: CatalogErrorKind,
}

/// Error variants for the Catalog aggregate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogErrorKind {
    /// Catalog reference URI cannot be empty.
    EmptyRef,

    /// Catalog reference URI exceeds maximum length.
    RefTooLong { max: usize, actual: usize },

    /// Cannot refresh metadata when no catalog is selected.
    NoCatalogSelected,
}

impl CatalogError {
    /// Creates a new error.
    pub fn new(kind: CatalogErrorKind) -> Self {
        Self { kind }
    }

    /// Returns a reference to the error kind.
    pub fn kind(&self) -> &CatalogErrorKind {
        &self.kind
    }

    // Convenience constructors

    /// Creates an `EmptyRef` error.
    pub fn empty_ref() -> Self {
        Self::new(CatalogErrorKind::EmptyRef)
    }

    /// Creates a `RefTooLong` error.
    pub fn ref_too_long(max: usize, actual: usize) -> Self {
        Self::new(CatalogErrorKind::RefTooLong { max, actual })
    }

    /// Creates a `NoCatalogSelected` error.
    pub fn no_catalog_selected() -> Self {
        Self::new(CatalogErrorKind::NoCatalogSelected)
    }
}

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            CatalogErrorKind::EmptyRef => write!(f, "catalog reference cannot be empty"),
            CatalogErrorKind::RefTooLong { max, actual } => {
                write!(
                    f,
                    "catalog reference cannot exceed {max} characters (got {actual})"
                )
            }
            CatalogErrorKind::NoCatalogSelected => write!(f, "no catalog selected"),
        }
    }
}

impl std::error::Error for CatalogError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_display_messages() {
        assert_eq!(
            CatalogError::empty_ref().to_string(),
            "catalog reference cannot be empty"
        );
        assert_eq!(
            CatalogError::no_catalog_selected().to_string(),
            "no catalog selected"
        );
    }

    #[test]
    fn error_kind_accessible() {
        let err = CatalogError::ref_too_long(1024, 2000);
        assert_eq!(
            err.kind(),
            &CatalogErrorKind::RefTooLong {
                max: 1024,
                actual: 2000
            }
        );
    }
}
