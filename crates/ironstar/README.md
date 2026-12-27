# ironstar (composition root)

Binary crate that wires all domain and infrastructure crates together behind axum HTTP handlers, SSE endpoints, and hypertext templates.
This crate has no spec counterpart -- it is the effect boundary where pure domain logic meets the outside world.
See the [crate dependency DAG](../README.md) for how this crate relates to the library crates.

The binary crate depends on the library crates, except for `ironstar-shared-kernel`, which it reaches through them.
Foundation and domain crates provide pure types and logic.
Infrastructure crates provide effectful implementations.
The composition root wires them together at startup and routes HTTP traffic to the appropriate handlers.

## Module structure

The `src/` directory is organized into four layers plus configuration and state.

```
src/
  main.rs              startup sequence, graceful shutdown
  lib.rs               top-level module declarations
  config.rs            Config from environment variables (12-factor)
  state.rs             AppState container, FromRef implementations

  domain/
    mod.rs             re-exports from domain crates (todo, session, analytics, workspace, ...)
    signals.rs         Datastar signal types (TodoSignals, ChartSignals)

  application/
    mod.rs             re-exports
    error.rs           AggregateError, CommandPipelineError
    give.rs            give: decide on a command, save, tell the open pages
    todo/              query_all_todos, query_todo_state
    catalog/           query_catalog_state, query_catalog_metadata
    query_session/     start_query, end_interrupted_query, the queries of the history
    workspace/         what workspaces, dashboards, saved queries and preferences show

  infrastructure/
    mod.rs             re-exports from infrastructure crates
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

Each optional subsystem (Zenoh, the tables) degrades gracefully if unavailable, logging a warning and continuing with reduced functionality.

## Who can reach it

ironstar listens on `127.0.0.1`, so only programs on the same machine reach it. A browser there is one of them, and it sends requests for any page that is open in it: a change is refused when the page is not one of ironstar's own. As long as nobody signs in, whoever uses this machine may see and change everything, and ironstar refuses to start with an `IRONSTAR_HOST` that lets other machines in. A query reads the tables in the folder named by `IRONSTAR_DATA_DIR` and nothing else on the machine, and it writes nothing. It is answered after 60 seconds at the latest, and sorting, grouping and joining take at most 1 GiB of memory. Cancelling it, or that time, ends its work at the next pause. One call of a function on a very large value has no pause and no limit of memory, so whoever may ask queries can still use up the machine: [what the limits hold](../ironstar-analytics-infra/README.md#what-the-limits-hold-and-what-not).

## Signing in

People sign in at an OpenID Connect server; ironstar itself knows no passwords and no passkeys. It needs the server's address, a name and a secret there, and its own public address, which is also the only name by which a proxy may pass requests on. The server must know two addresses of ironstar: `<address>/callback` for the way back, and `<address>/sign-out/server`, where it says that somebody has signed out (back-channel logout). On Linux the machine needs its root certificates, or `SSL_CERT_FILE` names a file with them; without any, ironstar does not start.

- **Who may come in:** somebody new may do nothing until he is given the right to use ironstar. One account is named in the settings, by its subject at the server; whoever owns it may always do everything, and gives the rights to others at `/people`. Nobody takes from himself the right to give rights. Everybody whom the server lets in becomes a person here, without any right, so the server decides who has an account at all.
- **What needs a proof:** giving and taking rights, and adding or taking off an account at `/you`. The server is asked to have him sign in again, by an account that is his already, and its answer has to say `mfa`. At Rauthy that stands for a passkey, and the client needs `force_mfa`; at another server it can be something weaker.
- **What is his:** whoever has begun a list entry, a workspace or a query owns it, and nobody else learns that it exists. Others see a workspace once it is made public, and change nothing in it. What was written while nobody signed in belongs to nobody, workspaces that were made public included, and is seen again only without signing in.
- **How long:** twelve hours, or until he signs out here or at the server.
- **When the server changes its keys,** signing in can fail for up to a minute.

To try it on your own machine, `cargo run --example sign_in_server` stands in for the server. It prints the settings.

## Looking after it

- **One program has the database open,** and a second one is refused. The commands therefore ask the server over a socket beside the database, `<database>.socket`, that only the server's own account can use; without a server they open the database themselves. No other tool may open the file while ironstar runs, `sqlite3` included: both would write as if they were alone. A copy can be opened by anything that reads SQLite's format.
- **Backup:** `ironstar copy <new file>` copies the database, and reads the copy through. A server that is running makes the copy, without stopping. Only the account that made the copy may read it, since it holds what everybody has written. The command reads the same `IRONSTAR_DATABASE`. Names of the form `<database>.copy-<UUID>` beside the database belong to the program: it removes them when it starts. The tables in `IRONSTAR_DATA_DIR` are not in it. Those with data can be made again from their source files. What a worker has computed is only in its table `run-<its name>`: so the folder belongs in the backup too, copied after the database: a run is written to the log only when its table is complete. Without the table, ask for the run again. To put a copy back, stop the program, move the database away and `<database>-wal` with it, put the copy in its place, run `ironstar end-sessions`, and start the program. What was written last is in `<database>-wal` and not yet in the database; left beside the copy, it would be taken for a part of it. Without the command, whoever has signed out since the copy is signed in again. It is for a stopped program, and beside a running one it is refused. **Rights that were taken away since the copy are there again:** look at `/people`.
- **Before the first start after SQLite:** a file that was made with SQLite is taken as it is, and brought up to date by whatever opens it first, `ironstar copy` included; copy it with `sqlite3 <database> ".backup <file>"` before. That also ends a write that was broken off when the program was killed, which only SQLite itself can do. The copy is also the way back: `sqlite3` still reads the file after ironstar has opened it, but nobody has tried to start an older ironstar on it.
- **Is it well:** `/health` says so, with the version and what is switched off; 503 means that the log cannot be read. `/health/ready` and `/health/live` answer with the status alone. All three answer without signing in and are meant for this machine: let the proxy keep them from others.
- **Telemetry:** `OTEL_EXPORTER_OTLP_ENDPOINT` names a collector on the same machine, `http://127.0.0.1:4318` for example. Without it nothing is sent. With it, ironstar needs the root certificates that signing in needs, although nothing is encrypted here. No identifier of a person or a thing is sent, and nothing that people wrote or asked. Measurements are sent once a minute and at the end, so a program that is killed loses those of up to a minute.
- **Stopping:** SIGTERM. The streams of open pages end at once, and the pages ask again until the program is back. Other open requests have `IRONSTAR_SHUTDOWN_TIMEOUT_SECS`, 30 if it is not set.

All settings are listed in [src/config.rs](src/config.rs).

## A first table

ironstar comes without data. A program of your own says how a file is read and what is known about it, and brings the table in. [examples/first_table.rs](examples/first_table.rs) is such a program, with three made-up days. While ironstar is not running, in `nix develop` at the top of the repository:

```sh
(cd web-components && pnpm install --frozen-lockfile && pnpm build)   # the pages' scripts and styles, which the program embeds
export IRONSTAR_DATA_DIR=data/tables
cargo run --example first_table <whom to ask about the data>
just rust serve
```

`accept` in [ironstar-run](../ironstar-run/src/data_set.rs) judges the file. It refuses one that is not the file described, one of which something is not known, such as its origin, its licence, or the unit of a column, and one with a row that is missing, there twice, or not expected. What passes becomes a table, and the log, `IRONSTAR_DATABASE`, says that it may be used, with everything known about it. `/data` lists that, and whoever may use ironstar sees there whom to ask. `/charts/<name>` draws the numbers of the newest version. Queries and the chart read only what the log lets be used, in the version of the table that it names; a table put into the folder by hand stays unread. The same once more changes nothing.

The type of a row says which column takes what from it (`Stored`), so the table has the rows that were accepted and no others. If a table of this name is there already, its rows are compared with them, and it is refused when they differ.

## Runs

A run is a computation that goes on when its page is closed. At `/runs` somebody asks for one on data that may be used, sees how far it is, and can ask it to stop. A run is in the log, and belongs to whoever asked for it.

<picture>
  <source media="(max-width: 600px)" srcset="../../spec/flows/run-1.narrow.svg">
  <img src="../../spec/flows/run-1.svg" alt="An analysis in five steps. A person allows the use of the data and asks to compute with it: the page shows that it waits. The workflow starts the run, a worker gives the rows, and the workflow ends the run: the page shows the result, with the version of the data.">
</picture>

- **After a kill** ironstar takes up every run whose workflow is saved and has not ended. The step that was broken off begins again; what was finished is not done twice ([a kill after the table was kept](../../spec/flows/run-5.svg)). So a run has one result.
- **Stopping** counts before the next attempt. The one that is running is not broken off.
- **A failed attempt** is made twice more, unless it would fail the same way again. An attempt ends after 15 minutes at the latest.
- **Two at a time:** two steps of all runs together go on at once, and the others wait.
- **An older log:** when it holds runs of a form that this version does not know, `/runs` cannot show any run and answers with an error.

One question counts the rows of a table and takes as long as is said, to try all this. The other gives them to a worker: a program of your own that computes something from them. `IRONSTAR_WORKER` names it with its full path. Without that setting the page says that no worker is configured, and nothing starts.

The worker is started once for each attempt. It gets all rows of the data as an [Arrow stream](https://arrow.apache.org/docs/format/Columnar.html#ipc-streaming-format) on its standard input, 10,000 at most, and writes one table to its standard output in the same way, 256 MiB at most. The columns it brings are whole numbers (`uint32`, none missing), decimal numbers (`float64`) or texts (`utf8`). An end with an error is a failed attempt. It is told nothing of ironstar's settings: not even `PATH` is set. ironstar asks only that the table has columns, each with a name of its own, and keeps it as it is, as the table `run-<its name>`, with what it was made from. What the numbers mean, ironstar does not know. The page of the run shows at most 100 rows, in no promised order.

The smallest worker brings back what it got:

```sh
#!/bin/sh
exec /bin/cat
```

## Effect boundary

This crate is where the spec's pure/effectful split materializes in running code.
The four-layer architecture enforces a strict async/sync boundary.

The *domain layer* (`domain/`) re-exports pure, synchronous types from the domain crates.
Aggregates, events, commands, and value objects live here with no I/O.

The *application layer* (`application/`) orchestrates async infrastructure calls around sync domain logic.
Command handlers load state from the event store (async), call the decider's decide function (sync, pure), and persist resulting events (async).
Query handlers fold events through views to compute read models on demand.

The *infrastructure layer* (`infrastructure/`) re-exports effectful implementations from infrastructure crates and provides the binary-specific asset serving, error mapping, and metrics initialization.

The *presentation layer* (`presentation/`) maps HTTP requests to application commands and renders responses as HTML fragments or SSE events using hypertext templates and the datastar-rust bridge.

The `AppState` struct holds all infrastructure dependencies and provides `FromRef` implementations so handlers extract only the state they need (e.g., `TodoAppState`, `AnalyticsAppState`, `HealthState`, `MetricsState`).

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
