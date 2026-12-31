//! Application layer error types for command handling.
//!
//! The application layer sits between domain and infrastructure, combining
//! domain errors into a single type suitable for command handler return types.
//!
//! # Naming clarification
//!
//! The 'Aggregate' in [`AggregateError`] refers to *error aggregation* (combining
//! multiple validation errors into a single result), not domain aggregates or
//! event sourcing aggregates. This error type works equally well with
//! deciders and with traditional aggregates.

use ironstar_core::{DomainError, ErrorCode, ValidationError};
use std::fmt;

/// Application-level errors combining validation and domain errors.
///
/// This type supports two error propagation styles:
///
/// - **Applicative** (collect all): The `Validation` variant holds a `Vec` to
///   support collecting all field errors before returning, enabling better UX.
/// - **Monadic** (fail fast): The `Domain` variant holds a single error for
///   immediate failure on business rule violations.
///
/// # Examples
///
/// ```rust,ignore
/// use ironstar::application::error::AggregateError;
/// use ironstar_core::{ValidationError, ValidationErrorKind};
///
/// // Collect multiple validation errors
/// let errors = vec![
///     ValidationError::new(ValidationErrorKind::EmptyField { field: "title".to_string() }),
///     ValidationError::new(ValidationErrorKind::EmptyField { field: "description".to_string() }),
/// ];
/// let aggregate_err: AggregateError = errors.into();
/// ```
#[derive(Debug)]
pub enum AggregateError {
    /// Multiple validation errors (applicative style - collect all errors).
    Validation(Vec<ValidationError>),
    /// Single domain logic error (monadic style - fail fast).
    Domain(DomainError),
}

impl fmt::Display for AggregateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Validation(errors) => {
                let messages: Vec<_> = errors.iter().map(ToString::to_string).collect();
                write!(f, "{}", messages.join("; "))
            }
            Self::Domain(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for AggregateError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Validation(errors) => errors.first().map(|e| -> &dyn std::error::Error { e }),
            Self::Domain(e) => Some(e),
        }
    }
}

impl From<ValidationError> for AggregateError {
    fn from(e: ValidationError) -> Self {
        Self::Validation(vec![e])
    }
}

impl From<Vec<ValidationError>> for AggregateError {
    fn from(errors: Vec<ValidationError>) -> Self {
        Self::Validation(errors)
    }
}

impl From<DomainError> for AggregateError {
    fn from(e: DomainError) -> Self {
        Self::Domain(e)
    }
}

impl AggregateError {
    /// Map to HTTP-compatible error code.
    #[must_use]
    pub fn error_code(&self) -> ErrorCode {
        match self {
            Self::Validation(_) => ErrorCode::ValidationFailed,
            Self::Domain(e) => e.error_code(),
        }
    }

    /// Check if this error contains validation errors.
    #[must_use]
    pub fn is_validation(&self) -> bool {
        matches!(self, Self::Validation(_))
    }

    /// Check if this error is a domain error.
    #[must_use]
    pub fn is_domain(&self) -> bool {
        matches!(self, Self::Domain(_))
    }

    /// Get all validation errors if this is a validation error.
    #[must_use]
    pub fn validation_errors(&self) -> Option<&[ValidationError]> {
        match self {
            Self::Validation(errors) => Some(errors),
            Self::Domain(_) => None,
        }
    }
}

// =============================================================================
// CommandPipelineError
// =============================================================================

use crate::infrastructure::error::InfrastructureError;
use ironstar_analytics::catalog::{CatalogError, CatalogErrorKind};
use ironstar_analytics::query_session::{QuerySessionError, QuerySessionErrorKind};
use ironstar_todo::{TodoError, TodoErrorKind};
use ironstar_workspace::{
    DashboardError, DashboardErrorKind, SavedQueryError, SavedQueryErrorKind, UserPreferencesError,
    UserPreferencesErrorKind, WorkspaceError, WorkspaceErrorKind, WorkspacePreferencesError,
    WorkspacePreferencesErrorKind,
};

/// Why a command did not write to the log: its area refused it, or the log could not be read or
/// written.
#[derive(Debug)]
pub enum CommandPipelineError {
    /// Todo aggregate domain error.
    Todo(TodoError),
    /// QuerySession aggregate domain error.
    QuerySession(QuerySessionError),
    /// Catalog aggregate domain error.
    Catalog(CatalogError),
    /// Workspace aggregate domain error.
    Workspace(WorkspaceError),
    /// WorkspacePreferences aggregate domain error.
    WorkspacePreferences(WorkspacePreferencesError),
    /// Dashboard aggregate domain error.
    Dashboard(DashboardError),
    /// SavedQuery aggregate domain error.
    SavedQuery(SavedQueryError),
    /// UserPreferences aggregate domain error.
    UserPreferences(UserPreferencesError),
    /// Infrastructure failure (from the log).
    Infrastructure(InfrastructureError),
}

impl CommandPipelineError {
    /// The word for it that the span of the request gets: the name of the rule or of the failure,
    /// and nothing of what was sent.
    #[must_use]
    pub fn word(&self) -> &'static str {
        match self {
            Self::Todo(e) => match e.kind() {
                TodoErrorKind::EmptyText => "EmptyText",
                TodoErrorKind::TextTooLong { .. } => "TextTooLong",
                TodoErrorKind::AlreadyExists => "AlreadyExists",
                TodoErrorKind::NotFound => "NotFound",
                TodoErrorKind::CannotComplete => "CannotComplete",
                TodoErrorKind::CannotUncomplete => "CannotUncomplete",
                TodoErrorKind::CannotDelete => "CannotDelete",
                TodoErrorKind::AlreadyCompleted => "AlreadyCompleted",
                TodoErrorKind::NotCompleted => "NotCompleted",
                TodoErrorKind::Deleted => "Deleted",
                TodoErrorKind::InvalidTransition { .. } => "InvalidTransition",
            },
            Self::QuerySession(e) => match e.kind() {
                QuerySessionErrorKind::QueryAlreadyInProgress => "QueryAlreadyInProgress",
                QuerySessionErrorKind::NoQueryInProgress => "NoQueryInProgress",
                QuerySessionErrorKind::QueryIdMismatch { .. } => "QueryIdMismatch",
                QuerySessionErrorKind::TerminalState { .. } => "TerminalState",
                QuerySessionErrorKind::InvalidTransition { .. } => "InvalidTransition",
            },
            Self::Catalog(e) => match e.kind() {
                CatalogErrorKind::EmptyRef => "EmptyRef",
                CatalogErrorKind::RefTooLong { .. } => "RefTooLong",
                CatalogErrorKind::NoCatalogSelected => "NoCatalogSelected",
            },
            Self::Workspace(e) => match e.kind() {
                WorkspaceErrorKind::AlreadyExists => "AlreadyExists",
                WorkspaceErrorKind::NotFound => "NotFound",
                WorkspaceErrorKind::InvalidName(_) => "InvalidName",
            },
            Self::WorkspacePreferences(e) => match e.kind() {
                WorkspacePreferencesErrorKind::NotInitialized => "NotInitialized",
                WorkspacePreferencesErrorKind::EmptyCatalogUri => "EmptyCatalogUri",
                WorkspacePreferencesErrorKind::CatalogUriTooLong { .. } => "CatalogUriTooLong",
            },
            Self::Dashboard(e) => match e.kind() {
                DashboardErrorKind::AlreadyExists => "AlreadyExists",
                DashboardErrorKind::NotFound => "NotFound",
                DashboardErrorKind::TabNotFound => "TabNotFound",
                DashboardErrorKind::ChartNotFound => "ChartNotFound",
            },
            Self::SavedQuery(e) => match e.kind() {
                SavedQueryErrorKind::AlreadyExists => "AlreadyExists",
                SavedQueryErrorKind::NotFound => "NotFound",
            },
            Self::UserPreferences(e) => match e.kind() {
                UserPreferencesErrorKind::NotInitialized => "NotInitialized",
            },
            Self::Infrastructure(e) => e.word(),
        }
    }
}

impl fmt::Display for CommandPipelineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Todo(e) => write!(f, "Todo: {e}"),
            Self::QuerySession(e) => write!(f, "QuerySession: {e}"),
            Self::Catalog(e) => write!(f, "Catalog: {e}"),
            Self::Workspace(e) => write!(f, "Workspace: {e}"),
            Self::WorkspacePreferences(e) => write!(f, "WorkspacePreferences: {e}"),
            Self::Dashboard(e) => write!(f, "Dashboard: {e}"),
            Self::SavedQuery(e) => write!(f, "SavedQuery: {e}"),
            Self::UserPreferences(e) => write!(f, "UserPreferences: {e}"),
            Self::Infrastructure(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for CommandPipelineError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Todo(e) => Some(e),
            Self::QuerySession(e) => Some(e),
            Self::Catalog(e) => Some(e),
            Self::Workspace(e) => Some(e),
            Self::WorkspacePreferences(e) => Some(e),
            Self::Dashboard(e) => Some(e),
            Self::SavedQuery(e) => Some(e),
            Self::UserPreferences(e) => Some(e),
            Self::Infrastructure(e) => Some(e),
        }
    }
}

impl From<InfrastructureError> for CommandPipelineError {
    fn from(e: InfrastructureError) -> Self {
        Self::Infrastructure(e)
    }
}

impl From<ironstar_event_store::EventStoreError> for CommandPipelineError {
    fn from(e: ironstar_event_store::EventStoreError) -> Self {
        Self::Infrastructure(InfrastructureError::from(e))
    }
}

impl From<ironstar_event_bus::EventBusError> for CommandPipelineError {
    fn from(e: ironstar_event_bus::EventBusError) -> Self {
        Self::Infrastructure(InfrastructureError::from(e))
    }
}

impl From<TodoError> for CommandPipelineError {
    fn from(e: TodoError) -> Self {
        Self::Todo(e)
    }
}

impl From<QuerySessionError> for CommandPipelineError {
    fn from(e: QuerySessionError) -> Self {
        Self::QuerySession(e)
    }
}

impl From<CatalogError> for CommandPipelineError {
    fn from(e: CatalogError) -> Self {
        Self::Catalog(e)
    }
}

impl From<WorkspaceError> for CommandPipelineError {
    fn from(e: WorkspaceError) -> Self {
        Self::Workspace(e)
    }
}

impl From<WorkspacePreferencesError> for CommandPipelineError {
    fn from(e: WorkspacePreferencesError) -> Self {
        Self::WorkspacePreferences(e)
    }
}

impl From<DashboardError> for CommandPipelineError {
    fn from(e: DashboardError) -> Self {
        Self::Dashboard(e)
    }
}

impl From<SavedQueryError> for CommandPipelineError {
    fn from(e: SavedQueryError) -> Self {
        Self::SavedQuery(e)
    }
}

impl From<UserPreferencesError> for CommandPipelineError {
    fn from(e: UserPreferencesError) -> Self {
        Self::UserPreferences(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironstar_core::{DomainErrorKind, ValidationErrorKind};

    #[test]
    fn from_single_validation_error() {
        let err = ValidationError::new(ValidationErrorKind::EmptyField {
            field: "title".to_string(),
        });
        let agg: AggregateError = err.into();
        assert!(agg.is_validation());
        assert_eq!(agg.validation_errors().unwrap().len(), 1);
    }

    #[test]
    fn from_multiple_validation_errors() {
        let errors = vec![
            ValidationError::new(ValidationErrorKind::EmptyField {
                field: "title".to_string(),
            }),
            ValidationError::new(ValidationErrorKind::EmptyField {
                field: "description".to_string(),
            }),
        ];
        let agg: AggregateError = errors.into();
        assert!(agg.is_validation());
        assert_eq!(agg.validation_errors().unwrap().len(), 2);
    }

    #[test]
    fn from_domain_error() {
        let err = DomainError::new(DomainErrorKind::NotFound {
            aggregate_type: "Todo".to_string(),
            aggregate_id: "123".to_string(),
        });
        let agg: AggregateError = err.into();
        assert!(agg.is_domain());
        assert_eq!(agg.error_code(), ErrorCode::NotFound);
    }

    #[test]
    fn display_multiple_validation_errors() {
        let errors = vec![
            ValidationError::new(ValidationErrorKind::EmptyField {
                field: "title".to_string(),
            }),
            ValidationError::new(ValidationErrorKind::EmptyField {
                field: "body".to_string(),
            }),
        ];
        let agg: AggregateError = errors.into();
        let display = agg.to_string();
        assert!(display.contains("title cannot be empty"));
        assert!(display.contains("body cannot be empty"));
        assert!(display.contains("; "));
    }
}
