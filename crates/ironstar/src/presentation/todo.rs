//! Todo HTTP handlers.
//!
//! Handlers call the application layer functions. They answer with JSON, except for the page
//! (HTML) and its feed (SSE).
//!
//! # Routes
//!
//! Page and query endpoints:
//! - `GET /todos` - Render the todo page
//! - `GET /todos/api` - List all todos
//! - `GET /todos/api/{id}` - Get a single todo by ID
//! - `GET /todos/api/feed` - The list of an open page
//!
//! Command endpoints:
//! - `POST /todos/api` - Create a new todo
//! - `POST /todos/api/{id}/complete` - Complete a todo
//! - `POST /todos/api/{id}/uncomplete` - Open a completed todo again
//! - `DELETE /todos/api/{id}` - Delete a todo
//! - `DELETE /todos/api/completed` - Delete all completed todos

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::sse::Event;
use axum::response::{Html, IntoResponse};
use chrono::Utc;
use hypertext::Renderable;
use serde::Deserialize;
use std::sync::Arc;
use tracing::instrument;
use uuid::Uuid;

use crate::application::todo::{query_all_todos, query_todo_state};
use crate::application::{give, given};
use crate::infrastructure::assets::AssetManifest;
use crate::presentation::error::AppError;
use crate::presentation::live::live;
use crate::presentation::once::Once;
use crate::presentation::rights::{CHANGE, READ};
use crate::presentation::todo_templates::{todo_footer, todo_list, todo_page};
use crate::state::AppState;
use ironstar_door::Verb::{Delete, Post};
use ironstar_door::{ForPrincipal, List, Mine, Principal};
use ironstar_event_bus::ZenohEventBus;
use ironstar_event_store::{EventRepository, EventStoreError};
use ironstar_live::{NOTHING_SENT, patch, patch_at};
use ironstar_todo::{TodoCommand, TodoEvent, TodoId, TodoItemView, TodoViewState, todo_view};

/// Application state for Todo handlers.
///
/// Contains the event repository for query and command operations,
/// and an optional event bus for post-persist event notification.
#[derive(Clone)]
pub struct TodoAppState {
    /// Event repository for persisting and fetching Todo events.
    pub repo: Arc<EventRepository<TodoCommand, TodoEvent>>,
    /// Optional event bus for publishing events after persistence.
    ///
    /// When `None`, events are persisted but not published to subscribers.
    /// Use `None` in tests that do not need the event bus.
    pub event_bus: Option<Arc<ZenohEventBus>>,
}

impl ForPrincipal for TodoAppState {
    fn of(self, principal: &Principal) -> Self {
        Self {
            repo: Arc::new(self.repo.of(principal.actor())),
            ..self
        }
    }
}

// =============================================================================
// Route configuration
// =============================================================================

/// Creates the Todo feature router with all endpoints.
///
/// # Routes, below `/todos`
///
/// - `GET /` - Render todo page (HTML)
/// - `GET /api` - List todos (JSON)
/// - `GET /api/{id}` - Get single todo (JSON)
/// - `POST /api` - Create todo (JSON)
/// - `POST /api/{id}/complete` - Complete todo (JSON)
/// - `POST /api/{id}/uncomplete` - Open a completed todo again (JSON)
/// - `DELETE /api/{id}` - Delete todo (JSON)
/// - `DELETE /api/completed` - Delete all completed todos (JSON)
/// - `GET /api/feed` - the list of an open page (SSE)
pub fn list() -> List<AppState> {
    List::default()
        .page("/", todo_page_handler)
        .read("/api", READ, list_todos)
        .read("/api/{id}", READ, get_todo)
        .read("/api/feed", READ, todo_feed_handler)
        .command("todo create", Post, "/api", CHANGE, create_todo)
        .command(
            "todo complete",
            Post,
            "/api/{id}/complete",
            CHANGE,
            complete_todo,
        )
        .command(
            "todo uncomplete",
            Post,
            "/api/{id}/uncomplete",
            CHANGE,
            uncomplete_todo,
        )
        .command("todo delete", Delete, "/api/{id}", CHANGE, delete_todo)
        .command(
            "todo clear",
            Delete,
            "/api/completed",
            CHANGE,
            clear_completed,
        )
}

/// GET /todos - Render the todo page with current todos.
#[instrument(name = "handler.todo.page", skip_all)]
async fn todo_page_handler(
    Mine(state): Mine<TodoAppState>,
    State(manifest): State<AssetManifest>,
) -> Result<impl IntoResponse, AppError> {
    // Query current todos
    let view_state = query_all_todos(&state.repo).await?;

    // Render page with manifest-resolved asset paths
    let html = todo_page(&manifest, &view_state.todos).render();

    Ok(Html(html.into_inner()))
}

/// GET /todos/api/feed - the list of an open page, whole each time something has changed.
///
/// `Last-Event-ID` is not asked for: a page that comes back needs the whole list too. It gets
/// `datastar-patch-elements` events, the last with the place in the log as its `id`.
///
/// # Response
///
/// - `200 OK` with `text/event-stream` content type
/// - `503 Service Unavailable` if event bus is not configured
#[instrument(name = "handler.todo.feed", skip_all)]
async fn todo_feed_handler(
    principal: Principal,
    Mine(state): Mine<TodoAppState>,
) -> Result<impl IntoResponse, StatusCode> {
    let repo = state.repo;
    let bus = state.event_bus.as_deref();
    live(principal, bus, &["Todo"], NOTHING_SENT, move |known| {
        list_since(Arc::clone(&repo), known)
    })
    .await
}

/// The list as it is now, if something was written after `known`.
async fn list_since(
    repo: Arc<EventRepository<TodoCommand, TodoEvent>>,
    known: i64,
) -> Result<(i64, Vec<Event>), EventStoreError> {
    let events = repo.fetch_since(&["Todo"], 0).await?;
    let latest = events.last().map_or(0, |e| e.sequence);
    if latest == known {
        return Ok((known, Vec::new()));
    }
    let view = todo_view();
    let shown = events.iter().fold((view.initial_state)(), |shown, stored| {
        (view.evolve)(&shown, &stored.event)
    });
    Ok((latest, view_state_to_sse_events(&shown, latest)))
}

/// The list, and what stands below it. The footer is always there, hidden when the list is empty, so
/// that Datastar finds it.
fn view_state_to_sse_events(view_state: &TodoViewState, latest_seq: i64) -> Vec<Event> {
    let footer = todo_footer(view_state.active_count(), view_state.completed_count);
    vec![
        patch(todo_list(&view_state.todos)),
        patch_at(footer, latest_seq),
    ]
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

/// GET /todos/api - List all todos.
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
#[instrument(name = "handler.todo.list", skip_all)]
pub async fn list_todos(Mine(state): Mine<TodoAppState>) -> Result<impl IntoResponse, AppError> {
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

/// GET /todos/api/{id} - Get a single todo by ID.
///
/// # Path parameters
///
/// - `id` - UUID of the todo to retrieve
///
/// # Response
///
/// - `200 OK` with JSON body containing the todo
/// - `404 Not Found` if the todo does not exist or is deleted
/// - `400 Bad Request` if the ID is not a valid UUID
/// - `500 Internal Server Error` on database/infrastructure failure
///
/// # Example response
///
/// ```json
/// { "id": "550e8400-...", "text": "Buy groceries", "completed": false }
/// ```
#[instrument(name = "handler.todo.get", skip_all)]
pub async fn get_todo(
    Mine(state): Mine<TodoAppState>,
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

/// POST /todos/api - Create a new todo.
///
/// The ID is generated server-side, and the timestamps are injected at this boundary layer.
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
#[instrument(name = "handler.todo.create", skip_all)]
pub async fn create_todo(
    Mine(state): Mine<TodoAppState>,
    Once(sent, Json(request)): Once<Json<CreateTodoRequest>>,
) -> Result<(StatusCode, Json<CommandResponse>), AppError> {
    let id = TodoId::new();
    let command = TodoCommand::Create {
        id,
        text: request.text,
        created_at: Utc::now(),
    };

    // Convert Arc<ZenohEventBus> to &ZenohEventBus for the generic call
    let event_bus_ref: Option<&ZenohEventBus> = state.event_bus.as_deref();
    let given = given(&state.repo, event_bus_ref, command, sent.as_ref()).await?;
    let events = given.events;
    // Sent again under its idempotency key, it is the todo of the first time.
    let id = events.first().map_or(id, |(event, _)| event.aggregate_id());

    let response = CommandResponse {
        id: id.into_inner(),
        events_count: events.len(),
    };

    Ok((StatusCode::ACCEPTED, Json(response)))
}

/// POST /todos/api/{id}/complete - Complete a todo.
///
/// Idempotent: completing an already completed todo returns success with no new events.
///
/// # Path parameters
///
/// - `id` - UUID of the todo to complete
///
/// # Response
///
/// - `202 Accepted` with JSON body containing event count
/// - `400 Bad Request` if the ID is not a valid UUID, or if the todo does not exist, was
///   deleted or belongs to somebody else
/// - `500 Internal Server Error` on infrastructure failure
///
/// # Example response
///
/// ```json
/// { "id": "550e8400-...", "eventsCount": 1 }
/// ```
#[instrument(name = "handler.todo.complete", skip_all)]
pub async fn complete_todo(
    Mine(state): Mine<TodoAppState>,
    Path(id): Path<Uuid>,
    Once(sent, _): Once<Bytes>,
) -> Result<(StatusCode, Json<CommandResponse>), AppError> {
    let todo_id = TodoId::from_uuid(id);
    let command = TodoCommand::Complete {
        id: todo_id,
        completed_at: Utc::now(),
    };

    let event_bus_ref: Option<&ZenohEventBus> = state.event_bus.as_deref();
    let given = given(&state.repo, event_bus_ref, command, sent.as_ref()).await?;
    let events = given.events;

    let response = CommandResponse {
        id,
        events_count: events.len(),
    };

    Ok((StatusCode::ACCEPTED, Json(response)))
}

/// POST /todos/api/{id}/uncomplete - Open a completed todo again.
///
/// Answers as [`complete_todo`] does.
#[instrument(name = "handler.todo.uncomplete", skip_all)]
pub async fn uncomplete_todo(
    Mine(state): Mine<TodoAppState>,
    Path(id): Path<Uuid>,
    Once(sent, _): Once<Bytes>,
) -> Result<(StatusCode, Json<CommandResponse>), AppError> {
    let command = TodoCommand::Uncomplete {
        id: TodoId::from_uuid(id),
        uncompleted_at: Utc::now(),
    };
    let bus = state.event_bus.as_deref();
    let events = given(&state.repo, bus, command, sent.as_ref())
        .await?
        .events;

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

/// DELETE /todos/api/completed - Delete all completed todos.
///
/// Each one is a command of its own, decided on what the todo is by then: one that was
/// opened again meanwhile stays. After an error the rest is not cleared; asking again
/// goes on from there.
#[instrument(name = "handler.todo.clear_completed", skip_all)]
pub async fn clear_completed(
    Mine(state): Mine<TodoAppState>,
) -> Result<(StatusCode, Json<ClearedResponse>), AppError> {
    let shown = query_all_todos(&state.repo).await?;
    let mut cleared = 0;
    for todo in shown.todos.into_iter().filter(|todo| todo.completed) {
        let command = TodoCommand::Clear {
            id: TodoId::from_uuid(todo.id),
            cleared_at: Utc::now(),
        };
        cleared += give(&state.repo, state.event_bus.as_deref(), command)
            .await?
            .len();
    }
    Ok((StatusCode::ACCEPTED, Json(ClearedResponse { cleared })))
}

/// DELETE /todos/api/{id} - Delete a todo.
///
/// This is a soft delete. Idempotent: deleting an already deleted todo returns
/// success with no new events.
///
/// # Path parameters
///
/// - `id` - UUID of the todo to delete
///
/// # Response
///
/// - `202 Accepted` with JSON body containing event count
/// - `400 Bad Request` if the ID is not a valid UUID, or if the todo does not exist or belongs
///   to somebody else
/// - `500 Internal Server Error` on infrastructure failure
///
/// # Example response
///
/// ```json
/// { "id": "550e8400-...", "eventsCount": 1 }
/// ```
#[instrument(name = "handler.todo.delete", skip_all)]
pub async fn delete_todo(
    Mine(state): Mine<TodoAppState>,
    Path(id): Path<Uuid>,
    Once(sent, _): Once<Bytes>,
) -> Result<(StatusCode, Json<CommandResponse>), AppError> {
    let todo_id = TodoId::from_uuid(id);
    let command = TodoCommand::Delete {
        id: todo_id,
        deleted_at: Utc::now(),
    };

    let event_bus_ref: Option<&ZenohEventBus> = state.event_bus.as_deref();
    let given = given(&state.repo, event_bus_ref, command, sent.as_ref()).await?;
    let events = given.events;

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
    use axum::Router;
    use axum::body::Body;
    use axum::http::Request;
    use axum::routing::get;
    use chrono::Utc;
    use ironstar_database::Database;
    use ironstar_event_bus::ZenohEventBus;
    use tower::ServiceExt;

    async fn create_test_database() -> Database {
        let database = Database::in_memory().await.expect("a database");
        let tables = database.bring_up_to_date(&[ironstar_event_store::EVENTS_MIGRATION_SQL]);
        tables.await.expect("its tables");
        database
    }

    fn create_router(repo: Arc<EventRepository<TodoCommand, TodoEvent>>) -> Router {
        Router::new()
            .route("/api/todos", get(list_todos))
            .route("/api/todos/{id}", get(get_todo))
            .layer(axum::Extension(Principal::local()))
            .with_state(TodoAppState {
                repo,
                event_bus: None,
            })
    }

    // Type alias for None event bus to satisfy generic constraint
    const NO_EVENT_BUS: Option<&ZenohEventBus> = None;

    #[tokio::test]
    async fn list_todos_empty() {
        let database = create_test_database().await;
        let repo = Arc::new(EventRepository::new(database));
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
        let database = create_test_database().await;
        let repo = Arc::new(EventRepository::new(database));
        let now = Utc::now();

        // Create some todos
        let id1 = TodoId::new();
        let id2 = TodoId::new();

        give(
            &repo,
            NO_EVENT_BUS,
            TodoCommand::Create {
                id: id1,
                text: "First".to_string(),
                created_at: now,
            },
        )
        .await
        .expect("create first todo");

        give(
            &repo,
            NO_EVENT_BUS,
            TodoCommand::Create {
                id: id2,
                text: "Second".to_string(),
                created_at: now,
            },
        )
        .await
        .expect("create second todo");

        give(
            &repo,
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
        let database = create_test_database().await;
        let repo = Arc::new(EventRepository::new(database));
        let now = Utc::now();

        let id = TodoId::new();
        give(
            &repo,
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
        let database = create_test_database().await;
        let repo = Arc::new(EventRepository::new(database));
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
        let database = create_test_database().await;
        let repo = Arc::new(EventRepository::new(database));
        let now = Utc::now();

        let id = TodoId::new();
        give(
            &repo,
            NO_EVENT_BUS,
            TodoCommand::Create {
                id,
                text: "To be deleted".to_string(),
                created_at: now,
            },
        )
        .await
        .expect("create todo");

        give(
            &repo,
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

    // TODO: Add integration tests for command handlers
    // The command handlers compile correctly but have an issue with axum's
    // Handler trait bounds in unit test context. Router-based tests will be
    // added as integration tests in crates/ironstar/tests/todo_commands.rs
    // where the full application context is available.
}
