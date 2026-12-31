//! Infrastructure layer error types.
//!
//! Infrastructure errors represent failures in external systems: databases,
//! message buses, and serialization.
//!
//! # Design notes
//!
//! Infrastructure errors wrap underlying library errors (Turso, serde_json). The `From`
//! implementations enable ergonomic error propagation with the `?` operator.

use ironstar_core::ErrorCode;
use ironstar_database::DatabaseError;
use std::fmt;

/// Infrastructure errors from persistence, queries, or the event bus.
///
/// This type wraps errors from external dependencies.
///
/// # Examples
///
/// ```rust,ignore
/// use ironstar::infrastructure::error::InfrastructureError;
///
/// // Create from an error of the database
/// async fn load_events(database: &Database) -> Result<Vec<Row>, InfrastructureError> {
///     Ok(database.rows("SELECT * FROM events", ()).await?)
/// }
/// ```
#[derive(Debug)]
pub struct InfrastructureError {
    kind: InfrastructureErrorKind,
}

/// Specific infrastructure failure kinds.
#[derive(Debug)]
pub enum InfrastructureErrorKind {
    /// The database refused or failed.
    Database(DatabaseError),
    /// Database operation failed (message-based).
    DatabaseMessage(String),
    /// JSON serialization/deserialization failed.
    Serialization(serde_json::Error),
    /// Event bus operation failed.
    EventBus(String),
    /// A query was refused or failed.
    Analytics(String),
    /// Resource not found in infrastructure layer.
    NotFound { resource: String, id: String },
    /// What he came by ended while his command was under way.
    NoMore,
    /// The idempotency key of the command was stored before with another request.
    KeyReused,
}

impl InfrastructureError {
    /// Create a new infrastructure error.
    #[must_use]
    pub fn new(kind: InfrastructureErrorKind) -> Self {
        Self { kind }
    }

    /// Get the specific infrastructure error kind.
    #[must_use]
    pub fn kind(&self) -> &InfrastructureErrorKind {
        &self.kind
    }

    /// The word for it that the span of the request gets.
    #[must_use]
    pub const fn word(&self) -> &'static str {
        match self.kind {
            InfrastructureErrorKind::Database(_) | InfrastructureErrorKind::DatabaseMessage(_) => {
                "Database"
            }
            InfrastructureErrorKind::Serialization(_) => "Serialization",
            InfrastructureErrorKind::EventBus(_) => "EventBus",
            InfrastructureErrorKind::Analytics(_) => "Analytics",
            InfrastructureErrorKind::NotFound { .. } => "NotFound",
            InfrastructureErrorKind::NoMore => "NoMore",
            InfrastructureErrorKind::KeyReused => "KeyReused",
        }
    }

    /// Map to HTTP-compatible error code.
    #[must_use]
    pub fn error_code(&self) -> ErrorCode {
        match &self.kind {
            InfrastructureErrorKind::Database(_) | InfrastructureErrorKind::DatabaseMessage(_) => {
                ErrorCode::DatabaseError
            }
            InfrastructureErrorKind::Serialization(_) => ErrorCode::InternalError,
            InfrastructureErrorKind::EventBus(_) => ErrorCode::ServiceUnavailable,
            InfrastructureErrorKind::Analytics(_) => ErrorCode::ServiceUnavailable,
            InfrastructureErrorKind::NotFound { .. } => ErrorCode::NotFound,
            InfrastructureErrorKind::NoMore => ErrorCode::Unauthorized,
            InfrastructureErrorKind::KeyReused => ErrorCode::IdempotencyKeyReused,
        }
    }

    /// Create a database error with a message.
    #[must_use]
    pub fn database(message: impl Into<String>) -> Self {
        Self::new(InfrastructureErrorKind::DatabaseMessage(message.into()))
    }

    /// Create an event bus error.
    #[must_use]
    pub fn event_bus(message: impl Into<String>) -> Self {
        Self::new(InfrastructureErrorKind::EventBus(message.into()))
    }

    /// Create an analytics error.
    #[must_use]
    pub fn analytics(message: impl Into<String>) -> Self {
        Self::new(InfrastructureErrorKind::Analytics(message.into()))
    }

    /// Create a not found error.
    #[must_use]
    pub fn not_found(resource: impl Into<String>, id: impl Into<String>) -> Self {
        Self::new(InfrastructureErrorKind::NotFound {
            resource: resource.into(),
            id: id.into(),
        })
    }
}

impl fmt::Display for InfrastructureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            InfrastructureErrorKind::Database(e) => write!(f, "database error: {e}"),
            InfrastructureErrorKind::DatabaseMessage(msg) => write!(f, "database error: {msg}"),
            InfrastructureErrorKind::Serialization(e) => write!(f, "serialization error: {e}"),
            InfrastructureErrorKind::EventBus(msg) => write!(f, "event bus error: {msg}"),
            InfrastructureErrorKind::Analytics(msg) => write!(f, "analytics error: {msg}"),
            InfrastructureErrorKind::NotFound { resource, id } => {
                write!(f, "{resource} {id} not found")
            }
            InfrastructureErrorKind::NoMore => write!(f, "your session or key has ended"),
            InfrastructureErrorKind::KeyReused => write!(
                f,
                "this idempotency key was used before, for another request, and that one was stored"
            ),
        }
    }
}

impl std::error::Error for InfrastructureError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.kind {
            InfrastructureErrorKind::Database(e) => Some(e),
            InfrastructureErrorKind::Serialization(e) => Some(e),
            _ => None,
        }
    }
}

impl From<DatabaseError> for InfrastructureError {
    fn from(e: DatabaseError) -> Self {
        Self::new(InfrastructureErrorKind::Database(e))
    }
}

impl From<serde_json::Error> for InfrastructureError {
    fn from(e: serde_json::Error) -> Self {
        Self::new(InfrastructureErrorKind::Serialization(e))
    }
}

impl From<ironstar_event_store::EventStoreError> for InfrastructureError {
    fn from(e: ironstar_event_store::EventStoreError) -> Self {
        Self::database(e.to_string())
    }
}

impl From<ironstar_event_bus::EventBusError> for InfrastructureError {
    fn from(e: ironstar_event_bus::EventBusError) -> Self {
        Self::event_bus(e.to_string())
    }
}

impl From<ironstar_analytics_infra::AnalyticsInfraError> for InfrastructureError {
    fn from(e: ironstar_analytics_infra::AnalyticsInfraError) -> Self {
        match e.kind() {
            ironstar_analytics_infra::AnalyticsInfraErrorKind::Analytics(_) => {
                Self::analytics(e.to_string())
            }
            ironstar_analytics_infra::AnalyticsInfraErrorKind::NotFound { resource, id } => {
                Self::not_found(resource, id)
            }
        }
    }
}

impl From<ironstar_session_store::SessionStoreError> for InfrastructureError {
    fn from(e: ironstar_session_store::SessionStoreError) -> Self {
        match e.kind() {
            ironstar_session_store::SessionStoreErrorKind::Database(_) => {
                Self::database(e.to_string())
            }
            ironstar_session_store::SessionStoreErrorKind::DatabaseMessage(_) => {
                Self::database(e.to_string())
            }
            ironstar_session_store::SessionStoreErrorKind::Serialization(_) => {
                Self::new(InfrastructureErrorKind::DatabaseMessage(e.to_string()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_code_mapping() {
        assert_eq!(
            InfrastructureError::event_bus("test").error_code(),
            ErrorCode::ServiceUnavailable
        );
        assert_eq!(
            InfrastructureError::analytics("test").error_code(),
            ErrorCode::ServiceUnavailable
        );
        assert_eq!(
            InfrastructureError::not_found("Event", "123").error_code(),
            ErrorCode::NotFound
        );
    }

    #[test]
    fn display_formatting() {
        let err = InfrastructureError::not_found("Event", "abc-123");
        assert_eq!(err.to_string(), "Event abc-123 not found");

        let err = InfrastructureError::event_bus("zenoh connection failed");
        assert_eq!(err.to_string(), "event bus error: zenoh connection failed");

        let err = InfrastructureError::analytics("query timeout");
        assert_eq!(err.to_string(), "analytics error: query timeout");
    }
}
