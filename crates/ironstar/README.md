# ironstar, the program

This crate is the binary `ironstar` and the library it is linked from.
It is the composition root of the workspace: `src/main.rs` opens the one database file, builds every adapter, hands them to the routes, and owns the order in which things start and stop.
It also holds what no other crate has: the HTML pages, the use cases for datasets and runs, and the two command-line subcommands.

This page is for a Rust developer who changes a page, a route, a use case or the start-up, or who writes the program that loads a table.
The patterns and the names of the source are explained on [`../README.md`](../README.md), and this page uses its terms.
Whoever installs and operates ironstar reads [`../../docs/running-ironstar.md`](../../docs/running-ironstar.md), which has the settings, sign-in, backup, updating, and the limits of analysis programs and SQL queries.

The files to open as the model are `src/presentation/todo.rs` and `todo_templates.rs` for a page with commands and a live feed, `src/presentation/data.rs` for a page that only reads, and `src/application/todo/queries.rs` for a query.

## Module structure

| Module | Holds |
|---|---|
| `src/main.rs` | the composition root: settings, start-up and shut-down order, the choice between sign-in and local mode, the subcommands `copy`, `end-sessions` and `try` |
| `config` | `Config`, the settings other than sign-in |
| `state` | `AppState`, one `EventRepository` per aggregate type, and `FromRef` implementations that give each group of handlers only its part |
| `application` | use cases: the command handler `give`, the queries that fold events through a `View`, the admission of datasets (`data`), the requests for the datasets that come with the program and their workflow step (`ingestion`), the runs and theirs (`runs`), the runtime that carries both (`workflows`), the SQL query session |
| `presentation` | the route table, handlers, HTML templates, the live feeds, the health endpoints, the mapping from errors to HTTP status |
| `infrastructure` | embedded static files, OpenTelemetry, and `MIGRATIONS`, the ordered list of SQL scripts of all crates |
| `commands` | what a subcommand asks of a running server over the local socket; today only `Copy` |
| `web/` | style sheets, the browser script and one web component, built with `bun run build` into `web/dist`, which the binary embeds |

The cut is by direction of dependency, and it is narrower than the names suggest.
`presentation` knows HTTP and HTML and calls `application`; `application` knows the adapters and the domain crates and nothing of HTTP; the rules themselves are in the domain crates and in `ironstar-run`.
`infrastructure` is not the persistence layer: the event store, the tables and the workflow engine are crates of their own, which `application` calls directly, without a trait between them.
`state` depends on both `application` and `presentation`, because it implements `FromRef` for types they define.

The module `application` is in this crate, and not in a crate of its own, for one reason that shows in the code: its use cases join adapters that must not know each other.
`let_be_used` joins the tables and the event log, and `Runs` joins the log, the tables, the worker, the workflow engine and the notifications.
Whoever builds another program on these crates copies and adapts these two; [`../README.md`](../README.md) says which crates to take.

Two type aliases fix what a run is in this application: `Question` (count rows, or hand the rows to the worker) and `Answer`, the input and the result with which `ironstar-run`'s generic `Run` and `Plan` are instantiated.
`FirstPlan` in `application/runs.rs` is its `Plan`; `application/ingestion.rs` has another one, for the requests for datasets.

## How a request is answered

From the outside in, a request passes these layers; the first is added in `main`, the others in `app_router` in `presentation/mod.rs`.

1. `own_pages_only` (`ironstar-door`): the `Host` and `Origin` check.
2. `measure` (`ironstar-telemetry`): a new UUID v7 as the name of the request, one span for it, and the duration metric. An `x-request-id` that the client sent is not read.
3. The route's guard, for every route built from the `List` and for `/people`: it finds the principal from the session cookie, or in local mode inserts `Principal::local()`, and puts a `Principal` into the request extensions.
4. The handler. Which rule refused a command, what failed and how many events were written, it tells the span through `ironstar_telemetry::tell`.

An error answer has the name of the request as its `errorId`, so the number that a person reports is in the log and on the span.

Routes come from four places.
`health::routes()` and the door's `open_routes` (sign-in, callback, sign-out, `/you`) are reachable without a session.
The door's `principal_routes` add `/people` behind the guard; it is not in the list below, so the test of the commands does not cover `POST /people`.
Everything else is one `List<AppState>`, assembled in `presentation::list()` from the `list()` of each module: `/`, `/dashboard`, `/todos`, `/analytics`, `/charts`, `/data`, `/runs`, `/workspace`.
Static files under `/static` and, in debug builds only, the hot-reload endpoint `/reload` are merged in beside them.

A handler takes its state through `Mine<T>`, which builds `T` from `AppState` by `FromRef` and scopes its repositories to the principal (`ForPrincipal::of`).
A command handler builds the command, taking the time from `Utc::now()` and a new id where one is needed, and calls `application::give`, or `application::given` with the idempotency key of the request.
Both look up the `Decider` for the command's type through the trait `Command`, which the macro `commands!` in `application/give.rs` implements for eight command types, call `EventRepository::write_once` and `Unsaved::save`, and publish the stored events on the Zenoh session.
The handler answers 202 with the id and the number of events, or for the catalog commands with the number alone; the page learns the new state through its feed.
A failed publication is logged and ignored, because every feed also reads the log by itself.

A page handler runs a query from `application`, which fetches events and folds them through a `View`, and renders with a template function.
A feed handler calls `presentation::live::live` with the aggregate types it listens to and a `look` function that returns the fragments to send.
Without a Zenoh session `live` answers 503.

Errors reach the client in two forms.
Handlers that return `AppError` answer JSON with a code and a status from `ErrorCode::http_status` in `ironstar-core`: 400 for a validation failure, 404, 409, 412 for an idempotency key that was used for another request, 401 for a credential that ended, 500 for a database error (a write lock that was not obtained in time is one of these), 503 for missing tables or notifications.
The runs handlers return `RunsError`, which answers plain text with 404, 409, 412, 401 or 500, and 422 for a body that names no dataset version or question.

A request that gives a command may carry the header `Idempotency-Key`, a string of 1 to 200 visible ASCII characters that its sender makes once and sends again with every repetition.
`Once` in `presentation/once.rs` takes it with a SHA-256 checksum of the method, the path and the body, and `given` hands both to the event store.
A request that arrives again under its key is answered as the first time, with the same status, the same id and the same number of events, and nothing is decided or stored again; this holds after a restart too, because the key is kept with the events.
Another request under a key whose command stored events is answered 412, and a key of another length or with other characters 400.
A command that was refused, or that had nothing to do, leaves no key and is decided again.
A key is one person's, and a request without the header is decided as often as it arrives.
Every route that gives one command honors the header; a handler that first gives a command of its own, such as the one that begins a person's preferences, hands the key with the last one.
`DELETE /todos/api/completed` gives one command per entry and ignores it.

The pages send a key from the forms that begin something, which are Add on `/todos` and Start and Compute on `/runs`.
`Keyed` in the same file renders a random id into the form, and the form sends that id, a slash and a count.
The key stands for what the form sends: when it sends the same as the last time and the last one was never answered, the same key goes out, as with the repetitions that Datastar sends by itself; in every other case the count goes up before the request is made.
So a page never sends two different requests under one key, and a text that was changed after a lost answer is a new command.
The other controls ask for what a repetition leaves as it is, and send no key.

Four paths do not go through `application::give`, and a change has to know them.

- Runs. `Runs::request` uses `EventRepository::write_once` so that the start of the workflow is committed with the event, and enqueues none for a request that came before under its key; the workflow's steps give their commands through `Runs::give`.
- SQL queries. A handler must call `application::query_session::start_query`, which gives the command and then spawns the task that runs the query, unless the request came before under its key. With `give` alone, the query would be in the log and never run.
- Datasets. No handler calls `let_be_used`: a separate program does.
- The datasets that come with ironstar. The start of the server asks for them (`Ingestions::ask`), and the workflow gives the other commands; `Ingestions::save` decides and appends them, since two of the rules look at more than one stream.

## Making a change

The steps for a new command, a new aggregate with a page, a stored column and a change of an existing page are in "Making a change" on [`../README.md`](../README.md).
A new aggregate begins in the Lean specification, as that page says; a page over data that exists does not touch it.
In this crate the changes come to these places.

| Change | Place |
|---|---|
| A route | the `list()` of its module in `presentation`, as `page`, `read` or `command`, and for a command the line in `tests/all/commands.txt` |
| A new aggregate type | a line in `commands!`, a repository field and a `FromRef` in `state.rs`, queries in `application`, a module in `presentation` mounted in `presentation::list()` |
| A table in the database file | a new script appended to `MIGRATIONS` in `infrastructure/mod.rs`, and its SHA-256 appended in the test below it |
| A setting | `Config` and `from_env`, the table in the module comment, and "All settings" in [`../../docs/running-ironstar.md`](../../docs/running-ironstar.md) |
| A subcommand | `commands::Command`, `Doing::do_it`, and the `match` in `run`; decide whether it asks a running server, as `copy` does, or opens the database itself, as `end-sessions` does |
| A style or the browser script | `web/`, then `bun run build`; a release build embeds `web/dist`, a debug build serves it from the working tree |

### A new page over data that exists

This is the smallest change: one handler, one template, one line in a `list()`.
The following is `presentation/data.rs` reduced to its shape.

```rust
pub fn list() -> List<AppState> {
    List::default().page("/", data_page)
}

async fn data_page(
    State(database): State<Database>,
    State(assets): State<AssetManifest>,
) -> Result<Response, StatusCode> {
    let all = usable_data(&DataLog::new(database)).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(page(&assets, "Data", listed(&all)))
}

fn listed(all: &[(DataRef, MayBeUsed)]) -> impl Renderable {
    maud! { main class="center stack" { h1 { "Data" } /* … */ } }
}
```

- `page` in `presentation/layout.rs` puts the content into the frame that every page shares: the head with the style sheet and the script, the link back to `/`, and the notice that appears when a request fails.
- The module is mounted with `.below("/data", data::list())` in `presentation::list()`, and the page gets into the navigation by a line in `start_page` in `presentation/start.rs`; there is no other menu.
- `List::page` is for people only. `List::read` is a `GET` that would also be open to an API key with the named right, and `List::command` a `POST`, `PUT` or `DELETE` with a name and such a right. For a signed-in person all three need the right `use` and nothing more; what the person then sees is decided by the repository.
- This handler reads datasets, which belong to nobody, and so takes the `Database` from the state. A page over a person's own streams takes `Mine<T>` instead, as `todo_page_handler` does.
- The API keys are implemented in `ironstar-door`. None can be made in this program because `entrance` in `src/main.rs` builds the door with an empty list of key rights; the rights that the routes declare are checked against that list only when it is not empty.

The edit loop: `nix run .#dev-platform` in the development shell runs the server under `cargo watch` and rebuilds the files under `web/` when they change.
A debug build serves `web/dist` from the working tree, and every page of a debug build holds a connection to `/reload`, which makes the browser load the page again when the server has restarted.
Without the watcher, run `bun run build` in `web/` after a change there and load the page again; a debug build reads the manifest anew for every page.
To see a page as a signed-in person without a provider, the tests in `tests/all/sign_in.rs` start the program with a provider made up in `tests/all/support/mod.rs`; `examples/sign_in_server.rs` runs that provider by itself.

## Loading a table

A table enters through Rust code; there is no upload page and no import command.
Two files are the template: [`tests/all/days.rs`](tests/all/days.rs) describes a table of three rows, and [`examples/first_table.rs`](examples/first_table.rs) admits it.
[Loading data](../../docs/guides/loading-data.md) is the guide with a table of its own ([`examples/weather.rs`](examples/weather.rs)).
A larger one is [`src/application/chemostat.rs`](src/application/chemostat.rs), the dataset of the page `/dashboard`: ten files in one table, with missing values and a key of two columns, which `ironstar --local` brings in.
[`src/application/algae_pairs.rs`](src/application/algae_pairs.rs), the dataset of the page `/dashboard/pairs`, is the example for a file whose columns repeat their names, so that species and bottle follow from the place of a column.
[`src/application/disturbances.rs`](src/application/disturbances.rs), the dataset of the page `/dashboard/disturbed`, is the example for a published file that is accepted with a correction: as published it is refused, because one label stands for two flasks, and the reader states how it reads the label.
For a table of your own:

1. Copy `tests/all/days.rs` to a new file and replace its contents step by step.
   The row type (`DayCount`) is a plain struct with one field per column.
2. Implement `Shape` for a marker type, as `ThreeDays` does.
   `layout` lists the columns, each with a name, a `Kind`, a unit (or the explicit statement `InUnit::None`) and a meaning, and names the key columns.
   `key` gives the key of a row, `expected` the exact set of keys if it is known beforehand, and `read` parses the text of the source files into rows.
3. Describe each source file as a `SourceFile`: where it comes from, its SHA-256, its license (`License::Stated` or `License::NoneStated`) and the day it was downloaded.
   Pass the file's actual text as a `Download`; `days.rs` has it in a constant, your code will read it from disk.
4. Call `accept` with the shape, a person to ask about the data, the source files and the downloads.
   It returns a `DataSet` or says what is missing or wrong: an empty field, a checksum that differs from the stated one, an unreadable row, a duplicate key, a missing or unexpected row.
5. Implement `Stored` for the row type: for each column name, a `Take` that reads the value from a row as a whole number, a decimal or a text.
6. Copy `examples/first_table.rs` to a new file in `examples/` and point its `#[path]` at your file. Change the dataset name, which is the constant `DAYS` in your copy of `days.rs` and not in the example: left as it is, your table is loaded as a new version of `days`.
   The name becomes the table name in SQL.
   It may have lowercase letters, digits, `_` and `-` only (`Tables::is_a_name`), and a name with `-` has to be written in double quotes in every query, so use `_`.
7. Stop ironstar, run your example with the same `IRONSTAR_DATABASE` and `IRONSTAR_DATA_DIR` as the server, and start ironstar again.
   The example opens the database itself, and only one process can.

The use case behind the example is `let_be_used` in `src/application/data.rs`.
It writes the rows as a Lance table named `<dataset>-<version>`, in a folder of its own under `IRONSTAR_DATA_DIR`, and then appends the event that publishes the version.
Running it again with the same description and the same rows changes nothing.
Running it with anything changed, including the person to ask, admits the next version with a table of its own; earlier versions and what was computed from them stay.
A query reads the newest version under the dataset's name.

The types `Shape`, `Layout`, `Kind` and `SourceFile` and the rules of `accept` are on the page of [`ironstar-run`](../ironstar-run/README.md).
`accept` checks that a unit and a meaning are stated; nothing checks that they are true.

## Bundled datasets

`BUNDLED` in `src/application/ingestion.rs` lists them, each as a `Source`: a name, a description and a function that reads the files.
A further one needs a file like `chemostat.rs` with such a `SOURCE`, and its line in `BUNDLED`; the number of workflow steps that run at once grows with the list.

A step of the workflow does one of three things: it saves `Started`, it makes one attempt, or it finds the end and stops.
The attempt reads the files, finds or makes the table (`table_for`), and then opens one write transaction.
In that it reads again whether its request is still open, and appends `MayBeUsed` and `Ended` or neither.
So the table is the only thing that can be there without the rest, and the next attempt compares its rows.
If they differ, `put_aside` renames its folder, in a write transaction too: only while the request is open, no version names the table and it still has other rows.

`append` in the same file writes the events of a request with an `INSERT` of its own.
`EventRepository` opens a transaction for one stream, and this one has two; `ironstar.events` therefore does not count the events of requests.

Which attempt it is stands in memory only (`Underway`), so after a restart a page says no number until the step begins.
A feed below `/dashboard/arriving/` keeps the line above the figures current, and loads the page anew when there is another version.
A page whose dataset is there and has nothing going on opens no feed.

## Startup and shutdown

`main` starts telemetry if a collector is named, installs the log subscriber, reads the settings and calls `run`.
The settings are read after the subscriber so that the warnings of `Config::from_env` are printed.
The module comment of `main.rs` numbers thirteen steps and leaves out what happens after the bind; this is what `run` does, and the order carries meaning at the marked step.

1. Reject `IRONSTAR_DATABASE_URL`. Without this, a deployment with the old variable would silently begin an empty database at the default path.
2. If a subcommand was given, run it and exit.
3. `open_database`: create the folder, `Database::open`, `Database::bring_up_to_date(&MIGRATIONS)`. A second process fails here, before it touches anything else.
4. Load the asset manifest, open the Zenoh session, open the tables. Each of the three may fail or be absent, and the program goes on with an empty manifest, without a bus, without tables.
   With `--local`, `tables_here` first makes the folder for tables, beside the database if none is named.
5. Build `AppState`, then `entrance`: sign-in if the settings say so, otherwise local mode. `who_comes_in` has decided between them before the database was opened: it fails with neither the settings nor `--local`, with both, and with `--local` on an address that is not loopback.
6. Build the router. `List::router` panics here if two commands have the same name.
7. Bind the listening socket.
8. `end_interrupted_query`: record as ended the SQL query that the last process left running. **After the bind**, because a second start that loses the port must not end a query that the first process is still running. The bind is a second guard besides the database lock; it guards only two processes on the same port.
9. With `--local` or `IRONSTAR_BUNDLED_DATASETS`, `Ingestions::ask`: end the open requests of other programs, and ask for each bundled dataset that is not settled. **Before the next step**, so that no workflow of an older program begins an attempt. The server listens by now and answers as soon as it reaches step 11.
   Then `workflows::carry_on`: start the workflow runtime, which releases every lock of the last process and resumes every unfinished run and request. One whose workflow the engine gave up is ended by `Runs::broken_off` or `Ingestions::end`, called every five seconds.
10. `remove_left_copies`, then listen on the socket for subcommands. If the socket cannot be made, only `ironstar copy` is affected.
11. Serve.

Shut-down is `serve_until`.
On the signal, axum stops accepting connections and waits for requests in flight; a response layer (`end_with`) makes every `text/event-stream` body end with an error at that moment.
Open pages find the next process by themselves, also behind a proxy that answers 502 meanwhile: `keep` in `presentation/layout.rs` opens their stream so that Datastar asks again after every end but a refusal, after one second and then after twice as long each time, up to 30 seconds.
After `IRONSTAR_SHUTDOWN_TIMEOUT_SECS` the remaining requests are dropped.
Then the socket task is aborted and `Workflows::stop` gives the runtime one second; a step broken off there is repeated by the next process.
Telemetry is flushed last, in `main`, with three seconds at most for the traces and three for the metrics.

## Tests

All integration tests are one test binary, `tests/all/main.rs`, because every binary that links this crate links the query engine again.
None of the following was seen to fail on a planted fault that the source keeps, so by the three words of evidence on [`../README.md`](../README.md) all of it is *Open*: a test that passes, no more.
The comment of `at_once.rs` says its test fails twenty-fold when a command is decided in one transaction and saved in another; that fault is not kept.

| Guarded | Test |
|---|---|
| One process per database file; `copy` with and without a server; a refused existing target; leftover copies removed, a person's own copies kept | `the_commands_work_beside_a_server_and_without_one` in `one_program.rs`, against the built binary |
| A killed server resumes its runs: three events per run, one computed table | `a_killed_server_takes_its_runs_up_again` in `runs.rs`, against the built binary with a worker |
| A run whose attempt the server never survives ends as failed, with three events | `a_run_that_the_server_never_survives_ends_as_failed` in `runs.rs`, against the built binary |
| A killed server brings each bundled dataset in once: three events per request, one version, one table; the next start asks for nothing. Beside sign-in they come in only with the setting. A run that an older program left in its queue ends | the three tests in `ingested.rs`, against the built binary; the last on `kept_run.sql`, a recording |
| A request answers as the specification does, on a real log; a stop after each step; another program before or after; a table in the way; a faulty file and a folder that cannot be written | the tests in `application/ingestion.rs` |
| Concurrent identical commands are decided one after the other | `the_same_wish_twenty_times_is_written_once` in `at_once.rs` |
| A request that arrives again under its idempotency key is stored once and answered as the first time, also twenty at once and after a restart; another request under the key is answered 412; a refused one leaves its key free | the eight tests in `sent_again.rs`; `a_request_that_comes_again_asks_for_one_run_and_starts_one_workflow` in `application/runs.rs`; `a_query_that_is_sent_again_under_its_key_is_started_once` in `presentation/analytics.rs` |
| A database written by an earlier version opens, receives the newer scripts and its events can still be read | `a_file_with_four_scripts_gets_the_fifth_and_keeps_its_content` in `kept_file.rs` |
| No migration script was changed | `no_script_has_changed_since_it_was_published` in `infrastructure/mod.rs` |
| Every command has a name and a declared key right | `every_command_stands_here_with_its_right` in `commands.rs` |
| Sign-in, rights, account linking, ownership of streams, feeds that end with the session, local mode only on loopback | `sign_in.rs`, over real connections with a provider made up in `support/mod.rs` |
| A feed after a lost connection, and an event between subscribing and reading | `feeds.rs`, `todo_feed.rs` |
| Telemetry carries nothing that people wrote | `the_collector_learns_nothing_that_people_wrote` in `telemetry.rs` |
| Shut-down: open streams break at once, a short request is answered, the limit holds | the four tests in `src/main.rs` |
| Admission of a dataset once and after a crash; the run's step function | the tests in `application/data.rs` and `application/runs.rs` |

The API-key tests in `sign_in.rs` run a second, made-up program with key rights; they test `ironstar-door`, not a behavior of this binary.

`kept_file.rs` and its recording need a word, because a change of a stored event meets them first.
The test loads `kept_file.sql`, a dump that `sqlite3` made of a database an earlier program had written, reads each recorded event through its Rust type and requires the JSON that comes back to equal the stored one.
It therefore fails if a new field is required, and also if an absent optional field is written back as `null`.
No recipe makes a recording.
To cover events with a new field, add `INSERT` lines to the dump, raise the count in the test, and for a to-do event extend the list of entries compared at its end; an aggregate type that is new to the dump also needs a line in `understood`.
Never replace the old lines: that the program still reads them is the point of the test.

Nothing guards these:

- most of the settings. `a_setting_that_cannot_be_used_is_named_in_the_log` in `one_program.rs` holds the warnings; no test starts the binary behind a proxy or with a data folder that is missing.
- the order of steps 7 to 9 of the start-up. Moving `end_interrupted_query` before the bind compiles and passes.
- that a handler uses `Mine<T>`. A handler that takes a repository from `AppState` directly acts for no person: it does not find the streams of people, and what it creates belongs to nobody and is shared by all.
- that a handler that starts a query calls `start_query` and not `give`.
- restore. `a_copy_that_is_put_back_is_what_it_was` in `ironstar-database` covers the database file; no test restores a database together with a folder of tables, or one without the other.
- the pages against the specification. The browser tests under `../../e2e/` cover a few paths, and none is derived from the Lean.
- the behavior behind a reverse proxy, and sign-in against a real provider.
