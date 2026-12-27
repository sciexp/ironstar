//! Infrastructure layer - effect implementations for persistence and messaging.
//!
//! Functions that open or ask the database, the event bus or the tables are `async`. The `new`
//! functions, helpers without I/O, loading the asset manifest, and starting and stopping the
//! telemetry are not.
//!
//! # What is here
//!
//! | What | Modules | Main types |
//! |------|---------|------------|
//! | The log | `event_store` | `EventRepository` |
//! | Sign-ins and keys | `session_store` | `SessionStore` |
//! | Messages to open pages | `event_bus`, `key_expr` | `ZenohEventBus` |
//! | Tables, queries and the worker | `analytics` | `Tables`, on Lance and DataFusion; `Worker` |
//! | Static files | [`assets`] | `AssetManifest` |
//! | Telemetry | [`telemetry`] | `Telemetry` |
//!
//! The tests use the same implementations, most of them with a database in memory.
//!
//! # What does NOT belong here
//!
//! - Business logic (belongs in [`crate::domain`])
//! - Request/response handling (belongs in [`crate::presentation`])
//! - Orchestration of multiple services (belongs in [`crate::application`])

// Inline re-export modules for extracted infrastructure crates.
// Each `pub mod` preserves the `crate::infrastructure::X` import path while
// the individual shim files have been removed.

pub mod event_bus {
    //! Event bus re-exports from `ironstar-event-bus` crate.
    pub use ironstar_event_bus::{
        EventBus, ZenohEventBus, open_embedded_session, publish_events_fire_and_forget,
        zenoh_embedded_config,
    };

    pub mod workspace {
        //! Workspace subscriber factory re-exports from `ironstar-event-bus` crate.
        pub use ironstar_event_bus::workspace::{
            ALL_WORKSPACE_AGGREGATE_TYPES, DASHBOARD_TYPE, SAVED_QUERY_TYPE, USER_PREFERENCES_TYPE,
            WORKSPACE_TYPE, WorkspaceSubscriberFactory, ZenohSubscriber, dashboard_events_pattern,
            saved_query_events_pattern, user_preferences_events_pattern, workspace_events_pattern,
        };
    }
}

pub mod event_store {
    //! Event store re-exports from `ironstar-event-store` crate.
    pub use ironstar_event_store::event_store::EVENTS_MIGRATION_SQL;
    pub use ironstar_event_store::{
        EventRepository, EventStoreError, EventStoreErrorKind, GiveError, StoredEvent,
    };
}

pub mod session_store {
    //! Session store re-exports from `ironstar-session-store` crate.
    pub use ironstar_session_store::{
        KEYS_MIGRATION_SQL, Kept, SESSIONS_MIGRATION_SQL, SessionStore, SessionStoreError,
        random_text,
    };
}

pub mod key_expr {
    //! Key expression utilities re-exports from `ironstar-event-bus` crate.
    pub use ironstar_event_bus::{
        ALL_EVENTS, DOUBLE_WILD, EVENTS_ROOT, EventKeyExpr, KeyExprParseError as ParseError,
        SINGLE_WILD, aggregate_instance_pattern, aggregate_type_pattern, event_key,
        event_key_without_sequence,
    };
}

pub mod analytics {
    //! Tables and queries, from the `ironstar-analytics-infra` crate.
    pub use ironstar_analytics_infra::{
        AnalyticsInfraError, Limits, NewColumn, Readable, Rows, Stored, Tables, Take, Values,
        Worker, worker,
    };
}

// Original code modules kept as real files
pub mod assets;
pub mod error;
pub mod telemetry;

pub use analytics::Tables;
pub use assets::{AssetManifest, StaticAssets, create_static_router, static_file_handler};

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
pub use error::{InfrastructureError, InfrastructureErrorKind};
pub use event_bus::workspace::{
    ALL_WORKSPACE_AGGREGATE_TYPES, DASHBOARD_TYPE, SAVED_QUERY_TYPE, USER_PREFERENCES_TYPE,
    WORKSPACE_TYPE, WorkspaceSubscriberFactory, dashboard_events_pattern,
    saved_query_events_pattern, user_preferences_events_pattern, workspace_events_pattern,
};
pub use event_bus::{
    EventBus, ZenohEventBus, open_embedded_session, publish_events_fire_and_forget,
    zenoh_embedded_config,
};
pub use event_store::{
    EVENTS_MIGRATION_SQL, EventRepository, EventStoreError, EventStoreErrorKind, StoredEvent,
};
pub use key_expr::{
    ALL_EVENTS, DOUBLE_WILD, EVENTS_ROOT, EventKeyExpr, ParseError as KeyExprParseError,
    SINGLE_WILD, aggregate_instance_pattern, aggregate_type_pattern, event_key,
    event_key_without_sequence,
};
pub use session_store::{
    KEYS_MIGRATION_SQL, Kept, SESSIONS_MIGRATION_SQL, SessionStore, SessionStoreError, random_text,
};
pub use telemetry::Telemetry;
