# Building your own application

There are two ways to build an application of your own: fork ironstar and replace the examples, or write a new application that depends on individual crates.
ironstar is designed to be forked.
Neither way has a release to build on, so note the commit you started from.

## Forking ironstar

A fork includes everything from the start: sign-in, the event log, tables with units and provenance, analysis programs, live pages, the specification and its tests.
Start it as described in [Getting started](getting-started.md), and then replace the examples one by one:

| Part | What it is in ironstar | In your application |
|---|---|---|
| `crates/ironstar/datasets/` | three bundled datasets | your own, [ingested by a program that you write](loading-data.md) |
| `dashboard.rs` in `crates/ironstar/src/presentation/` | the page with ten experiments | your figures; [Charts and tables](../concepts/charts-and-tables.md) has the rules they follow |
| `crates/ironstar-todo` and the modules `todo` | a to-do list, the smallest example of commands and events | your first business rules; the to-do list is [the template](adding-commands-and-rules.md#a-new-aggregate-with-a-page) |
| `spec/Ironstar/` | the business rules in Lean | your rules, and those of ironstar that you keep |

Your own rules do not have to be written in Lean.
Without a Lean specification you lose the comparison of the Rust code with a second, separate definition of the rules, but keep the types and the tests in Rust.
No guide covers the whole replacement yet.

## Depending on individual crates

An application that depends on the crates specifies a commit of the repository as a Git dependency.
Using the crates as Git dependencies has not been tested yet.
The application must also use the nightly toolchain pinned in `rust-toolchain.toml`, the Turso commit specified in the workspace `Cargo.toml`, and `#![recursion_limit = "256"]` at the root of its own crate, for the reason [`ironstar-database`](../../crates/ironstar-database/README.md) gives.

| You need | Depend on | Also pulls in | Note |
|---|---|---|---|
| An event log in one file | `ironstar-event-store`, `ironstar-database`, `ironstar-core` | Turso | Run `EVENTS_MIGRATION_SQL` and, after it, `NO_REPLACE_MIGRATION_SQL` as two of your migration scripts through `Database::bring_up_to_date`. If your commands carry idempotency keys, also run `COMMAND_IDS_MIGRATION_SQL`, the index that finds a key. Use `give` with a `Decider`, or, when your rules do not fit the `Decider` interface, `decide` with a closure and optional JSON metadata (`beside`); `ironstar` itself does not use this second method. Without `ironstar-door`, `EventRepository::new` returns a repository without an owner, and `.of(Actor::person(name))` one scoped to the user whose name you pass. |
| Sign-in, permissions and API keys for an axum application | `ironstar-door` | `ironstar-session`, `ironstar-session-store`, `ironstar-shared-kernel`, and the three above | Register every route in a `List`, the route table. Run the scripts of the event store from the row above, `NO_REPLACE_MIGRATION_SQL` included, and those in `ironstar_door::TABLES` among your migrations. Without `NO_REPLACE_MIGRATION_SQL`, `INSERT OR REPLACE` can remove an event. `ironstar-door` writes streams of the aggregate types `Account`, `Rights`, `Session` and `Key` into your event log; do not use these names. API keys are enabled only if you pass `SignIn::door` a non-empty list of `KeyRight`, the permissions that a key can have. |
| Pages with live updates | `ironstar-live` | `ironstar-door` and all its dependencies | `follow` and `patch` need only a stream of `()` as notifications and a function that reads, and a `tokio` channel can replace Zenoh. The crate depends on `ironstar-door` for `feed` alone, which takes a `Principal`, the user who makes the request, and ends the stream when that user is no longer authorized. If you never build a `Door`, you need none of its tables: `Principal::local()` is the user of an application without sign-in. |
| Traces and metrics of every request, sent to a collector | `ironstar-telemetry` | OpenTelemetry | Call `Telemetry::start` with the name and version of your application, wrap your routes in the middleware `measure`, and call `stop` at shutdown from a thread that may block, for example with `tokio::task::spawn_blocking`. |
| Notifications between parts of one process | `ironstar-event-bus` | Zenoh | Inside one process a channel does the same; [Library choices](../decisions.md) says why ironstar uses Zenoh. |
| Workflows that resume after a restart | `ironstar-workflow`, `ironstar-database` | duroxide, pinned to an exact version | Run `WORKFLOWS_MIGRATION_SQL`. Your step function must be idempotent. |
| Runs with states, retries and cancellation | `ironstar-run` | `ironstar-core` | Implement `Plan` for your input and result types; the integration with the event log and the workflow is `Runs` in `ironstar`, which you would copy and adapt. |
| Versioned tables with provenance and read-only SQL | `ironstar-analytics-infra`, `ironstar-run` | Lance, DataFusion | `let_be_used`, the function that uses both to publish a dataset version, is in `ironstar`. |

The Lean theorem `shared_knows_no_program` states, for the planned dependency graph of the crates in [`spec/Ironstar/CrateGraph.lean`](../../spec/Ironstar/CrateGraph.lean), that `ironstar-door`, `ironstar-live` and `ironstar-telemetry` depend on no domain crate other than `ironstar-session`.
For these three crates today's Cargo manifests declare exactly the dependencies of the planned graph; `ironstar-session` additionally depends on `ironstar-shared-kernel`.
`ironstar-todo`, `ironstar-workspace` and `ironstar-analytics` belong to this application and are useful to another application only as examples.

An application built this way has the same limitation as ironstar: one process per database file.
`Database::open` fails for a file that another process has open through Turso, but not for one that another tool such as `sqlite3` has open.
With `ironstar_database::commands`, a second process, such as a command-line tool, can send a request over a Unix domain socket to the process that has the database open; these requests are not the commands of a decider.
