# ironstar (composition root)

Binary crate that wires all domain and infrastructure crates together behind axum HTTP handlers, SSE endpoints, and hypertext templates.
This crate has no spec counterpart -- it is the effect boundary where pure domain logic meets the outside world.
See the [crate dependency DAG](../README.md) for how this crate relates to the 10 library crates.

## Composition diagram

```mermaid
flowchart TD
    app["ironstar\n(composition root)"]

    subgraph Foundation["Foundation"]
        core["ironstar-core"]
        shared["ironstar-shared-kernel"]
    end

    subgraph Domain["Domain"]
        todo["ironstar-todo"]
        session["ironstar-session"]
        analytics["ironstar-analytics"]
        workspace["ironstar-workspace"]
    end

    subgraph Infrastructure["Infrastructure"]
        evstore["ironstar-event-store"]
        evbus["ironstar-event-bus"]
        ainfra["ironstar-analytics-infra"]
        sstore["ironstar-session-store"]
    end

    app --> core
    app --> shared
    app --> todo
    app --> session
    app --> analytics
    app --> workspace
    app --> evstore
    app --> evbus
    app --> ainfra
    app --> sstore
```

The binary crate depends on all 10 library crates.
Foundation and domain crates provide pure types and logic.
Infrastructure crates provide effectful implementations.
The composition root wires them together at startup and routes HTTP traffic to the appropriate handlers.

## Module structure

The `src/` directory is organized into four layers plus configuration and state.

```
src/
  main.rs              startup sequence, graceful shutdown
  lib.rs               top-level module declarations
  config.rs            Config from environment variables (12-factor)
  state.rs             AppState container, FromRef implementations

  domain/
    mod.rs             re-exports from domain crates (todo, session, analytics, workspace, ...)
    signals.rs         Datastar signal types (TodoSignals, ChartSignals)

  application/
    mod.rs             command/query handler re-exports
    error.rs           AggregateError, CommandPipelineError
    todo/              handle_todo_command, query_all_todos, query_todo_state
    catalog/           handle_catalog_command, query_catalog_metadata
    query_session/     handle_query_session_command, spawn-after-persist
    workspace/         handle_workspace_command, workspace queries
    dashboard/         handle_dashboard_command
    saved_query/       handle_saved_query_command
    user_preferences/  handle_user_preferences_command
    workspace_preferences/ handle_workspace_preferences_command

  infrastructure/
    mod.rs             re-exports from infrastructure crates
    assets.rs          AssetManifest, static file router (rust-embed)
    error.rs           InfrastructureError, InfrastructureErrorKind
    metrics.rs         Prometheus recorder, 6 described metrics

  presentation/
    mod.rs             app_router composition, middleware stack
    todo.rs            Todo HTTP handlers and SSE endpoints
    todo_templates.rs  hypertext templates for Todo UI
    analytics.rs       Analytics HTTP handlers
    chart.rs           The page with the pelts and the values for it
    chart_templates.rs ECharts template rendering
    chart_transformer.rs  QueryResult → ChartConfig transformation
    bar_chart_transformer.rs  bar chart specialization
    workspace.rs       Workspace HTTP handlers
    components.rs      Reusable UI components (button, checkbox, icon, ...)
    datastar_bridge.rs ToDatastarEvents, SSE patch rendering
    extractors.rs      DatastarRequest, SessionExtractor
    layout.rs          Page layout template
    health.rs          /health/ready, /health/live endpoints
    metrics.rs         /metrics Prometheus exposition endpoint
    middleware.rs      UUID v7 request ID generation
    hotreload.rs       Hot reload SSE endpoint (debug builds only)
    error.rs           AppError → HTTP response mapping
```

## Startup sequence

The `main.rs` entry point follows a deterministic initialization.

1. Load `Config` from environment variables
2. Initialize tracing subscriber with `RUST_LOG` filter
3. Initialize Prometheus metrics recorder
4. Create SQLite database directory if needed
5. Create SQLite connection pool
6. Run database migrations
7. Load asset manifest (graceful fallback if frontend not built)
8. Initialize Zenoh event bus in embedded mode (optional, graceful fallback)
9. Open the folder with the tables, `IRONSTAR_DATA_DIR` (optional)
10. Construct `AppState` and the router
11. Start HTTP server; after SIGINT or SIGTERM open requests have `IRONSTAR_SHUTDOWN_TIMEOUT_SECS` to finish

Each optional subsystem (Zenoh, the tables) degrades gracefully if unavailable, logging a warning and continuing with reduced functionality.

## Who can reach it

ironstar listens on `127.0.0.1`, so only programs on the same machine reach it. A browser there is one of them, and it sends requests for any page that is open in it: a change is refused when the page is not one of ironstar's own. Nobody signs in yet: whoever reaches it may see and change everything. To let other machines in, a container for example, set `IRONSTAR_HOST=0.0.0.0`. A proxy on the same machine that passes on the name it was asked by gets 403 for every request: let it send `Host: localhost`, or set `IRONSTAR_HOST`, which also opens ironstar to every machine that reaches this one and ends the check of the name. A query reads the tables in the folder named by `IRONSTAR_DATA_DIR` and nothing else on the machine, and it writes nothing. It is answered after 60 seconds at the latest, and sorting, grouping and joining take at most 1 GiB of memory. Cancelling it, or that time, ends its work at the next pause. One call of a function on a very large value has no pause and no limit of memory, so whoever may ask queries can still use up the machine: [what the limits hold](../ironstar-analytics-infra/README.md#what-the-limits-hold-and-what-not).

All settings are listed in [src/config.rs](src/config.rs).

## A first table

The chart at `/charts/pelts` shows how many pelts of hares and lynxes were traded in the years 1900 to 1920. The numbers do not come with ironstar, because their file states no terms of use. With the file on this machine, this makes the table:

```sh
IRONSTAR_DATA_DIR=<folder> ironstar pelts <file> <whom to ask about the data>
```

Where the file is found, and the one with the years 1845 to 1935, stands in [ironstar-predator-prey](../ironstar-predator-prey/src/lib.rs); any other file is refused.

## Effect boundary

This crate is where the spec's pure/effectful split materializes in running code.
The four-layer architecture enforces a strict async/sync boundary.

The *domain layer* (`domain/`) re-exports pure, synchronous types from the domain crates.
Aggregates, events, commands, and value objects live here with no I/O.

The *application layer* (`application/`) orchestrates async infrastructure calls around sync domain logic.
Command handlers load state from the event store (async), call the decider's decide function (sync, pure), and persist resulting events (async).
Query handlers fold events through views to compute read models on demand.

The *infrastructure layer* (`infrastructure/`) re-exports effectful implementations from infrastructure crates and provides the binary-specific asset serving, error mapping, and metrics initialization.

The *presentation layer* (`presentation/`) maps HTTP requests to application commands and renders responses as HTML fragments or SSE events using hypertext templates and the datastar-rust bridge.

The `AppState` struct holds all infrastructure dependencies and provides `FromRef` implementations so handlers extract only the state they need (e.g., `TodoAppState`, `AnalyticsAppState`, `HealthState`, `MetricsState`).

## Cross-links

Foundation crates:
- [ironstar-core](../ironstar-core/README.md) (domain traits, error types, BoundedString, fmodel-rust re-exports)
- [ironstar-shared-kernel](../ironstar-shared-kernel/README.md) (UserId, OAuthProvider)

Domain crates:
- [ironstar-todo](../ironstar-todo/README.md) (Todo aggregate)
- [ironstar-session](../ironstar-session/README.md) (Session aggregate)
- [ironstar-analytics](../ironstar-analytics/README.md) (Catalog, QuerySession)
- [ironstar-workspace](../ironstar-workspace/README.md) (Workspace, Dashboard, SavedQuery, UserPreferences, WorkspacePreferences)

Infrastructure crates:
- [ironstar-event-store](../ironstar-event-store/README.md) (SqliteEventRepository, SSE stream composition)
- [ironstar-event-bus](../ironstar-event-bus/README.md) (ZenohEventBus, key expression utilities)
- [ironstar-analytics-infra](../ironstar-analytics-infra/README.md) (tables in Lance, queries by DataFusion)
- [ironstar-session-store](../ironstar-session-store/README.md) (SqliteSessionStore, TTL cleanup)

Spec: [spec/](../../spec/README.md) (what is decided; this crate realizes the effects *around* it)
