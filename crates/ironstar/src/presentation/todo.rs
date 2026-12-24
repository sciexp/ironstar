//! Todo HTTP handlers.
//!
//! This module provides axum handlers for Todo query and command endpoints.
//! Handlers call the application layer functions and format responses as JSON.
//!
//! # Routes
//!
//! Query endpoints:
//! - `GET /api/todos` - List all todos
//! - `GET /api/todos/:id` - Get a single todo by ID
//!
//! Command endpoints:
//! - `POST /api/todos` - Create a new todo
//! - `POST /api/todos/:id/complete` - Complete a todo
//! - `DELETE /api/todos/:id` - Delete a todo

use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{
    Html, IntoResponse,
    sse::{Event, Sse},
};
use axum::routing::{delete as route_delete, get, post};
use chrono::Utc;
use futures::Stream;
use futures::stream::StreamExt;
use hypertext::Renderable;
use serde::Deserialize;
use std::convert::Infallible;
use std::sync::Arc;
use tracing::{instrument, warn};
use uuid::Uuid;

use crate::application::todo::{handle_todo_command_zenoh, query_all_todos, query_todo_state};
use crate::domain::signals::TodoItemView;
use crate::domain::todo::commands::TodoCommand;
use crate::domain::todo::events::TodoEvent;
use crate::domain::todo::values::TodoId;
use crate::infrastructure::assets::AssetManifest;
use crate::infrastructure::event_bus::ZenohEventBus;
use crate::infrastructure::event_store::SqliteEventRepository;
use crate::infrastructure::key_expr::aggregate_type_pattern;
use crate::infrastructure::sse_stream::SseStreamBuilder;
use crate::presentation::datastar_bridge::ToDatastarEvents;
use crate::presentation::error::AppError;
use crate::presentation::todo_templates::todo_page;
use crate::state::AppState;
use ironstar_todo::{TodoViewState, todo_view};

/// Application state for Todo handlers.
///
/// Contains the event repository for query and command operations,
/// and an optional event bus for post-persist event notification.
#[derive(Clone)]
pub struct TodoAppState {
    /// Event repository for persisting and fetching Todo events.
    pub repo: Arc<SqliteEventRepository<TodoCommand, TodoEvent>>,
    /// Optional event bus for publishing events after persistence.
    ///
    /// When `None`, events are persisted but not published to subscribers.
    /// Use `None` in tests that don't require event bus integration.
    pub event_bus: Option<Arc<ZenohEventBus>>,
}

// =============================================================================
// Route configuration
// =============================================================================

/// Creates the Todo feature router with all endpoints.
///
/// # Routes
///
/// - `GET /` - Render todo page (HTML)
/// - `GET /api` - List todos (JSON)
/// - `GET /api/:id` - Get single todo (JSON)
/// - `POST /api` - Create todo (JSON)
/// - `POST /api/:id/complete` - Complete todo (JSON)
/// - `POST /api/:id/uncomplete` - Open a completed todo again (JSON)
/// - `DELETE /api/:id` - Delete todo (JSON)
/// - `DELETE /api/completed` - Delete all completed todos (JSON)
/// - `GET /api/feed` - SSE feed (placeholder)
pub fn routes() -> Router<AppState> {
    let router = Router::new()
        // HTML page endpoint
        .route("/", get(todo_page_handler))
        // JSON API endpoints (separate routes for each method)
        .route("/api", get(list_todos))
        .route("/api", post(create_todo))
        .route("/api/{id}", get(get_todo))
        .route("/api/{id}", route_delete(delete_todo))
        .route("/api/{id}/complete", post(complete_todo))
        .route("/api/{id}/uncomplete", post(uncomplete_todo))
        .route("/api/completed", route_delete(clear_completed))
        // SSE feed endpoint (placeholder for now)
        .route("/api/feed", get(todo_feed_handler));

    // Test-only: purge endpoint for E2E test isolation (debug builds only)
    #[cfg(debug_assertions)]
    let router = router.route("/api", route_delete(purge_all_todos));

    router
}

/// GET / - Render the todo page with current todos.
#[instrument(name = "handler.todo.page", skip(state, manifest))]
async fn todo_page_handler(
    State(state): State<TodoAppState>,
    State(manifest): State<AssetManifest>,
) -> Result<impl IntoResponse, AppError> {
    // Query current todos
    let view_state = query_all_todos(&state.repo).await?;

    // Render page with manifest-resolved asset paths
    let html = todo_page(&manifest, &view_state.todos).render();

    Ok(Html(html.into_inner()))
}

/// GET /api/feed - SSE stream for real-time todo updates.
///
/// Provides a Datastar-formatted SSE feed for the Todo aggregate. The feed
/// projects domain events through the Todo View to produce HTML fragments
/// that Datastar morphs into the DOM via `datastar-patch-elements` events.
///
/// 1. Supports reconnection via `Last-Event-ID` header
/// 2. Replays all historical events since the client's last known position,
///    folding them into a `TodoViewState` and emitting the rendered HTML
/// 3. Streams live events by applying each to the running view state and
///    emitting updated HTML fragments
/// 4. Sends keep-alive comments every 15 seconds
///
/// # Critical invariant: subscribe-before-replay
///
/// The Zenoh subscription is established **before** querying historical events.
/// This prevents race conditions where events arrive during replay and get missed.
///
/// # Response
///
/// - `200 OK` with `text/event-stream` content type
/// - `503 Service Unavailable` if event bus is not configured
///
/// # SSE event format
///
/// Each event is a `datastar-patch-elements` event with HTML fragments:
///
/// ```text
/// event: datastar-patch-elements
/// id: 3
/// data: selector #todo-list
/// data: elements <ul id="todo-list"><li>...</li></ul>
///
/// event: datastar-patch-elements
/// data: selector #todo-app footer
/// data: elements <footer>...</footer>
///
/// : keepalive
/// ```
#[instrument(name = "handler.todo.feed", skip(state, headers))]
async fn todo_feed_handler(
    State(state): State<TodoAppState>,
    headers: HeaderMap,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>> + Send>, StatusCode> {
    // Require event bus for SSE feed
    let event_bus = state.event_bus.as_ref().ok_or_else(|| {
        warn!("Todo feed requested but event bus not configured");
        StatusCode::SERVICE_UNAVAILABLE
    })?;

    // Extract Last-Event-ID for reconnection support
    let last_event_id: i64 = headers
        .get("Last-Event-ID")
        .and_then(|h| h.to_str().ok())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    // CRITICAL INVARIANT: Subscribe BEFORE loading historical events.
    // This prevents race conditions where events arrive during replay and get missed.
    // Events published while we query historical data are buffered by the subscriber.
    let subscriber = event_bus
        .session()
        .declare_subscriber(aggregate_type_pattern("Todo"))
        .await
        .map_err(|e| {
            warn!(error = %e, "Failed to create Zenoh subscriber for Todo feed");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;

    // Query historical events AFTER subscribing
    let historical_events = state
        .repo
        .query_since_sequence(last_event_id)
        .await
        .map_err(|e| {
            warn!(error = %e, "Failed to query historical events for Todo feed");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;

    // Fold historical events into view state
    let view = todo_view();
    let mut view_state = TodoViewState::default();
    let mut latest_seq: i64 = 0;
    for stored in &historical_events {
        view_state = (view.evolve)(&view_state, &stored.event);
        latest_seq = stored.sequence;
    }

    // Create replay stream: render projected state as Datastar PatchElements events.
    // Set the Last-Event-ID on the final event so clients can reconnect from this point.
    let replay_events = view_state_to_sse_events(&view_state, latest_seq);
    let replay_stream = futures::stream::iter(replay_events);

    // Create live stream: apply each Zenoh event to the running view state and
    // emit updated HTML fragments. State is threaded through using scan.
    let event_stream = futures::stream::unfold(subscriber, |sub| async move {
        match sub.recv_async().await {
            Ok(sample) => Some((sample, sub)),
            Err(_) => None,
        }
    });

    let live_stream = event_stream
        .filter_map(|sample| async move {
            let payload = sample.payload().to_bytes();
            match serde_json::from_slice::<TodoEvent>(&payload) {
                Ok(event) => Some(event),
                Err(e) => {
                    warn!(
                        key_expr = %sample.key_expr(),
                        error = %e,
                        "Failed to deserialize Zenoh sample in Todo feed, skipping"
                    );
                    None
                }
            }
        })
        .scan(view_state, |state, event| {
            let view = todo_view();
            *state = (view.evolve)(state, &event);
            let events: Vec<Result<Event, Infallible>> =
                state.to_datastar_events().into_iter().map(Ok).collect();
            futures::future::ready(Some(futures::stream::iter(events)))
        })
        .flatten();

    // Build combined stream with 15-second keep-alive
    let builder = SseStreamBuilder::new().with_keep_alive_secs(15);
    let stream = builder.build_with_streams(replay_stream, live_stream);

    Ok(Sse::new(stream))
}

/// Convert a `TodoViewState` into SSE events with optional Last-Event-ID tracking.
///
/// Renders the view state as Datastar `PatchElements` events. When `latest_seq` is
/// non-zero (historical events were replayed), the sequence number is set as the
/// SSE event ID on the final event to support `Last-Event-ID` reconnection.
fn view_state_to_sse_events(
    view_state: &TodoViewState,
    latest_seq: i64,
) -> Vec<Result<Event, Infallible>> {
    use crate::presentation::datastar_bridge::render_patch_elements_with_selector;
    use crate::presentation::todo_templates::{todo_footer, todo_list};

    let mut events = Vec::new();

    // Render the todo list targeting #todo-list
    let id_str = if latest_seq > 0 {
        Some(latest_seq.to_string())
    } else {
        None
    };

    // Always emit both list and footer events. The footer element is
    // always present in the DOM (hidden when empty) so Datastar can
    // morph it when transitioning from zero to non-zero todos. The
    // sequence ID goes on the last event for reconnection support.
    events.push(Ok(render_patch_elements_with_selector(
        todo_list(&view_state.todos),
        "#todo-list",
        None,
    )));
    let active = view_state.active_count();
    events.push(Ok(render_patch_elements_with_selector(
        todo_footer(active, view_state.completed_count),
        "#todo-app footer",
        id_str.as_deref(),
    )));

    events
}

/// Response type for the todo list endpoint.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TodoListResponse {
    /// List of all non-deleted todos.
    pub todos: Vec<TodoItemView>,
    /// Total count of todos.
    pub count: usize,
    /// Count of completed todos.
    pub completed_count: usize,
    /// Count of active (non-completed) todos.
    pub active_count: usize,
}

/// GET /api/todos - List all todos.
///
/// Returns all non-deleted todos across all aggregates by replaying
/// events through the View.
///
/// # Response
///
/// - `200 OK` with JSON body containing todos list and counts
/// - `500 Internal Server Error` on database/infrastructure failure
///
/// # Example response
///
/// ```json
/// {
///   "todos": [
///     { "id": "550e8400-...", "text": "Buy groceries", "completed": false },
///     { "id": "6ba7b810-...", "text": "Walk the dog", "completed": true }
///   ],
///   "count": 2,
///   "completedCount": 1,
///   "activeCount": 1
/// }
/// ```
#[instrument(name = "handler.todo.list", skip(state))]
pub async fn list_todos(State(state): State<TodoAppState>) -> Result<impl IntoResponse, AppError> {
    let view_state = query_all_todos(&state.repo).await?;

    let active_count = view_state.active_count();
    let response = TodoListResponse {
        todos: view_state.todos,
        count: view_state.count,
        completed_count: view_state.completed_count,
        active_count,
    };

    Ok(Json(response))
}

/// GET /api/todos/:id - Get a single todo by ID.
///
/// Returns the specified todo if it exists and is not deleted.
///
/// # Path parameters
///
/// - `id` - UUID of the todo to retrieve
///
/// # Response
///
/// - `200 OK` with JSON body containing the todo
/// - `404 Not Found` if the todo doesn't exist or is deleted
/// - `400 Bad Request` if the ID is not a valid UUID
/// - `500 Internal Server Error` on database/infrastructure failure
///
/// # Example response
///
/// ```json
/// { "id": "550e8400-...", "text": "Buy groceries", "completed": false }
/// ```
#[instrument(name = "handler.todo.get", skip(state), fields(todo_id = %id))]
pub async fn get_todo(
    State(state): State<TodoAppState>,
    Path(id): Path<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    let todo_id = TodoId::from_uuid(id);
    let view_state = query_todo_state(&state.repo, &todo_id).await?;

    // The view state for a single aggregate will have at most one todo
    // If the todo was deleted, the list will be empty
    match view_state.todos.into_iter().next() {
        Some(todo) => Ok((StatusCode::OK, Json(todo))),
        None => Err(AppError::not_found("Todo", id.to_string())),
    }
}

// =============================================================================
// Command handlers
// =============================================================================

/// Request body for creating a new todo.
#[derive(Debug, Deserialize)]
pub struct CreateTodoRequest {
    /// The text content of the todo item.
    pub text: String,
}

/// Response body for successful command operations.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandResponse {
    /// The ID of the affected todo.
    pub id: Uuid,
    /// Number of events produced by this command.
    pub events_count: usize,
}

// =============================================================================
// Test-only handlers (debug builds only)
// =============================================================================

/// DELETE /api - Purge all Todo events for E2E test isolation.
///
/// This handler exists only in debug builds. It performs a hard reset of the
/// Todo event store by temporarily disabling the immutability trigger,
/// deleting all Todo events, and re-enabling the trigger.
///
/// This bypasses event sourcing intentionally: E2E test isolation requires
/// a clean slate, not soft-deleted aggregates that still contribute events.
///
/// # Response
///
/// - `200 OK` with JSON body containing the number of deleted events
/// - `500 Internal Server Error` on database failure
#[cfg(debug_assertions)]
#[instrument(name = "handler.todo.purge_all", skip(state))]
async fn purge_all_todos(
    State(state): State<TodoAppState>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let pool = state.repo.pool();

    // Temporarily disable the immutability trigger, delete, then restore.
    // Wrap in a transaction for atomicity.
    let mut tx = pool.begin().await.map_err(|e| {
        warn!(error = %e, "Failed to begin transaction for purge");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    sqlx::query("DROP TRIGGER IF EXISTS prevent_event_delete")
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            warn!(error = %e, "Failed to drop delete trigger");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;

    let result = sqlx::query("DELETE FROM events WHERE aggregate_type = 'Todo'")
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            warn!(error = %e, "Failed to delete todo events");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;

    let deleted_count = result.rows_affected();

    sqlx::query(
        "CREATE TRIGGER IF NOT EXISTS prevent_event_delete \
         BEFORE DELETE ON events \
         BEGIN \
             SELECT RAISE(ABORT, 'Events are immutable: DELETE not allowed'); \
         END",
    )
    .execute(&mut *tx)
    .await
    .map_err(|e| {
        warn!(error = %e, "Failed to recreate delete trigger");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    tx.commit().await.map_err(|e| {
        warn!(error = %e, "Failed to commit purge transaction");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    tracing::info!(deleted_count, "purged all Todo events for test isolation");

    Ok(Json(serde_json::json!({
        "deleted": deleted_count,
    })))
}

/// POST /api/todos - Create a new todo.
///
/// Creates a new todo item with the given text. The ID is generated server-side.
/// Timestamps are injected at this boundary layer.
///
/// # Request body
///
/// ```json
/// { "text": "Buy groceries" }
/// ```
///
/// # Response
///
/// - `202 Accepted` with JSON body containing the created todo ID
/// - `400 Bad Request` if text validation fails (empty or too long)
/// - `500 Internal Server Error` on infrastructure failure
///
/// Returns 202 (not 201) because full state is delivered via SSE streams.
/// The response acknowledges the command was accepted; clients observe
/// state changes through their SSE subscriptions.
///
/// # Example response
///
/// ```json
/// { "id": "550e8400-...", "eventsCount": 1 }
/// ```
#[instrument(name = "handler.todo.create", skip(state, request))]
pub async fn create_todo(
    State(state): State<TodoAppState>,
    Json(request): Json<CreateTodoRequest>,
) -> Result<(StatusCode, Json<CommandResponse>), AppError> {
    let id = TodoId::new();
    let command = TodoCommand::Create {
        id,
        text: request.text,
        created_at: Utc::now(),
    };

    // Convert Arc<ZenohEventBus> to &ZenohEventBus for the generic call
    let event_bus_ref: Option<&ZenohEventBus> = state.event_bus.as_deref();
    let events = handle_todo_command_zenoh(Arc::clone(&state.repo), event_bus_ref, command).await?;

    let response = CommandResponse {
        id: id.into_inner(),
        events_count: events.len(),
    };

    Ok((StatusCode::ACCEPTED, Json(response)))
}

/// POST /api/todos/:id/complete - Complete a todo.
///
/// Marks the specified todo as completed. Idempotent: completing an already
/// completed todo returns success with no new events.
///
/// # Path parameters
///
/// - `id` - UUID of the todo to complete
///
/// # Response
///
/// - `202 Accepted` with JSON body containing event count
/// - `400 Bad Request` if the ID is not a valid UUID
/// - `404 Not Found` if the todo doesn't exist
/// - `409 Conflict` if the todo is in a state that cannot be completed (deleted)
/// - `500 Internal Server Error` on infrastructure failure
///
/// # Example response
///
/// ```json
/// { "id": "550e8400-...", "eventsCount": 1 }
/// ```
#[instrument(name = "handler.todo.complete", skip(state), fields(todo_id = %id))]
pub async fn complete_todo(
    State(state): State<TodoAppState>,
    Path(id): Path<Uuid>,
) -> Result<(StatusCode, Json<CommandResponse>), AppError> {
    let todo_id = TodoId::from_uuid(id);
    let command = TodoCommand::Complete {
        id: todo_id,
        completed_at: Utc::now(),
    };

    let event_bus_ref: Option<&ZenohEventBus> = state.event_bus.as_deref();
    let events = handle_todo_command_zenoh(Arc::clone(&state.repo), event_bus_ref, command).await?;

    let response = CommandResponse {
        id,
        events_count: events.len(),
    };

    Ok((StatusCode::ACCEPTED, Json(response)))
}

/// POST /api/todos/:id/uncomplete - Open a completed todo again.
///
/// Answers as [`complete_todo`] does.
#[instrument(name = "handler.todo.uncomplete", skip(state), fields(todo_id = %id))]
pub async fn uncomplete_todo(
    State(state): State<TodoAppState>,
    Path(id): Path<Uuid>,
) -> Result<(StatusCode, Json<CommandResponse>), AppError> {
    let command = TodoCommand::Uncomplete {
        id: TodoId::from_uuid(id),
        uncompleted_at: Utc::now(),
    };
    let events =
        handle_todo_command_zenoh(Arc::clone(&state.repo), state.event_bus.as_deref(), command)
            .await?;

    Ok((
        StatusCode::ACCEPTED,
        Json(CommandResponse {
            id,
            events_count: events.len(),
        }),
    ))
}

/// Response body of [`clear_completed`].
#[derive(Debug, serde::Serialize)]
pub struct ClearedResponse {
    /// How many todos were deleted.
    pub cleared: usize,
}

/// DELETE /api/todos/completed - Delete all completed todos.
///
/// Each one is a command of its own, decided on what the todo is by then: one that was
/// opened again meanwhile stays. After an error the rest is not cleared; asking again
/// goes on from there.
#[instrument(name = "handler.todo.clear_completed", skip(state))]
pub async fn clear_completed(
    State(state): State<TodoAppState>,
) -> Result<(StatusCode, Json<ClearedResponse>), AppError> {
    let shown = query_all_todos(&state.repo).await?;
    let mut cleared = 0;
    for todo in shown.todos.into_iter().filter(|todo| todo.completed) {
        let command = TodoCommand::Clear {
            id: TodoId::from_uuid(todo.id),
            cleared_at: Utc::now(),
        };
        cleared +=
            handle_todo_command_zenoh(Arc::clone(&state.repo), state.event_bus.as_deref(), command)
                .await?
                .len();
    }
    Ok((StatusCode::ACCEPTED, Json(ClearedResponse { cleared })))
}

/// DELETE /api/todos/:id - Delete a todo.
///
/// Soft deletes the specified todo. Idempotent: deleting an already deleted
/// todo returns success with no new events.
///
/// # Path parameters
///
/// - `id` - UUID of the todo to delete
///
/// # Response
///
/// - `202 Accepted` with JSON body containing event count
/// - `400 Bad Request` if the ID is not a valid UUID
/// - `404 Not Found` if the todo doesn't exist
/// - `500 Internal Server Error` on infrastructure failure
///
/// # Example response
///
/// ```json
/// { "id": "550e8400-...", "eventsCount": 1 }
/// ```
#[instrument(name = "handler.todo.delete", skip(state), fields(todo_id = %id))]
pub async fn delete_todo(
    State(state): State<TodoAppState>,
    Path(id): Path<Uuid>,
) -> Result<(StatusCode, Json<CommandResponse>), AppError> {
    let todo_id = TodoId::from_uuid(id);
    let command = TodoCommand::Delete {
        id: todo_id,
        deleted_at: Utc::now(),
    };

    let event_bus_ref: Option<&ZenohEventBus> = state.event_bus.as_deref();
    let events = handle_todo_command_zenoh(Arc::clone(&state.repo), event_bus_ref, command).await?;

    let response = CommandResponse {
        id,
        events_count: events.len(),
    };

    Ok((StatusCode::ACCEPTED, Json(response)))
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::application::todo::handle_todo_command;
    use crate::infrastructure::event_bus::ZenohEventBus;
    use axum::Router;
    use axum::body::Body;
    use axum::http::Request;
    use axum::routing::get;
    use chrono::Utc;
    use sqlx::sqlite::SqlitePoolOptions;
    use tower::ServiceExt;

    async fn create_test_pool() -> sqlx::SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("Failed to create test pool");

        sqlx::query(include_str!("../../migrations/001_events.sql"))
            .execute(&pool)
            .await
            .expect("Failed to run migration");

        pool
    }

    fn create_router(repo: Arc<SqliteEventRepository<TodoCommand, TodoEvent>>) -> Router {
        Router::new()
            .route("/api/todos", get(list_todos))
            .route("/api/todos/{id}", get(get_todo))
            .with_state(TodoAppState {
                repo,
                event_bus: None,
            })
    }

    // Type alias for None event bus to satisfy generic constraint
    const NO_EVENT_BUS: Option<&ZenohEventBus> = None;

    #[tokio::test]
    async fn list_todos_empty() {
        let pool = create_test_pool().await;
        let repo = Arc::new(SqliteEventRepository::new(pool));
        let app = create_router(repo);

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/todos")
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

        assert_eq!(json["todos"], serde_json::json!([]));
        assert_eq!(json["count"], 0);
        assert_eq!(json["completedCount"], 0);
        assert_eq!(json["activeCount"], 0);
    }

    #[tokio::test]
    async fn list_todos_returns_all() {
        let pool = create_test_pool().await;
        let repo = Arc::new(SqliteEventRepository::new(pool));
        let now = Utc::now();

        // Create some todos
        let id1 = TodoId::new();
        let id2 = TodoId::new();

        handle_todo_command(
            Arc::clone(&repo),
            NO_EVENT_BUS,
            TodoCommand::Create {
                id: id1,
                text: "First".to_string(),
                created_at: now,
            },
        )
        .await
        .expect("create first todo");

        handle_todo_command(
            Arc::clone(&repo),
            NO_EVENT_BUS,
            TodoCommand::Create {
                id: id2,
                text: "Second".to_string(),
                created_at: now,
            },
        )
        .await
        .expect("create second todo");

        handle_todo_command(
            Arc::clone(&repo),
            NO_EVENT_BUS,
            TodoCommand::Complete {
                id: id1,
                completed_at: now,
            },
        )
        .await
        .expect("complete first todo");

        let app = create_router(repo);

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/todos")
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

        assert_eq!(json["count"], 2);
        assert_eq!(json["completedCount"], 1);
        assert_eq!(json["activeCount"], 1);
    }

    #[tokio::test]
    async fn get_todo_found() {
        let pool = create_test_pool().await;
        let repo = Arc::new(SqliteEventRepository::new(pool));
        let now = Utc::now();

        let id = TodoId::new();
        handle_todo_command(
            Arc::clone(&repo),
            NO_EVENT_BUS,
            TodoCommand::Create {
                id,
                text: "Test todo".to_string(),
                created_at: now,
            },
        )
        .await
        .expect("create todo");

        let app = create_router(repo);

        let response = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/todos/{}", id.into_inner()))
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

        assert_eq!(json["text"], "Test todo");
        assert_eq!(json["completed"], false);
    }

    #[tokio::test]
    async fn get_todo_not_found() {
        let pool = create_test_pool().await;
        let repo = Arc::new(SqliteEventRepository::new(pool));
        let app = create_router(repo);

        let nonexistent_id = Uuid::new_v4();
        let response = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/todos/{}", nonexistent_id))
                    .body(Body::empty())
                    .expect("request body"),
            )
            .await
            .expect("request should succeed");

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn get_todo_deleted_returns_not_found() {
        let pool = create_test_pool().await;
        let repo = Arc::new(SqliteEventRepository::new(pool));
        let now = Utc::now();

        let id = TodoId::new();
        handle_todo_command(
            Arc::clone(&repo),
            NO_EVENT_BUS,
            TodoCommand::Create {
                id,
                text: "To be deleted".to_string(),
                created_at: now,
            },
        )
        .await
        .expect("create todo");

        handle_todo_command(
            Arc::clone(&repo),
            NO_EVENT_BUS,
            TodoCommand::Delete {
                id,
                deleted_at: now,
            },
        )
        .await
        .expect("delete todo");

        let app = create_router(repo);

        let response = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/todos/{}", id.into_inner()))
                    .body(Body::empty())
                    .expect("request body"),
            )
            .await
            .expect("request should succeed");

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    // TODO(ironstar-a9b.11): Add integration tests for command handlers
    // The command handlers compile correctly but have an issue with axum's
    // Handler trait bounds in unit test context. Router-based tests will be
    // added as integration tests in crates/ironstar/tests/todo_commands.rs
    // where the full application context is available.
}
