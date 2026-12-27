# ironstar (composition root)

Binary crate that wires all domain and infrastructure crates together behind axum HTTP handlers, SSE endpoints, and hypertext templates.
This crate has no spec counterpart -- it is the effect boundary where pure domain logic meets the outside world.
See the [crate dependency DAG](../README.md) for how this crate relates to the library crates.

The binary crate depends on the library crates, except for `ironstar-shared-kernel`, which it reaches through them.
Foundation and domain crates provide pure types and logic.
Infrastructure crates provide effectful implementations.
The composition root wires them together at startup and routes HTTP traffic to the handlers.

## Module structure

The `src/` directory is organized into three layers plus configuration and state. The rules of each area are in crates of their own.

```
src/
  main.rs              startup sequence, graceful shutdown
  lib.rs               top-level module declarations
  config.rs            Config from environment variables (12-factor)
  state.rs             AppState container, FromRef implementations

  application/
    mod.rs             re-exports
    error.rs           AggregateError, CommandPipelineError
    give.rs            give: decide on a command, save, tell the open pages
    todo/              query_all_todos, query_todo_state
    catalog/           query_catalog_state, query_catalog_metadata
    query_session/     start_query, end_interrupted_query, the queries of the history
    workspace/         what workspaces, dashboards, saved queries and preferences show

  infrastructure/
    mod.rs             the scripts for the tables, in their order
    unused_sessions.sql  a table that was never used, kept for the order
    assets.rs          AssetManifest, static file router (rust-embed)
    error.rs           InfrastructureError, InfrastructureErrorKind
    telemetry.rs       what the program tells a collector of itself

  presentation/
    mod.rs             app_router composition, middleware stack
    todo.rs            Todo HTTP handlers and SSE endpoints
    todo_templates.rs  hypertext templates for Todo UI
    analytics.rs       Analytics HTTP handlers
    chart.rs           A chart of a data set and the values for it
    data.rs            The page with the data that may be used
    chart_templates.rs ECharts template rendering
    chart_transformer.rs  QueryResult → ChartConfig transformation
    bar_chart_transformer.rs  bar chart specialization
    workspace.rs       Workspace HTTP handlers
    components.rs      Reusable UI components (button, checkbox, icon, ...)
    live.rs            the stream of an open page, when the event bus is heard
    signals.rs         what the browser and the server tell each other about a chart
    rights.rs          what a key may be allowed
    start.rs           GET /, where one begins
    layout.rs          Page layout template
    health.rs          /health/ready, /health/live endpoints
    middleware.rs      UUID v7 request ID generation
    hotreload.rs       Hot reload SSE endpoint (debug builds only)
    error.rs           AppError → HTTP response mapping
```

## Startup sequence

The `main.rs` entry point follows a deterministic initialization.

1. Load `Config` from environment variables
2. Initialize tracing subscriber with `RUST_LOG` filter
3. Begin to send telemetry, if a collector is named
4. Create the directory of the database if needed
5. Open the database; if another program has it open, end
6. Run database migrations
7. Load asset manifest (graceful fallback if frontend not built)
8. Initialize Zenoh event bus in embedded mode (optional, graceful fallback)
9. Open the folder with the tables, `IRONSTAR_DATA_DIR` (optional)
10. Construct `AppState` and the router
11. Start HTTP server; after SIGINT or SIGTERM open requests have `IRONSTAR_SHUTDOWN_TIMEOUT_SECS` to finish

If Zenoh or the tables cannot be opened, ironstar logs a warning and continues with reduced functionality.

## Who can reach it

ironstar listens on `127.0.0.1`, so only programs on the same machine reach it. A browser there is one of them, and it sends requests for any page that is open in it. A change is therefore refused when the page is not one of ironstar's own. As long as nobody signs in, whoever uses this machine may see and change everything. ironstar then refuses to start with an `IRONSTAR_HOST` that lets other machines in.

A query can only read, and only the tables in the folder named by `IRONSTAR_DATA_DIR`, nothing else on the machine. It has an answer or an error after 60 seconds at the latest, and sorting, grouping and joining take at most 1 GiB of memory. Canceling it, or that time, ends its work at the next pause. One call of a function on a very large value has no pause and no limit of memory. Whoever may ask queries can therefore still use up the machine: [what the limits hold](../ironstar-analytics-infra/README.md#what-the-limits-hold-and-what-not).

## Signing in

People sign in at an OpenID Connect server; ironstar itself handles neither passwords nor passkeys. It needs the server's address, a name and a secret there, and its own public address. The name in that public address is also the only one by which a proxy may pass requests on.

The server must know two addresses of ironstar. After signing in, the browser comes back to `<address>/callback`. At `<address>/sign-out/server` the server says that somebody has signed out (back-channel logout).

On Linux the machine needs its root certificates, or `SSL_CERT_FILE` names a file with them; without any, ironstar does not start.

To try it on your own machine, `cargo run --example sign_in_server` starts a small sign-in server that asks for no proof of who somebody is. It prints the settings that ironstar needs to use it.

### Who may come in

Everybody whom the server lets in becomes a person here, without any right, so the server decides who has an account at all. Somebody new may do nothing until he is given the right to use ironstar.

One account is named in the settings, by its subject at the server. Whoever owns it may always do everything, and gives the rights to others at `/people`. Nobody can take the right to give rights from himself.

### What needs a proof

Whoever gives or takes rights, or adds or takes off an account at `/you`, has to prove anew who he is. The server is asked to have him sign in again, by an account that is his already, and its answer has to say `mfa`. At Rauthy that stands for a passkey, and the client needs `force_mfa`; at another server it can be something weaker.

ironstar does not give out keys to programs yet, although [ironstar-door](../ironstar-door/README.md) can.

### What belongs to whom

Whoever has begun a list entry, a workspace or a query owns it, and nobody else learns that it exists. Others see a workspace once it is made public, but cannot change anything in it.

What was written while nobody signed in belongs to nobody, and this includes workspaces that were made public. It is seen again only without signing in.

### How long somebody stays signed in

Somebody stays signed in for twelve hours, or until he signs out here or at the server.

When the server changes its keys, signing in can fail for up to a minute.

## Looking after it

### One program has the database open

Only one program can have the database open, and a second one is refused. The commands therefore ask the running server, over a socket beside the database, `<database>.socket`. Only the server's own account can use that socket. Without a server the commands open the database themselves.

No other tool may open the file while ironstar runs, `sqlite3` included: both would write as if they were alone. A copy can be opened by anything that reads SQLite's format.

### Making a backup

`ironstar copy <new file>` copies the database, and reads the copy through. The command reads the same `IRONSTAR_DATABASE`. A server that is running makes the copy, without stopping. Only the account that made the copy may read it, since it holds what everybody has written.

Names of the form `<database>.copy-<UUID>` beside the database belong to the program: it removes them when it starts.

The tables in `IRONSTAR_DATA_DIR` are not in the copy. Those with data can be made again from their source files, but what a worker has computed is only in the table of its run, `run-<identifier of the run>`. So the folder belongs in the backup too. Copy it after the database, because a run is written to the log only when its table is complete. If the table of a run is missing, ask for the run again.

### Putting a copy back

1. Stop the program.
2. Move the database away, and `<database>-wal` with it.
3. Put the copy in the place of the database.
4. Run `ironstar end-sessions`.
5. Start the program.

What was written last is in `<database>-wal` and not yet in the database. If that file were left beside the copy, it would be taken for a part of it.

Without `ironstar end-sessions`, whoever has signed out since the copy is signed in again. The command is for a stopped program, and beside a running one it is refused.

**Rights that were taken away since the copy are there again:** look at `/people`.

### A database made with SQLite

ironstar takes a file that was made with SQLite as it is. The first ironstar command that opens it brings it up to date, `ironstar copy` included. So before the first start, copy it with `sqlite3 <database> ".backup <file>"`. That also ends a write that was broken off when the program was killed, which only SQLite itself can do.

The copy is also the way back. `sqlite3` still reads the file after ironstar has opened it, but nobody has tried to start an older ironstar on it.

### Whether it is well

`/health` says whether ironstar is well, with the version and what is switched off; 503 means that the log cannot be read. `/health/ready` and `/health/live` answer with the status alone. All three answer without signing in and are meant for this machine: let the proxy keep them from others.

### Telemetry

`OTEL_EXPORTER_OTLP_ENDPOINT` names a collector on the same machine, `http://127.0.0.1:4318` for example. Without it nothing is sent. With it, ironstar needs the root certificates that signing in needs, although nothing is encrypted here.

No identifier of a person or a thing is sent, and nothing that people wrote or asked. Measurements are sent once a minute and at the end, so a program that is killed loses those of up to a minute.

### Stopping

SIGTERM stops ironstar. The streams of open pages end at once, and the pages ask again until the program is back. Other open requests have `IRONSTAR_SHUTDOWN_TIMEOUT_SECS` to finish, 30 seconds if it is not set.

### Settings

All settings are listed in [src/config.rs](src/config.rs).

## A first table

ironstar comes without data. A program of your own says how a file is read and what is known about it, and brings the table in. [examples/first_table.rs](examples/first_table.rs) is such a program, with three made-up days. While ironstar is not running, in `nix develop` at the top of the repository:

```sh
(cd crates/ironstar/web && bun install --frozen-lockfile && bun run build)   # the pages' scripts and styles, which the program embeds
export IRONSTAR_DATA_DIR=data/tables
cargo run --example first_table <whom to ask about the data>
just rust serve
```

`accept` in [ironstar-run](../ironstar-run/src/data_set.rs) judges the file. It refuses a file in three cases:

- It is not the file described.
- Something about it is not known, such as its origin, its license, or the unit of a column.
- A row is missing, there twice, or not expected.

What passes becomes a table, and the log, `IRONSTAR_DATABASE`, says that it may be used, with everything known about it. If you load the same rows with the same details once more, the table and the log stay as they are.

**To correct data, load them again under the same name,** from a corrected file or with a corrected program. If the rows or the details differ, that makes version 2. Version 1 keeps its table, and a run on it still reads its rows. Each version is a full copy in `IRONSTAR_DATA_DIR`, in a folder with its number, such as `days-2.lance`. ironstar never removes one. If you remove one by hand, that version cannot be read any more, and no other rows take its place.

If the program is killed between the table and the log, load the same data once more, and it goes on. With other data it stops and tells you which folder to move away. No version uses that folder.

`/data` lists each version with all that is known about it, and whoever may use ironstar sees there whom to ask. `/charts/<name>` draws the numbers of the newest version. Queries and the chart read only what the log lets be used, in the version of the table that it names. A table put into the folder by hand stays unread.

`/data` also shows the SHA-256 checksum of the program that read the file. When the same file has two versions, the checksum tells whether that program had changed. It covers the program's own file, but not a library that is loaded when it starts or a second file that it reads.

The type of a row says which column takes what from it (`Stored`), so the table has the rows that were accepted and no others. A missing value is kept without a reason. If the reason matters, give it a column of its own.

## Runs

A run is a computation that goes on when its page is closed. At `/runs` somebody asks for one on data that may be used, sees how far it is, and can ask it to stop. A run is in the log, and belongs to whoever asked for it.

<picture>
  <source media="(max-width: 600px)" srcset="../../spec/flows/run-1.narrow.svg">
  <img src="../../spec/flows/run-1.svg" alt="An analysis in five steps. A person allows the use of the data and asks to compute with it: the page shows that it waits. The workflow starts the run, a worker gives the rows, and the workflow ends the run: the page shows the result, with the version of the data.">
</picture>

After a kill, ironstar takes up every run whose workflow is saved and has not ended. The step that was broken off begins again; what was finished is not done twice ([a kill after the table was kept](../../spec/flows/run-5.svg)). So a run has one result.

A failed attempt is made twice more, unless it would fail the same way again. An attempt ends after 15 minutes at the latest. When somebody asks a run to stop, no further attempt begins. The attempt that is running is not broken off, and if it succeeds, the run ends with its result.

Two steps of all runs together go on at once, and the others wait.

When an older log holds runs of a form that this version does not know, `/runs` cannot show any run and answers with an error.

One question counts the rows of a table and takes as long as is said, to try all this. The other gives them to a worker: a program of your own that computes something from them. `IRONSTAR_WORKER` names it with its full path. Without that setting the page says that no worker is configured, and nothing starts.

The worker is started once for each attempt. On its standard input it gets all rows of the data, 10,000 at most, as an [Arrow stream](https://arrow.apache.org/docs/format/Columnar.html#ipc-streaming-format). It writes one table to its standard output in the same way, 256 MiB at most. The columns it brings are whole numbers (`uint32`, none missing), decimal numbers (`float64`) or texts (`utf8`). An end with an error is a failed attempt. The worker is told nothing of ironstar's settings: not even `PATH` is set.

Each column can say more in its metadata: `unit` and `meaning`. A column that a worker gets without `unit` has none. When a worker brings a column without `unit`, ironstar does not know whether it has none.

ironstar asks only that the table has columns, each with a name of its own. It keeps the table as it is, under the name `run-<identifier of the run>`, with what it was made from. What the numbers mean, ironstar does not know. The page of the run shows at most 100 rows, in no promised order.

With every table ironstar keeps the SHA-256 checksum of the file that `IRONSTAR_WORKER` names, and the page of the run shows it. So the file has to be readable, and an attempt fails when the file changes meanwhile. The checksum covers this file alone. It does not cover an interpreter, libraries, or anything else that the program reads or starts.

A worker can also say what it is, in the metadata of the Arrow schema: `worker` for its name and `worker_version` for its version. ironstar keeps the first 200 characters of each and shows them as the worker's own word. A version without a name is not kept, and neither is anything else in that metadata.

The smallest worker brings back what it got:

```sh
#!/bin/sh
exec /bin/cat
```

## Effect boundary

This crate is where the spec's pure/effectful split materializes in running code.
The four-layer architecture enforces a strict async/sync boundary.

The *domain layer* is in crates of its own, with pure, synchronous types.
These are aggregates, events, commands, and value objects, and they work without I/O.

The *application layer* (`application/`) orchestrates async infrastructure calls around sync domain logic.
Command handlers load state from the event store (async), call the decider's decide function (sync, pure), and persist resulting events (async).
Query handlers fold events through views to compute read models on demand.

The *infrastructure layer* is in crates of its own too. What is in `infrastructure/` is the asset serving, the error type and the telemetry of this program itself.

The *presentation layer* (`presentation/`) maps HTTP requests to application commands. It answers with JSON, with HTML from hypertext templates, or with SSE events made by the `datastar` crate.

The `AppState` struct holds all infrastructure dependencies and provides `FromRef` implementations so handlers extract only the state they need (e.g., `TodoAppState`, `AnalyticsAppState`, `WorkspaceAppState`, `HealthState`).

## Cross-links

Foundation crates:
- [ironstar-core](../ironstar-core/README.md) (domain traits, error types, BoundedString, fmodel-rust re-exports)
- [ironstar-shared-kernel](../ironstar-shared-kernel/README.md) (UserId)

Domain crates:
- [ironstar-todo](../ironstar-todo/README.md) (Todo aggregate)
- [ironstar-session](../ironstar-session/README.md) (Session aggregate)
- [ironstar-analytics](../ironstar-analytics/README.md) (Catalog, QuerySession)
- [ironstar-workspace](../ironstar-workspace/README.md) (Workspace, Dashboard, SavedQuery, UserPreferences, WorkspacePreferences)

Infrastructure crates:
- [ironstar-event-store](../ironstar-event-store/README.md) (EventRepository)
- [ironstar-event-bus](../ironstar-event-bus/README.md) (ZenohEventBus, key expression utilities)
- [ironstar-analytics-infra](../ironstar-analytics-infra/README.md) (tables in Lance, queries by DataFusion)
- [ironstar-session-store](../ironstar-session-store/README.md) (which browser has which session)

Shared with other programs:
- [ironstar-door](../ironstar-door/README.md) (signing in, who may come in, the pages for both, and the list of what the program answers)
- [ironstar-live](../ironstar-live/README.md) (the stream of an open page)

Spec: [spec/](../../spec/README.md) (what is decided; this crate realizes the effects *around* it)
