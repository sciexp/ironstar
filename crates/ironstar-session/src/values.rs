//! Value objects with smart constructors for Session aggregate.
//!
//! Value objects are immutable, equality-compared by value (not identity),
//! and validated at construction time where applicable.
//!
//! # Types
//!
//! - `SessionId`: UUID wrapper for session identity
//! - `UserId`: UUID wrapper for user identity (Shared Kernel type)
//! - `Account`: Who somebody is at a sign-in server

pub use ironstar_shared_kernel::UserId;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

/// An account at a sign-in server: who somebody is there. The issuer is the server's own
/// address, and the subject its name for the person, which it never gives to another. The
/// person's e-mail address is neither: it can change hands.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "domain/")]
pub struct Account {
    pub issuer: String,
    pub subject: String,
}

impl Account {
    #[must_use]
    pub fn new(issuer: impl Into<String>, subject: impl Into<String>) -> Self {
        Self {
            issuer: issuer.into(),
            subject: subject.into(),
        }
    }

    /// The name of its stream. The address of a server has no blank in it, so two accounts
    /// never share one.
    #[must_use]
    pub fn stream(&self) -> String {
        format!("{} {}", self.issuer, self.subject)
    }
}

/// Unique identifier for a Session.
///
/// Wraps a UUID v4, providing type safety to prevent mixing up different
/// ID types (e.g., passing a `UserId` where a `SessionId` is expected).
///
/// # Construction
///
/// - `SessionId::new()` - Generate a new random ID
/// - `SessionId::from_uuid(uuid)` - Wrap an existing UUID (for deserialization)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(export, export_to = "domain/", type = "string")]
#[serde(transparent)]
pub struct SessionId(Uuid);

impl SessionId {
    /// Generate a new random SessionId.
    #[must_use]
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    /// Wrap an existing UUID as a SessionId.
    ///
    /// Use this when deserializing from storage or parsing from input.
    /// For new sessions, prefer `SessionId::new()`.
    #[must_use]
    pub fn from_uuid(uuid: Uuid) -> Self {
        Self(uuid)
    }

    /// Extract the inner UUID.
    #[must_use]
    pub fn into_inner(self) -> Uuid {
        self.0
    }
}

impl Default for SessionId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for SessionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    mod session_id {
        use super::*;

        #[test]
        fn new_generates_unique_ids() {
            let id1 = SessionId::new();
            let id2 = SessionId::new();
            assert_ne!(id1, id2);
        }

        #[test]
        fn from_uuid_roundtrips() {
            let uuid = Uuid::new_v4();
            let id = SessionId::from_uuid(uuid);
            assert_eq!(id.into_inner(), uuid);
        }

        #[test]
        fn serializes_as_string() {
            let id = SessionId::from_uuid(Uuid::nil());
            let json = serde_json::to_string(&id).unwrap();
            assert_eq!(json, "\"00000000-0000-0000-0000-000000000000\"");
        }
    }
}
