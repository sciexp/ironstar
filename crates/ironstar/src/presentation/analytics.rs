//! Analytics HTTP handlers for Catalog and QuerySession aggregates.
//!
//! Provides REST endpoints for catalog management and query execution,
//! plus a combined SSE feed for real-time analytics event streaming.
//!
//! # Routes
//!
//! Catalog, whose choice is stored and used by no query:
//! - `POST /api/catalog/select` - Select a catalog
//! - `POST /api/catalog/refresh` - Refresh catalog metadata
//! - `GET /api/catalog` - Query current catalog state
//!
//! QuerySession:
//! - `POST /api/queries` - Start a new query
//! - `DELETE /api/queries/{id}` - Cancel a running query
//! - `GET /api/queries/{id}` - Get specific query from history
//! - `GET /api/queries` - List query history
//!
//! SSE:
//! - `GET /api/feed` - Combined Catalog + QuerySession event stream

use axum::Json;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::response::sse::Event;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tracing::instrument;
use uuid::Uuid;

use crate::application::catalog::query_catalog_state;
use crate::application::data::{DataLog, readable};
use crate::application::query_session::{
    self, QueryExecutionParams, RunningQuery, query_query_history, query_session_state,
};
use crate::application::{came_before, given};
use crate::infrastructure::error::InfrastructureError;
use crate::presentation::error::AppError;
use crate::presentation::live::live;
use crate::presentation::once::Once;
use crate::presentation::rights::{CHANGE, COMPUTE, READ};
use crate::state::AppState;
use ironstar_analytics::catalog::{
    CatalogCommand, CatalogEvent, CatalogMetadata, CatalogRef, DatasetInfo,
};
use ironstar_analytics::query_session::{QuerySessionCommand, QuerySessionEvent};
use ironstar_analytics::views::catalog::CatalogViewState;
use ironstar_analytics::views::query_session::{QueryHistoryEntry, QuerySessionViewState};
use ironstar_analytics::{QueryId, SqlQuery};
use ironstar_analytics_infra::Tables;
use ironstar_door::Verb::{Delete, Post};
use ironstar_door::{ForPrincipal, List, Mine, Principal};
use ironstar_event_bus::ZenohEventBus;
use ironstar_event_store::{EventRepository, EventStoreError};

/// Application state for Analytics handlers.
///
/// Contains event repositories for Catalog and QuerySession aggregates,
/// plus the optional event bus for SSE streaming and post-persist notification.
#[derive(Clone)]
pub struct AnalyticsAppState {
    pub catalog_repo: Arc<EventRepository<CatalogCommand, CatalogEvent>>,
    pub query_session_repo: Arc<EventRepository<QuerySessionCommand, QuerySessionEvent>>,
    pub event_bus: Option<Arc<ZenohEventBus>>,
    /// Runs the queries.
    pub tables: Option<Tables>,
    /// Says which of them may be read.
    pub data_log: DataLog,
    /// The query that is being worked on.
    pub running_query: RunningQuery,
}

impl ForPrincipal for AnalyticsAppState {
    fn of(self, principal: &Principal) -> Self {
        Self {
            catalog_repo: Arc::new(self.catalog_repo.of(principal.actor())),
            query_session_repo: Arc::new(self.query_session_repo.of(principal.actor())),
            ..self
        }
    }
}

// =============================================================================
// Route configuration
// =============================================================================

/// Creates the Analytics feature router with all endpoints.
pub fn list() -> List<AppState> {
    List::default()
        .read("/api/catalog", READ, get_catalog)
        .read("/api/queries", READ, list_query_history)
        .read("/api/queries/{id}", READ, get_query)
        .read("/api/feed", READ, analytics_feed_handler)
        .command(
            "catalog select",
            Post,
            "/api/catalog/select",
            CHANGE,
            select_catalog,
        )
        .command(
            "catalog refresh",
            Post,
            "/api/catalog/refresh",
            CHANGE,
            refresh_catalog,
        )
        .command("query start", Post, "/api/queries", COMPUTE, start_query)
        .command(
            "query cancel",
            Delete,
            "/api/queries/{id}",
            COMPUTE,
            cancel_query,
        )
}

// =============================================================================
// SSE feed
// =============================================================================

/// The kinds of events that the feed sends.
const KINDS: [&str; 2] = ["Catalog", "QuerySession"];

/// GET /api/feed - the events of the catalog and of the queries, each once and in order.
///
/// Each event has the name of its kind, its place in the log as `id`, and itself as JSON. A
/// page that comes back with `Last-Event-ID` gets what is after it.
///
/// # Response
///
/// - `200 OK` with `text/event-stream` content type
/// - `503 Service Unavailable` if event bus is not configured
#[instrument(name = "handler.analytics.feed", skip_all)]
async fn analytics_feed_handler(
    principal: Principal,
    Mine(state): Mine<AnalyticsAppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, StatusCode> {
    let last_event_id: i64 = headers
        .get("Last-Event-ID")
        .and_then(|h| h.to_str().ok())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    let log =
        EventRepository::new(state.query_session_repo.database().clone()).of(principal.actor());
    let bus = state.event_bus.as_deref();
    live(principal, bus, &KINDS, last_event_id, move |known| {
        events_since(log.clone(), known)
    })
    .await
}

/// An event of any of these kinds, passed on as it was written. Its form is theirs: whoever
/// raises that of one of these kinds raises it here.
#[derive(Clone, serde::Deserialize)]
struct AsWritten(serde_json::Value);

impl ironstar_core::EventType for AsWritten {
    fn event_type(&self) -> String {
        "AsWritten".to_owned()
    }
}

async fn events_since(
    log: EventRepository<(), AsWritten>,
    known: i64,
) -> Result<(i64, Vec<Event>), EventStoreError> {
    let events = log.fetch_since(&KINDS, known).await?;
    let latest = events.last().map_or(known, |e| e.sequence);
    let sent = events
        .into_iter()
        .map(|stored| {
            Event::default()
                .id(stored.sequence.to_string())
                .event(stored.event_type)
                .data(stored.event.0.to_string())
        })
        .collect();
    Ok((latest, sent))
}

// =============================================================================
// Catalog query handlers
// =============================================================================

/// GET /api/catalog - Query current catalog state.
#[instrument(name = "handler.catalog.get", skip_all)]
pub async fn get_catalog(
    Mine(state): Mine<AnalyticsAppState>,
) -> Result<Json<CatalogStateResponse>, AppError> {
    let view_state = query_catalog_state(&state.catalog_repo).await?;
    Ok(Json(CatalogStateResponse::from(view_state)))
}

/// Response for the catalog state query.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogStateResponse {
    pub has_catalog: bool,
    pub catalog_ref: Option<String>,
    pub metadata: Option<CatalogMetadata>,
    pub dataset_count: usize,
}

impl From<CatalogViewState> for CatalogStateResponse {
    fn from(state: CatalogViewState) -> Self {
        let has_catalog = state.has_catalog();
        let dataset_count = state.dataset_count();
        let catalog_ref = state.catalog_ref.as_ref().map(|r| r.as_str().to_string());
        Self {
            has_catalog,
            catalog_ref,
            dataset_count,
            metadata: state.metadata,
        }
    }
}

// =============================================================================
// Catalog command handlers
// =============================================================================

/// Request body for selecting a catalog.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectCatalogRequest {
    pub catalog_ref: String,
}

/// Response body for successful command operations.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalyticsCommandResponse {
    pub events_count: usize,
}

/// POST /api/catalog/select - Select a catalog.
#[instrument(name = "handler.catalog.select", skip_all)]
pub async fn select_catalog(
    Mine(state): Mine<AnalyticsAppState>,
    Once(sent, Json(request)): Once<Json<SelectCatalogRequest>>,
) -> Result<(StatusCode, Json<AnalyticsCommandResponse>), AppError> {
    let catalog_ref = CatalogRef::new(request.catalog_ref)?;
    let command = CatalogCommand::SelectCatalog {
        catalog_ref,
        selected_at: Utc::now(),
    };

    let event_bus_ref: Option<&ZenohEventBus> = state.event_bus.as_deref();
    let given = given(&state.catalog_repo, event_bus_ref, command, sent.as_ref()).await?;
    let events = given.events;

    Ok((
        StatusCode::ACCEPTED,
        Json(AnalyticsCommandResponse {
            events_count: events.len(),
        }),
    ))
}

/// Request body for refreshing catalog metadata.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefreshCatalogRequest {
    pub datasets: Vec<DatasetInfo>,
}

/// POST /api/catalog/refresh - Refresh catalog metadata.
#[instrument(name = "handler.catalog.refresh", skip_all)]
pub async fn refresh_catalog(
    Mine(state): Mine<AnalyticsAppState>,
    Once(sent, Json(request)): Once<Json<RefreshCatalogRequest>>,
) -> Result<(StatusCode, Json<AnalyticsCommandResponse>), AppError> {
    let now = Utc::now();
    let metadata = CatalogMetadata {
        datasets: request.datasets,
        last_refreshed: now,
    };
    let command = CatalogCommand::RefreshCatalogMetadata {
        metadata,
        refreshed_at: now,
    };

    let event_bus_ref: Option<&ZenohEventBus> = state.event_bus.as_deref();
    let given = given(&state.catalog_repo, event_bus_ref, command, sent.as_ref()).await?;
    let events = given.events;

    Ok((
        StatusCode::ACCEPTED,
        Json(AnalyticsCommandResponse {
            events_count: events.len(),
        }),
    ))
}

// =============================================================================
// QuerySession query handlers
// =============================================================================

/// Response for the session state query.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionStateResponse {
    pub is_idle: bool,
    pub is_in_progress: bool,
    pub status: String,
    pub completed_count: usize,
    pub failed_count: usize,
    pub canceled_count: usize,
    pub total_finished: usize,
}

impl From<&QuerySessionViewState> for SessionStateResponse {
    fn from(state: &QuerySessionViewState) -> Self {
        Self {
            is_idle: state.is_idle(),
            is_in_progress: state.is_in_progress(),
            status: format!("{:?}", state.status),
            completed_count: state.completed_count,
            failed_count: state.failed_count,
            canceled_count: state.canceled_count,
            total_finished: state.total_finished(),
        }
    }
}

/// Response for query history entries.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryHistoryResponse {
    pub history: Vec<QueryHistoryEntryResponse>,
    pub session: SessionStateResponse,
}

/// A single query history entry for JSON serialization.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryHistoryEntryResponse {
    pub query_id: Uuid,
    pub sql: String,
    pub dataset_ref: Option<String>,
    pub started_at: chrono::DateTime<Utc>,
    pub outcome: String,
}

impl From<&QueryHistoryEntry> for QueryHistoryEntryResponse {
    fn from(entry: &QueryHistoryEntry) -> Self {
        Self {
            query_id: entry.query_id.into_inner(),
            sql: entry.sql.as_str().to_string(),
            dataset_ref: entry.dataset_ref.as_ref().map(|r| r.as_str().to_string()),
            started_at: entry.started_at,
            outcome: format!("{:?}", entry.outcome),
        }
    }
}

/// GET /api/queries - List query history.
#[instrument(name = "handler.query_session.list", skip_all)]
pub async fn list_query_history(
    Mine(state): Mine<AnalyticsAppState>,
) -> Result<Json<QueryHistoryResponse>, AppError> {
    let view_state = query_session_state(&state.query_session_repo).await?;
    let history = view_state
        .query_history
        .iter()
        .map(QueryHistoryEntryResponse::from)
        .collect();

    Ok(Json(QueryHistoryResponse {
        history,
        session: SessionStateResponse::from(&view_state),
    }))
}

/// GET /api/queries/{id} - Get specific query from history.
#[instrument(name = "handler.query_session.get", skip_all)]
pub async fn get_query(
    Mine(state): Mine<AnalyticsAppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<QueryHistoryEntryResponse>, AppError> {
    let history = query_query_history(&state.query_session_repo).await?;
    let query_id = QueryId::from_uuid(id);

    let entry = history
        .iter()
        .find(|e| e.query_id == query_id)
        .ok_or_else(|| AppError::not_found("Query", id.to_string()))?;

    Ok(Json(QueryHistoryEntryResponse::from(entry)))
}

// =============================================================================
// QuerySession command handlers
// =============================================================================

/// Request body for starting a new query.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartQueryRequest {
    pub sql: String,
    pub dataset_ref: Option<String>,
}

/// POST /api/queries - Start a new analytics query.
#[instrument(name = "handler.query_session.start", skip_all)]
pub async fn start_query(
    Mine(state): Mine<AnalyticsAppState>,
    Once(sent, Json(request)): Once<Json<StartQueryRequest>>,
) -> Result<(StatusCode, Json<StartQueryResponse>), AppError> {
    // Sent again under its idempotency key, it is the query of the first time, whatever has
    // become of the tables since.
    let before = came_before(&state.query_session_repo, "QuerySession", sent.as_ref()).await?;
    let mut started = before.iter().flatten();
    let started = started.find_map(|(event, _)| QueryExecutionParams::from_event(event));
    if let (Some(events), Some(started)) = (&before, started) {
        let answer = StartQueryResponse {
            query_id: started.query_id.into_inner(),
            events_count: events.len(),
        };
        return Ok((StatusCode::ACCEPTED, Json(answer)));
    }

    let Some(tables) = state.tables.clone() else {
        return Err(InfrastructureError::analytics("there is no folder with tables").into());
    };

    let tables = readable(&tables, &state.data_log)
        .await
        .map_err(|e| InfrastructureError::analytics(e.to_string()))?;

    let query_id = QueryId::new();
    let sql = SqlQuery::new(&request.sql)?;
    let dataset_ref = request
        .dataset_ref
        .map(ironstar_analytics::DatasetRef::new)
        .transpose()?;

    let command = QuerySessionCommand::StartQuery {
        query_id,
        sql,
        dataset_ref,
        chart_config: None,
        started_at: Utc::now(),
    };

    let events = query_session::start_query(
        Arc::clone(&state.query_session_repo),
        state.event_bus.clone(),
        tables,
        &state.running_query,
        command,
        sent.as_ref(),
    )
    .await?;
    // Sent again under its idempotency key, it is the query of the first time.
    let started = events
        .iter()
        .find_map(|(event, _)| QueryExecutionParams::from_event(event));
    let query_id = started.map_or(query_id, |started| started.query_id);

    Ok((
        StatusCode::ACCEPTED,
        Json(StartQueryResponse {
            query_id: query_id.into_inner(),
            events_count: events.len(),
        }),
    ))
}

/// Response for the start query command.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartQueryResponse {
    pub query_id: Uuid,
    pub events_count: usize,
}

/// Request body for canceling a query.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CancelQueryRequest {
    #[serde(default)]
    pub reason: Option<String>,
}

/// DELETE /api/queries/{id} - Cancel a running query.
#[instrument(name = "handler.query_session.cancel", skip_all)]
pub async fn cancel_query(
    Mine(state): Mine<AnalyticsAppState>,
    Path(id): Path<Uuid>,
    Once(sent, body): Once<Option<Json<CancelQueryRequest>>>,
) -> Result<(StatusCode, Json<AnalyticsCommandResponse>), AppError> {
    let query_id = QueryId::from_uuid(id);
    let reason = body.and_then(|b| b.0.reason);
    let command = QuerySessionCommand::CancelQuery {
        query_id,
        reason,
        canceled_at: Utc::now(),
    };

    let event_bus_ref: Option<&ZenohEventBus> = state.event_bus.as_deref();
    let log = &state.query_session_repo;
    let events = given(log, event_bus_ref, command, sent.as_ref())
        .await?
        .events;

    state.running_query.stop(query_id);

    Ok((
        StatusCode::ACCEPTED,
        Json(AnalyticsCommandResponse {
            events_count: events.len(),
        }),
    ))
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use crate::application::give;
    use axum::Router;
    use axum::body::Body;
    use axum::http::Request;
    use axum::routing::get;
    use ironstar_database::Database;
    use tower::ServiceExt;

    async fn create_test_database() -> Database {
        let database = Database::in_memory().await.expect("a database");
        let tables = database.bring_up_to_date(&[ironstar_event_store::EVENTS_MIGRATION_SQL]);
        tables.await.expect("its tables");
        database
    }

    const NO_EVENT_BUS: Option<&ZenohEventBus> = None;

    fn create_analytics_state(database: Database) -> AnalyticsAppState {
        AnalyticsAppState {
            catalog_repo: Arc::new(EventRepository::new(database.clone())),
            query_session_repo: Arc::new(EventRepository::new(database.clone())),
            data_log: DataLog::new(database),
            event_bus: None,
            tables: None,
            running_query: RunningQuery::default(),
        }
    }

    fn create_router(state: AnalyticsAppState) -> Router {
        Router::new()
            .route("/api/catalog", get(get_catalog))
            .route("/api/queries", get(list_query_history).post(start_query))
            .route("/api/queries/{id}", get(get_query).delete(cancel_query))
            .layer(axum::Extension(Principal::local()))
            .with_state(state)
    }

    #[tokio::test]
    async fn get_catalog_empty_returns_no_catalog() {
        let database = create_test_database().await;
        let state = create_analytics_state(database);
        let app = create_router(state);

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/catalog")
                    .body(Body::empty())
                    .expect("request body"),
            )
            .await
            .expect("request should succeed");

        assert_eq!(response.status(), StatusCode::OK);

        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body read");
        let json: serde_json::Value = serde_json::from_slice(&body).expect("json parse");

        assert_eq!(json["hasCatalog"], false);
        assert!(json["catalogRef"].is_null());
        assert_eq!(json["datasetCount"], 0);
    }

    #[tokio::test]
    async fn get_catalog_after_select_returns_catalog() {
        let database = create_test_database().await;
        let state = create_analytics_state(database);

        let command = CatalogCommand::SelectCatalog {
            catalog_ref: CatalogRef::new("ducklake:test").unwrap(),
            selected_at: Utc::now(),
        };
        give(&state.catalog_repo, NO_EVENT_BUS, command)
            .await
            .expect("select should succeed");

        let app = create_router(state);

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/catalog")
                    .body(Body::empty())
                    .expect("request body"),
            )
            .await
            .expect("request should succeed");

        assert_eq!(response.status(), StatusCode::OK);

        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body read");
        let json: serde_json::Value = serde_json::from_slice(&body).expect("json parse");

        assert_eq!(json["hasCatalog"], true);
        assert_eq!(json["catalogRef"], "ducklake:test");
    }

    #[tokio::test]
    async fn list_queries_empty_returns_idle() {
        let database = create_test_database().await;
        let state = create_analytics_state(database);
        let app = create_router(state);

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/queries")
                    .body(Body::empty())
                    .expect("request body"),
            )
            .await
            .expect("request should succeed");

        assert_eq!(response.status(), StatusCode::OK);

        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body read");
        let json: serde_json::Value = serde_json::from_slice(&body).expect("json parse");

        assert_eq!(json["session"]["isIdle"], true);
        assert_eq!(json["history"], serde_json::json!([]));
    }

    #[tokio::test]
    async fn get_query_not_found() {
        let database = create_test_database().await;
        let state = create_analytics_state(database);
        let app = create_router(state);

        let nonexistent = Uuid::new_v4();
        let response = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/queries/{nonexistent}"))
                    .body(Body::empty())
                    .expect("request body"),
            )
            .await
            .expect("request should succeed");

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    async fn ask(app: &Router, method: &str, sql: &str) -> (StatusCode, serde_json::Value) {
        let request = Request::builder()
            .method(method)
            .uri("/api/queries")
            .header("content-type", "application/json")
            .body(Body::from(serde_json::json!({ "sql": sql }).to_string()))
            .expect("request");
        let response = app.clone().oneshot(request).await.expect("response");
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body");
        (status, serde_json::from_slice(&body).expect("json"))
    }

    /// Asks, waits until the query has ended, and says how.
    async fn ending(app: &Router, sql: &str) -> String {
        assert_eq!(ask(app, "POST", sql).await.0, StatusCode::ACCEPTED, "{sql}");
        for _ in 0..200 {
            let (_, now) = ask(app, "GET", "").await;
            if now["session"]["isInProgress"] == false {
                let last = now["history"]
                    .as_array()
                    .and_then(|h| h.last())
                    .expect("history");
                assert_eq!(last["sql"], sql);
                return last["outcome"].as_str().expect("outcome").to_owned();
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        "still running".to_owned()
    }

    struct Folder(std::path::PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("ironstar-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&path).expect("a folder");
            Self(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    async fn state_with_tables(folder: &Folder) -> AnalyticsAppState {
        let tables = Tables::open(&folder.0, ironstar_analytics_infra::Limits::default());
        AnalyticsAppState {
            tables: Some(tables.await.expect("tables")),
            ..create_analytics_state(create_test_database().await)
        }
    }

    #[tokio::test]
    async fn queries_run_one_after_another() {
        let folder = Folder::new("queries");
        let app = create_router(state_with_tables(&folder).await);

        let first = ending(&app, "select unnest([1, 2, 3])").await;
        assert!(first.starts_with("Completed { row_count: 3"), "{first}");
        let wrong = ending(&app, "select * from no_such_table").await;
        assert!(wrong.starts_with("Failed"), "{wrong}");
        let outside = ending(&app, "select * from '/etc/hosts'").await;
        assert!(outside.starts_with("Failed"), "{outside}");
        let writing = ending(&app, "copy (select 1) to 'new.csv'").await;
        assert!(writing.starts_with("Failed"), "{writing}");
        let unknown = format!("select * from {}", "x".repeat(9_000));
        let unknown = ending(&app, &unknown).await;
        assert!(
            unknown.starts_with("Failed") && unknown.len() < 700,
            "{unknown}"
        );
        let next = ending(&app, "select 1").await;
        assert!(next.starts_with("Completed { row_count: 1"), "{next}");
    }

    /// Without the key the second one is refused while the first is under way, and is a query of
    /// its own afterwards.
    #[tokio::test]
    async fn a_query_that_is_sent_again_under_its_key_is_started_once() {
        let folder = Folder::new("sent-again");
        let app = create_router(state_with_tables(&folder).await);
        let start = || {
            let request = Request::post("/api/queries")
                .header("content-type", "application/json")
                .header("idempotency-key", "form/0")
                .body(Body::from(r#"{"sql":"select 1"}"#))
                .expect("a request");
            let app = app.clone();
            async move {
                let answer = app.oneshot(request).await.expect("an answer");
                let status = answer.status();
                let body = axum::body::to_bytes(answer.into_body(), usize::MAX).await;
                let body = serde_json::from_slice(&body.expect("a body")).expect("json");
                (status, body)
            }
        };
        let first: (_, serde_json::Value) = start().await;
        assert_eq!(first.0, StatusCode::ACCEPTED);
        assert_eq!(start().await, first);
        for _ in 0..200 {
            if ask(&app, "GET", "").await.1["session"]["isInProgress"] == false {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(start().await, first);
        let (_, now) = ask(&app, "GET", "").await;
        assert_eq!(now["history"].as_array().expect("a history").len(), 1);
    }

    /// The folder of tables is asked for before a query is started. A query that was stored is
    /// answered without it.
    #[tokio::test]
    async fn a_query_that_was_stored_is_answered_though_it_would_be_refused_now() {
        let folder = Folder::new("stored");
        let with = state_with_tables(&folder).await;
        let without = AnalyticsAppState {
            tables: None,
            ..with.clone()
        };
        let start = |state: AnalyticsAppState, key: Option<&'static str>| async move {
            let mut request =
                Request::post("/api/queries").header("content-type", "application/json");
            if let Some(key) = key {
                request = request.header("idempotency-key", key);
            }
            let request = request.body(Body::from(r#"{"sql":"select 1"}"#));
            let app = create_router(state);
            let answer = app.oneshot(request.expect("a request")).await;
            let answer = answer.expect("an answer");
            let status = answer.status();
            let body = axum::body::to_bytes(answer.into_body(), usize::MAX).await;
            let body: serde_json::Value =
                serde_json::from_slice(&body.expect("a body")).expect("json");
            (status, body)
        };
        let first = start(with, Some("form/0")).await;
        assert_eq!(first.0, StatusCode::ACCEPTED);
        assert_eq!(start(without.clone(), Some("form/0")).await, first);
        let new = start(without, None).await;
        assert_eq!(new.0, StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn canceling_ends_the_work() {
        let folder = Folder::new("cancel");
        let state = state_with_tables(&folder).await;
        let running = state.running_query.clone();
        let app = create_router(state);

        let endless = "select count(*) from generate_series(1, 100000000000) a(x) where x % 7 = 3";
        let (status, started) = ask(&app, "POST", endless).await;
        assert_eq!(status, StatusCode::ACCEPTED);
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert!(running.is_working());

        let request = Request::builder()
            .method("DELETE")
            .uri(format!(
                "/api/queries/{}",
                started["queryId"].as_str().expect("an id")
            ))
            .body(Body::empty())
            .expect("a request");
        let answer = app.clone().oneshot(request).await.expect("an answer");
        assert_eq!(answer.status(), StatusCode::ACCEPTED);
        for _ in 0..100 {
            if !running.is_working() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(!running.is_working(), "it works on");
        let next = ending(&app, "select 1").await;
        assert!(next.starts_with("Completed"), "{next}");
    }

    #[tokio::test]
    async fn without_tables_no_query_is_accepted() {
        let app = create_router(create_analytics_state(create_test_database().await));
        assert_eq!(
            ask(&app, "POST", "select 1").await.0,
            StatusCode::SERVICE_UNAVAILABLE
        );
        assert_eq!(ask(&app, "GET", "").await.1["session"]["isIdle"], true);
    }
}
