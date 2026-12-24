---
title: ironstar-event-store
---

# ironstar-event-store

Infrastructure crate implementing the event persistence layer for ironstar.
It realizes `LogStore` of the [specification](../../spec/Ironstar/Log.lean) as `SqliteEventRepository`, providing append-only event storage with optimistic locking, and the stream of an open page.
See the [crate DAG](../README.md) for where this crate fits in the workspace dependency graph.

## Module structure

```mermaid
flowchart TD
    lib["lib.rs\n(re-exports)"]
    es["event_store.rs\n(SqliteEventRepository,\nStoredEvent, EventRepository impl)"]
    sse["sse_stream.rs\n(notices, follow)"]
    err["error.rs\n(EventStoreError,\nEventStoreErrorKind)"]
    sql["events_migration.sql\n(DDL schema)"]

    lib --> es
    lib --> sse
    lib --> err
    es --> err
    es --> sql
```

## Interface realization

`LogStore` has four operations. `SqliteEventRepository` offers what serves for three of them; what the specification says about conflicts, repeated commands and a restored log is not all realized yet, see `spec/Ironstar/Realization.lean`.

| `LogStore` | Rust implementation | What it does |
|------------|---------------------|--------------|
| `append` | `save_with_command` | Append events in one transaction |
| `read` | `fetch_events` | Fetch the events of a command's aggregate, in order |
| `after` | `fetch_since` | Fetch the events of some kinds after a place in the log, for a page that looks for what is new |

The fmodel-rust `EventRepository` trait is implemented directly:

```rust
impl<C, E> EventRepository<C, E, String, EventStoreError> for SqliteEventRepository<C, E>
where
    C: Identifier + DeciderType + Sync + Send,
    E: Identifier + EventType + DeciderType + IsFinal
        + Serialize + DeserializeOwned + Clone + Sync + Send,
{
    async fn fetch_events(&self, command: &C) -> Result<Vec<(E, String)>, EventStoreError>;
    async fn save(&self, events: &[E]) -> Result<Vec<(E, String)>, EventStoreError>;
    async fn version_provider(&self, event: &E) -> Result<Option<String>, EventStoreError>;
}
```

Extension methods beyond the trait:

```rust
impl<C, E> SqliteEventRepository<C, E>
where
    E: DeserializeOwned + Clone,
{
    pub async fn fetch_since(&self, aggregate_types: &[&str], since: i64) -> Result<Vec<StoredEvent<E>>, EventStoreError>;
    pub async fn fetch_all_events_by_type(&self, aggregate_type: &str) -> Result<Vec<(E, String)>, EventStoreError>;
    pub async fn fetch_events_by_aggregate(&self, aggregate_type: &str, aggregate_id: &str) -> Result<Vec<(E, String)>, EventStoreError>;
}
```

## Event store schema

The `events` table uses an append-only design with optimistic locking via a `previous_id` chain.
The global `id` column provides monotonic ordering across all aggregates for SSE `Last-Event-ID` semantics.

| Column | Type | Purpose |
|--------|------|---------|
| `id` | `INTEGER PRIMARY KEY AUTOINCREMENT` | Global SSE sequence (monotonic) |
| `event_id` | `TEXT NOT NULL UNIQUE` | Event UUID, used as Version for optimistic locking |
| `aggregate_type` | `TEXT NOT NULL` | From `DeciderType` trait (e.g., "Todo") |
| `aggregate_id` | `TEXT NOT NULL` | From `Identifier` trait |
| `previous_id` | `TEXT UNIQUE REFERENCES events(event_id)` | Chain predecessor for optimistic locking (NULL for first event) |
| `event_type` | `TEXT NOT NULL` | Event variant name from `EventType` trait |
| `schema_version` | `INTEGER NOT NULL DEFAULT 1` | For upcaster routing during schema evolution |
| `payload` | `TEXT NOT NULL` | JSON event data, validated via `CHECK(json_valid(payload))` |
| `command_id` | `TEXT` | Causation tracking (command UUID) |
| `metadata` | `TEXT` | JSON correlation context |
| `final` | `INTEGER NOT NULL DEFAULT 0` | Terminal state marker from `IsFinal` trait |
| `created_at` | `TEXT NOT NULL` | ISO 8601 UTC timestamp |

Four triggers enforce invariants at the database level: immutability (no UPDATE or DELETE), first-event validation (NULL `previous_id` only for the first event per aggregate), same-aggregate chain integrity, and finalization (no appends to a finalized stream).

## The stream of an open page

`sse_stream` does what `Page.look` in [Feed.lean](../../spec/Ironstar/Feed.lean) says: what a page gets is built from the log at every look. The event bus only says *when* to look. So a notice that comes twice, late or not at all makes no page wrong, and neither does a lost connection.

- `notices` turns subscribers of the event bus into a stream of notices.
- `follow` looks at once and after each notice, and keeps a quiet connection open with a comment every 15 seconds. When the log cannot be read, the stream ends and the browser comes back.

Subscribe before calling `follow`. What is written between then and the first look comes with that look, and its notice finds nothing new.

## Cross-links

- [Log.lean](../../spec/Ironstar/Log.lean) -- the log, and what a program that keeps it owes.
- [ironstar-event-bus](../ironstar-event-bus/README.md) -- Zenoh-based event distribution (realizes `EventNotifier` and `EventSubscriber`).
- [ironstar (binary)](../ironstar/README.md) -- Composition root where `SqliteEventRepository` is instantiated and wired to handlers and SSE endpoints.
