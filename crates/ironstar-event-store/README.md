---
title: ironstar-event-store
---

# ironstar-event-store

Infrastructure crate implementing the event persistence layer for ironstar.
It realizes `LogStore` of the [specification](../../spec/Ironstar/Log.lean) as `EventRepository`, providing an append-only log in which every command is decided on all that was written before.
See the [crate DAG](../README.md) for where this crate fits in the workspace dependency graph.

## Module structure

```mermaid
flowchart TD
    lib["lib.rs\n(re-exports)"]
    es["event_store.rs\n(EventRepository,\nStoredEvent)"]
    err["error.rs\n(EventStoreError,\nEventStoreErrorKind)"]
    sql["events_migration.sql\n(DDL schema)"]

    lib --> es
    lib --> err
    es --> err
    es --> sql
```

## Interface realization

`LogStore` has four operations. `EventRepository` offers what serves for three of them. Reading, deciding and appending are one transaction here, so a conflict cannot arise and is not reported. What the specification says about repeated commands and a restored log is not realized yet, see `spec/Ironstar/Realization.lean`.

| `LogStore` | Rust implementation | What it does |
|------------|---------------------|--------------|
| `append` | `give` | Read a stream, decide on a command, and append what follows, in one transaction |
| `read` | `fetch_events_by_aggregate` | Fetch the events of a stream, in order |
| `after` | `fetch_since` | Fetch the events of some kinds after a place in the log, for a page that looks for what is new |

`give` takes the write lock of the database before it reads. Two commands for the same thing at the same moment are decided one after the other. Only one program has the log open. This holds for one stream: a rule that spans two, such as "at most ten open entries", is not kept by it. Everything that can be refused is refused by the area's `Decider`; `GiveError` tells a refusal from a log that cannot be used.

## Event store schema

The `events` table uses an append-only design. In each stream every event names the one before it (`previous_id`).
The global `id` column provides monotonic ordering across all aggregates for SSE `Last-Event-ID` semantics.

| Column | Type | Purpose |
|--------|------|---------|
| `id` | `INTEGER PRIMARY KEY AUTOINCREMENT` | Global SSE sequence (monotonic) |
| `event_id` | `TEXT NOT NULL UNIQUE` | Event UUID |
| `aggregate_type` | `TEXT NOT NULL` | From `DeciderType` trait (e.g., "Todo") |
| `aggregate_id` | `TEXT NOT NULL` | From `Identifier` trait |
| `previous_id` | `TEXT UNIQUE REFERENCES events(event_id)` | The event before it in the stream (NULL for the first) |
| `event_type` | `TEXT NOT NULL` | Event variant name from `EventType` trait |
| `schema_version` | `INTEGER NOT NULL DEFAULT 1` | The number of the event's form, `EventType::FORM`. A form that the program does not know is refused |
| `payload` | `TEXT NOT NULL` | JSON event data, validated via `CHECK(json_valid(payload))` |
| `command_id` | `TEXT` | Always empty: no program writes it |
| `metadata` | `TEXT` | JSON: the person who acted (`actor`), the key if one was used (`key`), and what the program adds (`beside`). Empty if there is none of them |
| `final` | `INTEGER NOT NULL DEFAULT 0` | Terminal state marker from `IsFinal` trait |
| `created_at` | `TEXT NOT NULL` | ISO 8601 UTC timestamp |

Triggers enforce four invariants at the database level:

- Events are immutable: UPDATE and DELETE are refused.
- Only the first event of an aggregate has NULL as its `previous_id`.
- The `previous_id` of every other event names an event of the same aggregate.
- A finalized stream takes no more events.

## Cross-links

- [ironstar-live](../ironstar-live/README.md) -- the stream of an open page, which looks into this log.
- [Log.lean](../../spec/Ironstar/Log.lean) -- the log, and what a program that keeps it owes.
- [ironstar-event-bus](../ironstar-event-bus/README.md) -- Zenoh-based event distribution (realizes `EventNotifier` and `EventSubscriber`).
- [ironstar (binary)](../ironstar/README.md) -- Composition root where `EventRepository` is instantiated and wired to handlers and SSE endpoints.
