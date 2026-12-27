//! Infrastructure layer - static files, telemetry, and the scripts for the tables.
//!
//! # What is here
//!
//! | What | Module | Main type |
//! |------|---------|------------|
//! | Static files | [`assets`] | `AssetManifest` |
//! | Telemetry | [`telemetry`] | `Telemetry` |
//!
//! The log, the sign-ins, the messages to open pages, and the tables with their queries are in
//! crates of their own: `ironstar-event-store`, `ironstar-session-store`, `ironstar-event-bus` and
//! `ironstar-analytics-infra`. The tests use the same implementations, most of them with a
//! database in memory.
//!
//! # What does NOT belong here
//!
//! - Business logic (belongs in the crate of its area, such as [`ironstar_todo`])
//! - Request/response handling (belongs in [`crate::presentation`])
//! - Orchestration of multiple services (belongs in [`crate::application`])

pub mod assets;
pub mod error;
pub mod telemetry;

use ironstar_event_store::EVENTS_MIGRATION_SQL;
use ironstar_session_store::{KEYS_MIGRATION_SQL, SESSIONS_MIGRATION_SQL};

pub use assets::{AssetManifest, StaticAssets, create_static_router, static_file_handler};
pub use error::{InfrastructureError, InfrastructureErrorKind};
pub use telemetry::Telemetry;

/// The scripts that make the tables, in the order in which they came. A file only knows how many
/// of them it has seen. So a new one comes at the end, and none is taken out, moved, or changed in
/// what it does.
pub const MIGRATIONS: [&str; 5] = [
    EVENTS_MIGRATION_SQL,
    // The program never used this table, and the next script replaces it.
    include_str!("unused_sessions.sql"),
    SESSIONS_MIGRATION_SQL,
    ironstar_workflow::WORKFLOWS_MIGRATION_SQL,
    KEYS_MIGRATION_SQL,
];
