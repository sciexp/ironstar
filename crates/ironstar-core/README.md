# ironstar-core

Foundation crate providing domain traits, error types, validated value objects, and fmodel-rust re-exports.
This crate realizes `Decider` and `View` of the [specification](../../spec/lean/Ironstar/Decider.lean) and sits at the root of the [crate dependency DAG](../README.md).
Every domain crate depends on ironstar-core rather than on fmodel-rust directly, so that its version is managed in one place.

## Module structure

```mermaid
flowchart TD
    lib["lib.rs\n(public API, re-exports)"]
    traits["traits\n(DeciderType, EventType, IsFinal)"]
    values["values\n(BoundedString, DashboardTitle,\nTabTitle, GridSize)"]
    error["error\n(ValidationError, DomainError)"]
    error_code["error_code\n(ErrorCode → HTTP status)"]
    fmodel["fmodel-rust\n(Decider, View,\nEventRepository)"]

    lib --> traits
    lib --> values
    lib --> error
    lib --> error_code
    lib --> fmodel
    error --> error_code
    values --> error
```

## Key types

The crate's public API falls into four categories.

*Domain marker traits* define the behavioral contracts that every aggregate and event type must satisfy.
`DeciderType` returns the aggregate type name for polymorphic routing.
`EventType` returns the event variant name for JSON schema evolution.
`IsFinal` marks terminal aggregate states that refuse further commands.

*fmodel-rust re-exports* centralize the framework's core abstractions so downstream crates never depend on fmodel-rust directly.
The re-exported types are `Decider`, `View`, `Identifier`, `EventComputation`, `ViewStateComputation`, `EventRepository`, `EventSourcedAggregate`, and `DeciderTestSpecification`.

*Error types* provide UUID-tracked errors with backtrace capture for distributed tracing.
`ValidationError` covers field-level validation failures (empty field, format mismatch, length bounds, numeric range).
`DomainError` covers business rule violations (invalid state transition, version conflict, not found, already exists).
`ErrorCode` maps domain errors to HTTP status codes (400, 401, 403, 404, 409, 500, 503).

*Validated value objects* implement the "parse, don't validate" principle.
`BoundedString`, `DashboardTitle`, `TabTitle`, and `GridSize` enforce invariants at construction time and are detailed in the next section.

## Correspondence to spec

`Decider` and `View` in Lean are the structs of the same names in fmodel-rust: `decide`, `evolve` and the initial state, and a view without `decide`.
`IsFinal` is the trait of the same name.
What follows from an event is not a saga here but a workflow, in [Workflow.lean](../../spec/lean/Ironstar/Workflow.lean).

Keeping the log and waking its readers are *not* in this crate but in [ironstar-event-store](../ironstar-event-store/README.md) and [ironstar-event-bus](../ironstar-event-bus/README.md).

## BoundedString

`BoundedString<const MIN: usize, const MAX: usize>` encodes string length constraints at the type level using const generics.

```rust
pub struct BoundedString<const MIN: usize, const MAX: usize>(String);

// Construction is fallible: invalid input is rejected at parse time
let title: BoundedString<1, 200> = BoundedString::new("  Sales Overview  ", "title")?;
assert_eq!(title.as_str(), "Sales Overview"); // trimmed automatically

// Domain-specific newtypes wrap BoundedString with serde integration
type DashboardTitle = BoundedString<1, 200>; // simplified; actual impl is a newtype struct
```

The smart constructor trims whitespace, counts characters (not bytes) for Unicode correctness, and returns `ValidationError` with structured context (field name, bounds, actual length) on failure.
Downstream newtypes like `DashboardTitle`, `TabTitle`, `TodoText`, and `WorkspaceName` wrap `BoundedString` with specific bounds and derive `Serialize`/`Deserialize` via `TryFrom<String>`, ensuring validation runs on deserialization.

## Cross-links

Spec: [Decider.lean](../../spec/lean/Ironstar/Decider.lean)

Domain crates that depend on ironstar-core:
- [ironstar-shared-kernel](../ironstar-shared-kernel/README.md) (cross-domain value objects)
- [ironstar-todo](../ironstar-todo/README.md) (Todo aggregate)
- [ironstar-session](../ironstar-session/README.md) (Session aggregate)
- [ironstar-analytics](../ironstar-analytics/README.md) (Catalog, QuerySession aggregates)
- [ironstar-workspace](../ironstar-workspace/README.md) (Workspace, Dashboard, SavedQuery, UserPreferences, WorkspacePreferences aggregates)

Infrastructure crates that depend on ironstar-core:
- [ironstar-event-store](../ironstar-event-store/README.md) (SqliteEventRepository)
- [ironstar-event-bus](../ironstar-event-bus/README.md) (ZenohEventBus)
