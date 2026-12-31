//! Presentation layer - HTTP routes, handlers, and hypertext templates.
//!
//! This layer handles HTTP concerns: routing, request parsing, response
//! formatting, SSE streams, and HTML template rendering. Handlers are `async`
//! because HTTP I/O is inherently asynchronous.
//!
//! # Async handlers calling application layer
//!
//! Presentation handlers are async functions that:
//!
//! 1. Parse and validate HTTP requests (extractors)
//! 2. Call application layer commands/queries (async)
//! 3. Format responses as JSON, HTML or SSE events
//!
//! ```rust,ignore
//! pub async fn create_todo(
//!     Mine(state): Mine<TodoAppState>,
//!     Json(request): Json<CreateTodoRequest>,
//! ) -> Result<(StatusCode, Json<CommandResponse>), AppError> {
//!     let id = TodoId::new();
//!     let command = TodoCommand::Create {
//!         id,
//!         text: request.text,
//!         created_at: Utc::now(),
//!     };
//!
//!     // The application layer decides, saves the events and publishes them
//!     let events = give(&state.repo, state.event_bus.as_deref(), command).await?;
//!
//!     let response = CommandResponse {
//!         id: id.into_inner(),
//!         events_count: events.len(),
//!     };
//!     Ok((StatusCode::ACCEPTED, Json(response)))
//! }
//! ```
//!
//! # Datastar SSE integration
//!
//! Ironstar uses Datastar for reactive UI via Server-Sent Events. The
//! presentation layer:
//!
//! - Establishes SSE connections (`text/event-stream`)
//! - Sends signals (`datastar-patch-signals`)
//! - Sends pieces of the page (`datastar-patch-elements`)
//! - Handles `Last-Event-ID` where a page can go on from its place
//!
//! ```rust,ignore
//! async fn todo_feed_handler(
//!     principal: Principal,
//!     Mine(state): Mine<TodoAppState>,
//! ) -> Result<impl IntoResponse, StatusCode> {
//!     let repo = state.repo;
//!     let bus = state.event_bus.as_deref();
//!     // Whenever a todo has changed, the page gets the whole list
//!     live(principal, bus, &["Todo"], NOTHING_SENT, move |known| {
//!         list_since(Arc::clone(&repo), known)
//!     })
//!     .await
//! }
//! ```
//!
//! # Hypertext templates
//!
//! HTML rendering uses the `hypertext` crate for lazy template composition.
//! Templates are pure functions that produce HTML thunks, keeping rendering
//! logic testable and composable.
//!
//! ```rust,ignore
//! fn todo_item(todo: &TodoItemView) -> impl Renderable {
//!     maud! {
//!         li "data-id"=(todo.id.to_string()) {
//!             (checkbox("completed", todo.completed, ""))
//!             span { (todo.text) }
//!         }
//!     }
//! }
//! ```
//!
//! # Layer boundaries
//!
//! The presentation layer should NOT contain:
//!
//! - Business logic (belongs in the crate of its area, such as [`ironstar_todo`])
//! - Database queries (belongs in the crates for them, such as [`ironstar_event_store`])
//! - Service orchestration (belongs in [`crate::application`])
//!
//! If a handler grows complex, extract logic into the application layer.
//!
//! # What belongs here
//!
//! - HTTP route definitions and handler functions
//! - Request extractors and response formatters
//! - SSE stream setup and event rendering
//! - HTML template functions (hypertext/maud)
//! - Static asset serving configuration
//! - Error response formatting
//! - Health check endpoints for infrastructure probes
//!
//! # What does NOT belong here
//!
//! - Domain types or business rules (belongs in the crate of its area, such as [`ironstar_todo`])
//! - Database or network I/O (belongs in crates of their own, such as [`ironstar_event_store`])
//! - Multi-step workflows (belongs in [`crate::application`])
//! - Synchronous business logic (domain functions should be sync)

pub mod analytics;
pub mod bar_chart_transformer;
pub mod chart;
pub mod chart_templates;
pub mod chart_transformer;
pub mod components;
pub mod dashboard;
pub mod data;
pub mod disturbed;
pub mod error;
pub mod figures;
pub mod health;
#[cfg(debug_assertions)]
pub mod hotreload;
pub mod layout;
pub mod live;
pub mod once;
pub mod pairs;
pub mod plot;
pub mod rights;
pub mod runs;
pub mod signals;
pub mod start;
pub mod todo;
pub mod todo_templates;
pub mod workspace;

pub use bar_chart_transformer::BarChartTransformer;
pub use chart::list as chart_list;
pub use chart_templates::{chart_page, echarts_chart_with_feedback};
pub use chart_transformer::{
    ChartConfig, ChartTransformer, ChartType, QueryResult, TransformError,
};
pub use components::{button, checkbox, loading_spinner, text_field};
pub use error::{AppError, AppErrorKind, ErrorResponse};
pub use health::{
    HealthChecks, HealthResponse, HealthState, HealthStatus, health_router, routes as health_routes,
};
pub use todo::{TodoAppState, TodoListResponse, get_todo, list_todos};
pub use todo_templates::{todo_app, todo_footer, todo_item, todo_list, todo_page};

use crate::infrastructure::create_static_router;
use crate::state::AppState;
use axum::middleware::from_fn;
use axum::{Extension, Router};
use ironstar_door::{Entrance, List};
use ironstar_telemetry::measure;

/// All that is answered to whoever may come in. A new page or command belongs into one of these.
pub fn list() -> List<AppState> {
    List::default()
        .page("/", start::start_page)
        .below("/dashboard", dashboard::list())
        .below("/todos", todo::list())
        .below("/analytics", analytics::list())
        .below("/charts", chart::list())
        .below("/data", data::list())
        .below("/runs", runs::list())
        .below("/workspace", workspace::list())
}

/// Compose the application router from all feature routers.
///
/// Router composition follows a clear hierarchy:
/// - Health endpoints at root (/health/*), for everybody
/// - Signing in, for everybody
/// - The door's own pages for principals, such as /people
/// - The features that [`list`] names, for principals
/// - Static assets at /static, for everybody
///
/// Each feature router uses `Router<AppState>` and handlers extract
/// domain-specific state via `FromRef`.
///
/// # Around all of them
///
/// `measure` gives each request its name, its span and its measurement. What the door and the
/// handlers know is added to that span.
pub fn app_router(state: AppState, entrance: &Entrance) -> Router {
    let principals = Router::new()
        .merge(ironstar_door::principal_routes(entrance))
        .merge(list().router(entrance))
        .layer(Extension(entrance.clone()));
    let open = Router::new()
        .merge(health::routes())
        .merge(ironstar_door::open_routes(entrance));
    let stateful = open.merge(principals).with_state(state);

    // Merge stateless routers after state is applied, then add
    // observability middleware. Layer order matters: layers added last
    // execute first on requests.
    #[allow(unused_mut)]
    let mut router = stateful.merge(create_static_router());

    // In debug builds, add the hot reload SSE endpoint that enables
    // automatic page refresh when cargo-watch restarts the server.
    #[cfg(debug_assertions)]
    {
        router = router.merge(hotreload::routes());
    }

    router.layer(from_fn(measure))
}
