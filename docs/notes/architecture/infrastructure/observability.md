# Observability architecture

Ironstar uses a layered observability stack combining request correlation, structured tracing, and OpenTelemetry to provide visibility into request flow, domain logic, and event store operations.

## Request correlation

Every HTTP request receives a UUID v7 identifier that flows through the entire request lifecycle.

### Middleware stack

Request correlation is implemented via tower-http layers configured in `crates/ironstar/src/presentation/mod.rs:166-201`:

1. `SetRequestIdLayer` — generates UUID v7 request ID; an `x-request-id` that comes with the request is dropped
2. `TraceLayer` — creates tracing span per request with method, route, and request_id
3. `PropagateRequestIdLayer` — copies request ID to response header

The middleware uses `MakeRequestUuidV7` (defined in `crates/ironstar/src/presentation/middleware.rs`) to generate time-ordered identifiers instead of random UUIDs.
UUID v7 provides natural chronological sorting in log analysis tools due to its time-ordered prefix.

### Request ID flow

When a request arrives:
1. `SetRequestIdLayer` calls `MakeRequestUuidV7::make_request_id()` to generate a new UUID v7
2. The request ID is stored in request extensions as `tower_http::request_id::RequestId`
3. `TraceLayer` extracts the ID from headers and records it in the `http.request` span
4. `PropagateRequestIdLayer` copies the ID to the response `x-request-id` header

### Accessing request IDs in logs

The request ID appears in structured log output as the `request_id` field on the `http.request` span.
All events logged within a request handler automatically inherit this field from the parent span context.

## Handler instrumentation

All HTTP handlers use the `#[instrument]` attribute to create tracing spans with consistent naming.
As of s5j.2, 35 handlers across 5 presentation files are instrumented:

- `crates/ironstar/src/presentation/todo.rs` — 7 handlers
- `crates/ironstar/src/presentation/analytics.rs` — 8 handlers
- `crates/ironstar/src/presentation/chart.rs` — handlers for chart pages and SSE
- `crates/ironstar/src/presentation/workspace.rs` — workspace CRUD and SSE handlers
- `crates/ironstar/src/presentation/health.rs` — health check endpoints

### Span naming convention

Handler spans follow the hierarchical naming pattern `handler.{domain}.{operation}`:

- `handler.todo.create` — create todo operation
- `handler.todo.complete` — complete todo operation
- `handler.analytics.feed` — analytics SSE stream
- `handler.catalog.get` — get catalog state
- `handler.query_session.start` — start query session

This convention enables trace filtering by domain (all `handler.todo.*` spans) or operation type (all `*.create` spans).

### Instrumenting a new handler

Add the `#[instrument]` attribute with appropriate span name and field configuration:

```rust
#[instrument(
    name = "handler.domain.operation",
    skip(state, request_body),
    fields(entity_id = %id)
)]
pub async fn my_handler(
    State(state): State<MyState>,
    Path(id): Path<String>,
    Form(request_body): Form<MyInput>,
) -> Result<impl IntoResponse, AppError> {
    // Handler implementation
}
```

The `skip` parameter excludes complex types (state, large request bodies) from span fields.
The `fields` parameter records primitive values or types with `Display` (via `%` prefix).

Handlers that accept extractors like `State`, `Path`, `Form`, or `Json` should skip those parameters to avoid verbose span output.
Only record business-relevant identifiers (IDs, keys) as span fields.

## Event store instrumentation

The event store (defined in `crates/ironstar-event-store/src/event_store.rs`) instruments all operations with tracing spans.

### Span naming pattern

Event store spans follow the pattern `event_store.{operation}`:

- `event_store.fetch_all_by_type` — fetch events across all instances of an aggregate type
- `event_store.fetch_by_aggregate` — fetch events for specific aggregate instance
- `event_store.give` — read a stream, decide on a command, and append what follows, in one transaction
- `event_store.fetch_since` — query the events of some kinds after a place in the log

### Recorded span fields

Event store spans record the following fields where applicable:

- `aggregate_type` — the aggregate type (e.g., "Todo", "Session")
- `aggregate_id` — the aggregate instance identifier
- `event_count` — number of events fetched or persisted
- `since` — global sequence number for fetch_since operations

Fields are recorded either at span creation (via `fields()` attribute) or dynamically during execution via `tracing::Span::current().record("field_name", value)`.

### Example trace output

When persisting a todo creation event, the trace contains:

```text
event_store.append aggregate_type="Todo" aggregate_id="todo-abc123" event_count=1
```

When fetching events for a command:

```text
event_store.fetch_events aggregate_type="Todo" aggregate_id="todo-abc123" event_count=3
```

## Deciders

`decide` and `evolve` write nothing to the log and open no span, so that the same command on the same state always gives the same answer.
What the log shows of a command comes from around them: the span of the handler, and the span `event_store.give` with `aggregate_type` and `event_count`.
A refusal is written where it is turned into an answer, in `crates/ironstar/src/presentation/error.rs`, with the `error_id` that the answer carries as `errorId`: at debug level, and at error level for a 5xx.

## Telemetry

ironstar sends the course of its requests and three measurements to an OpenTelemetry collector, when `OTEL_EXPORTER_OTLP_ENDPOINT` names one. What is sent is described in `crates/ironstar-telemetry/README.md`, and the measurement of queries in `crates/ironstar/src/infrastructure/telemetry.rs`. There is no page to fetch numbers from.

## Log level guidelines

Use the following log levels to maintain signal-to-noise ratio:

- **error** — unrecoverable failures requiring operator intervention, data corruption, invariant violations
- **warn** — degraded operation that may recover, retryable failures, unexpected but handled conditions
- **info** — request lifecycle events, business events (command accepted, event persisted), service startup/shutdown
- **debug** — detailed flow through application layers, intermediate state, function entry/exit for non-hot-path code
- **trace** — per-event detail during replay, verbose diagnostics for performance-sensitive code

Handler instrumentation uses info level by default.
Event store operations use info for fetch/append and debug for detailed event counts.

## Development workflow

### Viewing traces locally

`just platform up` starts the program and shows its log. Where it sends its measurements and the course of its requests is said by `OTEL_EXPORTER_OTLP_ENDPOINT`; without it nothing is sent.

### Filtering traces

Use `RUST_LOG` environment variable to control trace output:

```bash
# Show all info and above
RUST_LOG=info cargo run

# Show debug for specific crate
RUST_LOG=ironstar_event_store=debug cargo run

# Show only spans matching a pattern
RUST_LOG=handler.todo=debug cargo run
```

The hierarchical span naming convention enables precise filtering:
- `handler.*` — all handler spans
- `handler.todo.*` — all todo domain handlers
- `event_store.*` — all event store operations

### Debugging request flow

To trace a request end-to-end:

1. Set `RUST_LOG=debug` to see all layers
2. Identify the request ID from the `http.request` span in logs
3. Filter logs by request_id to see the complete request lifecycle
4. Follow the span hierarchy: `http.request` → `handler.domain.operation` → `event_store.give`

All events within a request context automatically carry the request_id field from the parent span.
