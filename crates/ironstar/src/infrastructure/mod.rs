//! Infrastructure layer - effect implementations for persistence and messaging.
//!
//! This layer provides concrete implementations of I/O operations. All functions
//! and methods here are `async` because they perform side effects: database
//! queries, network calls, file operations, or inter-process communication.
//!
//! # Async-only by design
//!
//! Every public function in this module must be `async`. This is a deliberate
//! architectural constraint that enforces the effect boundary:
//!
//! - **Domain layer**: sync, pure, no I/O
//! - **Application layer**: async orchestration around sync domain calls
//! - **Infrastructure layer**: async, effectful, all I/O lives here
//!
//! If you find yourself writing a sync function in infrastructure, it likely
//! belongs in the domain layer or is a private helper that should be inlined.
//!
//! # Port/adapter pattern
//!
//! Infrastructure implements port traits defined in the interfaces crate.
//! This enables dependency inversion: application code depends on abstract
//! interfaces, not concrete implementations.
//!
//! ```rust,ignore
//! // Port trait (in ironstar-interfaces)
//! #[async_trait]
//! pub trait EventStore: Send + Sync {
//!     async fn append(&self, events: Vec<NewEvent>) -> Result<(), EventStoreError>;
//!     async fn load_stream(&self, stream_id: &str) -> Result<Vec<StoredEvent>, EventStoreError>;
//! }
//!
//! // Adapter (in this module)
//! pub struct TursoEventStore {
//!     pool: Database,
//! }
//!
//! #[async_trait]
//! impl EventStore for TursoEventStore {
//!     async fn append(&self, events: Vec<NewEvent>) -> Result<(), EventStoreError> {
//!         // Turso-specific implementation
//!     }
//!     // ...
//! }
//! ```
//!
//! # Effect categories
//!
//! This layer handles several categories of effects:
//!
//! | Category | Examples | Rust types |
//! |----------|----------|------------|
//! | Persistence | Event store, session store, projections | `Database` |
//! | Messaging | Event bus, pub/sub | `zenoh::Publisher`, `tokio::broadcast` |
//! | Tables | Data sets, queries | `Tables`, on Lance and DataFusion |
//! | External APIs | OAuth providers, third-party services | `reqwest::Client` |
//!
//! # Testability
//!
//! Infrastructure adapters should be swappable for testing. Common patterns:
//!
//! - **In-memory implementations**: Fast, isolated unit tests
//! - **Test containers**: Integration tests with real databases
//! - **Mock servers**: External API testing with `wiremock`
//!
//! ```rust,ignore
//! // In-memory adapter for testing
//! pub struct InMemoryEventStore {
//!     events: Arc<RwLock<Vec<StoredEvent>>>,
//! }
//!
//! #[async_trait]
//! impl EventStore for InMemoryEventStore {
//!     async fn append(&self, events: Vec<NewEvent>) -> Result<(), EventStoreError> {
//!         let mut store = self.events.write().await;
//!         store.extend(events.into_iter().map(StoredEvent::from));
//!         Ok(())
//!     }
//! }
//! ```
//!
//! # What belongs here
//!
//! - Database adapters (event store, session store, projections)
//! - Message bus adapters (Zenoh publisher/subscriber, broadcast channels)
//! - Tables and queries on them (Lance, DataFusion)
//! - External service clients (OAuth, HTTP APIs)
//! - File system operations (asset loading, configuration)
//!
//! # What does NOT belong here
//!
//! - Business logic (belongs in [`crate::domain`])
//! - Request/response handling (belongs in [`crate::presentation`])
//! - Orchestration of multiple services (belongs in [`crate::application`])
//! - Synchronous functions (by design, everything here is async)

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
        Kept, SESSIONS_MIGRATION_SQL, SessionStore, SessionStoreError, random_text,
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
        AnalyticsInfraError, Limits, NewColumn, Readable, Rows, Tables, Values, Worker, worker,
    };
}

pub mod sse_stream {
    //! The stream of an open page, from the `ironstar-event-store` crate.
    pub use ironstar_event_store::{follow, notices};
}

// Original code modules kept as real files
pub mod assets;
pub mod error;
pub mod sign_in_server;
pub mod telemetry;

pub use analytics::Tables;
pub use assets::{AssetManifest, StaticAssets, create_static_router, static_file_handler};

/// The scripts that make the tables, in the order in which they came.
pub const MIGRATIONS: [&str; 4] = [
    include_str!("../../migrations/001_events.sql"),
    include_str!("../../migrations/002_sessions.sql"),
    include_str!("../../migrations/003_sign_in.sql"),
    ironstar_workflow::WORKFLOWS_MIGRATION_SQL,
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
    Kept, SESSIONS_MIGRATION_SQL, SessionStore, SessionStoreError, random_text,
};
pub use sign_in_server::{ServerError, SignInServer};
pub use sse_stream::{follow, notices};
pub use telemetry::Telemetry;
