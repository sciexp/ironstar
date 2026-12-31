//! Workspace bounded context HTTP handlers.
//!
//! Each of the five aggregate types has handlers here: Workspace, Dashboard, SavedQuery,
//! UserPreferences, and WorkspacePreferences. Not every command has a route.
//!
//! # Routes
//!
//! Query endpoints:
//! - `GET /api` - List all workspaces
//! - `GET /api/{id}/dashboard/{dashboard_id}` - Get dashboard layout
//! - `GET /api/{id}/queries` - List saved queries for a workspace
//! - `GET /api/user/preferences` - Get user preferences
//!
//! Workspace lifecycle:
//! - `POST /api` - Create a new workspace
//! - `POST /api/{id}/rename` - Rename a workspace
//! - `POST /api/{id}/visibility` - Change workspace visibility
//!
//! Dashboard management:
//! - `POST /api/{id}/dashboard` - Create a dashboard in a workspace
//! - `POST /api/{id}/dashboard/{dashboard_id}/chart` - Add a chart to a dashboard
//!
//! Saved queries:
//! - `POST /api/{id}/query` - Save a query in a workspace
//!
//! Workspace preferences:
//! - `POST /api/{id}/preferences/catalog` - Set default catalog
//! - `POST /api/{id}/preferences/catalog/clear` - Clear default catalog
//!
//! User preferences:
//! - `POST /api/user/preferences/theme` - Set user theme
//! - `POST /api/user/preferences/locale` - Set user locale

use axum::Json;
use axum::body::Bytes;
use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::Utc;
use serde::Deserialize;
use std::sync::Arc;
use tracing::instrument;
use uuid::Uuid;

use crate::application::error::CommandPipelineError;
use crate::application::workspace::{
    query_dashboard_layout, query_saved_query_list, query_user_preferences,
    query_visible_workspaces, query_workspace_list,
};
use crate::application::{give, given};
use crate::presentation::error::AppError;
use crate::presentation::once::Once;
use crate::presentation::rights::{CHANGE, READ};
use crate::state::AppState;
use ironstar_analytics::{DatasetRef, SqlQuery};
use ironstar_door::Verb::Post;
use ironstar_door::{ForPrincipal, List, Mine, Principal};
use ironstar_event_bus::ZenohEventBus;
use ironstar_event_store::EventRepository;
use ironstar_session::UserId;
use ironstar_workspace::dashboard::{ChartPlacement, DashboardId, DashboardTitle};
use ironstar_workspace::saved_query::{QueryName, SavedQueryId};
use ironstar_workspace::user_preferences::{Locale, PreferencesId, Theme};
use ironstar_workspace::workspace::{Visibility, WorkspaceId, WorkspaceName};
use ironstar_workspace::workspace_preferences::CatalogUri;
use ironstar_workspace::{
    DashboardCommand, DashboardEvent, SavedQueryCommand, SavedQueryEvent, UserPreferencesCommand,
    UserPreferencesEvent, WorkspaceCommand, WorkspaceEvent, WorkspaceListViewState,
    WorkspacePreferencesCommand, WorkspacePreferencesEvent,
};

/// Application state for Workspace bounded context handlers.
///
/// Contains event repositories for all five aggregate types and an optional
/// event bus for post-persist notification.
#[derive(Clone)]
pub struct WorkspaceAppState {
    pub workspace_repo: Arc<EventRepository<WorkspaceCommand, WorkspaceEvent>>,
    pub dashboard_repo: Arc<EventRepository<DashboardCommand, DashboardEvent>>,
    pub saved_query_repo: Arc<EventRepository<SavedQueryCommand, SavedQueryEvent>>,
    pub user_preferences_repo: Arc<EventRepository<UserPreferencesCommand, UserPreferencesEvent>>,
    pub workspace_preferences_repo:
        Arc<EventRepository<WorkspacePreferencesCommand, WorkspacePreferencesEvent>>,
    pub event_bus: Option<Arc<ZenohEventBus>>,
}

impl WorkspaceAppState {
    /// A workspace that is his. Only its owner can add something to it.
    async fn own(&self, id: Uuid) -> Result<WorkspaceId, AppError> {
        let his = query_workspace_list(&self.workspace_repo).await?;
        find(&his, id).ok_or_else(|| AppError::not_found("Workspace", id.to_string()))
    }

    /// A workspace that he may see: his own, or a public one.
    async fn visible(&self, id: Uuid) -> Result<WorkspaceId, AppError> {
        let shown = query_visible_workspaces(&self.workspace_repo).await?;
        find(&shown, id).ok_or_else(|| AppError::not_found("Workspace", id.to_string()))
    }
}

fn find(among: &WorkspaceListViewState, id: Uuid) -> Option<WorkspaceId> {
    let id = WorkspaceId::from_uuid(id);
    let is_there = among.workspaces.iter().any(|w| w.workspace_id == id);
    is_there.then_some(id)
}

impl ForPrincipal for WorkspaceAppState {
    fn of(self, principal: &Principal) -> Self {
        Self {
            workspace_repo: Arc::new(self.workspace_repo.of(principal.actor())),
            dashboard_repo: Arc::new(self.dashboard_repo.of(principal.actor())),
            saved_query_repo: Arc::new(self.saved_query_repo.of(principal.actor())),
            user_preferences_repo: Arc::new(self.user_preferences_repo.of(principal.actor())),
            workspace_preferences_repo: Arc::new(
                self.workspace_preferences_repo.of(principal.actor()),
            ),
            ..self
        }
    }
}

// =============================================================================
// Route configuration
// =============================================================================

/// Creates the Workspace feature router with query and command endpoints.
pub fn list() -> List<AppState> {
    let dashboard = "/api/{id}/dashboard/{dashboard_id}";
    let chart = "/api/{id}/dashboard/{dashboard_id}/chart";
    let catalog = "/api/{id}/preferences/catalog";
    let no_catalog = "/api/{id}/preferences/catalog/clear";
    List::default()
        .read("/api", READ, list_workspaces)
        .read(dashboard, READ, get_dashboard_layout)
        .read("/api/{id}/queries", READ, list_saved_queries)
        .read("/api/user/preferences", READ, get_user_preferences)
        .command("workspace create", Post, "/api", CHANGE, create_workspace)
        .command(
            "workspace rename",
            Post,
            "/api/{id}/rename",
            CHANGE,
            rename_workspace,
        )
        .command(
            "workspace show",
            Post,
            "/api/{id}/visibility",
            CHANGE,
            set_visibility,
        )
        .command(
            "dashboard create",
            Post,
            "/api/{id}/dashboard",
            CHANGE,
            create_dashboard,
        )
        .command("dashboard add-chart", Post, chart, CHANGE, add_chart)
        .command("query save", Post, "/api/{id}/query", CHANGE, save_query)
        .command(
            "workspace catalog",
            Post,
            catalog,
            CHANGE,
            set_default_catalog,
        )
        .command(
            "workspace no-catalog",
            Post,
            no_catalog,
            CHANGE,
            clear_default_catalog,
        )
        .command(
            "user theme",
            Post,
            "/api/user/preferences/theme",
            CHANGE,
            set_theme,
        )
        .command(
            "user locale",
            Post,
            "/api/user/preferences/locale",
            CHANGE,
            set_locale,
        )
}

// =============================================================================
// Response types
// =============================================================================

/// Response body for successful workspace command operations.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandResponse {
    /// The ID of the affected aggregate.
    pub id: Uuid,
    /// Number of events produced by this command.
    pub events_count: usize,
}

// =============================================================================
// Query response types
// =============================================================================

/// A single workspace entry in the list response.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceListItem {
    pub workspace_id: WorkspaceId,
    pub name: WorkspaceName,
    pub owner_id: UserId,
    pub visibility: Visibility,
    pub created_at: chrono::DateTime<Utc>,
}

/// Response body for the workspace list query.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceListResponse {
    pub workspaces: Vec<WorkspaceListItem>,
    pub count: usize,
}

/// Response body for the dashboard layout query.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardLayoutResponse {
    pub dashboard_id: Option<DashboardId>,
    pub workspace_id: Option<WorkspaceId>,
    pub name: Option<DashboardTitle>,
    pub placements: Vec<ChartPlacement>,
    pub chart_count: usize,
    pub tab_count: usize,
}

/// A single saved query entry in the list response.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedQueryListItem {
    pub query_id: SavedQueryId,
    pub workspace_id: WorkspaceId,
    pub name: QueryName,
    pub sql: String,
    pub dataset_ref: String,
    pub saved_at: chrono::DateTime<Utc>,
}

/// Response body for the saved query list query.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedQueryListResponse {
    pub queries: Vec<SavedQueryListItem>,
    pub count: usize,
}

/// Response body for the user preferences query.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserPreferencesResponse {
    pub preferences_id: Option<PreferencesId>,
    pub user_id: Option<UserId>,
    pub theme: Theme,
    pub locale: Locale,
    pub initialized: bool,
}

// =============================================================================
// Query handlers
// =============================================================================

/// GET /api - List all workspaces.
#[instrument(name = "handler.workspace.list", skip_all)]
pub async fn list_workspaces(
    Mine(state): Mine<WorkspaceAppState>,
) -> Result<impl IntoResponse, AppError> {
    let view_state = query_visible_workspaces::<WorkspaceCommand>(&state.workspace_repo).await?;

    let workspaces: Vec<WorkspaceListItem> = view_state
        .workspaces
        .into_iter()
        .map(|w| WorkspaceListItem {
            workspace_id: w.workspace_id,
            name: w.name,
            owner_id: w.owner_id,
            visibility: w.visibility,
            created_at: w.created_at,
        })
        .collect();
    let count = workspaces.len();

    Ok(Json(WorkspaceListResponse { workspaces, count }))
}

/// GET /api/{id}/dashboard/{dashboard_id} - Get dashboard layout.
#[instrument(name = "handler.dashboard.get_layout", skip_all)]
pub async fn get_dashboard_layout(
    Mine(state): Mine<WorkspaceAppState>,
    Path((workspace_id, dashboard_id)): Path<(Uuid, Uuid)>,
) -> Result<impl IntoResponse, AppError> {
    let workspace_id = state.visible(workspace_id).await?;
    let view_state = query_dashboard_layout::<DashboardCommand>(
        &state.dashboard_repo,
        DashboardId::from_uuid(dashboard_id),
    )
    .await?;

    if view_state.workspace_id != Some(workspace_id) {
        return Err(AppError::not_found("Dashboard", dashboard_id.to_string()));
    }

    Ok(Json(DashboardLayoutResponse {
        dashboard_id: view_state.dashboard_id,
        workspace_id: view_state.workspace_id,
        name: view_state.name,
        placements: view_state.placements,
        chart_count: view_state.chart_count,
        tab_count: view_state.tab_count,
    }))
}

/// GET /api/{id}/queries - List saved queries for a workspace.
#[instrument(name = "handler.saved_query.list", skip_all)]
pub async fn list_saved_queries(
    Mine(state): Mine<WorkspaceAppState>,
    Path(workspace_id): Path<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    let ws_id = state.visible(workspace_id).await?;
    let view_state = query_saved_query_list::<SavedQueryCommand>(&state.saved_query_repo).await?;
    let filtered = view_state.queries_for_workspace(&ws_id);

    let queries: Vec<SavedQueryListItem> = filtered
        .into_iter()
        .map(|q| SavedQueryListItem {
            query_id: q.query_id,
            workspace_id: q.workspace_id,
            name: q.name.clone(),
            sql: q.sql.clone(),
            dataset_ref: q.dataset_ref.clone(),
            saved_at: q.saved_at,
        })
        .collect();
    let count = queries.len();

    Ok(Json(SavedQueryListResponse { queries, count }))
}

/// GET /api/user/preferences - Get user preferences.
#[instrument(name = "handler.user_preferences.get", skip_all)]
pub async fn get_user_preferences(
    Mine(state): Mine<WorkspaceAppState>,
    principal: Principal,
) -> Result<impl IntoResponse, AppError> {
    let view_state = query_user_preferences::<UserPreferencesCommand>(
        &state.user_preferences_repo,
        &principal.person,
    )
    .await?;

    Ok(Json(UserPreferencesResponse {
        preferences_id: view_state.preferences_id,
        user_id: view_state.user_id,
        theme: view_state.theme,
        locale: view_state.locale,
        initialized: view_state.initialized,
    }))
}

// =============================================================================
// Request payload types
// =============================================================================

/// Request body for creating a new workspace.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateWorkspaceRequest {
    pub name: String,
    pub visibility: Visibility,
}

/// Request body for renaming a workspace.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameWorkspaceRequest {
    pub new_name: String,
}

/// Request body for changing workspace visibility.
#[derive(Debug, Deserialize)]
pub struct SetVisibilityRequest {
    pub visibility: Visibility,
}

/// Request body for creating a dashboard.
#[derive(Debug, Deserialize)]
pub struct CreateDashboardRequest {
    pub name: String,
}

/// Request body for adding a chart to a dashboard.
#[derive(Debug, Deserialize)]
pub struct AddChartRequest {
    pub placement: ChartPlacement,
}

/// Request body for saving a query.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveQueryRequest {
    pub name: String,
    pub sql: String,
    /// Asked for, because an event with an invented one cannot be corrected.
    pub dataset_ref: String,
}

/// Request body for setting the default catalog.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetDefaultCatalogRequest {
    pub catalog_uri: String,
}

/// Request body for setting user theme.
#[derive(Debug, Deserialize)]
pub struct SetThemeRequest {
    pub theme: Theme,
}

/// Request body for setting user locale.
#[derive(Debug, Deserialize)]
pub struct SetLocaleRequest {
    pub locale: String,
}

// =============================================================================
// Workspace command handlers
// =============================================================================

/// POST /api - Create a new workspace.
///
/// Returns 202 Accepted. Workspaces have no feed: a page asks `GET /api` for the new list.
#[instrument(name = "handler.workspace.create", skip_all)]
pub async fn create_workspace(
    Mine(state): Mine<WorkspaceAppState>,
    principal: Principal,
    Once(sent, Json(request)): Once<Json<CreateWorkspaceRequest>>,
) -> Result<(StatusCode, Json<CommandResponse>), AppError> {
    let id = WorkspaceId::new();
    let command = WorkspaceCommand::Create {
        workspace_id: id,
        name: request.name,
        owner_id: principal.person,
        visibility: request.visibility,
        created_at: Utc::now(),
    };

    let event_bus_ref: Option<&ZenohEventBus> = state.event_bus.as_deref();
    let given = given(&state.workspace_repo, event_bus_ref, command, sent.as_ref()).await?;
    let events = given.events;
    // Sent again under its idempotency key, it is the workspace of the first time.
    let id = events.first().map_or(id, |(event, _)| event.aggregate_id());

    Ok((
        StatusCode::ACCEPTED,
        Json(CommandResponse {
            id: id.into_inner(),
            events_count: events.len(),
        }),
    ))
}

/// POST /api/{id}/rename - Rename a workspace.
#[instrument(name = "handler.workspace.rename", skip_all)]
pub async fn rename_workspace(
    Mine(state): Mine<WorkspaceAppState>,
    Path(id): Path<Uuid>,
    Once(sent, Json(request)): Once<Json<RenameWorkspaceRequest>>,
) -> Result<(StatusCode, Json<CommandResponse>), AppError> {
    let workspace_id = WorkspaceId::from_uuid(id);
    let command = WorkspaceCommand::Rename {
        workspace_id,
        new_name: request.new_name,
        renamed_at: Utc::now(),
    };

    let event_bus_ref: Option<&ZenohEventBus> = state.event_bus.as_deref();
    let given = given(&state.workspace_repo, event_bus_ref, command, sent.as_ref()).await?;
    let events = given.events;

    Ok((
        StatusCode::ACCEPTED,
        Json(CommandResponse {
            id,
            events_count: events.len(),
        }),
    ))
}

/// POST /api/{id}/visibility - Change workspace visibility.
#[instrument(name = "handler.workspace.set_visibility", skip_all)]
pub async fn set_visibility(
    Mine(state): Mine<WorkspaceAppState>,
    Path(id): Path<Uuid>,
    Once(sent, Json(request)): Once<Json<SetVisibilityRequest>>,
) -> Result<(StatusCode, Json<CommandResponse>), AppError> {
    let workspace_id = WorkspaceId::from_uuid(id);
    let command = WorkspaceCommand::SetVisibility {
        workspace_id,
        visibility: request.visibility,
        changed_at: Utc::now(),
    };

    let event_bus_ref: Option<&ZenohEventBus> = state.event_bus.as_deref();
    let given = given(&state.workspace_repo, event_bus_ref, command, sent.as_ref()).await?;
    let events = given.events;

    Ok((
        StatusCode::ACCEPTED,
        Json(CommandResponse {
            id,
            events_count: events.len(),
        }),
    ))
}

// =============================================================================
// Dashboard command handlers
// =============================================================================

/// POST /api/{id}/dashboard - Create a dashboard in a workspace.
#[instrument(name = "handler.dashboard.create", skip_all)]
pub async fn create_dashboard(
    Mine(state): Mine<WorkspaceAppState>,
    Path(workspace_id): Path<Uuid>,
    Once(sent, Json(request)): Once<Json<CreateDashboardRequest>>,
) -> Result<(StatusCode, Json<CommandResponse>), AppError> {
    let workspace_id = state.own(workspace_id).await?;
    let dashboard_id = DashboardId::new();
    let command = DashboardCommand::CreateDashboard {
        dashboard_id,
        workspace_id,
        name: DashboardTitle::new(request.name)?,
        created_at: Utc::now(),
    };

    let event_bus_ref: Option<&ZenohEventBus> = state.event_bus.as_deref();
    let given = given(&state.dashboard_repo, event_bus_ref, command, sent.as_ref()).await?;
    let events = given.events;
    // Sent again under its idempotency key, it is the dashboard of the first time.
    let first = events.first().map(|(event, _)| event.dashboard_id());
    let dashboard_id = first.unwrap_or(dashboard_id);

    Ok((
        StatusCode::ACCEPTED,
        Json(CommandResponse {
            id: dashboard_id.into_inner(),
            events_count: events.len(),
        }),
    ))
}

/// POST /api/{id}/dashboard/{dashboard_id}/chart - Add a chart to a dashboard.
#[instrument(name = "handler.dashboard.add_chart", skip_all)]
pub async fn add_chart(
    Mine(state): Mine<WorkspaceAppState>,
    Path((workspace_id, dashboard_id)): Path<(Uuid, Uuid)>,
    Once(sent, Json(request)): Once<Json<AddChartRequest>>,
) -> Result<(StatusCode, Json<CommandResponse>), AppError> {
    state.own(workspace_id).await?;
    let db_id = DashboardId::from_uuid(dashboard_id);
    let command = DashboardCommand::AddChart {
        dashboard_id: db_id,
        placement: request.placement,
        added_at: Utc::now(),
    };

    let event_bus_ref: Option<&ZenohEventBus> = state.event_bus.as_deref();
    let given = given(&state.dashboard_repo, event_bus_ref, command, sent.as_ref()).await?;
    let events = given.events;

    Ok((
        StatusCode::ACCEPTED,
        Json(CommandResponse {
            id: dashboard_id,
            events_count: events.len(),
        }),
    ))
}

// =============================================================================
// SavedQuery command handlers
// =============================================================================

/// POST /api/{id}/query - Save a query in a workspace.
#[instrument(name = "handler.saved_query.save", skip_all)]
pub async fn save_query(
    Mine(state): Mine<WorkspaceAppState>,
    Path(workspace_id): Path<Uuid>,
    Once(sent, Json(request)): Once<Json<SaveQueryRequest>>,
) -> Result<(StatusCode, Json<CommandResponse>), AppError> {
    let workspace_id = state.own(workspace_id).await?;
    let query_id = SavedQueryId::new();
    let command = SavedQueryCommand::SaveQuery {
        query_id,
        workspace_id,
        name: QueryName::new(request.name)?,
        sql: SqlQuery::new(request.sql)?,
        dataset_ref: DatasetRef::new(request.dataset_ref)?,
        saved_at: Utc::now(),
    };

    let event_bus_ref: Option<&ZenohEventBus> = state.event_bus.as_deref();
    let given = given(
        &state.saved_query_repo,
        event_bus_ref,
        command,
        sent.as_ref(),
    )
    .await?;
    let events = given.events;
    // Sent again under its idempotency key, it is the query of the first time.
    let query_id = events
        .first()
        .map_or(query_id, |(event, _)| event.query_id());

    Ok((
        StatusCode::ACCEPTED,
        Json(CommandResponse {
            id: query_id.into_inner(),
            events_count: events.len(),
        }),
    ))
}

// =============================================================================
// Workspace preferences command handlers
// =============================================================================

/// POST /api/{id}/preferences/catalog - Set default catalog for workspace.
#[instrument(name = "handler.workspace_preferences.set_catalog", skip_all)]
pub async fn set_default_catalog(
    Mine(state): Mine<WorkspaceAppState>,
    Path(id): Path<Uuid>,
    Once(sent, Json(request)): Once<Json<SetDefaultCatalogRequest>>,
) -> Result<(StatusCode, Json<CommandResponse>), AppError> {
    let workspace_id = state.own(id).await?;

    // Ensure workspace preferences are initialized first, then set catalog
    let init_command = WorkspacePreferencesCommand::InitializeWorkspacePreferences {
        workspace_id,
        initialized_at: Utc::now(),
    };
    let event_bus_ref: Option<&ZenohEventBus> = state.event_bus.as_deref();

    let _ = give(
        &state.workspace_preferences_repo,
        event_bus_ref,
        init_command,
    )
    .await?;

    let command = WorkspacePreferencesCommand::SetDefaultCatalog {
        workspace_id,
        catalog_uri: CatalogUri::new(request.catalog_uri)
            .map_err(|e| AppError::from(CommandPipelineError::from(e)))?,
        set_at: Utc::now(),
    };

    let given = given(
        &state.workspace_preferences_repo,
        event_bus_ref,
        command,
        sent.as_ref(),
    )
    .await?;
    let events = given.events;

    Ok((
        StatusCode::ACCEPTED,
        Json(CommandResponse {
            id,
            events_count: events.len(),
        }),
    ))
}

/// POST /api/{id}/preferences/catalog/clear - Clear default catalog.
#[instrument(name = "handler.workspace_preferences.clear_catalog", skip_all)]
pub async fn clear_default_catalog(
    Mine(state): Mine<WorkspaceAppState>,
    Path(id): Path<Uuid>,
    Once(sent, _): Once<Bytes>,
) -> Result<(StatusCode, Json<CommandResponse>), AppError> {
    let workspace_id = state.own(id).await?;
    let command = WorkspacePreferencesCommand::ClearDefaultCatalog {
        workspace_id,
        cleared_at: Utc::now(),
    };

    let event_bus_ref: Option<&ZenohEventBus> = state.event_bus.as_deref();
    let given = given(
        &state.workspace_preferences_repo,
        event_bus_ref,
        command,
        sent.as_ref(),
    )
    .await?;
    let events = given.events;

    Ok((
        StatusCode::ACCEPTED,
        Json(CommandResponse {
            id,
            events_count: events.len(),
        }),
    ))
}

// =============================================================================
// User preferences command handlers
// =============================================================================

/// POST /api/user/preferences/theme - Set user theme.
#[instrument(name = "handler.user_preferences.set_theme", skip_all)]
pub async fn set_theme(
    Mine(state): Mine<WorkspaceAppState>,
    principal: Principal,
    Once(sent, Json(request)): Once<Json<SetThemeRequest>>,
) -> Result<(StatusCode, Json<CommandResponse>), AppError> {
    let user_id = principal.person;
    let prefs_id = PreferencesId::new();

    let event_bus_ref: Option<&ZenohEventBus> = state.event_bus.as_deref();

    // Initialize preferences if needed (idempotent)
    let init_command = UserPreferencesCommand::InitializePreferences {
        preferences_id: prefs_id,
        user_id,
        initialized_at: Utc::now(),
    };
    let _ = give(&state.user_preferences_repo, event_bus_ref, init_command).await?;

    let command = UserPreferencesCommand::SetTheme {
        user_id,
        theme: request.theme,
        set_at: Utc::now(),
    };

    let given = given(
        &state.user_preferences_repo,
        event_bus_ref,
        command,
        sent.as_ref(),
    )
    .await?;
    let events = given.events;

    Ok((
        StatusCode::ACCEPTED,
        Json(CommandResponse {
            id: user_id.into_inner(),
            events_count: events.len(),
        }),
    ))
}

/// POST /api/user/preferences/locale - Set user locale.
#[instrument(name = "handler.user_preferences.set_locale", skip_all)]
pub async fn set_locale(
    Mine(state): Mine<WorkspaceAppState>,
    principal: Principal,
    Once(sent, Json(request)): Once<Json<SetLocaleRequest>>,
) -> Result<(StatusCode, Json<CommandResponse>), AppError> {
    let user_id = principal.person;
    let prefs_id = PreferencesId::new();

    let event_bus_ref: Option<&ZenohEventBus> = state.event_bus.as_deref();

    let init_command = UserPreferencesCommand::InitializePreferences {
        preferences_id: prefs_id,
        user_id,
        initialized_at: Utc::now(),
    };
    let _ = give(&state.user_preferences_repo, event_bus_ref, init_command).await?;

    let command = UserPreferencesCommand::SetLocale {
        user_id,
        locale: Locale::new(request.locale)?,
        set_at: Utc::now(),
    };

    let given = given(
        &state.user_preferences_repo,
        event_bus_ref,
        command,
        sent.as_ref(),
    )
    .await?;
    let events = given.events;

    Ok((
        StatusCode::ACCEPTED,
        Json(CommandResponse {
            id: user_id.into_inner(),
            events_count: events.len(),
        }),
    ))
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use axum::Router;
    use axum::body::Body;
    use axum::http::Request;
    use axum::routing::post;
    use ironstar_database::Database;
    use tower::ServiceExt;

    async fn create_test_database() -> Database {
        let database = Database::in_memory().await.expect("a database");
        let tables = database.bring_up_to_date(&[ironstar_event_store::EVENTS_MIGRATION_SQL]);
        tables.await.expect("its tables");
        database
    }

    async fn create_workspace_router(
        workspace_repo: Arc<EventRepository<WorkspaceCommand, WorkspaceEvent>>,
        dashboard_repo: Arc<EventRepository<DashboardCommand, DashboardEvent>>,
        saved_query_repo: Arc<EventRepository<SavedQueryCommand, SavedQueryEvent>>,
    ) -> Router {
        let state = WorkspaceAppState {
            workspace_repo,
            dashboard_repo,
            saved_query_repo,
            user_preferences_repo: Arc::new(EventRepository::new(
                Database::in_memory().await.expect("a database"),
            )),
            workspace_preferences_repo: Arc::new(EventRepository::new(
                Database::in_memory().await.expect("a database"),
            )),
            event_bus: None,
        };

        Router::new()
            .route("/api", post(create_workspace))
            .route("/api/{id}/rename", post(rename_workspace))
            .route("/api/{id}/visibility", post(set_visibility))
            .layer(axum::Extension(Principal::local()))
            .with_state(state)
    }

    #[tokio::test]
    async fn create_workspace_returns_accepted() {
        let database = create_test_database().await;
        let repo = Arc::new(EventRepository::new(database.clone()));
        let db_repo = Arc::new(EventRepository::new(database.clone()));
        let sq_repo = Arc::new(EventRepository::new(database));
        let app = create_workspace_router(repo, db_repo, sq_repo).await;

        let body = serde_json::json!({
            "name": "Test Workspace",
            "visibility": "private"
        });

        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api")
                    .header("content-type", "application/json")
                    .body(Body::from(serde_json::to_string(&body).unwrap()))
                    .unwrap(),
            )
            .await
            .expect("request should succeed");

        assert_eq!(response.status(), StatusCode::ACCEPTED);

        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let resp: CommandResponse = serde_json::from_slice(&body).expect("valid JSON response");
        assert_eq!(resp.events_count, 1);
    }

    #[tokio::test]
    async fn rename_nonexistent_workspace_returns_error() {
        let database = create_test_database().await;
        let repo = Arc::new(EventRepository::new(database.clone()));
        let db_repo = Arc::new(EventRepository::new(database.clone()));
        let sq_repo = Arc::new(EventRepository::new(database));
        let app = create_workspace_router(repo, db_repo, sq_repo).await;

        let body = serde_json::json!({ "newName": "New Name" });

        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/{}/rename", Uuid::new_v4()))
                    .header("content-type", "application/json")
                    .body(Body::from(serde_json::to_string(&body).unwrap()))
                    .unwrap(),
            )
            .await
            .expect("request should succeed");

        // Should return an error status (domain error → NotFound)
        assert_ne!(response.status(), StatusCode::ACCEPTED);
    }

    async fn ask(
        app: &Router,
        method: &str,
        uri: &str,
        body: serde_json::Value,
    ) -> (StatusCode, serde_json::Value) {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .expect("request");
        let response = app.clone().oneshot(request).await.expect("response");
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body");
        (status, serde_json::from_slice(&body).unwrap_or_default())
    }

    async fn settings_router() -> Router {
        let database = create_test_database().await;
        Router::new()
            .route("/{id}/catalog", post(set_default_catalog))
            .route("/", post(create_workspace))
            .layer(axum::Extension(Principal::local()))
            .with_state(WorkspaceAppState {
                workspace_repo: Arc::new(EventRepository::new(database.clone())),
                dashboard_repo: Arc::new(EventRepository::new(database.clone())),
                saved_query_repo: Arc::new(EventRepository::new(database.clone())),
                user_preferences_repo: Arc::new(EventRepository::new(database.clone())),
                workspace_preferences_repo: Arc::new(EventRepository::new(database)),
                event_bus: None,
            })
    }

    #[tokio::test]
    async fn the_usual_catalog_can_be_set_again() {
        let app = settings_router().await;
        let new = serde_json::json!({ "name": "W", "visibility": "private" });
        let (_, made) = ask(&app, "POST", "/", new).await;
        let uri = format!("/{}/catalog", made["id"].as_str().expect("its id"));
        for catalog in ["ducklake:a", "ducklake:b", "ducklake:b"] {
            let body = serde_json::json!({ "catalogUri": catalog });
            assert_eq!(
                ask(&app, "POST", &uri, body).await.0,
                StatusCode::ACCEPTED,
                "{catalog}"
            );
        }
    }
}
