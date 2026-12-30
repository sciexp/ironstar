//! Infrastructure layer - static files, telemetry, and the scripts for the tables.
//!
//! # What is here
//!
//! | What | Module | Main type |
//! |------|---------|------------|
//! | Static files | [`assets`] | `AssetManifest` |
//! | How long a query took, for the collector | [`telemetry`] | |
//!
//! The log, the sign-ins, the messages to open pages, and the tables with their queries are in
//! crates of their own: `ironstar-event-store`, `ironstar-session-store`, `ironstar-event-bus` and
//! `ironstar-analytics-infra`. What else is sent to a collector is in `ironstar-telemetry`. The
//! tests use the same implementations, most of them with a database in memory.
//!
//! # What does NOT belong here
//!
//! - Business logic (belongs in the crate of its area, such as [`ironstar_todo`])
//! - Request/response handling (belongs in [`crate::presentation`])
//! - Orchestration of multiple services (belongs in [`crate::application`])

pub mod assets;
pub mod error;
pub mod telemetry;

use ironstar_event_store::{
    COMMAND_IDS_MIGRATION_SQL, EVENTS_MIGRATION_SQL, NO_REPLACE_MIGRATION_SQL,
};
use ironstar_session_store::{KEYS_MIGRATION_SQL, SESSIONS_MIGRATION_SQL};

pub use assets::{AssetManifest, StaticAssets, create_static_router, static_file_handler};
pub use error::{InfrastructureError, InfrastructureErrorKind};

/// The scripts that make the tables, in the order in which they came. A file only knows how many
/// of them it has seen. So a new one comes at the end, and none is taken out, moved, or changed in
/// what it does.
///
/// The number is also how an older program learns that it cannot work with the file. So whatever is
/// written in a form that it cannot read, a new kind of event or of workflow too, needs a new
/// script, even one without a statement. A new version of duroxide needs one too, since it writes
/// the workflows in a form of its own.
pub const MIGRATIONS: [&str; 8] = [
    EVENTS_MIGRATION_SQL,
    // The program never used this table, and the next script replaces it.
    include_str!("unused_sessions.sql"),
    SESSIONS_MIGRATION_SQL,
    ironstar_workflow::WORKFLOWS_MIGRATION_SQL,
    KEYS_MIGRATION_SQL,
    COMMAND_IDS_MIGRATION_SQL,
    NO_REPLACE_MIGRATION_SQL,
    include_str!("ingestion_workflow.sql"),
];

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};

    /// A database that somebody has does not run a script again that was changed. A new script gets
    /// a new line at the end; the lines that are here stay.
    #[test]
    fn no_script_has_changed_since_it_was_published() {
        let hashes = super::MIGRATIONS.map(|script| {
            let hash = Sha256::digest(script);
            hash.iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        });
        assert_eq!(
            hashes,
            [
                "82f0d486ff0bb07df55e6b5e3894999048a0535bc2cde0bf010d1821a3033c80",
                "b4ec17ee58e1e2635f33bca61629e7d5ae4f94fec9da007de74824192f97a683",
                "d8a63ec6d9d36f5fe536439d3cb41e726d1b264dcdbd07adf2394f562cd08035",
                "a9e9c2ef9fff221b950697468abdbe71a24f46e0268b212799d6acfc572aa06a",
                "b4dca573492bba296b58fc8cd7dbccca0825152c15ff05d881464c1bdeddabd2",
                "170c81d37b84329055f033381b51923e4d7296b692d84becb7ee5d4e42d3eee8",
                "1fac8763aa2de166ee42c4f90ca5f351bbfa789d6fa35234666bbfb69aefc4b4",
                "706d2d80a40950131b773b4679f6f6ba2835fe752a3d00fce56cab67438c70b0",
            ]
        );
    }
}
