//! Application state shared across HTTP handlers.
//!
//! AppState is the central state container for the application. It holds all
//! infrastructure dependencies and is passed to handlers via axum's State extractor.
//!
//! # Design
//!
//! AppState uses optional fields for capabilities that may not be available:
//!
//! - `event_bus: Option<Arc<ZenohEventBus>>`: pub/sub for SSE feeds
//! - `tables: Option<Tables>`: tables for queries and charts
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
//! async fn list_todos(Mine(state): Mine<TodoAppState>) -> Result<impl IntoResponse, AppError> {
//!     // Handler receives only Todo-related state, with the repository of the principal who asks
//! }
//! ```

use crate::application::data::DataLog;
use crate::application::ingestion::{BUNDLED, Ingestions, Underway};
use crate::application::query_session::RunningQuery;
use crate::application::runs::Runs;
use crate::infrastructure::AssetManifest;
use crate::presentation::analytics::AnalyticsAppState;
use crate::presentation::health::HealthState;
use crate::presentation::todo::TodoAppState;
use crate::presentation::workspace::WorkspaceAppState;
use axum::extract::FromRef;
use ironstar_analytics::catalog::{CatalogCommand, CatalogEvent};
use ironstar_analytics::query_session::{QuerySessionCommand, QuerySessionEvent};
use ironstar_analytics_infra::{Tables, Worker};
use ironstar_database::Database;
use ironstar_event_bus::ZenohEventBus;
use ironstar_event_store::EventRepository;
use ironstar_todo::{TodoCommand, TodoEvent};
use ironstar_workspace::{
    DashboardCommand, DashboardEvent, SavedQueryCommand, SavedQueryEvent, UserPreferencesCommand,
    UserPreferencesEvent, WorkspaceCommand, WorkspaceEvent, WorkspacePreferencesCommand,
    WorkspacePreferencesEvent,
};
use std::sync::Arc;

/// Central application state container.
///
/// This struct holds all infrastructure dependencies needed by HTTP handlers.
/// Use `FromRef` implementations to extract domain-specific subsets of state.
#[derive(Clone)]
pub struct AppState {
    /// The file with the log and the sign-ins.
    pub database: Database,

    /// Asset manifest for static file resolution.
    pub assets: AssetManifest,

    /// Optional Zenoh event bus for pub/sub.
    ///
    /// When `None`, events are persisted but not published to subscribers.
    /// The feeds of open pages then answer with 503.
    pub event_bus: Option<Arc<ZenohEventBus>>,
    /// The tables for queries and charts. When `None`, they answer that there are none.
    pub tables: Option<Tables>,

    /// The program that computes.
    pub worker: Option<Worker>,

    /// Which attempts to bring in a dataset are being made.
    pub underway: Underway,

    /// The query that is being worked on.
    pub running_query: RunningQuery,

    /// Shared Todo event repository.
    ///
    /// Cached here to avoid recreating for each request.
    todo_repo: Arc<EventRepository<TodoCommand, TodoEvent>>,

    /// Shared Catalog event repository.
    catalog_repo: Arc<EventRepository<CatalogCommand, CatalogEvent>>,

    /// Shared QuerySession event repository.
    query_session_repo: Arc<EventRepository<QuerySessionCommand, QuerySessionEvent>>,

    /// Shared Workspace event repository.
    workspace_repo: Arc<EventRepository<WorkspaceCommand, WorkspaceEvent>>,

    /// Shared Dashboard event repository.
    dashboard_repo: Arc<EventRepository<DashboardCommand, DashboardEvent>>,

    /// Shared SavedQuery event repository.
    saved_query_repo: Arc<EventRepository<SavedQueryCommand, SavedQueryEvent>>,

    /// Shared UserPreferences event repository.
    user_preferences_repo: Arc<EventRepository<UserPreferencesCommand, UserPreferencesEvent>>,

    /// Shared WorkspacePreferences event repository.
    workspace_preferences_repo:
        Arc<EventRepository<WorkspacePreferencesCommand, WorkspacePreferencesEvent>>,
}

impl AppState {
    /// Create a new AppState with required dependencies.
    ///
    /// Optional capabilities (event_bus, tables) can be set
    /// using the builder-style methods.
    #[must_use]
    pub fn new(database: Database, assets: AssetManifest) -> Self {
        let todo_repo = Arc::new(EventRepository::new(database.clone()));
        let catalog_repo = Arc::new(EventRepository::new(database.clone()));
        let query_session_repo = Arc::new(EventRepository::new(database.clone()));
        let workspace_repo = Arc::new(EventRepository::new(database.clone()));
        let dashboard_repo = Arc::new(EventRepository::new(database.clone()));
        let saved_query_repo = Arc::new(EventRepository::new(database.clone()));
        let user_preferences_repo = Arc::new(EventRepository::new(database.clone()));
        let workspace_preferences_repo = Arc::new(EventRepository::new(database.clone()));

        Self {
            database,
            assets,
            event_bus: None,
            tables: None,
            worker: None,
            underway: Underway::default(),
            running_query: RunningQuery::default(),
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
            data_log: DataLog::new(app_state.database.clone()),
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

impl FromRef<AppState> for Runs {
    fn from_ref(app_state: &AppState) -> Self {
        Self {
            log: EventRepository::new(app_state.database.clone()),
            data: DataLog::new(app_state.database.clone()),
            tables: app_state.tables.clone(),
            worker: app_state.worker.clone(),
            event_bus: app_state.event_bus.clone(),
        }
    }
}

/// For the pages, which only look. Whoever carries the workflows adds which program runs.
impl FromRef<AppState> for Ingestions {
    fn from_ref(app_state: &AppState) -> Self {
        Self {
            data: DataLog::new(app_state.database.clone()),
            tables: app_state.tables.clone(),
            sources: &BUNDLED,
            program: None,
            underway: app_state.underway.clone(),
            event_bus: app_state.event_bus.clone(),
        }
    }
}

impl FromRef<AppState> for HealthState {
    fn from_ref(app_state: &AppState) -> Self {
        Self {
            database: app_state.database.clone(),
            live_pages: app_state.event_bus.is_some(),
            tables: app_state.tables.is_some(),
        }
    }
}

impl FromRef<AppState> for AssetManifest {
    fn from_ref(app_state: &AppState) -> Self {
        app_state.assets.current()
    }
}

impl FromRef<AppState> for Database {
    fn from_ref(app_state: &AppState) -> Self {
        app_state.database.clone()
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
    use ironstar_database::Database;

    async fn in_memory() -> Database {
        Database::in_memory().await.expect("a database")
    }

    #[tokio::test]
    async fn app_state_creation() {
        let database = in_memory().await;
        let assets = AssetManifest::default();

        let state = AppState::new(database, assets);

        assert!(!state.has_event_bus());
        assert!(state.tables.is_none());
    }

    #[tokio::test]
    async fn from_ref_todo_app_state() {
        let database = in_memory().await;
        let assets = AssetManifest::default();
        let state = AppState::new(database, assets);

        let todo_state: TodoAppState = TodoAppState::from_ref(&state);

        // TodoAppState should have None event_bus when AppState has None
        assert!(todo_state.event_bus.is_none());
    }

    #[tokio::test]
    async fn from_ref_health_state() {
        let database = in_memory().await;
        let assets = AssetManifest::default();
        let state = AppState::new(database, assets);

        let _health_state: HealthState = HealthState::from_ref(&state);
        // HealthState successfully extracted
    }
}
