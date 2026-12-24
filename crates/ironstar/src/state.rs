//! Application state shared across HTTP handlers.
//!
//! AppState is the central state container for the application. It holds all
//! infrastructure dependencies and is passed to handlers via axum's State extractor.
//!
//! # Design
//!
//! AppState uses optional fields for capabilities that may not be available:
//!
//! - `event_bus: Option<Arc<ZenohEventBus>>` — pub/sub for SSE feeds
//! - `session_store: Option<Arc<dyn SessionStore>>` — authentication sessions
//! - `tables: Option<Tables>` — tables for queries and charts
//!
//! This allows the application to start with reduced functionality when some
//! infrastructure is unavailable or disabled.
//!
//! # FromRef pattern
//!
//! Domain-specific states implement `FromRef<AppState>` to allow handlers to
//! extract only the dependencies they need:
//!
//! ```rust,ignore
//! async fn list_todos(State(todo_state): State<TodoAppState>) -> impl IntoResponse {
//!     // Handler receives only Todo-related state
//! }
//! ```

use crate::application::query_session::RunningQuery;
use crate::domain::dashboard::{DashboardCommand, DashboardEvent};
use crate::domain::saved_query::{SavedQueryCommand, SavedQueryEvent};
use crate::domain::todo::commands::TodoCommand;
use crate::domain::todo::events::TodoEvent;
use crate::domain::user_preferences::{UserPreferencesCommand, UserPreferencesEvent};
use crate::domain::workspace::{WorkspaceCommand, WorkspaceEvent};
use crate::domain::workspace_preferences::{
    WorkspacePreferencesCommand, WorkspacePreferencesEvent,
};
use crate::domain::{CatalogCommand, CatalogEvent, QuerySessionCommand, QuerySessionEvent};
use crate::infrastructure::{
    AssetManifest, SqliteEventRepository, SqliteSessionStore, Tables, ZenohEventBus,
};
use crate::presentation::analytics::AnalyticsAppState;
use crate::presentation::health::HealthState;
use crate::presentation::metrics::MetricsState;
use crate::presentation::todo::TodoAppState;
use crate::presentation::workspace::WorkspaceAppState;
use axum::extract::FromRef;
use metrics_exporter_prometheus::PrometheusHandle;
use sqlx::sqlite::SqlitePool;
use std::sync::Arc;

// Re-export Session for convenience.
pub use crate::infrastructure::Session;

/// Central application state container.
///
/// This struct holds all infrastructure dependencies needed by HTTP handlers.
/// Use `FromRef` implementations to extract domain-specific subsets of state.
#[derive(Clone)]
pub struct AppState {
    /// SQLite connection pool for event store and sessions.
    pub db_pool: SqlitePool,

    /// Asset manifest for static file resolution.
    pub assets: AssetManifest,

    /// Optional Zenoh event bus for pub/sub.
    ///
    /// When `None`, events are persisted but not published to subscribers.
    /// SSE feeds will still work via polling from the event store.
    pub event_bus: Option<Arc<ZenohEventBus>>,

    /// Optional session store for authentication.
    ///
    /// When `None`, authentication is disabled.
    pub session_store: Option<Arc<SqliteSessionStore>>,

    /// The tables for queries and charts. When `None`, they answer that there are none.
    pub tables: Option<Tables>,

    /// The query that is being worked on.
    pub running_query: RunningQuery,

    /// Prometheus metrics handle for rendering exposition format.
    ///
    /// Used by the `/metrics` endpoint to render accumulated metrics on demand.
    pub prometheus_handle: PrometheusHandle,

    /// Shared Todo event repository.
    ///
    /// Cached here to avoid recreating for each request.
    todo_repo: Arc<SqliteEventRepository<TodoCommand, TodoEvent>>,

    /// Shared Catalog event repository.
    catalog_repo: Arc<SqliteEventRepository<CatalogCommand, CatalogEvent>>,

    /// Shared QuerySession event repository.
    query_session_repo: Arc<SqliteEventRepository<QuerySessionCommand, QuerySessionEvent>>,

    /// Shared Workspace event repository.
    workspace_repo: Arc<SqliteEventRepository<WorkspaceCommand, WorkspaceEvent>>,

    /// Shared Dashboard event repository.
    dashboard_repo: Arc<SqliteEventRepository<DashboardCommand, DashboardEvent>>,

    /// Shared SavedQuery event repository.
    saved_query_repo: Arc<SqliteEventRepository<SavedQueryCommand, SavedQueryEvent>>,

    /// Shared UserPreferences event repository.
    user_preferences_repo: Arc<SqliteEventRepository<UserPreferencesCommand, UserPreferencesEvent>>,

    /// Shared WorkspacePreferences event repository.
    workspace_preferences_repo:
        Arc<SqliteEventRepository<WorkspacePreferencesCommand, WorkspacePreferencesEvent>>,
}

impl AppState {
    /// Create a new AppState with required dependencies.
    ///
    /// Optional capabilities (event_bus, session_store, analytics) can be set
    /// using the builder-style methods.
    #[must_use]
    pub fn new(
        db_pool: SqlitePool,
        assets: AssetManifest,
        prometheus_handle: PrometheusHandle,
    ) -> Self {
        let todo_repo = Arc::new(SqliteEventRepository::new(db_pool.clone()));
        let catalog_repo = Arc::new(SqliteEventRepository::new(db_pool.clone()));
        let query_session_repo = Arc::new(SqliteEventRepository::new(db_pool.clone()));
        let workspace_repo = Arc::new(SqliteEventRepository::new(db_pool.clone()));
        let dashboard_repo = Arc::new(SqliteEventRepository::new(db_pool.clone()));
        let saved_query_repo = Arc::new(SqliteEventRepository::new(db_pool.clone()));
        let user_preferences_repo = Arc::new(SqliteEventRepository::new(db_pool.clone()));
        let workspace_preferences_repo = Arc::new(SqliteEventRepository::new(db_pool.clone()));

        Self {
            db_pool,
            assets,
            event_bus: None,
            session_store: None,
            tables: None,
            running_query: RunningQuery::default(),
            prometheus_handle,
            todo_repo,
            catalog_repo,
            query_session_repo,
            workspace_repo,
            dashboard_repo,
            saved_query_repo,
            user_preferences_repo,
            workspace_preferences_repo,
        }
    }

    /// Set the Zenoh event bus.
    #[must_use]
    pub fn with_event_bus(mut self, event_bus: Arc<ZenohEventBus>) -> Self {
        self.event_bus = Some(event_bus);
        self
    }

    /// Set the session store.
    #[must_use]
    pub fn with_session_store(mut self, session_store: Arc<SqliteSessionStore>) -> Self {
        self.session_store = Some(session_store);
        self
    }

    /// Set the tables.
    #[must_use]
    pub fn with_tables(mut self, tables: Tables) -> Self {
        self.tables = Some(tables);
        self
    }

    /// Check if the event bus is available.
    #[must_use]
    pub fn has_event_bus(&self) -> bool {
        self.event_bus.is_some()
    }

    /// Check if the session store is available.
    #[must_use]
    pub fn has_session_store(&self) -> bool {
        self.session_store.is_some()
    }
}

// =============================================================================
// FromRef implementations for domain-specific states
// =============================================================================

impl FromRef<AppState> for TodoAppState {
    fn from_ref(app_state: &AppState) -> Self {
        Self {
            repo: Arc::clone(&app_state.todo_repo),
            event_bus: app_state.event_bus.clone(),
        }
    }
}

impl FromRef<AppState> for AnalyticsAppState {
    fn from_ref(app_state: &AppState) -> Self {
        Self {
            catalog_repo: Arc::clone(&app_state.catalog_repo),
            query_session_repo: Arc::clone(&app_state.query_session_repo),
            event_bus: app_state.event_bus.clone(),
            tables: app_state.tables.clone(),
            running_query: app_state.running_query.clone(),
        }
    }
}

impl FromRef<AppState> for WorkspaceAppState {
    fn from_ref(app_state: &AppState) -> Self {
        Self {
            workspace_repo: Arc::clone(&app_state.workspace_repo),
            dashboard_repo: Arc::clone(&app_state.dashboard_repo),
            saved_query_repo: Arc::clone(&app_state.saved_query_repo),
            user_preferences_repo: Arc::clone(&app_state.user_preferences_repo),
            workspace_preferences_repo: Arc::clone(&app_state.workspace_preferences_repo),
            event_bus: app_state.event_bus.clone(),
        }
    }
}

impl FromRef<AppState> for HealthState {
    fn from_ref(app_state: &AppState) -> Self {
        Self {
            db_pool: app_state.db_pool.clone(),
        }
    }
}

impl FromRef<AppState> for MetricsState {
    fn from_ref(app_state: &AppState) -> Self {
        Self {
            prometheus_handle: app_state.prometheus_handle.clone(),
        }
    }
}

impl FromRef<AppState> for AssetManifest {
    fn from_ref(app_state: &AppState) -> Self {
        app_state.assets.clone()
    }
}

impl FromRef<AppState> for SqlitePool {
    fn from_ref(app_state: &AppState) -> Self {
        app_state.db_pool.clone()
    }
}

impl FromRef<AppState> for Option<Tables> {
    fn from_ref(app_state: &AppState) -> Self {
        app_state.tables.clone()
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use crate::infrastructure::metrics::test_prometheus_handle;
    use sqlx::sqlite::SqlitePoolOptions;

    async fn create_test_pool() -> SqlitePool {
        SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("test pool")
    }

    #[tokio::test]
    async fn app_state_creation() {
        let pool = create_test_pool().await;
        let assets = AssetManifest::default();
        let handle = test_prometheus_handle();

        let state = AppState::new(pool, assets, handle);

        assert!(!state.has_event_bus());
        assert!(!state.has_session_store());
        assert!(state.tables.is_none());
    }

    #[tokio::test]
    async fn from_ref_todo_app_state() {
        let pool = create_test_pool().await;
        let assets = AssetManifest::default();
        let handle = test_prometheus_handle();
        let state = AppState::new(pool, assets, handle);

        let todo_state: TodoAppState = TodoAppState::from_ref(&state);

        // TodoAppState should have None event_bus when AppState has None
        assert!(todo_state.event_bus.is_none());
    }

    #[tokio::test]
    async fn from_ref_health_state() {
        let pool = create_test_pool().await;
        let assets = AssetManifest::default();
        let handle = test_prometheus_handle();
        let state = AppState::new(pool, assets, handle);

        let _health_state: HealthState = HealthState::from_ref(&state);
        // HealthState successfully extracted
    }

    #[tokio::test]
    async fn from_ref_metrics_state() {
        let pool = create_test_pool().await;
        let assets = AssetManifest::default();
        let handle = test_prometheus_handle();
        let state = AppState::new(pool, assets, handle);

        let metrics_state: MetricsState = MetricsState::from_ref(&state);
        // MetricsState should render without error
        let output = metrics_state.prometheus_handle.render();
        assert!(output.is_empty() || output.contains('#'));
    }
}
