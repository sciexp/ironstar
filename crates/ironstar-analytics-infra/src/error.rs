//! Analytics infrastructure error types.
//!
//! Crate-specific errors of the tables and the queries on them.
//! The binary crate's `InfrastructureError` provides `From<AnalyticsInfraError>`
//! for unified error handling at the composition root.

use std::fmt;

use ironstar_core::ErrorCode;

/// Analytics infrastructure errors.
#[derive(Debug)]
pub struct AnalyticsInfraError {
    kind: AnalyticsInfraErrorKind,
}

/// Specific analytics infrastructure failure kinds.
#[derive(Debug)]
pub enum AnalyticsInfraErrorKind {
    /// The tables cannot be reached, or a query was refused or failed.
    Analytics(String),
    /// Resource not found in analytics infrastructure.
    NotFound { resource: String, id: String },
}

impl AnalyticsInfraError {
    /// Create a new analytics infrastructure error.
    #[must_use]
    pub fn new(kind: AnalyticsInfraErrorKind) -> Self {
        Self { kind }
    }

    /// Create an analytics error.
    #[must_use]
    pub fn analytics(message: impl Into<String>) -> Self {
        Self::new(AnalyticsInfraErrorKind::Analytics(message.into()))
    }

    /// Create a not found error.
    #[must_use]
    pub fn not_found(resource: impl Into<String>, id: impl Into<String>) -> Self {
        Self::new(AnalyticsInfraErrorKind::NotFound {
            resource: resource.into(),
            id: id.into(),
        })
    }

    /// Get the specific error kind.
    #[must_use]
    pub fn kind(&self) -> &AnalyticsInfraErrorKind {
        &self.kind
    }

    /// Map to HTTP-compatible error code.
    #[must_use]
    pub fn error_code(&self) -> ErrorCode {
        match &self.kind {
            AnalyticsInfraErrorKind::Analytics(_) => ErrorCode::ServiceUnavailable,
            AnalyticsInfraErrorKind::NotFound { .. } => ErrorCode::NotFound,
        }
    }
}

impl fmt::Display for AnalyticsInfraError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            AnalyticsInfraErrorKind::Analytics(msg) => write!(f, "analytics error: {msg}"),
            AnalyticsInfraErrorKind::NotFound { resource, id } => {
                write!(f, "{resource} {id} not found")
            }
        }
    }
}

impl std::error::Error for AnalyticsInfraError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_code_mapping() {
        assert_eq!(
            AnalyticsInfraError::analytics("test").error_code(),
            ErrorCode::ServiceUnavailable
        );
        assert_eq!(
            AnalyticsInfraError::not_found("Event", "123").error_code(),
            ErrorCode::NotFound
        );
    }

    #[test]
    fn display_formatting() {
        let err = AnalyticsInfraError::analytics("query timeout");
        assert_eq!(err.to_string(), "analytics error: query timeout");

        let err = AnalyticsInfraError::not_found("Catalog", "space");
        assert_eq!(err.to_string(), "Catalog space not found");
    }
}
