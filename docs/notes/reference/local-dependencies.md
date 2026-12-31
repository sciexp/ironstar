# Local dependency paths

> A note from January 2026. What holds today is in [decisions](../../decisions.md).

All dependencies with local source code available for reference.

## Core Rust dependencies

| Dependency | Source | Description |
|------------|------------|-------------|
| axum | [`tokio-rs/axum`](https://github.com/tokio-rs/axum) | Web framework with SSE support |
| tokio | [`tokio-rs/tokio`](https://github.com/tokio-rs/tokio) | Async runtime |
| hypertext | [`vidhanio/hypertext`](https://github.com/vidhanio/hypertext) | Lazy HTML templating (maud-compatible syntax) |
| sqlx | [`transact-rs/sqlx`](https://github.com/transact-rs/sqlx) | Async SQL with compile-time validation |
| moka | [`moka-rs/moka`](https://github.com/moka-rs/moka) | Async in-memory cache with TTL for analytics |
| rkyv | [`rkyv/rkyv`](https://github.com/rkyv/rkyv) | Zero-copy deserialization for cache serialization |
| async-duckdb | [`jessekrubin/async-duckdb`](https://github.com/jessekrubin/async-duckdb) | Async DuckDB wrapper with connection pooling |
| duckdb-rs | [`duckdb/duckdb-rs`](https://github.com/duckdb/duckdb-rs) | DuckDB Rust bindings (wrapped by async-duckdb) |
| ts-rs | [`Aleph-Alpha/ts-rs`](https://github.com/Aleph-Alpha/ts-rs) | TypeScript type generation from Rust structs |
| rust-embed | [rust-embed](https://pyrossh.dev/repos/rust-embed) | Static asset embedding at compile time |
| fmodel-rust | [`fraktalio/fmodel-rust`](https://github.com/fraktalio/fmodel-rust) | Functional domain modeling with Decider pattern (primary ES abstraction) |

## fmodel ecosystem

The fmodel ecosystem is built upon Jeremie Chassaing's Decider pattern, the minimal algebraic interface for functional event sourcing.
The Decider pattern enforces near-pure functional semantics: `decide(command, state) -> events` and `evolve(state, event) -> state` are synchronous pure functions with no I/O, making aggregates trivially testable and composable.
Fraktalio maintains implementations across languages (Kotlin, Rust, TypeScript) and the fstore-sql persistence layer, all sharing this foundational pattern.
ironstar adopts fmodel-rust as its primary event sourcing abstraction based on the evaluation in `docs/notes/architecture/decisions/fmodel-rust-adoption-evaluation.md`.

| Repository | Source | Description |
|------------|------------|-------------|
| fmodel-rust | [`fraktalio/fmodel-rust`](https://github.com/fraktalio/fmodel-rust) | Core library: Decider, View, Saga, EventSourcedAggregate |
| fmodel-rust-demo | [`fraktalio/fmodel-rust-demo`](https://github.com/fraktalio/fmodel-rust-demo) | Working example implementing fstore-sql pattern with sqlx (Order + Restaurant domains) |
| fmodel-rust-postgres | [`fraktalio/fmodel-rust-postgres`](https://github.com/fraktalio/fmodel-rust-postgres) | PostgreSQL EventRepository implementing fstore-sql pattern via pgrx |
| fstore-sql | [`fraktalio/fstore-sql`](https://github.com/fraktalio/fstore-sql) | Canonical PostgreSQL event store schema (SQL functions API, not Rust); reference for all EventRepository implementations |
| fmodel (Kotlin) | [`fraktalio/fmodel`](https://github.com/fraktalio/fmodel) | Original Kotlin implementation (canonical reference) |

### fstore-sql pattern

fstore-sql is not a Rust crate but a PostgreSQL-native event store schema maintained by Fraktalio.
Both fmodel-rust-demo and fmodel-rust-postgres implement this pattern rather than importing it as a dependency.
The pattern provides:

- `events` table with `previous_id` UUID chain for optimistic locking
- `offset BIGSERIAL` for global monotonic ordering (SSE Last-Event-ID)
- Immutability via PostgreSQL rules preventing DELETE/UPDATE
- `stream_events()` function with partition locking for concurrent consumers

ironstar's SQLite schema (in the evaluation document, lines 135-198) adapts this pattern for SQLite.
Key files: [`fstore-sql/schema.sql`](https://github.com/fraktalio/fstore-sql/blob/main/schema.sql) (468 lines), [`fstore-sql/README.md`](https://github.com/fraktalio/fstore-sql/blob/main/README.md).

### Key abstractions

- `Decider<C, S, E>`: Pure decision-making (`decide`, `evolve`, `initial_state`)
- `View<S, E>`: Pure event projection for read models
- `Saga<AR, A>`: Event-to-command choreography for process managers
- `EventSourcedAggregate`: Application layer wiring Decider + EventRepository

### Composition

- `combine()`: Merge independent Deciders (different command/event types)
- `merge()`: Merge Deciders/Views with same event type

See [`fmodel-rust/README.md`](https://github.com/fraktalio/fmodel-rust/blob/main/README.md) for complete API documentation.

## CQRS/Event sourcing references (historical)

These libraries were evaluated during ironstar's architecture design phase.
fmodel-rust was selected over cqrs-es/esrs due to its pure function enforcement and algebraic composition model.
See `docs/notes/architecture/decisions/fmodel-rust-adoption-evaluation.md` for the complete evaluation.

For theoretical foundations and cross-cutting event sourcing principles, see [event sourcing](https://github.com/sciexp/vanixiets/blob/main/modules/home/ai/plugins/preferences-event-driven-systems/.apm/skills/preferences-event-sourcing/SKILL.md).
That document synthesizes Hoffman's Laws with category-theoretic grounding and provides decision frameworks for when to use event sourcing.

### Primary source materials

| Source | Form | Key Patterns |
|--------|------------|--------------|
| Kevin Hoffman, *Real World Event Sourcing* (2024) | the book | Ten Laws of Event Sourcing, process managers, injectors/notifiers, event schema evolution |
| Debasish Ghosh, *Functional and Reactive Domain Modeling* (2016) | the book | Module algebra (signatures/algebras/interpreters), algebraic laws, free monads, reactive streams |
| Scott Wlaschin, *Domain Modeling Made Functional* (2018) | the book | Aggregates as consistency boundaries, workflows as pipelines, railway-oriented programming |

The preference documents synthesize all three approaches:
- Wlaschin provides practical patterns (smart constructors, workflows as pipelines, making illegal states unrepresentable)
- Ghosh provides algebraic foundations (signatures/algebras/interpreters, laws as specifications, abstraction hierarchy)
- Hoffman provides event sourcing depth (aggregate design, projection patterns, process managers, operational concerns)

### Rust pattern libraries (evaluated, not adopted as dependencies)

| Reference | Source | Patterns Studied | Why Not Adopted |
|-----------|------------|------------------|-----------------|
| cqrs-es | [`serverlesstechnology/cqrs`](https://github.com/serverlesstechnology/cqrs) | Aggregate trait, EventStore abstraction, TestFramework DSL | Mutable `apply(&mut self)` violates purity |
| sqlite-es | [`johnbcodes/sqlite-es`](https://github.com/johnbcodes/sqlite-es) | SQLite event schema, optimistic locking | Thin adapter; value in patterns, not library |
| esrs | [`primait/event_sourcing.rs`](https://github.com/primait/event_sourcing.rs) | Pure sync aggregates, Upcaster pattern | PostgreSQL-only; no SQLite backend |
| kameo_es | [`sierra-db/kameo_es`](https://github.com/sierra-db/kameo_es) | Actor + ES composition | Alpha maturity |
| SierraDB | [`sierra-db/sierradb`](https://github.com/sierra-db/sierradb) | Distributed event store design | Pre-production; overkill for single-node |

### Patterns retained from these references (now implemented via fmodel-rust)

- Pure synchronous decision logic: fmodel's `Decider::decide` and `Decider::evolve`
- Event schema evolution: custom Upcaster pattern at deserialization layer
- TestFramework DSL: fmodel's `DeciderTestSpecification` with given/when/then
- SQLite event store schema: custom `EventRepository` implementation with global sequence for SSE Last-Event-ID

## Datastar ecosystem

The Datastar core developers are primarily Go developers, so the Go SDK and templates represent the most mature, fleshed-out examples of high-performance Datastar integration patterns.
When implementing ironstar, study the Go examples (especially northstar) as primary references for patterns like web component integration and SSE streaming architecture, then adapt them for Rust's type system and functional idioms.
Note: northstar uses Tailwind+DaisyUI while ironstar uses Open Props + Open Props UI, so CSS styling patterns will differ.

| Dependency | Source | Description |
|------------|------------|-------------|
| datastar | [`starfederation/datastar`](https://github.com/starfederation/datastar) | Main datastar repository (frontend JS + SDK specs) |
| datastar documentation | [data-star.dev/docs](https://data-star.dev/docs) | Datastar guide and reference |
| datastar-rust | [`starfederation/datastar-rust`](https://github.com/starfederation/datastar-rust) | Rust SDK for SSE generation |
| datastar-rust-lince | [`lince-social/lince`](https://github.com/lince-social/lince) | Real-world usage example |
| datastar-go | [`starfederation/datastar-go`](https://github.com/starfederation/datastar-go) | Go SDK (reference implementation) |
| datastar-go-template-minimal | a local template, public source not known | Minimal Go template (SSE basics without NATS) |
| northstar | [`zangster300/northstar`](https://github.com/zangster300/northstar) | Full-featured Go template with NATS, Templ, web components |

**Canonical SDK specification**: [`datastar/sdk/ADR.md`](https://github.com/starfederation/datastar/blob/develop/sdk/ADR.md)

All ironstar SSE implementations must conform to this specification.
Key types: `PatchElements`, `PatchSignals`, `ReadSignals<T>`.

## Alternative Datastar implementations (reference)

| Implementation | Source | Description |
|----------------|------------|-------------|
| http-nu | [`cablehead/http-nu`](https://github.com/cablehead/http-nu) | Nushell-scriptable HTTP server with Datastar SDK |
| xs | [`cablehead/xs`](https://github.com/cablehead/xs) | Event store with http-nu + Datastar examples |

These projects take a different architectural approach (Nushell scripting vs compiled Rust) but contain useful Datastar integration patterns and edge case handling.
See their TodoMVC implementations for SSE formatting and signal parsing patterns.

## Infrastructure and tooling

| Dependency | Source | Description |
|------------|------------|-------------|
| nix-cargo-crane | [`ipetkov/crane`](https://github.com/ipetkov/crane) | Crane library for Nix-based Rust builds (cargoNextest, cargoTest, cargoDocTest) |
| rust-flake | [`juspay/rust-flake`](https://github.com/juspay/rust-flake) | Flake module abstraction over crane with rust-overlay integration |
| cargo-nextest | [`nextest-rs/nextest`](https://github.com/nextest-rs/nextest) | Fast test runner with partitioning, JUnit output, retries |
| process-compose | [`F1bonacc1/process-compose`](https://github.com/F1bonacc1/process-compose) | Process orchestration |
| process-compose-flake | [`Platonic-Systems/process-compose-flake`](https://github.com/Platonic-Systems/process-compose-flake) | Nix flake integration |
| rolldown | [`rolldown/rolldown`](https://github.com/rolldown/rolldown) | Rust-native JS/CSS bundler |
| rollup-plugin-output-manifest | [`shuizhongyueming/rollup-plugin-output-manifest`](https://github.com/shuizhongyueming/rollup-plugin-output-manifest) | Rolldown manifest.json generation (maps entry names to hashed filenames) |
| zenoh | [`eclipse-zenoh/zenoh`](https://github.com/eclipse-zenoh/zenoh) | Distributed pub/sub + storage (future) |

## CSS and styling

| Dependency | Source | Description |
|------------|------------|-------------|
| open-props | [`argyleink/open-props`](https://github.com/argyleink/open-props) | CSS design tokens library |
| open-props-ui | [Open Props UI](https://open-props-ui.netlify.app) | Pure CSS component library (copy-paste model) |

## Reference implementations (alternative approaches)

| Dependency | Source | Description |
|------------|------------|-------------|
| maud | [`lambda-fairy/maud`](https://github.com/lambda-fairy/maud) | Alternative HTML templating (eager evaluation) |
| askama | [`askama-rs/askama`](https://github.com/askama-rs/askama) | Alternative HTML templating (file-based) |
| nats.rs | [`nats-io/nats.rs`](https://github.com/nats-io/nats.rs) | NATS Rust client (for reference, not used) |
| nats-server | [`nats-io/nats-server`](https://github.com/nats-io/nats-server) | NATS server (Go, for reference) |

## Template references

| Template | Source | Description |
|----------|------------|-------------|
| rust-nix-template | [`srid/rust-nix-template`](https://github.com/srid/rust-nix-template) | Rust + Nix template pattern |
| typescript-nix-template | [`sciexp/typescript-nix-template`](https://github.com/sciexp/typescript-nix-template) | TypeScript + Nix template pattern |
| python-nix-template | [`sciexp/python-nix-template`](https://github.com/sciexp/python-nix-template) | Python + Nix template pattern |
| hypertext-typst-nix-youwen5-web | [`youwen5/web`](https://github.com/youwen5/web) | Hypertext + Nix pattern (uses Tailwind, not datastar) |

## Integration pattern references

| Pattern | Source | Description |
|---------|------------|-------------|
| Remote DuckLake query example | an example repository that is not public | DuckDB + DuckLake + HuggingFace query pattern (hf:// protocol) |
| marhar-frozen | [`marhar/frozen`](https://github.com/marhar/frozen) | DuckLake fixture data creation tools |
| marhar-duckdb-tools | [`marhar/duckdb_tools`](https://github.com/marhar/duckdb_tools) | DuckDB tooling for data lake operations |
| ducklake | [`duckdb/ducklake`](https://github.com/duckdb/ducklake) | DuckDB extension for versioned data lake catalogs |
| sciexp-fixtures | [sciexp/fixtures](https://huggingface.co/datasets/sciexp/fixtures) | DuckLake test fixtures on HuggingFace (`hf://datasets/sciexp/fixtures`) |

These patterns enable the axum backend to query remote datasets (HuggingFace Hub, S3-compatible storage) via DuckDB's httpfs extension, serving data for ECharts/Vega visualizations without local data ingestion.
See "Remote data sources via httpfs" in `docs/notes/architecture/core/architecture-decisions.md` section 6 for implementation details.

### Analytics test fixtures

The `sciexp-fixtures` repository provides the canonical DuckLake catalog for ironstar analytics development and testing.

| Property | Value |
|----------|-------|
| HuggingFace URL | `hf://datasets/sciexp/fixtures` |
| Catalog file | `lakes/frozen/space.db` (git-lfs, Xet-backed) |
| Query examples | `queries/space.sql` |

**Attachment pattern**:

```sql
INSTALL httpfs; INSTALL ducklake;
LOAD httpfs; LOAD ducklake;
ATTACH 'ducklake:hf://datasets/sciexp/fixtures/lakes/frozen/space.db' AS space;
SHOW TABLES FROM space.main;  -- astronauts, missions, mission_crew, spacecraft
```

The catalog contains absolute `hf://datasets/sciexp/fixtures/...` paths, so queries resolve data files from HuggingFace Hub.

Use this dataset for validating 9b1 (httpfs extension), c7z (DuckLake/hf:// integration), and 753.4 (ds-echarts backend).

## Visualization libraries

| Library | Source | Description |
|---------|------------|-------------|
| echarts | [`apache/echarts`](https://github.com/apache/echarts) | Apache ECharts (see northstar ds-echarts Lit component for reference) |
| vega-embed | [`vega/vega-embed`](https://github.com/vega/vega-embed) | Vega-Lite chart embedding (wrap in web component) |
| mosaic | [`uwdata/mosaic`](https://github.com/uwdata/mosaic) | Grammar of graphics for large datasets (candidate for integration) |
