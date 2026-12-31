# Starting your own application

There are two ways to an application of your own: a fork of ironstar, in which you replace the examples, or a new program that takes single crates.
The fork is what ironstar is made for.
Neither has a release to build on, so note the commit you began with.

## Forking ironstar

A fork has everything from the first day: sign-in, the event log, tables with units and origin, analysis programs, live pages, the specification and its tests.
Start it as [Getting started](getting-started.md) says, and then replace the examples one by one:

| Part | What it is in ironstar | In your application |
|---|---|---|
| `crates/ironstar/datasets/` | three published datasets | your own, [loaded as a table](loading-a-table.md) |
| `dashboard.rs` in `crates/ironstar/src/presentation/` | the page with ten experiments | your figures; [Charts and tables](../concepts/data-presentation.md) has the rules they follow |
| `crates/ironstar-todo` and the modules `todo` | a to-do list, the smallest example of commands and events | your first rules; the to-do list is [the template](changing-the-rules.md#a-new-aggregate-with-a-page) |
| `spec/Ironstar/` | the rules in Lean | your rules, or the parts you kept |

Rules of your own do not have to be written in Lean.
Without it you lose the comparison of the Rust with a second, independent text, and keep the types and the tests in Rust.
No guide leads through the whole replacement yet.

## Building on single crates

A dependent names a commit of the repository as a git dependency.
As git dependencies the crates were not tried yet.
It also takes over the nightly toolchain pinned in `rust-toolchain.toml`, the Turso commit named in the workspace `Cargo.toml`, and `#![recursion_limit = "256"]` at the root of its own crate, for the reason [`ironstar-database`](../../crates/ironstar-database/README.md) gives.

| You need | Take | You also get | Note |
|---|---|---|---|
| An event log in one file | `ironstar-event-store`, `ironstar-database`, `ironstar-core` | Turso | Run `EVENTS_MIGRATION_SQL` and, after it, `NO_REPLACE_MIGRATION_SQL` as two of your scripts through `Database::bring_up_to_date`. Use `give` with a `Decider`, or `decide` with a closure and free metadata (`beside`) when your rules have another shape; `ironstar` itself does not use the second. Without the door, `EventRepository::new` gives a repository that belongs to nobody, and `.of(Actor::person(name))` one for a principal you name. |
| Sign-in, rights and API keys for an axum program | `ironstar-door` | `ironstar-session`, `ironstar-session-store`, `ironstar-shared-kernel`, and the three above | Build every route from a `List`. Run `EVENTS_MIGRATION_SQL` and the scripts in `ironstar_door::TABLES` among your migrations. The door writes streams of the kinds `Account`, `Rights`, `Session` and `Key` into your log; do not use these names. Keys exist only if you pass rights to `SignIn::door`. |
| Pages that update themselves | `ironstar-live` | `ironstar-door` and all it brings | `follow` and `patch` need only a stream of `()` and a function that reads, and a `tokio` channel can stand in for Zenoh. The crate depends on the door for `feed` alone, which takes a `Principal` and stops the stream when the principal may no longer see it. If you never build a `Door`, you need none of its tables: `Principal::local()` is the principal of a program without sign-in. |
| Measurements of every request at a collector | `ironstar-telemetry` | OpenTelemetry | Call `Telemetry::start` with the name and version of your program, put `measure` around your routes, and call `stop` at the end from a thread that may wait. |
| Notifications between parts of one process | `ironstar-event-bus` | Zenoh | Inside one process a channel does the same; [Design decisions](../decisions.md) says why Zenoh is kept. |
| Work that survives a restart | `ironstar-workflow`, `ironstar-database` | duroxide at one exact version | Run `WORKFLOWS_MIGRATION_SQL`. Your step function must be safe to repeat. |
| Runs with states, retries and cancellation | `ironstar-run` | `ironstar-core` | Implement `Plan` for your input and result types; the wiring to the log and the workflow is `Runs` in `ironstar`, which you would copy and adapt. |
| Versioned tables with provenance and read-only SQL | `ironstar-analytics-infra`, `ironstar-run` | Lance, DataFusion | `let_be_used`, the use case that joins the two, is in `ironstar`. |

The theorem `shared_knows_no_program` says, of the planned graph, that `ironstar-door`, `ironstar-live` and `ironstar-telemetry` use no domain crate other than `ironstar-session`.
For these three crates today's manifests name exactly what the planned graph names; `ironstar-session` additionally brings `ironstar-shared-kernel`.
`ironstar-todo`, `ironstar-workspace` and `ironstar-analytics` belong to this application and are useful to another program only as examples.

A program built this way has the same limit as ironstar: one process per database file.
`Database::open` refuses a file that another process has open through Turso, not one that another tool such as `sqlite3` has open, and `ironstar_database::commands` is the way a second process, such as a command-line tool, asks the running one to act for it.
