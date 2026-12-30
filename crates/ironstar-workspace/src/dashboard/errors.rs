//! Domain error types for the Dashboard aggregate.
//!
//! Error types represent business rule violations in the dashboard
//! lifecycle. Infrastructure failures belong in the application layer.

use std::fmt;

/// Domain error for the Dashboard aggregate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DashboardError {
    kind: DashboardErrorKind,
}

/// Error variants for the Dashboard decider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DashboardErrorKind {
    /// Dashboard already exists with this ID.
    AlreadyExists,

    /// Dashboard does not exist (must create first).
    NotFound,

    /// Tab not found in this dashboard.
    TabNotFound,

    /// Chart not found in this dashboard.
    ChartNotFound,
}

impl DashboardError {
    /// Creates a new error.
    pub fn new(kind: DashboardErrorKind) -> Self {
        Self { kind }
    }

    /// Returns a reference to the error kind.
    pub fn kind(&self) -> &DashboardErrorKind {
        &self.kind
    }

    pub fn already_exists() -> Self {
        Self::new(DashboardErrorKind::AlreadyExists)
    }

    pub fn not_found() -> Self {
        Self::new(DashboardErrorKind::NotFound)
    }

    pub fn tab_not_found() -> Self {
        Self::new(DashboardErrorKind::TabNotFound)
    }

    pub fn chart_not_found() -> Self {
        Self::new(DashboardErrorKind::ChartNotFound)
    }
}

impl fmt::Display for DashboardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            DashboardErrorKind::AlreadyExists => {
                write!(f, "dashboard already exists")
            }
            DashboardErrorKind::NotFound => {
                write!(f, "dashboard not found")
            }
            DashboardErrorKind::TabNotFound => {
                write!(f, "tab not found in dashboard")
            }
            DashboardErrorKind::ChartNotFound => {
                write!(f, "chart not found in dashboard")
            }
        }
    }
}

impl std::error::Error for DashboardError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_display_messages() {
        assert_eq!(
            DashboardError::already_exists().to_string(),
            "dashboard already exists"
        );
        assert_eq!(
            DashboardError::not_found().to_string(),
            "dashboard not found"
        );
        assert_eq!(
            DashboardError::tab_not_found().to_string(),
            "tab not found in dashboard"
        );
        assert_eq!(
            DashboardError::chart_not_found().to_string(),
            "chart not found in dashboard"
        );
    }

    #[test]
    fn error_kind_accessible() {
        let err = DashboardError::tab_not_found();
        assert_eq!(err.kind(), &DashboardErrorKind::TabNotFound);
    }
}
