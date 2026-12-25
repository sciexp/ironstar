//! What ironstar keeps of a sign-in outside the log: see [`store`].

pub mod error;
pub mod store;

pub use error::{SessionStoreError, SessionStoreErrorKind};
pub use store::{Kept, SESSIONS_MIGRATION_SQL, SessionStore, random_text};
