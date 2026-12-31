# Ironstar design principles

> A note from December 2025. What holds today is in [decisions](../../../decisions.md).

This document establishes foundational design principles for ironstar.

## Guiding principles

From our development guidelines, the ironstar stack must embody:

> *"Side effects should be explicit in type signatures and isolated at boundaries to preserve compositionality."*

> *"Integration of all codebases would correspond to an indexed monad transformer stack in the category of effects."*

This translates to concrete selection criteria:

| Principle | Concrete Requirement |
|-----------|---------------------|
| Algebraic data types | Sum types for states, product types for data |
| Explicit effects | `Result<T, E>`, `Option<T>`, `Future<Output=T>` in signatures |
| Compositionality | Pure functions, lawful abstractions, referential transparency |
| Boundary isolation | Effects pushed to edges, pure core |
| Type-level guarantees | Invalid states unrepresentable |

### Alignment with Hoffman's Laws

Ironstar's guiding principles align with Kevin Hoffman's "Ten Laws of Event Sourcing" from *Real World Event Sourcing*.
The following Laws are explicitly embodied in our architecture:

| Hoffman's Law | Ironstar Principle |
|---------------|-------------------|
| **Law 1**: Events are immutable and past tense | Events stored in append-only SQLite; event types use past tense naming |
| **Law 3**: All projection data from events | Projections derive exclusively from event stream, no external data sources |
| **Law 7**: Work is a side effect | Pure aggregates with all I/O at boundaries; async/sync boundary marks effect boundary |
| **Law 5**: All projections stem from events | DuckDB analytics and moka cache are disposable, rebuilt from events |
| **Law 2**: Event schemas are immutable | Schema evolution via versioned event types with upcasters, not mutations |
| **Law 10**: Aggregates own event streams | TestFramework DSL asserts events, not aggregate internals |

For complete Law definitions and theoretical synthesis, see [event sourcing](https://github.com/sciexp/vanixiets/blob/main/modules/home/ai/plugins/preferences-event-driven-systems/.apm/skills/preferences-event-sourcing/SKILL.md).
For implementation details, see `../decisions/cqrs-implementation-decisions.md`.

---

## Domain layer principles

The domain layer contains pure business logic with no infrastructure dependencies.
This purity enables local reasoning, trivial testing, and clean separation of concerns.

### Pure domain logic via Decider pattern

Domain logic implements the Decider pattern, enforcing purity through type signatures.
fmodel-rust's `Decider::decide` receives immutable state and a command, returning either events or an error.
fmodel-rust's `Decider::evolve` applies events to state, producing new state.
No I/O, no async, no hidden dependencies—purity enforced by construction.

```rust
use fmodel_rust::decider::Decider;

pub fn query_session_decider<'a>() -> Decider<'a, QueryCommand, QuerySessionState, QueryEvent, QueryError> {
    Decider {
        decide: Box::new(|command, state| match command {
            QueryCommand::ExecuteQuery { dataset, sql, chart_config } => {
                if state.has_running_query() {
                    return Err(QueryError::QueryAlreadyRunning);
                }
                if dataset.is_empty() || sql.is_empty() {
                    return Err(QueryError::InvalidQuery);
                }
                Ok(vec![QueryEvent::QueryStarted {
                    query_id: QueryId::new(),
                    dataset: dataset.clone(),
                    sql: sql.clone(),
                    chart_config: chart_config.clone(),
                    timestamp: Utc::now(),
                }])
            }
            QueryCommand::CancelQuery { query_id } => {
                if state.current_query_id != Some(*query_id) {
                    return Err(QueryError::NoSuchQuery);
                }
                Ok(vec![QueryEvent::QueryCancelled { query_id: *query_id }])
            }
        }),

        evolve: Box::new(|state, event| match event {
            QueryEvent::QueryStarted { query_id, dataset, sql, chart_config, .. } => {
                QuerySessionState {
                    current_query_id: Some(*query_id),
                    dataset: dataset.clone(),
                    sql: sql.clone(),
                    chart_config: chart_config.clone(),
                    ..*state
                }
            }
            QueryEvent::QueryCancelled { .. } => QuerySessionState {
                current_query_id: None,
                ..*state
            }
        }),

        initial_state: Box::new(|| QuerySessionState::default()),
    }
}
```

This purity has algebraic significance: Deciders form a *coalgebra* over the state type, with events as the coproduct.
The `evolve` function is the unfold operation, reconstructing state from the event stream.
fmodel-rust enforces purity via type signatures: `decide` and `evolve` are pure functions with no async, no mutable state.

External service calls (API lookups, validation against external data) happen in the command handler *before* calling the Decider.
The Decider receives pre-validated, pre-enriched data.

### Effect boundaries

The design separates pure computation from effectful operations across three conceptual layers:

| Layer | Responsibility | Effects |
|-------|----------------|---------|
| Domain | Algebraic types, pure validation, state machines | None |
| Application | Command/query handlers at the async boundary | I/O coordination |
| Infrastructure | Effect implementations (database, network, pub/sub) | All I/O |

The async/sync boundary is the effect boundary: if a function is `async`, it performs I/O; if sync, it is pure.

**Note**: This 3-layer conceptual model maps to the 8-layer crate architecture (layers 0-7): Domain corresponds to Layers 0-1 (Foundation + Domain), Application to Layers 2-3 (Application + Interfaces), and Infrastructure to Layers 4-5 (Infrastructure + Services).
See `crate-architecture.md` for the complete layering and multi-crate decomposition plan.

```
Domain Layer (Pure)
    Decider::decide — sync, pure, no I/O
    Decider::evolve — sync, pure, deterministic

Application Layer (Effect Boundary)
    EventSourcedAggregate::handle — async, I/O for loading/saving
    Projection updaters — async, I/O for read models

Infrastructure Layer (Effect Implementation)
    EventRepository::save — async, database I/O
    EventBus::publish — async, channel send
```

This separation enables:

- Testing domain logic without mocks or fixtures
- Swapping infrastructure implementations without touching domain code
- Reasoning about business rules independent of I/O concerns

### Testing pure Deciders

Because Deciders are pure functions, testing requires no infrastructure.
fmodel-rust provides `DeciderTestSpecification` for given/when/then testing:

```rust
#[cfg(test)]
mod tests {
    use fmodel_rust::decider::DeciderTestSpecification;
    use super::*;

    #[test]
    fn decider_rejects_concurrent_queries() {
        let query_id = QueryId::new();
        let existing_state = QuerySessionState {
            current_query_id: Some(query_id),
            dataset: "iris.parquet".to_string(),
            sql: "SELECT * FROM iris".to_string(),
            chart_config: None,
        };

        DeciderTestSpecification::default()
            .for_decider(query_session_decider())
            .given_state(existing_state)
            .when(QueryCommand::ExecuteQuery {
                dataset: "penguins.parquet".to_string(),
                sql: "SELECT * FROM penguins".to_string(),
                chart_config: None,
            })
            .then_error(QueryError::QueryAlreadyRunning);
    }

    #[test]
    fn decider_accepts_valid_query() {
        DeciderTestSpecification::default()
            .for_decider(query_session_decider())
            .given(vec![])  // No prior events
            .when(QueryCommand::ExecuteQuery {
                dataset: "iris.parquet".to_string(),
                sql: "SELECT * FROM iris LIMIT 10".to_string(),
                chart_config: None,
            })
            .then(vec![QueryEvent::QueryStarted {
                query_id: /* captured */,
                dataset: "iris.parquet".to_string(),
                sql: "SELECT * FROM iris LIMIT 10".to_string(),
                chart_config: None,
                timestamp: /* captured */,
            }]);
    }
}
```

No database setup, no async runtime, no mocking.
This is the payoff of pure Deciders: business logic becomes as testable as a calculator.
fmodel-rust's `DeciderTestSpecification` DSL provides given/when/then assertions matching the evaluation doc pattern (lines 462-517).

---

## Frontend architecture philosophy

Datastar's core principle is *server-driven UI*: the server sends HTML fragments and signal updates via SSE, and the browser renders them.
This inverts the SPA model where the client manages state and the server provides JSON APIs.
The Tao of Datastar states: "Most state should live in the backend. Since the frontend is exposed to the user, the backend should be the source of truth."

This architectural constraint dramatically simplifies frontend tooling requirements.
When the server drives state, client-side reactivity frameworks become redundant rather than complementary.
We need only thin presentation layers that compose with Datastar's signal system rather than competing with it.

### Anti-pattern: client-side reactivity duplication

Lit, React, Vue, and Svelte each provide their own reactivity systems.
When paired with Datastar, you would have two competing reactivity graphs: the framework's internal state and Datastar's signals.
This leads to state synchronization bugs, increased bundle size, and architectural incoherence.

Datastar already provides:

- Signals (`$foo`) — reactive variables with automatic change propagation
- Computed signals (`data-computed`) — derived state
- Two-way binding (`data-bind`) — form inputs synchronized with signals
- Conditional rendering (`data-show`) — declarative visibility
- Class binding (`data-class`) — reactive styling

These capabilities cover 90% of what React hooks or Vue reactivity provide, but with server-driven truth.
The remaining 10% (complex client-only interactions like drag-and-drop, rich text editing, or data visualization) are handled via thin vanilla web components that emit events for Datastar to process.

### Anti-pattern: Rust WASM frameworks

Leptos and Dioxus are excellent frameworks for building SPAs in Rust with WASM.
However, they embody the SPA philosophy: compile Rust to WASM, run a reactive framework in the browser, manage state on the client.

This directly contradicts the hypermedia-driven architecture:

```
SPA Model:      Server → JSON → Client (WASM/JS) → Virtual DOM → Render
Hypermedia:     Server → HTML → Browser native DOM
```

Using Leptos or Dioxus alongside Datastar would create two parallel systems for the same job.
Ironstar commits to the hypermedia approach fully, using the browser's native capabilities augmented by Datastar's signal system.

---

## Glossary

This glossary defines key architectural terms used throughout ironstar's documentation.
For detailed implementation patterns, see the linked documents.

### Port trait

A port trait defines the interface contract for an infrastructure capability without specifying its implementation.
Port traits live in the `ironstar-interfaces` crate and use `async_trait` for async methods.

```rust
#[async_trait]
pub trait EventStore: Send + Sync {
    async fn append(&self, event: NewEvent) -> Result<StoredEvent, EventStoreError>;
    async fn load_all(&self) -> Result<Vec<StoredEvent>, EventStoreError>;
}
```

Port traits enable dependency inversion: domain and application layers depend on abstract interfaces, not concrete implementations.
This allows swapping implementations for testing (in-memory mock) or production (SQLite, PostgreSQL) without changing domain logic.
See `crate-services-composition.md` for port trait organization patterns.

### Adapter

An adapter is a concrete implementation of a port trait, translating between the domain's interface expectations and a specific infrastructure technology.

```rust
pub struct SqliteEventStore {
    pool: SqlitePool,
}

#[async_trait]
impl EventStore for SqliteEventStore {
    async fn append(&self, event: NewEvent) -> Result<StoredEvent, EventStoreError> {
        // SQLite-specific implementation
    }
}
```

Adapters live in the `ironstar-adapters` crate and contain all infrastructure-specific code (SQL queries, HTTP clients, file I/O).
Multiple adapters can implement the same port trait, enabling runtime backend selection via configuration.
See `crate-services-composition.md` section "Configuration-driven adapter selection" for the tagged enum pattern.

### HasXxx trait

A HasXxx trait provides access to a specific capability through a getter method.
This pattern enables fine-grained dependency injection where functions declare exactly which services they need.

```rust
pub trait HasEventStore {
    fn event_store(&self) -> Arc<dyn EventStore>;
}

async fn handle_command<S: HasEventStore>(services: &S, cmd: Command) {
    services.event_store().append(event).await?;
}
```

HasXxx traits are composable: a struct implementing multiple HasXxx traits can be passed to any function requiring a subset of those capabilities.
This avoids the God object anti-pattern where every handler receives the entire AppState.
See `crate-services-composition.md` section "HasXxx capability trait pattern" for complete examples.

### All composition root

The All struct implements all HasXxx traits, serving as the central service registry that wires up dependencies.
It is constructed once at application startup and cloned into each request context.

```rust
#[derive(Clone)]
pub struct All {
    event_store: Arc<dyn EventStore>,
    session_store: Arc<dyn SessionStore>,
    // ... all services
}

impl HasEventStore for All {
    fn event_store(&self) -> Arc<dyn EventStore> { self.event_store.clone() }
}
```

The name "All" comes from Golem's composition pattern, reflecting its role as the universal provider of capabilities.
Handlers that need everything can require `impl HasAll`, while specialized handlers can require specific trait combinations.
See `crate-services-composition.md` section "Composition root" for initialization patterns.

### Upcaster

An Upcaster transforms events from old schema versions to the current schema during event loading, enabling backward-compatible schema evolution without data migrations.

```rust
pub trait EventUpcaster {
    fn can_upcast(&self, event_type: &str, event_version: &str) -> bool;
    fn upcast(&self, payload: Value) -> Value;
}
```

Upcasters are registered in an UpcasterChain and applied lazily when loading events from the event store.
This keeps the event store immutable (events are historical facts that never change) while allowing the domain model to evolve.
See `../cqrs/event-sourcing-core.md` section "Event schema evolution with upcasters" for complete implementation.

### Projection

A projection is a read model derived from events, optimized for specific query patterns.
Projections subscribe to the event bus and update their state in response to events.

```rust
pub struct TodoListProjection {
    todos: HashMap<String, TodoState>,
}

impl TodoListProjection {
    pub fn handle_event(&mut self, event: &TodoEvent) {
        match event {
            TodoEvent::Created { id, text } => {
                self.todos.insert(id.clone(), TodoState { text: text.clone(), completed: false });
            }
            TodoEvent::Completed { id } => {
                if let Some(todo) = self.todos.get_mut(id) {
                    todo.completed = true;
                }
            }
        }
    }
}
```

Projections are ephemeral; they can be deleted and rebuilt from the event store at any time.
This enables schema evolution by replaying events through new projection logic.
See `../cqrs/projection-patterns.md` for caching strategies and DuckDB integration.

### Observable

An Observable represents a stream of values over time that can be subscribed to.
In ironstar, the event bus (Zenoh Publisher) is an observable, emitting events to multiple subscribers.

The Observable pattern comes from functional reactive programming (FRP) and can be understood categorically as a coalgebra over the temporal functor.
Concretely, subscribers receive each event exactly once in the order emitted (per Rust's broadcast semantics with buffering).

See `../infrastructure/zenoh-event-bus.md` for the canonical event bus architecture and `../infrastructure/event-bus-compatibility-patterns.md` for optional fallback patterns (tokio::broadcast fallback for extreme resource constraints).

### Effect boundary

An effect boundary is the architectural layer where pure computation transitions to effectful I/O operations.
In ironstar, the async/sync boundary marks the effect boundary: async functions perform I/O, sync functions are pure.

```rust
// Pure domain logic (sync, no effects)
pub fn query_session_decider<'a>() -> Decider<'a, QueryCommand, QuerySessionState, QueryEvent, QueryError> {
    Decider {
        decide: Box::new(|command, state| {
            // Pure computation
        }),
        evolve: Box::new(|state, event| {
            // Pure state transition
        }),
        initial_state: Box::new(|| QuerySessionState::default()),
    }
}

// Effect boundary (async, performs I/O)
async fn execute_command(cmd: QueryCommand, aggregate: EventSourcedAggregate<...>) -> Result<(), AppError> {
    let events = aggregate.handle(&cmd).await?;  // Effect: fetch, decide (pure), evolve (pure), save
    Ok(())
}
```

Isolating effects at boundaries enables local reasoning about pure functions, testability without mocks, and principled composition.
See `design-principles.md` section "Effect boundaries" for the complete layer model.

### Module algebra (signature/algebra/interpreter)

Domain services follow a three-part structure from Debasish Ghosh's "Functional and Reactive Domain Modeling":

**Signature**: A trait defining abstract operations without implementation.
The signature publishes the contract—what operations exist and their types.

```rust
// Signature: abstract operations
pub trait EventStore: Send + Sync {
    type Error: Error;

    async fn append(&self, events: Vec<StoredEvent>) -> Result<(), Self::Error>;
    async fn load(&self, stream_id: &str) -> Result<Vec<StoredEvent>, Self::Error>;
}
```

**Algebra**: A concrete implementation of the signature.
Multiple algebras can implement the same signature for different contexts.

```rust
// Algebra: SQLite implementation
pub struct SqliteEventStore { pool: SqlitePool }

impl EventStore for SqliteEventStore {
    type Error = sqlx::Error;

    async fn append(&self, events: Vec<StoredEvent>) -> Result<(), Self::Error> {
        // SQLite-specific implementation
    }
}

// Algebra: In-memory implementation (for testing)
pub struct InMemoryEventStore { events: Arc<RwLock<Vec<StoredEvent>>> }

impl EventStore for InMemoryEventStore {
    type Error = Infallible;
    // In-memory implementation
}
```

**Interpreter**: Runtime selection and execution context.
Configuration determines which algebra is instantiated.

```rust
// Interpreter: configuration-driven selection
fn create_event_store(config: &Config) -> Box<dyn EventStore<Error = anyhow::Error>> {
    match config.storage {
        StorageConfig::Sqlite { path } => Box::new(SqliteEventStore::new(path)),
        StorageConfig::InMemory => Box::new(InMemoryEventStore::new()),
    }
}
```

This separation enables:

- **Testability**: Swap SqliteEventStore for InMemoryEventStore in tests
- **Flexibility**: Add new storage backends without changing clients
- **Clarity**: Interface contract is explicit and documented

### Categorical vocabulary

Ironstar's architecture uses concepts from category theory.
Plain-English definitions:

**Free monoid**: A structure where the only operation is "append" with no inverse.
Event streams are free monoids—you can only add events, never remove or modify them.
The "free" means no additional laws beyond associativity and identity.

**Catamorphism**: A fold operation that reduces a structure to a single value.
State reconstruction is a catamorphism: `fold(apply_event, initial_state, events) → current_state`.
The term means "downward shape"—collapsing structure.

**Kleisli arrow**: A function that returns a wrapped value, like `A → Result<B, E>`.
Command validation is Kleisli composition—each step returns Result, and the `?` operator chains them.
Named after mathematician Heinrich Kleisli.

**Functor**: A structure-preserving map between categories.
ACLs are functors—they translate types and operations from one context to another while preserving relationships.
The `map` operation on Option/Result is a functor.

**Adjunction**: A pair of functors that are "optimal" translations between categories.
Projections form a Galois connection (a type of adjunction)—abstracting events to views loses information, but concretizing views back gives the "best approximation."

**Coalgebra**: The dual of algebra—instead of combining values, it unfolds them.
Deciders are coalgebras: given current state and command, produce events and next state.
Web components are coalgebras: given current state, produce output and next-state function.
State machines are coalgebraic.

**Profunctor**: A two-argument functor, contravariant in the first argument, covariant in the second.
CQRS has profunctor structure: commands (input) compose backwards, views (output) compose forwards.

These terms appear in `semantic-model.md` with formal definitions.
This glossary provides intuition.

---

## Related documentation

For specific technology choices and component justifications, see `architecture-decisions.md`.
