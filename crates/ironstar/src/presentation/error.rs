//! Presentation layer error types with HTTP response integration.
//!
//! This module defines [`AppError`], the top-level error type used at HTTP
//! boundaries. It unifies all error categories from lower layers and implements
//! axum's [`IntoResponse`] for automatic HTTP response generation.
//!
//! # Error flow
//!
//! ```text
//! ValidationError ──┐
//!                   ├──> AggregateError ──┐
//! DomainError ──────┘                     ├──> AppError ──> HTTP Response
//!                                         │
//! InfrastructureError ────────────────────┘
//! ```
//!
//! # HTTP response format
//!
//! All errors are serialized to JSON with consistent structure:
//!
//! ```json
//! {
//!   "code": "VALIDATION_FAILED",
//!   "message": "title cannot be empty",
//!   "errorId": "550e8400-e29b-41d4-a716-446655440000"
//! }
//! ```

use crate::application::error::{AggregateError, CommandPipelineError};
use crate::infrastructure::error::InfrastructureError;
use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use ironstar_analytics::catalog::{CatalogError, CatalogErrorKind};
use ironstar_analytics::query_session::QuerySessionErrorKind;
use ironstar_analytics::{AnalyticsValidationError, AnalyticsValidationErrorKind};
use ironstar_core::{
    DomainError, DomainErrorKind, ErrorCode, ValidationError, ValidationErrorKind,
};
use ironstar_telemetry::tell;
use ironstar_todo::TodoErrorKind;
use ironstar_workspace::{
    DashboardErrorKind, SavedQueryErrorKind, UserPreferencesErrorKind, WorkspaceErrorKind,
    WorkspacePreferencesErrorKind,
};
use serde::{Deserialize, Serialize};
use std::fmt;
use uuid::Uuid;

/// Top-level application error unifying all error categories. It has the ID that the answer and the log share.
///
/// This is the error type returned from HTTP handlers. It captures errors from
/// all lower layers and converts them to appropriate HTTP responses.
///
/// # From implementations
///
/// Errors can be converted from any lower layer using `?` or `.into()`:
///
/// ```rust,ignore
/// async fn create_todo(
///     Mine(state): Mine<TodoAppState>,
///     Json(request): Json<CreateTodoRequest>,
/// ) -> Result<impl IntoResponse, AppError> {
///     let command = TodoCommand::Create { /* ... */ };
///     // CommandPipelineError -> AppError
///     give(&state.repo, state.event_bus.as_deref(), command).await?;
///     Ok(StatusCode::ACCEPTED)
/// }
/// ```
#[derive(Debug)]
pub struct AppError {
    id: Uuid,
    kind: AppErrorKind,
}

/// Specific application error kinds.
#[derive(Debug)]
pub enum AppErrorKind {
    /// Validation error from a domain crate.
    Validation(ValidationError),
    /// Business rule violation from a domain crate.
    Domain(DomainError),
    /// Infrastructure failure (database, queries, event bus).
    Infrastructure(InfrastructureError),
    /// Resource not found at presentation layer.
    NotFound { resource: String, id: String },
}

impl AppError {
    /// Create a new application error. Its ID is the name of the request that is being answered, so
    /// the number that a person sees stands on the span of the request too.
    #[must_use]
    pub fn new(kind: AppErrorKind) -> Self {
        Self {
            id: tell::request_id().unwrap_or_else(Uuid::new_v4),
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
    pub fn kind(&self) -> &AppErrorKind {
        &self.kind
    }

    /// Map to HTTP-compatible error code.
    #[must_use]
    pub fn error_code(&self) -> ErrorCode {
        match &self.kind {
            AppErrorKind::Validation(_) => ErrorCode::ValidationFailed,
            AppErrorKind::Domain(e) => e.error_code(),
            AppErrorKind::Infrastructure(e) => e.error_code(),
            AppErrorKind::NotFound { .. } => ErrorCode::NotFound,
        }
    }

    /// Convert to HTTP status code.
    #[must_use]
    pub fn http_status(&self) -> StatusCode {
        StatusCode::from_u16(self.error_code().http_status())
            .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
    }

    /// Convert to JSON error response.
    #[must_use]
    pub fn to_response(&self) -> ErrorResponse {
        ErrorResponse {
            code: self.error_code(),
            message: self.to_string(),
            error_id: self.id,
            details: None,
        }
    }

    /// Create a not found error.
    #[must_use]
    pub fn not_found(resource: impl Into<String>, id: impl Into<String>) -> Self {
        Self::new(AppErrorKind::NotFound {
            resource: resource.into(),
            id: id.into(),
        })
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            AppErrorKind::Validation(e) => write!(f, "{e}"),
            AppErrorKind::Domain(e) => write!(f, "{e}"),
            AppErrorKind::Infrastructure(e) => write!(f, "{e}"),
            AppErrorKind::NotFound { resource, id } => write!(f, "{resource} {id} not found"),
        }
    }
}

impl std::error::Error for AppError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.kind {
            AppErrorKind::Validation(e) => Some(e),
            AppErrorKind::Domain(e) => Some(e),
            AppErrorKind::Infrastructure(e) => Some(e),
            AppErrorKind::NotFound { .. } => None,
        }
    }
}

/// JSON error response structure with error ID for correlation.
///
/// This structure is serialized to JSON for HTTP error responses. The `errorId`
/// field enables clients to report errors with correlation IDs for debugging.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorResponse {
    /// HTTP-compatible error code.
    pub code: ErrorCode,
    /// Human-readable error message.
    pub message: String,
    /// Unique error ID for tracing correlation.
    pub error_id: Uuid,
    /// Optional additional details, such as errors of single fields.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<serde_json::Value>,
}

// Conversions from lower layers

impl From<ValidationError> for AppError {
    fn from(e: ValidationError) -> Self {
        Self::new(AppErrorKind::Validation(e))
    }
}

impl From<DomainError> for AppError {
    fn from(e: DomainError) -> Self {
        Self::new(AppErrorKind::Domain(e))
    }
}

impl From<AggregateError> for AppError {
    fn from(e: AggregateError) -> Self {
        match e {
            // Take first validation error for AppError
            // Future: extend AppError to hold Vec<ValidationError> if needed
            AggregateError::Validation(mut v) => {
                // SAFETY: AggregateError::Validation is only constructed with non-empty Vec
                // via From<ValidationError> which creates vec![e] or From<Vec<ValidationError>>
                // which should not be called with empty vec (caller invariant)
                #[allow(clippy::expect_used)]
                let first = v.pop().expect("validation errors non-empty");
                Self::new(AppErrorKind::Validation(first))
            }
            AggregateError::Domain(d) => Self::new(AppErrorKind::Domain(d)),
        }
    }
}

impl From<InfrastructureError> for AppError {
    fn from(e: InfrastructureError) -> Self {
        Self::new(AppErrorKind::Infrastructure(e))
    }
}

impl From<CommandPipelineError> for AppError {
    fn from(e: CommandPipelineError) -> Self {
        let word = e.word();
        if let CommandPipelineError::Infrastructure(infra) = &e
            && infra.error_code().http_status() >= 500
        {
            tell::failed(word);
        } else {
            tell::refused(word);
        }

        match e {
            CommandPipelineError::Todo(todo_err) => {
                // Map TodoError to HTTP-semantic AppErrorKind
                let kind = todo_err.kind().clone();
                match kind {
                    // Validation-like errors → ValidationError
                    TodoErrorKind::EmptyText => Self::new(AppErrorKind::Validation(
                        ValidationError::new(ValidationErrorKind::EmptyField {
                            field: "text".to_string(),
                        }),
                    )),
                    TodoErrorKind::TextTooLong { max, actual } => {
                        Self::new(AppErrorKind::Validation(ValidationError::new(
                            ValidationErrorKind::TooLong {
                                field: "text".to_string(),
                                max_length: max,
                                actual_length: actual,
                            },
                        )))
                    }
                    // NotFound → DomainError::NotFound
                    TodoErrorKind::NotFound => Self::new(AppErrorKind::Domain(DomainError::new(
                        DomainErrorKind::NotFound {
                            aggregate_type: "Todo".to_string(),
                            aggregate_id: "unknown".to_string(),
                        },
                    ))),
                    // State conflict errors → DomainError with appropriate kind
                    TodoErrorKind::AlreadyExists => Self::new(AppErrorKind::Domain(
                        DomainError::new(DomainErrorKind::AlreadyExists {
                            aggregate_type: "Todo".to_string(),
                            aggregate_id: "unknown".to_string(),
                        }),
                    )),
                    // State transition errors → DomainError::InvalidTransition
                    TodoErrorKind::CannotComplete
                    | TodoErrorKind::CannotUncomplete
                    | TodoErrorKind::CannotDelete
                    | TodoErrorKind::AlreadyCompleted
                    | TodoErrorKind::NotCompleted
                    | TodoErrorKind::Deleted
                    | TodoErrorKind::InvalidTransition { .. } => Self::new(AppErrorKind::Domain(
                        DomainError::new(DomainErrorKind::InvalidTransition {
                            from: "current".to_string(),
                            to: format!("{kind:?}"),
                        }),
                    )),
                }
            }
            CommandPipelineError::QuerySession(qs_err) => {
                // Map QuerySessionError to HTTP-semantic AppErrorKind
                let kind = qs_err.kind().clone();
                match kind {
                    QuerySessionErrorKind::QueryAlreadyInProgress => {
                        Self::new(AppErrorKind::Domain(DomainError::new(
                            DomainErrorKind::InvalidTransition {
                                from: "active query".to_string(),
                                to: "start query".to_string(),
                            },
                        )))
                    }
                    QuerySessionErrorKind::NoQueryInProgress => Self::new(AppErrorKind::Domain(
                        DomainError::new(DomainErrorKind::NotFound {
                            aggregate_type: "QuerySession".to_string(),
                            aggregate_id: "no active query".to_string(),
                        }),
                    )),
                    QuerySessionErrorKind::QueryIdMismatch { .. }
                    | QuerySessionErrorKind::TerminalState { .. }
                    | QuerySessionErrorKind::InvalidTransition { .. } => {
                        Self::new(AppErrorKind::Domain(DomainError::new(
                            DomainErrorKind::InvalidTransition {
                                from: format!("{kind:?}"),
                                to: "requested".to_string(),
                            },
                        )))
                    }
                }
            }
            CommandPipelineError::Catalog(cat_err) => {
                // Map CatalogError to HTTP-semantic AppErrorKind
                let kind = cat_err.kind().clone();
                match kind {
                    CatalogErrorKind::EmptyRef => Self::new(AppErrorKind::Validation(
                        ValidationError::new(ValidationErrorKind::EmptyField {
                            field: "catalog_ref".to_string(),
                        }),
                    )),
                    CatalogErrorKind::RefTooLong { max, actual } => {
                        Self::new(AppErrorKind::Validation(ValidationError::new(
                            ValidationErrorKind::TooLong {
                                field: "catalog_ref".to_string(),
                                max_length: max,
                                actual_length: actual,
                            },
                        )))
                    }
                    CatalogErrorKind::NoCatalogSelected => Self::new(AppErrorKind::Domain(
                        DomainError::new(DomainErrorKind::InvalidTransition {
                            from: format!("{kind:?}"),
                            to: "requested".to_string(),
                        }),
                    )),
                }
            }
            CommandPipelineError::Workspace(ws_err) => {
                let kind = ws_err.kind().clone();
                match kind {
                    WorkspaceErrorKind::AlreadyExists => Self::new(AppErrorKind::Domain(
                        DomainError::new(DomainErrorKind::AlreadyExists {
                            aggregate_type: "Workspace".to_string(),
                            aggregate_id: "unknown".to_string(),
                        }),
                    )),
                    WorkspaceErrorKind::NotFound => Self::new(AppErrorKind::Domain(
                        DomainError::new(DomainErrorKind::NotFound {
                            aggregate_type: "Workspace".to_string(),
                            aggregate_id: "unknown".to_string(),
                        }),
                    )),
                    WorkspaceErrorKind::InvalidName(reason) => Self::new(AppErrorKind::Validation(
                        ValidationError::new(ValidationErrorKind::InvalidFormat {
                            field: "name".to_string(),
                            expected: reason,
                        }),
                    )),
                }
            }
            CommandPipelineError::WorkspacePreferences(wp_err) => {
                let kind = wp_err.kind().clone();
                match kind {
                    WorkspacePreferencesErrorKind::NotInitialized => Self::new(
                        AppErrorKind::Domain(DomainError::new(DomainErrorKind::NotFound {
                            aggregate_type: "WorkspacePreferences".to_string(),
                            aggregate_id: "unknown".to_string(),
                        })),
                    ),
                    WorkspacePreferencesErrorKind::EmptyCatalogUri => {
                        Self::new(AppErrorKind::Validation(ValidationError::new(
                            ValidationErrorKind::EmptyField {
                                field: "catalog_uri".to_string(),
                            },
                        )))
                    }
                    WorkspacePreferencesErrorKind::CatalogUriTooLong { max, actual } => {
                        Self::new(AppErrorKind::Validation(ValidationError::new(
                            ValidationErrorKind::TooLong {
                                field: "catalog_uri".to_string(),
                                max_length: max,
                                actual_length: actual,
                            },
                        )))
                    }
                }
            }
            CommandPipelineError::Dashboard(dash_err) => {
                let kind = dash_err.kind().clone();
                match kind {
                    DashboardErrorKind::AlreadyExists => Self::new(AppErrorKind::Domain(
                        DomainError::new(DomainErrorKind::AlreadyExists {
                            aggregate_type: "Dashboard".to_string(),
                            aggregate_id: "unknown".to_string(),
                        }),
                    )),
                    DashboardErrorKind::NotFound => Self::new(AppErrorKind::Domain(
                        DomainError::new(DomainErrorKind::NotFound {
                            aggregate_type: "Dashboard".to_string(),
                            aggregate_id: "unknown".to_string(),
                        }),
                    )),
                    DashboardErrorKind::TabNotFound | DashboardErrorKind::ChartNotFound => {
                        Self::new(AppErrorKind::Domain(DomainError::new(
                            DomainErrorKind::NotFound {
                                aggregate_type: "Dashboard".to_string(),
                                aggregate_id: format!("{kind:?}"),
                            },
                        )))
                    }
                }
            }
            CommandPipelineError::SavedQuery(sq_err) => {
                let kind = sq_err.kind().clone();
                match kind {
                    SavedQueryErrorKind::AlreadyExists => Self::new(AppErrorKind::Domain(
                        DomainError::new(DomainErrorKind::AlreadyExists {
                            aggregate_type: "SavedQuery".to_string(),
                            aggregate_id: "unknown".to_string(),
                        }),
                    )),
                    SavedQueryErrorKind::NotFound => Self::new(AppErrorKind::Domain(
                        DomainError::new(DomainErrorKind::NotFound {
                            aggregate_type: "SavedQuery".to_string(),
                            aggregate_id: "unknown".to_string(),
                        }),
                    )),
                }
            }
            CommandPipelineError::UserPreferences(up_err) => {
                let kind = up_err.kind().clone();
                match kind {
                    UserPreferencesErrorKind::NotInitialized => Self::new(AppErrorKind::Domain(
                        DomainError::new(DomainErrorKind::NotFound {
                            aggregate_type: "UserPreferences".to_string(),
                            aggregate_id: "unknown".to_string(),
                        }),
                    )),
                }
            }
            CommandPipelineError::Infrastructure(infra) => {
                Self::new(AppErrorKind::Infrastructure(infra))
            }
        }
    }
}

impl From<CatalogError> for AppError {
    fn from(e: CatalogError) -> Self {
        let kind = e.kind().clone();
        match kind {
            CatalogErrorKind::EmptyRef => Self::new(AppErrorKind::Validation(
                ValidationError::new(ValidationErrorKind::EmptyField {
                    field: "catalog_ref".to_string(),
                }),
            )),
            CatalogErrorKind::RefTooLong { max, actual } => Self::new(AppErrorKind::Validation(
                ValidationError::new(ValidationErrorKind::TooLong {
                    field: "catalog_ref".to_string(),
                    max_length: max,
                    actual_length: actual,
                }),
            )),
            CatalogErrorKind::NoCatalogSelected => Self::new(AppErrorKind::Domain(
                DomainError::new(DomainErrorKind::InvalidTransition {
                    from: format!("{kind:?}"),
                    to: "requested".to_string(),
                }),
            )),
        }
    }
}

impl From<AnalyticsValidationError> for AppError {
    fn from(e: AnalyticsValidationError) -> Self {
        let kind = e.kind().clone();
        match kind {
            AnalyticsValidationErrorKind::EmptySql => Self::new(AppErrorKind::Validation(
                ValidationError::new(ValidationErrorKind::EmptyField {
                    field: "sql".to_string(),
                }),
            )),
            AnalyticsValidationErrorKind::SqlTooLong { max, actual } => Self::new(
                AppErrorKind::Validation(ValidationError::new(ValidationErrorKind::TooLong {
                    field: "sql".to_string(),
                    max_length: max,
                    actual_length: actual,
                })),
            ),
            AnalyticsValidationErrorKind::EmptyDatasetRef => Self::new(AppErrorKind::Validation(
                ValidationError::new(ValidationErrorKind::EmptyField {
                    field: "dataset_ref".to_string(),
                }),
            )),
            AnalyticsValidationErrorKind::DatasetRefTooLong { max, actual } => Self::new(
                AppErrorKind::Validation(ValidationError::new(ValidationErrorKind::TooLong {
                    field: "dataset_ref".to_string(),
                    max_length: max,
                    actual_length: actual,
                })),
            ),
            AnalyticsValidationErrorKind::InvalidDatasetRefFormat { reason } => {
                Self::new(AppErrorKind::Validation(ValidationError::new(
                    ValidationErrorKind::InvalidFormat {
                        field: "dataset_ref".to_string(),
                        expected: reason.to_string(),
                    },
                )))
            }
            AnalyticsValidationErrorKind::InvalidChartConfig { reason } => {
                Self::new(AppErrorKind::Validation(ValidationError::new(
                    ValidationErrorKind::InvalidFormat {
                        field: "chart_config".to_string(),
                        expected: reason.to_string(),
                    },
                )))
            }
            AnalyticsValidationErrorKind::SchemaIncompatible { message } => {
                Self::new(AppErrorKind::Validation(ValidationError::new(
                    ValidationErrorKind::InvalidFormat {
                        field: "schema".to_string(),
                        expected: message,
                    },
                )))
            }
        }
    }
}

// Axum IntoResponse integration

impl IntoResponse for AppError {
    /// Whoever reports the `errorId` of his answer can be helped only if the log has it too.
    fn into_response(self) -> Response {
        let status = self.http_status();
        if let AppErrorKind::Infrastructure(e) = &self.kind
            && status.is_server_error()
        {
            tell::failed(e.word());
        }
        if status.is_server_error() {
            tracing::error!(error_id = %self.id, %status, error = %self, "Could not answer");
        } else {
            tracing::debug!(error_id = %self.id, %status, error = %self, "Refused");
        }
        let body = Json(self.to_response());
        (status, body).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironstar_core::{DomainErrorKind, ValidationErrorKind};

    #[test]
    fn app_error_has_unique_id() {
        let err1 = AppError::not_found("Todo", "123");
        let err2 = AppError::not_found("Todo", "123");
        assert_ne!(err1.error_id(), err2.error_id());
    }

    #[test]
    fn from_validation_error() {
        let validation = ValidationError::new(ValidationErrorKind::EmptyField {
            field: "title".to_string(),
        });
        let app: AppError = validation.into();
        assert_eq!(app.error_code(), ErrorCode::ValidationFailed);
        assert_eq!(app.http_status(), StatusCode::BAD_REQUEST);
    }

    #[test]
    fn from_domain_error() {
        let domain = DomainError::new(DomainErrorKind::NotFound {
            aggregate_type: "Todo".to_string(),
            aggregate_id: "abc".to_string(),
        });
        let app: AppError = domain.into();
        assert_eq!(app.error_code(), ErrorCode::NotFound);
        assert_eq!(app.http_status(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn error_response_serialization() {
        let err = AppError::not_found("Todo", "123");
        let response = err.to_response();
        let json = serde_json::to_string(&response).unwrap();
        assert!(json.contains("\"code\":\"NOT_FOUND\""));
        assert!(json.contains("\"errorId\""));
        assert!(json.contains("Todo 123 not found"));
    }

    #[tokio::test]
    async fn the_id_in_the_answer_is_in_the_log() {
        use std::sync::{Arc, Mutex};

        #[derive(Clone, Default)]
        struct Log(Arc<Mutex<Vec<u8>>>);
        impl std::io::Write for Log {
            fn write(&mut self, said: &[u8]) -> std::io::Result<usize> {
                let mut log = self.0.lock().map_err(|_| std::io::ErrorKind::Other)?;
                log.extend_from_slice(said);
                Ok(said.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }

        // While only one subscriber is registered, `tracing` asks the thread that reaches a
        // log line first and keeps its answer. A test beside this one would say that nobody
        // listens. With a second one, for all threads, it asks both.
        tracing::subscriber::set_global_default(tracing_subscriber::registry()).unwrap();
        for (error, level) in [
            (AppError::not_found("Todo", "123"), "DEBUG"),
            (InfrastructureError::database("disk full").into(), "ERROR"),
        ] {
            let log = Log::default();
            let to = log.clone();
            let subscriber = tracing_subscriber::fmt()
                .with_max_level(tracing::Level::DEBUG)
                .with_ansi(false)
                .with_writer(move || to.clone())
                .finish();
            let answer = tracing::subscriber::with_default(subscriber, || error.into_response());
            let body = axum::body::to_bytes(answer.into_body(), usize::MAX)
                .await
                .unwrap();
            let answer: ErrorResponse = serde_json::from_slice(&body).unwrap();
            let said = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
            assert!(said.contains(&answer.error_id.to_string()), "{said}");
            assert!(said.contains(level), "{said}");
        }
    }
}
