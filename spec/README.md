# Ironstar specification

What ironstar does is specified in Lean, in [lean/](lean/): the log, data sets, runs, the to-do list, sign-in, workspaces, and queries. `lean/check.sh` tries the specification, plants faults in it, and prints the cases that tests of the crates compare with the Rust.

What is left in Idris2 is `Core`: the general patterns (Decider, View, Saga, Effect, Event) and what they are assumed to satisfy. No area builds on it any more.

## Bounded context classification

Each bounded context is classified per DDD strategic design.

| Context | Classification | Rationale |
|---------|---------------|-----------|
| Analytics | Core domain | Primary value proposition: DuckLake catalog selection, query execution, chart visualization |
| Session | Supporting | Enables OAuth authentication and provides user identity to other contexts via shared kernel |
| Workspace | Supporting | User organization: dashboards, saved queries, preferences (user-scoped and workspace-scoped) |
| Todo | Generic (example) | Canonical CQRS/ES demonstration validating the infrastructure works for any domain |

## Spec-to-implementation correspondence

Each spec module maps to one or more Rust crates.
The divergences column notes where the Idris2 formalization and the Rust implementation differ structurally.

| Spec module | Idris2 key types | Rust crate | Rust key types | Divergences |
|-------------|-----------------|------------|----------------|-------------|
| Core.Decider | `Decider c s e err`, `Sum a b`, `combine` | ironstar-core + fmodel-rust | `DeciderType`, `fmodel_rust::Decider` | Rust uses trait-based dispatch; Idris2 uses a record with function fields |
| Core.Effect | `EventRepository`, `EventNotifier`, `EventSubscriber` | ironstar-event-store, ironstar-event-bus | `SqliteEventRepository`, `ZenohEventBus` | Spec uses interfaces; Rust uses concrete implementations |
| Core.Event | `EventIdLT`, `MonotonicIds`, `EventEnvelope` | ironstar-event-store | event types | Dependent types (ordering proofs) have no Rust equivalent |
| Core.View | `View s e`, `merge` | ironstar-core + fmodel-rust | `fmodel_rust::View` | Same structure |
| Core.Saga | `Saga ar a`, `chain`, `merge` | ironstar-core + fmodel-rust | `fmodel_rust::Saga` | Same structure |
| (no spec) | -- | ironstar (binary crate) | `AppState`, axum routes, handlers | Composition root is outside spec scope |
| (no spec) | -- | ironstar-analytics-infra | `DuckDBService`, moka cache | Infrastructure is outside spec scope |
| (no spec) | -- | ironstar-session-store | `SqliteSessionStore` | Infrastructure is outside spec scope |

## Algebraic properties

The spec includes proof terms that verify correctness invariants at the type level.
These exist as 0-quantity (erased) terms that are checked at compile time but have no runtime representation.

The key properties proved or postulated are:

- Replay determinism: `foldlAssociative` establishes that folding over concatenated event lists is associative, enabling snapshot correctness (`foldl f s (es1 ++ es2) = foldl f (foldl f s es1) es2`).
- Free monoid structure of event logs: `appendLeftIdentity`, `appendRightIdentity`, and `appendAssociative` verify that event lists form a monoid under concatenation, formalizing append-only semantics.
- Purity of decide functions: `decideIsPure` states that `decide` is referentially transparent for the same command and state.
- Determinism of evolve: `evolveIsDeterministic` states that evolving the same state with the same event always produces the same result.
- Incremental projection: `projectIncremental` establishes that projecting over a concatenation equals projecting incrementally from a snapshot, justifying read model snapshots.

Rust cannot express these properties in its type system.
They are maintained by convention (pure functions, no interior mutability in aggregates) and verified through property-based testing.
See [Core patterns](Core/README.md) for the full treatment of these properties.

## Navigation

- [Core patterns](Core/README.md) -- Decider, View, Saga, Effect, Event
- Analytics: specified in Lean, [lean/Ironstar/Analytics.lean](lean/Ironstar/Analytics.lean)
- Session: specified in Lean, [lean/Ironstar/Session.lean](lean/Ironstar/Session.lean)
- Todo: specified in Lean, [lean/Ironstar/Todo.lean](lean/Ironstar/Todo.lean)
- Workspace: specified in Lean, [lean/Ironstar/Workspace.lean](lean/Ironstar/Workspace.lean)
