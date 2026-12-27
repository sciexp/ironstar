---
title: ironstar-event-bus
---

# ironstar-event-bus

Infrastructure crate implementing event distribution via Zenoh for ironstar.
It realizes the waking of followers in the [specification](../../spec/Ironstar/Feed.lean), providing fire-and-forget event publishing, key expression routing, and subscriber factories.
See the [crate DAG](../README.md) for where this crate fits in the workspace dependency graph.

## Module structure

```mermaid
flowchart TD
    lib["lib.rs\n(re-exports)"]
    eb["event_bus.rs\n(EventBus trait,\nZenohEventBus,\nembedded config)"]
    ke["key_expr.rs\n(EventKeyExpr,\npattern constructors,\nparse/display)"]
    ws["workspace.rs\n(WorkspaceSubscriberFactory)"]
    err["error.rs\n(EventBusError,\nEventBusErrorKind)"]

    lib --> eb
    lib --> ke
    lib --> ws
    lib --> err
    eb --> ke
    eb --> err
    ws --> ke
    ws --> err
```

## Interface realization

| What | Rust implementation | Key methods |
|------|---------------------|-------------|
| Publish an event | `ZenohEventBus` (via `EventBus` trait) | `publish` |
| Publish several | `publish_events_fire_and_forget` | Iterates and publishes, logging failures without propagating |
| Follow | `ZenohEventBus::session()` + Zenoh `declare_subscriber` | Direct session access for key-expression-filtered subscriptions |
| Follow a workspace | `WorkspaceSubscriberFactory` | `subscribe_workspace`, `subscribe_dashboard`, `subscribe_saved_query`, `subscribe_user_preferences`, `subscribe_all` |

The `EventBus` trait defines the publish-only interface:

```rust
pub trait EventBus: Send + Sync {
    fn publish<E>(&self, event: &E) -> impl Future<Output = Result<(), EventBusError>> + Send
    where
        E: Identifier + DeciderType + Serialize + Sync;
}
```

The trait intentionally omits a `subscribe` method.
Zenoh's `Subscriber` type ties its lifecycle to `Drop`, which does not translate cleanly to a trait abstraction.
Instead, `ZenohEventBus::session()` exposes the underlying `Arc<Session>` for direct subscription access, preserving Zenoh's zero-copy efficiency and key expression wildcards.

`ZenohEventBus` runs in embedded mode by default (no network communication), configured via `zenoh_embedded_config()`.
Its endpoints are fixed as empty in `zenoh_embedded_config()`.
Sending events to other machines would need another configuration there, and only one program can have the database open.

## Key expression utilities

The `key_expr` module defines the hierarchical key expression schema used for Zenoh routing.

```text
events/{aggregate_type}/{aggregate_id}/{sequence}
  |         |                |              |
  |         |                |              +-- Event sequence number (monotonic per aggregate)
  |         |                +-- Aggregate instance ID (e.g., UUID)
  |         +-- Aggregate type name (e.g., "Todo", "Session")
  +-- Root namespace for domain events
```

Pattern constructors build key expressions for common subscription scenarios:

| Function | Pattern | Use case |
|----------|---------|----------|
| `aggregate_type_pattern("Todo")` | `events/Todo/**` | All Todo events (type-wide projection) |
| `aggregate_instance_pattern("Todo", "abc-123")` | `events/Todo/abc-123/**` | Single aggregate SSE feed |
| `event_key("Todo", "abc-123", 5)` | `events/Todo/abc-123/5` | Specific event (point lookup) |
| `event_key_without_sequence("Todo", "abc-123")` | `events/Todo/abc-123` | Current publish format |
| `ALL_EVENTS` | `events/**` | Global audit log |

The `EventKeyExpr` type provides validated, parsed key expressions with `FromStr`/`Display` implementations and round-trip fidelity.

## Cross-links

- [Feed.lean](../../spec/Ironstar/Feed.lean) -- what a page shows, whatever is lost, repeated or late on the bus.
- [ironstar-event-store](../ironstar-event-store/README.md) -- The log.
