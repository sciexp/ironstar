# The crates of ironstar

The seventeen crates in this directory are one event-sourced web application, `ironstar`, and the parts it is assembled from.
The parts are kept apart so that another program can take the event store, the sign-in or the workflow store without the rest of the application; [Building your own program on these crates](#building-your-own-program-on-these-crates) says what each brings with it.

The design answers four ways in which a server for scientific tables and analysis runs goes wrong.

- A result exists and nobody can say what it was computed from.
  So what happened is stored as events and state is only ever computed from them, a dataset is constructed by one function that refuses files without stated provenance, and a computed table carries the dataset version and the checksum of the program that made it.
- A computation that was requested is lost when the server stops.
  So the request and the start of its workflow are committed in one transaction, and the workflow engine keeps its state in the same database file as the events.
- Two requests at the same moment are both decided on a state that only one of them leaves behind.
  So a command is read, decided and appended inside one write transaction, and the database has one writer at a time.
- A page shows something that is not in the log, or misses something that is.
  So a page is never sent a change: it is told that there is something new and reads the log again.

Everything else follows from one constraint: one process owns one database file, on one machine.
Because of this constraint a single write lock can replace optimistic concurrency control, and nothing here is distributed.

The business rules are pure Rust functions, written by hand from a specification in [`../spec/`](../spec/README.md).
The specification is written in Lean 4, a functional programming language that is also a proof assistant: its definitions can be run like a program, and theorems about them are checked by machine.
[How the Rust is held to the specification](#how-the-rust-is-held-to-the-specification) says what that does and does not establish.

The Rust is at an early stage.
No crate has a release, every crate has the version `0.0.0` and `publish = false`, and interfaces change without notice.
Each crate has a page of its own for the detail this page leaves out; the table below links to them.

## Crates and dependencies

```mermaid
flowchart TD
%% names: ironstar-core, ironstar-run, ironstar-shared-kernel, ironstar-todo, ironstar-analytics, ironstar-workspace, ironstar-session, ironstar-database, ironstar-event-store, ironstar-session-store, ironstar-workflow, ironstar-event-bus, ironstar-analytics-infra, ironstar-door, ironstar-live, ironstar-telemetry
  subgraph shared["shared: built for other programs too"]
    live["ironstar-live"]
    door["ironstar-door"]
    telemetry["ironstar-telemetry"]
  end
  subgraph adapter["adapter: one outside thing each"]
    estore["ironstar-event-store"]
    sstore["ironstar-session-store"]
    workflow["ironstar-workflow"]
    bus["ironstar-event-bus"]
    infra["ironstar-analytics-infra"]
    db["ironstar-database"]
  end
  subgraph domain["domain: rules only"]
    workspace["ironstar-workspace"]
    analytics["ironstar-analytics"]
    session["ironstar-session"]
    todo["ironstar-todo"]
  end
  subgraph foundation["foundation"]
    run["ironstar-run"]
    core["ironstar-core"]
    kernel["ironstar-shared-kernel"]
  end
  live --> door
  door --> estore & sstore & session & db & core
  estore --> db & core
  sstore --> db & core
  workflow --> db
  bus --> core
  infra --> core
  workspace --> analytics & core & kernel
  analytics --> core
  session --> core & kernel
  todo --> core
  run --> core
```

An arrow is an entry in the `[dependencies]` table of the crate it starts from.
The program, `ironstar`, is not drawn: it names every crate in the picture except `ironstar-shared-kernel`.
The layer of a crate is the one that `Crate.layer` in [`../spec/Ironstar/CrateGraph.lean`](../spec/Ironstar/CrateGraph.lean) gives it.
`ironstar-shared-kernel` has no layer there, because the specification plans a graph without it; it is drawn with the foundations because it depends on no other crate here.

| Crate | Layer | Contains |
|---|---|---|
| [`ironstar-core`](ironstar-core/README.md) | foundation | the structs `Decider` and `View`; the traits `EventType`, `DeciderType`, `IsFinal`; error and value types that some of the domain crates use (`DomainError` three, `ValidationError` two, `BoundedString` one, `ironstar-run` none) |
| [`ironstar-run`](ironstar-run/README.md) | foundation | provenance metadata of a dataset and its only constructor `accept`; the aggregate of one analysis run; `Plan`, the trait by which an application says what a run's workflow does next |
| [`ironstar-shared-kernel`](ironstar-shared-kernel/README.md) | none | `UserId`, used by `ironstar-session` and `ironstar-workspace` |
| [`ironstar-todo`](ironstar-todo/README.md) | domain | the to-do list: one aggregate and one read model; the smallest complete example |
| [`ironstar-session`](ironstar-session/README.md) | domain | aggregates for browser sessions, links between a person and an OpenID Connect account, rights and API keys; the validation of an ID token as a pure function |
| [`ironstar-analytics`](ironstar-analytics/README.md) | domain | the aggregate behind the SQL query endpoint (one query at a time per person) and a stored catalog choice that no query uses |
| [`ironstar-workspace`](ironstar-workspace/README.md) | domain | five aggregates: workspace, its preferences, dashboard, saved query, user preferences |
| [`ironstar-database`](ironstar-database/README.md) | adapter | the one database file: [Turso](https://github.com/tursodatabase/turso) in SQLite's format, a pool of five connections, write transactions, migrations, a consistent copy while the server runs |
| [`ironstar-event-store`](ironstar-event-store/README.md) | adapter | the table `events` and `EventRepository`, which is both the repository and the command handler |
| [`ironstar-session-store`](ironstar-session-store/README.md) | adapter | what must not stand in an append-only log: the hash of a session cookie, the state of a sign-in under way, when an API key was last used |
| [`ironstar-workflow`](ironstar-workflow/README.md) | adapter | [duroxide](https://github.com/microsoft/duroxide) with a storage provider on `ironstar-database` |
| [`ironstar-event-bus`](ironstar-event-bus/README.md) | adapter | an in-process [Zenoh](https://zenoh.io) session that tells open pages which kind of stream changed |
| [`ironstar-analytics-infra`](ironstar-analytics-infra/README.md) | adapter | [Lance](https://github.com/lancedb/lance) tables in one folder, read-only SQL over them with [DataFusion](https://datafusion.apache.org), and the child process that runs an analysis program |
| [`ironstar-door`](ironstar-door/README.md) | shared | authentication and authorization for an axum program: OpenID Connect sign-in, sessions, rights, API keys, a guarded route table, a cross-site request check |
| [`ironstar-live`](ironstar-live/README.md) | shared | the server-sent event stream of an open page, and the [Datastar](https://data-star.dev) patch events sent on it |
| [`ironstar-telemetry`](ironstar-telemetry/README.md) | shared | what a program sends to an [OpenTelemetry](https://opentelemetry.io) collector: the duration of its requests and its own spans |
| [`ironstar`](ironstar/README.md) | program | routes, HTML, the wiring of all of the above, the admission of datasets, the runs, the workflows of both, the command line |

Three placements are not what the layer names suggest.
`ironstar-run` is a foundation in the specification and holds domain rules; it is generic over the input and the result of a run, and the concrete analysis types are in `ironstar`.
`ironstar` is not only presentation: its module `application` holds the use cases for datasets and runs, which no other crate has.
`ironstar-analytics` contains a module `workflow` with traits for a query pipeline that nothing implements.

[`../docs/decisions.md`](../docs/decisions.md) says why each external library was chosen.

## Names on this page

Many identifiers and most doc comments in the source use everyday words for things that have an established name.
This table is for looking up: pass over it now, and come back when an identifier below or in the source is unclear.

| Identifier | Established term |
|---|---|
| `EventRepository` (`ironstar-event-store`) | repository over the event table for one aggregate type, and also the command handler. |
| `EventRepository::give` | command handler: load, fold, decide, append, commit |
| `EventRepository::write`, `Unsaved`, `Unsaved::save` | the same without the commit; the open transaction with the appended events; commit |
| `EventRepository::decide` | the same for rules given as a closure and not as a `Decider` |
| `Database::write`, `Writing` | begin a write transaction (`BEGIN IMMEDIATE`); the transaction, rolled back when dropped |
| `Database::bring_up_to_date`, `MIGRATIONS` | run the migrations that the file has not seen; their ordered list |
| `EventType::FORM`, column `schema_version` | version number of the JSON form of an event type |
| `Actor` | the principal a repository reads and writes for; the owner of the streams it may see |
| `CameBy`, `GiveError::NoMore` | a credential that is checked again inside the write transaction (an API key); the refusal when it was revoked meanwhile |
| `GiveError::Refused`, `GiveError::NotYours` | domain error from `decide`; the stream belongs to another principal |
| `Guest`, `Mine<T>` (`ironstar-door`) | authenticated principal; axum extractor that gives a handler its state scoped to that principal |
| `List`, `KeyNeeds` | the route table from which all guarded routes are built; the permission an API key needs for a route |
| `feed`, `follow`, `look`, `known` (`ironstar-live`) | the SSE stream with and without a re-check of the principal; the function that reads the log; the last global position the page has seen |
| `accept`, `DataSet`, `Description`, `Shape` (`ironstar-run`) | smart constructor of a dataset; the validated dataset; its provenance metadata; the trait by which an application describes one kind of table |
| `Allow`, `MayBeUsed`, `usable`, `let_be_used` | command and event that publish a dataset version; the query for the published versions; the use case that writes the table and then the event |
| `Ingest`, `Books`, `Ingestions` | the request to bring in a bundled dataset, which is the input of a `Run`; the read model of all requests and versions on which its commands are decided; the use case with the workflow step |
| `Plan`, `Plan::next`, `Carried`, `Step` | workflow definition; the next step as a pure function of the run's state; the state the workflow engine carries between steps; one step |
| `Workflows::carry_on`, `start_in` (`ironstar-workflow`) | start the workflow runtime, resume every unfinished workflow and report each one the engine gave up; enqueue a workflow start inside the caller's transaction |
| `Tables`, `Worker` (`ironstar-analytics-infra`) | the Lance namespace with its DataFusion session; the analysis program as a child process |

## Patterns

### Event sourcing

The durable record of what users and the program did is one append-only table, `events`, created by `events_migration.sql` in `ironstar-event-store`.
Triggers reject `UPDATE`, `DELETE` and `INSERT OR REPLACE`, a stream is a chain through the unique column `previous_id`, and an event marked `final` closes its stream.
Current state is never stored: it is a left fold over the events of one stream.

The history is stored because the application's purpose is to answer what happened: which dataset version was admitted with which description, who requested a run, how it ended.
Sessions and rights are streams too, so the same log says who was allowed to do what at which time.
`ironstar-door` keeps API keys as streams in the same way, for a program that gives keys out; `ironstar` does not.

Where it ends:

- There are no snapshots. Every command reads its whole stream, and a list page reads every event of its aggregate type in the streams its principal owns, so a list grows with what one person did.
- There is no upcasting, the conversion of old stored events to a newer form when they are read. `event_from` returns an error for an event whose `schema_version` differs from `EventType::FORM` of the running program.
- Not everything durable is an event. The rows of a dataset are in Lance, the state of running workflows is in duroxide's tables, and `ironstar-session-store` holds what must not stand in a log that is never erased.
- Events are immutable and never deleted, so personal data that goes into an event stays there.

### Decider

The rules of each aggregate are a `Decider`, a struct of `ironstar-core` that holds three functions: `decide` maps a command and the state to new events or a refusal, `evolve` applies one event to the state, and `initial_state` gives the state before the first event.
The shape is chosen because it makes the rules pure functions that run without a database, and because the specification has the same three parts (`Decider` in `../spec/Ironstar/Decider.lean`), so the two can be run on the same cases.
These are the signatures for the to-do list, and the command handler that takes any `Decider`:

```rust
// ironstar-todo/src/decider.rs
pub type TodoDecider<'a> = Decider<'a, TodoCommand, Option<TodoState>, TodoEvent, TodoError>;
pub fn todo_decider<'a>() -> TodoDecider<'a>
fn decide(command: &TodoCommand, state: &Option<TodoState>) -> Result<Vec<TodoEvent>, TodoError>
fn evolve(state: &Option<TodoState>, event: &TodoEvent) -> Option<TodoState>

// ironstar-event-store/src/event_store.rs, impl EventRepository<C, E>
pub async fn give<S, W>(&self, decider: &Decider<'_, C, S, E, W>, stream: &str, command: &C)
    -> Result<Vec<(E, String)>, GiveError<W>>
```

A refused command is an error and stores nothing.
An accepted command that changes nothing returns an empty list.
Time and new identifiers reach `decide` inside the command: the HTTP handler calls `Utc::now()` and generates the id.

Departures from the usual form:

- Several `evolve` functions are total by ignoring what does not fit. `Run::evolve` ends in `(run, _) => run`, and the session and workspace deciders end in `_ => state.clone()`. A new event variant therefore compiles without a decision on what it does to the state. `evolve` in `ironstar-todo` matches every variant.
- `Books::decide` decides a command of one request on all requests and all versions. `Ingestions` therefore reads them inside the write transaction that saves the answer, and does not use `EventRepository::give`.
- `run_decider(usable)` closes over a fact from other streams, the list of published dataset versions. `Runs::request` reads that list before the write transaction begins. This is harmless today only because a published version is never withdrawn.
- The aggregate type under which events are stored is taken from the command (`DeciderType`), not from the event.

### Functional core, imperative shell

The domain crates and `ironstar-run` perform no I/O and read no clock.
Their functions are synchronous, and everything `async` is in the adapters and in `ironstar`.
Purity is what makes the comparison with the specification possible.

It is not ports and adapters.
`ironstar` calls the concrete `EventRepository`, `Tables`, `Worker` and `Workflows`, and no trait stands between the application and its storage.
The one trait of that kind, `EventBus` in `ironstar-event-bus`, has one implementation.
The tests therefore run against the real adapters, with an in-memory database where the test does not need a file.

The purity rests on review.
The check on dependencies described below sees only dependencies between these seventeen crates, so nothing fails when a domain crate gains a dependency on `tokio`.

### One write transaction per command, and no optimistic concurrency control

`EventRepository::decide` begins a transaction with `BEGIN IMMEDIATE`, which takes the single write lock of the database, reads the stream, runs the rules, and inserts the new events.
`give` then commits.
Two commands are therefore never decided on the same state: the second waits for the lock and is decided on what the first stored.
Each connection is given a busy timeout of five seconds (`TURN` in `ironstar-database`); a command that does not get the lock fails with a storage error and nothing is stored.
All events of one command are stored or none, because a dropped `Writing` is rolled back.

This replaces optimistic concurrency control; it does not implement it.
A command carries no expected version, so a command composed from an outdated page is decided against the current state and no conflict is reported.
A command can carry an idempotency key: one that arrives again under its key is not decided again, and is answered with the events that were stored the first time (`EventRepository::decide_once`).
Without a key a retried command is decided again.
Many commands tolerate both, because their `decide` returns no events when the state already is what the command asks for; creating a to-do entry twice without a key creates two.
The comments in `events_migration.sql` speak of optimistic locking through `previous_id` and of a `command_id` for causation; the column `command_id` holds the idempotency key and is `NULL` without one, and `previous_id` is written but can never conflict under the lock.
The specification describes an append with an expected version and lists it among what the Rust does not have yet.
Its recognition of a repeated command, `Log.before`, is what `decide_once` does, and the two are compared on cases.

A client whose answer was lost after the commit can therefore send the command again only under the idempotency key it was sent with: without one, a command that makes a new id per request, such as creating a to-do entry or requesting a run, is then stored twice.
[`ironstar`](ironstar/README.md) says what a client should do and what the pages do.

Limit: the write lock serializes all streams, not one.
A slow command delays every other command of the server.

### Stream ownership

The principal who appends the first event of a stream owns it; the owner is stored in the metadata of that event.
An `EventRepository` is scoped to one principal with `EventRepository::of` and reads only that principal's streams; to that principal, a stream of somebody else does not exist, for reading and for commands.
The extractor `Mine<T>` of `ironstar-door` does the scoping for a handler, so a handler written with it cannot read another person's streams by accident.
Streams begun by the program itself, and those written while ironstar ran without sign-in, belong to nobody and are visible to a repository without a principal.
Datasets are such streams.

Where it ends: a stream has one owner and only the owner can write to it, so two people cannot work on the same aggregate.
Three methods of the repository read past the owner, and whoever calls them decides what a person gets to see; the only use is reading a workspace that its owner marked public.
[`ironstar-event-store`](ironstar-event-store/README.md) has the answers a command on a foreign stream gets, and [`ironstar-workspace`](ironstar-workspace/README.md) what sharing a workspace opens.

### Read models folded on every request

A query replays events through a `View`, a struct of `ironstar-core` with the `evolve` and the initial state of a read model, and returns the result.
`query_all_todos` in `ironstar` is the example.
No projection is stored, so there is no projector, no position to save and nothing to rebuild.
Commands and queries take different paths through the code, and that separation is all that is here of CQRS: both sides read the same table in the same process.
The cost is the replay: a list page folds every event of its aggregate type in its principal's streams on each request and again for each refresh of each open page.
This was not measured on a large log.

### Live pages: notification, then re-read

The server renders HTML with [hypertext](https://github.com/vidhanio/hypertext), and the browser holds no application state.
An open page keeps one server-sent event connection, over which the server sends HTML fragments that Datastar morphs into the document.

After a commit, the application publishes on the Zenoh session.
A subscriber takes from that only that some stream of an aggregate type changed: `ZenohEventBus::notices` discards the payload and keeps at most one pending notification per aggregate type.
`follow` in `ironstar-live` then calls the page's `look` function, which reads the log and returns the fragments to send, or nothing if the last global position is the one the page already has.
`follow` also looks when no notification came for 15 seconds.
A notification that is lost, late or repeated therefore cannot make a page wrong, only late by at most that interval.
`feed` wraps `follow` and asks before every send whether the principal's session is still valid, so a page that outlives its session stops receiving.

A page whose connection drops asks for the feed again and gets the whole state with the first look, so nothing has to be resumed; [`ironstar-live`](ironstar-live/README.md) has the detail.

Departures and limits:

- This is not an outbox. Nothing is delivered outside the process, the publication is not transactional with the commit, and it does not need to be.
- With `IRONSTAR_ENABLE_ZENOH=false` commands still work and every page feed answers 503, so pages no longer update; the comment on `Config::enable_zenoh` mentions only the first half.
- The page feeds send the whole list each time, not a difference.

### Durable execution, and the workflow as a process manager

A run is a workflow executed by duroxide.
`ironstar-workflow` gives duroxide a storage provider on the same database file, which makes two things possible.

`Runs::request` appends the event `Requested` with `EventRepository::write`, enqueues the start of the workflow on the same open transaction with `start_in`, and commits once.
This is a transactional outbox with duroxide's queue table as the outbox: neither the request nor its workflow exists without the other.
It departs from the usual outbox in that the consumer is the same process.

The workflow has one kind of step, `Runs::step`, which reads the run's stream, folds it, asks `Plan::next` what to do, and does that one thing: append `Started`, make one attempt, or append `Ended`.
In this it is a process manager: it turns the state of the run into the next command.
It departs from the usual form in that it subscribes to nothing; it reads the stream again before every step.
Steps are executed at least once, and repeating one is safe for two reasons.
`Plan::next` is a pure function of the stream and of the attempts the workflow remembers, so a step whose event is already stored is not chosen again; and `Run::decide` answers a repeated `Start` or the same `Finish` with no events.

The datasets that come with ironstar are brought in by workflows of the same kind, on the same runtime.
`Ingestions` saves a request and the start of its workflow in one transaction; the request is a `Run` with another input, and the same `Plan::next` says what a step does.
It differs in one point: the attempt itself saves the end of the request, together with the event that the version may be used, so that neither is there without the other.
[`ironstar`](ironstar/README.md#the-datasets-that-come-with-the-program) has the details.

Limits:

- Kills, failing steps and attempts of the analysis are counted separately: after the tenth kill during one step the engine gives the workflow up and the run is ended as failed, an orderly stop is not counted, and a step that returns an error has no limit; [`ironstar-workflow`](ironstar-workflow/README.md) says how duroxide counts, retries and how many steps it runs at once.
- duroxide is pinned to one exact version, because the provider's tables are a copy of that version's schema.
- The SQL query endpoint does not use this. `start_query` spawns a task, and a query that was running when the server stopped is ended in the log at the next start by `end_interrupted_query`, not resumed.

### A dataset is constructed, not validated afterwards

`DataSet` in `ironstar-run` has private fields, and `accept` is the only function that makes one.
It refuses a description with a missing field, files whose SHA-256 differs from the stated checksum, rows that cannot be read, duplicate keys, and rows that are missing or unexpected where the table's `Shape` knows which rows must be there.
A field counts as stated when it says that there is nothing to state: `InUnit::None` for a column without a unit, and a license given as none stated.
The command `Allow` can only be built from a `DataSet`, so no command exists for refused data.

The event `MayBeUsed` derives `Deserialize` and has public fields, so the log could hold one that `accept` would have refused, written by another program or by hand.
`usable` therefore checks the description of every event again and leaves out a version that lacks a field.

### Two stores, ordered and not transactional

The rows of a dataset version are a Lance table of their own, such as `days-1`, and the fact that the version may be used is an event.
`let_be_used` in `ironstar` writes the table first and the event second.
If the process dies between the two, a table exists that no query reads, because queries are given only the tables the log names; repeating the admission finds the table, compares its rows and goes on.
A workflow of `Ingestions` does the same; a table with other rows, which another program has left, it moves aside, and `let_be_used` stops with an error.
The same order holds for a table that a run computes: table, then `Ended`.
What is not covered is the other direction: a Lance folder that is deleted or replaced under an event that names it.
A query refuses a table that is missing, that lacks the Lance version the event names, or whose stored description differs from the event's.
A table with the same description and version and other rows is served without notice, because a query compares the description only.

### Migrations are append-only

`MIGRATIONS` in `ironstar` lists the SQL scripts of all crates in the order they were added, and the database file records only how many it has run.
A script is therefore never changed, moved or removed, and the test `no_script_has_changed_since_it_was_published` pins the SHA-256 of each.
A file that has run more scripts than the program knows is refused (`DatabaseError::Later`).

## The path of one command

Creating a to-do entry, from the form to the other open windows.

```mermaid
sequenceDiagram
%% names: ironstar, ironstar-door, ironstar-event-store, ironstar-database, ironstar-todo, ironstar-event-bus, ironstar-live
  autonumber
  participant B as browser
  participant D as ironstar-door
  participant H as ironstar
  participant S as ironstar-event-store
  participant DB as ironstar-database
  participant R as ironstar-todo
  participant Z as ironstar-event-bus
  participant L as ironstar-live
  B->>D: POST /todos/api {text}
  Note over D: own_pages_only, then the guard of the route, which accepts the session cookie, or anyone when ironstar runs without sign-in
  D->>H: create_todo(Mine(state), Json(request))
  H->>H: TodoCommand::Create with a new id and Utc::now()
  H->>S: give → EventRepository::give(todo_decider, stream, command)
  S->>DB: Database::write: BEGIN IMMEDIATE
  S->>DB: SELECT the stream
  S->>R: fold evolve over the events, then decide
  alt the rules refuse
    R-->>S: Err(TodoError)
    S-->>H: GiveError::Refused, transaction dropped and rolled back
    H-->>B: an error status with the reason as JSON
  else accepted
    R-->>S: Ok([Created])
    S->>DB: INSERT each event with previous_id
    S->>DB: COMMIT
    S-->>H: the events with their ids
    H->>Z: publish on events/Todo/{id}
    H-->>B: 202 {id, eventsCount}
    Z-->>L: a notification without content
    L->>H: look(known): list_since
    H->>DB: SELECT every Todo event of this principal
    H->>H: fold todo_view, render the list and the footer
    L-->>B: datastar-patch-elements on the open SSE connection
  end
```

Authentication happens before the handler runs, and authorization in two places.
The route's guard decides whether this principal may use the route at all, from the entry in the `List`.
The repository decides which streams the principal sees, inside the transaction.
API keys are part of `ironstar-door` and not of this program as it is wired: `ironstar` passes the door an empty list of rights, so no key can be made and every bearer token is answered with 401.
The routes nevertheless declare the right a key would need (`presentation/rights.rs`), which is why adding a command means naming one.

The handler answers 202 and not the new state.
The page that sent the command learns the result the same way every other open page does, through its own SSE connection, which it opened with `GET /todos/api/feed` when it loaded.
Steps 17 to 21 run once for every open page whose feed subscribes to the aggregate type `Todo`; each reads only its own principal's streams.

One handler is not one command.
`clear_completed` reads the list and gives one `Clear` command per completed entry, each in a transaction of its own, so a failure in the middle leaves some entries cleared.

The crate pages have the detail of each step:

| Step | Page |
|---|---|
| sign-in, sessions, rights, API keys, the route table, the cross-site check | [`ironstar-door`](ironstar-door/README.md) |
| routes, handlers, HTTP status codes, HTML, settings | [`ironstar`](ironstar/README.md) |
| the table, the transaction, stream ownership, metadata, the form number of an event | [`ironstar-event-store`](ironstar-event-store/README.md) |
| the file, the pool, the write lock, migrations, the copy | [`ironstar-database`](ironstar-database/README.md) |
| the rules of the to-do list | [`ironstar-todo`](ironstar-todo/README.md) |
| notifications and key expressions | [`ironstar-event-bus`](ironstar-event-bus/README.md) |
| the SSE stream and the patch events | [`ironstar-live`](ironstar-live/README.md) |

## One run through a kill of the server

A person asks for a computation on the dataset version `days`, version 1, and the server is killed while the analysis program runs.

```mermaid
sequenceDiagram
%% names: ironstar, ironstar-event-store, ironstar-workflow, ironstar-run, ironstar-analytics-infra
  autonumber
  participant B as browser
  participant H as ironstar (Runs)
  participant S as ironstar-event-store
  participant W as ironstar-workflow
  participant P as ironstar-run
  participant T as ironstar-analytics-infra
  B->>H: POST /runs/api
  H->>S: EventRepository::write(run_decider, Request)
  Note over S: transaction open, event Requested appended
  H->>W: start_in(the same transaction)
  H->>S: Unsaved::save: COMMIT
  H-->>B: the id of the run
  W->>H: step, nothing remembered
  H->>P: Plan::next(fresh, Waiting) = Start
  H->>S: give(Start): event Started
  W->>W: step result saved
  W->>H: step
  H->>P: Plan::next(fresh, Running) = Work, attempt 1
  H->>T: Worker::work: rows to the child process
  Note over H,T: the server is killed here
  Note over W: next start: Workflows::carry_on releases every lock and resumes
  W->>H: the same step again, still nothing remembered
  H->>P: Plan::next(fresh, Running) = Work, attempt 1
  H->>T: is there a table run-{id} made from this input?
  alt the table was written before the kill
    T-->>H: the table
  else
    H->>T: Worker::work again, check, Tables::keep
  end
  W->>W: step result saved: attempt 1 made a table
  W->>H: step
  H->>P: Plan::next(made, Running) = Finish(Finished)
  H->>S: give(Finish): event Ended, which closes the stream
  W->>H: step
  H->>P: Plan::next(made, Ended) = Done
```

What survives the kill is what was committed to the one file, that is the events and duroxide's history and queues, and any finished Lance table.
What the workflow remembers between steps (`Carried`: how many attempts, and how the last one ended) is the saved result of the previous step, so an attempt that was cut off was never counted.

The analysis program may run twice for one run.
It keeps no table itself: it writes its rows through a pipe to the server that started it, and that server checks and keeps them.
What the orphaned child of a killed server writes is therefore lost, and the second server starts the program again.
The other case is a table that the first server had kept before the kill while the step was not yet saved: the second server finds it, computes nothing, and reads the checksum of the program from that table, not from the program file it has now.

A request to cancel is an event of its own, `CancelAsked`, that the page's handler appends.
The workflow sees it because it reads the stream before each step; an attempt that is under way is not interrupted.

The test `a_killed_server_takes_its_runs_up_again` in `ironstar/tests/all/runs.rs` starts the built program, kills it during an attempt, starts it again and requires three events per run and exactly one computed table.
It does not kill at a chosen point between two database writes, and neither do the two other tests that kill a process: `a_run_that_the_server_never_survives_ends_as_failed` beside it, which kills the server until the engine gives the run's workflow up, and `a_workflow_that_is_killed_again_and_again_is_given_up` in `ironstar-workflow/tests/carry.rs`.
`the_next_program_goes_on_with_the_step_that_was_broken_off` in `ironstar-workflow/tests/carry.rs` kills nothing: it stops one `Workflows` in an orderly way and starts a second in the same process.
Loss of power is tested only for the event log (see [`../modules/README.md`](../modules/README.md#the-power-failure-test)).

| Part | Page |
|---|---|
| the run's states, `Plan`, datasets and their provenance | [`ironstar-run`](ironstar-run/README.md) |
| the storage provider, what duroxide replays, retries | [`ironstar-workflow`](ironstar-workflow/README.md) |
| how an analysis program is started, tables, query limits | [`ironstar-analytics-infra`](ironstar-analytics-infra/README.md); the program's side is in [Analysis programs](../docs/guides/analysis-programs.md) |
| the concrete questions and answers, admission of a dataset, the pages | [`ironstar`](ironstar/README.md) |

## How the Rust is held to the specification

The method is refinement-driven development: the specification is the authority, the code is written by hand from it, and each clause of the specification is bound to a check that can fail.
Nothing generates the Rust from the Lean or the Lean from the Rust.

Evidence is reported in three words.
*Proved* means a theorem checked by Lean.
*Tested* means a check that was seen to fail on a deliberately planted fault.
*Open* means everything else, including a test that passes and was never seen to fail.

| What must hold | Check | Evidence | About what |
|---|---|---|---|
| Properties of the rules for every possible input, for example that the first end of a run stands, and that a run has ended once a bounded number of its workflow's steps has been completed | theorems in the `*Laws.lean` files under `../spec/Ironstar/`; not every area has a file of its own: the theorems of the to-do list are in `AreaLaws.lean`, and papers and the comparison of two models have none | Proved | the Lean definitions, not the Rust. The model of the workflow has no kill and no step that fails. A run whose workflow the engine gives up after ten kills is ended by a rule of its own, `Run.brokenOff`, with the theorem `Run.broken_off_ends`; in the Rust a step that returns an error is still repeated without limit, so such a run need not end. |
| A wrong definition in the specification is noticed | `../spec/check.sh faults` applies hand-written faults to the specification, one at a time, and each must make the examples or a theorem fail | Tested | the Lean definitions, their examples, the lists of names and the crate graph |
| The rules in Rust answer as the specification does | the specification prints cases, the files `tests/*-cases.jsonl` hold them, and a Rust test in each of `ironstar-todo`, `ironstar-session`, `ironstar-workspace`, `ironstar-analytics`, `ironstar-run`, `ironstar-event-store` and `ironstar` replays them | Open: no fault is planted in the Rust, except by hand in `decide_once`, where the comparison noticed five | `decide`, `evolve`, the views, `accept`, `usable`, `Plan::next`, `Run::broken_off`, `decide_once` and `Books::decide`, on the cases in the files |
| The case files are what the specification prints | `../spec/check.sh source` compares each file with the output of the Lean program `cases` | Open | the committed files |
| Every declaration of the specification has a named Rust counterpart, or is listed as planned or as specification only | `../spec/Ironstar/Realization.lean` does not compile otherwise; `check.sh source` then looks for a public item of each name in the crate's source | Open for the search | names only: the search is a `grep` and compares no signature |
| Which crate may depend on which | theorems in `../spec/Ironstar/CrateGraph.lean` about the list `Crate.today`, which `../spec/check.sh source` compares with the manifests; see below | Proved for the list; Open for the comparison | the `[dependencies]` tables of the manifests |
| A command that was answered with success is in the log after loss of power | a test in a virtual machine, described in [Durability](../docs/reference/durability.md) | Tested, for creating to-do entries, on the code it names | `ironstar-database` and `ironstar-event-store` |
| Of many commands at once for one free seat, exactly one writes (`of_many_at_once_one_gets_the_seat`); twenty identical requests over HTTP store one event (`the_same_wish_twenty_times_is_written_once`); a workflow whose request was rolled back never starts (`a_workflow_begins_only_with_what_asked_for_it`) | these Rust tests, in `ironstar-event-store`, `ironstar` and `ironstar-workflow` | Open | the adapters |
| Events stored by an earlier version are still read as they were written | `kept_file.rs` in `ironstar` and `kept_log.rs` in `ironstar-door` load a recorded database | Open | the event kinds `Account`, `Data`, `Rights`, `Run`, `Session`, `Todo`; no recording has an event `Ingestion` yet |

The cases are not random: they are every short sequence of commands and of events over a small alphabet, and for datasets, names and sign-in a list of chosen values.
The Rust is compared with the specification on those and on nothing else.
The comparison is differential testing against golden files: the two sides do not run together, Lean writes inputs and expected outputs to a file and Rust reads it.

### The dependency graph

That today's crates keep to the layers rests on two steps.
`check.sh source` compares the manifests with the list `Crate.today` in `CrateGraph.lean`, and theorems in the same file say that this list keeps to the rules.
The same theorems hold for `Crate.uses`, the graph the project is moving toward.

The planned graph has a crate `ironstar-analysis` that does not exist yet, has no `ironstar-shared-kernel`, and lets `ironstar-analytics-infra` use `ironstar-run`.
Five rules are Proved for each of the two graphs: it has no cycle, a foundation uses only foundations, an adapter uses no domain and no other adapter except `ironstar-database`, a domain uses no adapter, and the shared crates use no domain except `ironstar-session`.

`Crate.today` is compared with the `[dependencies]` tables of the seventeen manifests as complete sets, so an added or removed dependency between these crates fails the check until the list says the same.
If the new edge breaks a rule, the list no longer compiles.
By reading, today's graph differs from the planned one only in the three points above.

### What is not established

- Nothing is proved about the Rust. The theorems are about the Lean definitions, and the Rust is tied to them by tests on the enumerated cases.
- A large part of the specification describes what the Rust does not do yet. The list `planned` in `Realization.lean` includes the append with an expected version and a command id (`Log.append`), the page model (`Page`), the `Area` that says who may give which command, and everything under `ironstar_analysis`. Theorems about those are results about a design. The list itself says less than its name: an entry means that no public Rust item of that name exists, and the program already does some of what is listed, such as clearing the completed entries.
- The list `realized` in `Realization.lean` records only that a Rust item of that name exists. The run and its `Plan` stand in that list although their cases are compared; of them only `Run.brokenOff` stands in `inForce`.
- The adapters and `ironstar` are outside the comparison, apart from the requests for datasets, whose cases are played on a database: HTTP handlers, HTML, the workflow provider and the tables have only their own Rust tests.
- The flake packages Charon and Aeneas, two tools that translate Rust into a Lean model about which theorems could be proved (`../modules/aeneas-toolchain/`). No check in this repository runs them on these crates.
- Whether the specification says what is intended is a question for review.

[`../spec/README.md`](../spec/README.md) has the numbers of cases and faults, the file that holds the theorems of each area, and the detail for whoever maintains these checks.

## Making a change

The dependency direction gives the order: specification, domain crate, then `ironstar`.
When the Rust and the specification differ, decide which is wrong; never regenerate one from the other to make them agree.
Every recipe ends the same way: `just rust test -p <crate>` for the crate you changed (the arguments go to cargo-nextest), `just spec check source`, which is quick, then `just rust check` and `just spec check faults`, which takes minutes and does not read the Rust.

### A new field in an existing command and event

The example is an optional due date on a to-do entry.

1. Add the field in the Lean definition of the command and of the event, and to their printers in `../spec/Cases.lean`, with at least one command in the alphabet that sets it. `Realization.lean` needs no entry: it lists types and functions, not fields.
2. Print the case file again and add the field to the Rust types, to the parser and the printers in the crate's `*_cases.rs`, and to `decide`, `evolve` and each `View` that should show it.
3. In the stored event the field must be absent-tolerant: old events do not have it. Use an `Option` that is left out of the JSON when empty; the form number stays.
4. In `ironstar`, take the field in the request type of the handler and show it in the template.

The test in `ironstar/tests/all/kept_file.rs` reads recorded events of an earlier version through today's types, so it fails if the new field is required or if an absent field is written back as `null`.
[`ironstar`](ironstar/README.md) says how a recording is extended to cover events with the new field.

Nothing guards what the absence of the field means: that rule is in `evolve` and the views, and changing it later changes what old events fold to.

### A new command or a new rule in an existing aggregate

1. Change the definition in the aggregate's file under `../spec/Ironstar/`, and state what must hold as an example in its `*Tried.lean`, or as a theorem in its `*Laws.lean` where the area has one.
2. A new declaration must be entered in one of the lists in `Realization.lean`, with the Rust path it will have.
3. If the command or event is new, add it to the alphabet and the JSON printer of its area in `../spec/Cases.lean`, and print the case file again; `check.sh` names the command to run when a file differs.
4. Change the Rust until the crate's `*_cases.rs` test passes. That test has a parser for commands and events and printers for events and refusals (`say_event`, `say_refusal` in `todo_cases.rs`), and each needs the new case. A new event also needs its arm in `EventType::event_type`, in `IsFinal`, in `evolve` and in every `View`.
5. Add a `broken` line to `../spec/check.sh` with the fault that would undo your rule.
6. In `ironstar`, write the handler: it takes `Mine<…>` of its state, builds the command with the time and any new id, and calls `application::give`. Add its route to the `list()` of its module in `presentation`, with a name and the right an API key would need, and the line to `tests/all/commands.txt`.
7. A new kind of refusal gets its HTTP status and its words in `From<CommandPipelineError> for AppError` in `ironstar/src/presentation/error.rs`, where each kind of refusal is matched by name.

The compiler or a check stops you at step 2 (the specification does not compile), at step 3 if you forget to print the file (the comparison fails), at step 4 (the Rust test fails, if the cases reach the rule), at a new event variant where a `match` is exhaustive, and at step 6 for the list of commands (the test `every_command_stands_here_with_its_right`).

Nothing guards these:

- a theorem or example you did not write;
- an alphabet in `Cases.lean` that never produces the new command, in which case every comparison passes without having tested it;
- a new event variant in an aggregate whose `evolve` ends in a catch-all arm: it compiles and changes no state;
- a fault you did not add to `check.sh`, without which the new rule is not known to be tested even in the specification;
- the Rust side of the comparison as such: no fault is ever planted there;
- a rule that depends on a concurrent or outdated request, since a command carries no expected version.

### A new aggregate with a page

Take `ironstar-todo` and the modules `todo` of `ironstar` as the template.
Together they are about 3,900 lines, tests and comments included: 2,500 in the crate, and 1,400 in `application/todo/queries.rs`, `presentation/todo.rs` and `presentation/todo_templates.rs`.

A new crate pays when the rules have a specification file and a case file of their own, or when another program may take them; it costs step 3.
Otherwise add a module to an existing domain crate, as `ironstar-workspace` holds five aggregates.
No SQL migration is needed either way: the table `events` takes events of any aggregate type.

1. Specify it in a new file under `../spec/Ironstar/` with its examples, import it in `Realization.lean` and list its declarations; add its cases to `Cases.lean` and the pair of area and crate to the loop in `check.sh`.
2. Write the rules in an existing domain crate or a new one: commands, events, state, the `Decider`, and a `View` for each read model. The event type implements `EventType`, `DeciderType`, `IsFinal` and `Identifier`; `Identifier::identifier` of a command is the id of the stream it goes to.
3. A new crate needs an entry in the workspace `Cargo.toml`, a case in the type `Crate` of `CrateGraph.lean` with its name, layer, `uses` and `rank` (the lists in `Realization.lean` accept only paths that begin with a crate named there), an entry in `Crate.today`, a regenerated `Cargo.nix` (`just nix cargo-nix`), and for a new external package a line in `../docs/decisions.md`.
4. In `ironstar`: one line in the `commands!` macro in `application/give.rs`, the type of its refusals in `application/error.rs` and `presentation/error.rs`, a repository in `AppState` with a `FromRef` for the handler's state, the query functions in `application`, and handlers, templates and a `list()` in `presentation`, mounted in `presentation::list()`.
5. For a live page, add a feed route that calls `live` in `ironstar/src/presentation/live.rs` with the aggregate type and a `look` function that returns the fragments, and open it from the template with `data-init`. `live` subscribes to the notifications of that aggregate type and hands them to `ironstar_live::feed`.
6. Publishing is done by `application::give` after the commit, for every command registered in `commands!`. Code that calls `EventRepository::give` or `write` itself must publish itself, as `Runs::tell` does.

Checks stop you at: a declaration in no list, manifests that differ from `Crate.today`, a stale `Cargo.nix`, a package missing from `decisions.md`, a command missing from `commands.txt` or standing there in another order than the routes, two commands with one name (a panic at startup), and an unclosed tag in a template (hypertext checks at compile time).

Nothing guards these:

- whether the handler uses `Mine<T>`. A handler that takes the unscoped repository from `AppState` reads and writes without ownership.
- whether the aggregate type string of the command equals the one the queries and the feed use. A mismatch stores events that no query finds.
- whether the page shows what the view computes; the pages have tests of their own and a few browser tests under `../e2e/`, and none is derived from the specification.
- whether the new crate keeps to its layer, beyond the edges between these crates.
- the stored form of the new events: `kept_file.rs` covers only the six kinds named above.
- a missing publication. The page then still updates, up to 15 seconds late, at the look that `follow` makes without a notification, so a test or a glance can pass.

### A new stored column

Three different things are stored in columns, and each has its own rule.

| What | Where | Rule | What nothing guards |
|---|---|---|---|
| A field of a stored event | the event type in its domain crate | There is no upcasting. A new field must be optional with a default for old events, or the type's `EventType::FORM` is raised, after which the program refuses every older event of that type until a conversion is written in `event_from`. Never rename or remove a stored field. | For kinds other than the six in `kept_file.rs`, a rename compiles and old events then fail to deserialize at the first read. What the absence of an optional field means is decided in code and not recorded. |
| A column or table in the database file | a new SQL script in the owning crate | Append the script to `MIGRATIONS` in `ironstar/src/infrastructure/mod.rs` and its hash to the test below it. Never edit a script that exists. The table `events` rejects `UPDATE`, so existing rows cannot be backfilled. | The order and content of scripts for a program other than `ironstar` that assembles its own list. |
| A column of a dataset | the `Shape`, its `Layout` and the `Stored` implementation of the row type in the program that admits the data | Changed rows or a changed description make a new version of the dataset with a table of its own; older versions and the tables computed from them stay as they are. `accept` refuses a column that says nothing about its unit or its meaning; "no unit" is an accepted statement. | Whether the unit and meaning stated are true. |

### A change of a page only

HTML is in `ironstar/src/presentation/*_templates.rs` and beside the handlers, the style sheets and the browser script in `ironstar/web/`, built with `bun run build` in that directory.
Neither the specification nor a domain crate is involved.
A fragment sent over SSE replaces the element with the same `id`, so an element that a feed patches must exist in the first rendering of the page with that `id`; the footer of the to-do list is always rendered for this reason.
Nothing compares a page with the specification.
The pictures under `../spec/flows/` are generated from the specification and show what a page is meant to show at each moment, and `check.sh` compares them only with the Lean that draws them.

## Building your own program on these crates

A dependent names a commit of the repository as a git dependency.
As git dependencies the crates were not tried yet.
It also takes over the nightly toolchain pinned in `../rust-toolchain.toml`, the Turso commit named in the workspace `Cargo.toml`, and `#![recursion_limit = "256"]` at the root of its own crate, for the reason [`ironstar-database`](ironstar-database/README.md) gives.

| You need | Take | You also get | Note |
|---|---|---|---|
| An event log in one file | `ironstar-event-store`, `ironstar-database`, `ironstar-core` | Turso | Run `EVENTS_MIGRATION_SQL` and, after it, `NO_REPLACE_MIGRATION_SQL` as two of your scripts through `Database::bring_up_to_date`. Use `give` with a `Decider`, or `decide` with a closure and free metadata (`beside`) when your rules have another shape; `ironstar` itself does not use the second. Without the door, `EventRepository::new` gives a repository that belongs to nobody, and `.of(Actor::person(name))` one for a principal you name. |
| Sign-in, rights and API keys for an axum program | `ironstar-door` | `ironstar-session`, `ironstar-session-store`, `ironstar-shared-kernel`, and the three above | Build every route from a `List`. Run `EVENTS_MIGRATION_SQL` and the scripts in `ironstar_door::TABLES` among your migrations. The door writes streams of the kinds `Account`, `Rights`, `Session` and `Key` into your log; do not use these names. Keys exist only if you pass rights to `SignIn::door`. |
| Pages that update themselves | `ironstar-live` | `ironstar-door` and all it brings | `follow` and `patch` need only a stream of `()` and a function that reads, and a `tokio` channel can stand in for Zenoh. The crate depends on the door for `feed` alone, which takes a `Guest` and stops the stream when the principal may no longer see it. If you never build a `Door`, you need none of its tables: `Guest::local()` is the principal of a program without sign-in. |
| Measurements of every request at a collector | `ironstar-telemetry` | OpenTelemetry | Call `Telemetry::start` with the name and version of your program, put `measure` around your routes, and call `stop` at the end from a thread that may wait. |
| Notifications between parts of one process | `ironstar-event-bus` | Zenoh | Inside one process a channel does the same; `../docs/decisions.md` says why Zenoh is kept. |
| Work that survives a restart | `ironstar-workflow`, `ironstar-database` | duroxide at one exact version | Run `WORKFLOWS_MIGRATION_SQL`. Your step function must be safe to repeat. |
| Runs with states, retries and cancellation | `ironstar-run` | `ironstar-core` | Implement `Plan` for your input and result types; the wiring to the log and the workflow is `Runs` in `ironstar`, which you would copy and adapt. |
| Versioned tables with provenance and read-only SQL | `ironstar-analytics-infra`, `ironstar-run` | Lance, DataFusion | `let_be_used`, the use case that joins the two, is in `ironstar`. |

The specification's theorem `shared_knows_no_program` says, of the planned graph, that `ironstar-door`, `ironstar-live` and `ironstar-telemetry` use no domain crate other than `ironstar-session`.
For these three crates today's manifests name exactly what the planned graph names; `ironstar-session` additionally brings `ironstar-shared-kernel`.
`ironstar-todo`, `ironstar-workspace` and `ironstar-analytics` belong to this application and are useful to another program only as examples.

A program built this way inherits the constraint from the top of this page: one process per database file.
`Database::open` refuses a file that another process has open through Turso, not one that another tool such as `sqlite3` has open, and `ironstar_database::commands` is the way a second process, such as a command-line tool, asks the running one to act for it.

## Commands

Run these in the repository root, inside the development shell, `nix develop`.
The source is an ordinary Cargo workspace, but whether it builds without Nix was never tried.

| Command | Does |
|---|---|
| `just rust test` | all Rust tests with cargo-nextest, including the comparison with the committed case files; `just rust test -p ironstar-todo` runs one crate |
| `just rust check` | formatting, lints and tests |
| `just rust clippy` | lints on every target, warnings denied |
| `just rust serve` | runs the program without sign-in on <http://localhost:3000> |
| `just rust doc` | the API documentation of all crates, private items included |
| `just spec build` | type-checks the specification and its proofs |
| `just spec check source` | compares names, case files, flow pictures and the dependency list with the Rust |
| `just spec check faults` | plants the faults in the specification; takes minutes |
| `just nix cargo-nix` | regenerates `Cargo.nix` after a manifest or `Cargo.lock` changed |
| `just nix check` | everything the continuous integration runs |
