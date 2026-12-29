# Architecture

ironstar is one process that owns one database file and one folder of tables, on one machine.
The database file holds the event log, the sessions and the state of every running workflow; the folder holds the rows of every dataset version as [Lance](https://github.com/lancedb/lance) tables.
There is no database server, no message broker and no workflow orchestrator.

Every pattern below follows from that constraint or is made simple by it.
One owner of one file means that a single write lock replaces optimistic concurrency control, that a workflow starts in the transaction of the event that requests it, and that nothing is distributed.

[The crates](../../crates/README.md) has each pattern in depth, with the identifiers of the source.

## One run

A person admits a dataset and asks for a computation on it.
The picture follows that run through the page, the workflow, the analysis program and the event log.
It is generated from the specification, and a check fails when the two differ.

<picture>
  <source media="(max-width: 600px)" srcset="../../spec/flows/run-1.narrow.svg">
  <img src="../../spec/flows/run-1.svg" alt="One run in four events. The dataset is admitted and the log records that it may be used. The person requests a computation, the workflow starts the run, the analysis program returns a table in one attempt, and the workflow ends the run. The log records requested, started and finished in turn, and the page goes from waiting to running to finished with the table and the dataset version it came from.">
</picture>

[One run through a kill of the server](../../crates/README.md#one-run-through-a-kill-of-the-server) follows the same run when the process dies during the attempt.

## Event sourcing

What users and the program did is stored as events in one append-only table, and triggers reject `UPDATE`, `DELETE` and `INSERT OR REPLACE`.
Current state is never stored: it is a left fold over the events of one stream.

The history is the product.
The questions ironstar answers are which version of a dataset was admitted with which description, who requested a run, and how it ended, and a log answers them without a second record that could disagree.
Sessions and rights are streams in the same log, so it also says who was allowed to do what, and when.

There are no snapshots and no stored projections: every command replays its stream, and every page folds its read model on request.
There is nothing to rebuild and no projector position to keep.

More: [Event sourcing](../../crates/README.md#event-sourcing), [Read models folded on every request](../../crates/README.md#read-models-folded-on-every-request).

## Deciders

The rules of each aggregate are a decider: `decide` maps a command and the state to new events or a refusal, `evolve` applies one event to the state, and an initial state starts the fold.
The struct is `Decider` of [`ironstar-core`](../../crates/ironstar-core/README.md).

The rules are therefore pure, synchronous functions that run without a database or a clock; time and new identifiers arrive inside the command.
The specification has the same three parts, so the Lean definitions and the Rust functions run on the same cases.
A refused command is an error and stores nothing: the log holds what happened.

More: [Decider](../../crates/README.md#decider), [Functional core, imperative shell](../../crates/README.md#functional-core-imperative-shell).

## One write transaction per command

A command handler opens a transaction with `BEGIN IMMEDIATE`, which takes the database's single write lock, reads the stream, runs `decide`, appends the events and commits.
Two commands are never decided on the same state: the second waits for the lock and sees what the first stored.
All events of one command are stored or none.

This replaces optimistic concurrency control.
A command carries no expected version, so no conflict is ever reported, and a command composed on an outdated page is decided on the current state.
A command sent again under its idempotency key is answered with the events stored the first time.

The price is one writer for all streams: a slow command delays every other.

More: [One write transaction per command](../../crates/README.md#one-write-transaction-per-command-and-no-optimistic-concurrency-control), [The path of one command](../../crates/README.md#the-path-of-one-command).

## Durable workflows in the same file

A run is a [duroxide](https://github.com/microsoft/duroxide) workflow, and ironstar gives duroxide a storage provider on its own database file.
The event `Requested` and the start of its workflow are committed in one transaction, so neither exists without the other.
This is a transactional outbox whose outbox is the engine's queue and whose consumer is the same process.

The workflow is a process manager with one kind of step: read the run's stream, fold it, ask a pure function for the next action, and take it.
Steps are executed at least once.
Repeating one is safe, because the next action is a function of the stream and of the attempts that the workflow remembers, and a repeated command yields no events.
After a kill the next start resumes every unfinished workflow at the step that was cut off; a workflow that is killed ten times in one step is given up, and its run ends as failed.

More: [Durable execution, and the workflow as a process manager](../../crates/README.md#durable-execution-and-the-workflow-as-a-process-manager).

## Live pages: notification, then re-read

The server renders HTML, and an open page that shows something which changes, today `/todos` and `/runs`, holds one server-sent event connection over which [Datastar](https://data-star.dev) receives fragments and morphs them into the document.
The browser holds no application state; charts are web components.

A page is never sent a change.
After a commit the process publishes the event as a notification; the page's feed takes from it only that a stream of its kind has changed, reads the log again and sends what it finds.
It also reads when no notification arrived for 15 seconds.
A notification that is lost, late or repeated makes a page late by at most that interval and never wrong, so the notification needs no transaction and no outbox.
A page that reconnects gets the whole state with its first read, and nothing is resumed.

More: [Live pages: notification, then re-read](../../crates/README.md#live-pages-notification-then-re-read), [`ironstar-live`](../../crates/ironstar-live/README.md).

## Versioned tables

Each version of a dataset is a Lance table of its own that is never rewritten, and the fact that the version may be used is an event.
SQL over the tables runs in [DataFusion](https://datafusion.apache.org) and reads only the tables the log names.

A dataset is constructed, not validated afterwards: one function, `accept`, makes it, and refuses a missing field of the description, a file whose SHA-256 differs from the stated one, unreadable rows and duplicate keys.
The command that admits data can be built only from its result, so no command exists for refused data.

The table store and the log are two stores without a common transaction, so they are ordered: the table is written first and the event second.
A process that dies between the two leaves a table that no query reads, and repeating the admission finds it and goes on.
A table computed by a run is stored the same way, with the dataset version it came from and the checksum of the program that made it.

More: [A dataset is constructed, not validated afterwards](../../crates/README.md#a-dataset-is-constructed-not-validated-afterwards), [Two stores, ordered and not transactional](../../crates/README.md#two-stores-ordered-and-not-transactional).

## Specification and implementation

The rules exist twice: as a specification in Lean 4 under [`spec/Ironstar/`](../../spec/README.md), and as an implementation in Rust under [`crates/`](../../crates/README.md).
This is which module of the one answers to which crate of the other, and what joins them:

```mermaid
flowchart LR
  %% names: Todo.lean, Session.lean, Door.lean, People.lean, Keys.lean, Workspace.lean, Analytics.lean, Data.lean, Run.lean, Workflow.lean, Path.lean, Log.lean, CrateGraph.lean, ironstar-todo, ironstar-session, ironstar-workspace, ironstar-analytics, ironstar-run, ironstar-event-store
  subgraph spec["Specification: spec/Ironstar/, in Lean 4"]
    todoL["Todo.lean"]
    sessionL["Session.lean, Door.lean,<br/>People.lean, Keys.lean"]
    workspaceL["Workspace.lean"]
    analyticsL["Analytics.lean"]
    dataL["Data.lean"]
    runL["Run.lean, Workflow.lean,<br/>Path.lean"]
    logL["Log.lean"]
    graphL["CrateGraph.lean"]
  end
  subgraph impl["Implementation: crates/, in Rust"]
    todoR["ironstar-todo"]
    sessionR["ironstar-session"]
    workspaceR["ironstar-workspace"]
    analyticsR["ironstar-analytics"]
    runR["ironstar-run"]
    storeR["ironstar-event-store"]
    manifests["Cargo.toml<br/>of every crate"]
  end
  todoL -- "todo-cases.jsonl" --> todoR
  sessionL -- "session-, door-,<br/>key-cases.jsonl,<br/>not who owns a stream" --> sessionR
  workspaceL -- "workspace-,<br/>name-cases.jsonl" --> workspaceR
  analyticsL -- "analytics-cases.jsonl" --> analyticsR
  dataL -- "data-cases.jsonl" --> runR
  runL -- "run-cases.jsonl,<br/>rules and next step only" --> runR
  logL -- "sent-cases.jsonl,<br/>repeated commands only" --> storeR
  graphL -- "check.sh source,<br/>list of dependencies" --> manifests
```

Each arrow is a check.
The Lean modules on the left export test vectors, inputs with the specification's answers, into the file on the arrow, and a test in the crate on the right requires the same answers of the Rust.
For three of them the vectors cover a part only, as their labels say.
Those of `Run.lean`, `Workflow.lean` and `Path.lean` try the rules of a run and which step comes next, not how a table is kept or one attempt is made.
Those of `People.lean` leave out who owns a stream, which is implemented in `ironstar-event-store` and has Rust tests there.
Those of `Log.lean` try only a command that arrives again.
The last arrow is different: a script compares which of these crates each `Cargo.toml` names under `[dependencies]` with the list in `CrateGraph.lean`.

Not drawn, because they have no test vectors of their own: on the left `Area.lean`, `Feed.lean`, `Known.lean`, `Layouts.lean`, `Verdict.lean`, `Compare.lean` and `Papers.lean`, most of which describe what is planned, and the files that hold proofs, examples and pictures; on the right the program `ironstar` with its pages, and the crates for shared types, the database, sessions, workflows, tables, notifications, sign-in and live pages, which have Rust tests of their own.

The theorems, the examples and the planted faults stay inside the left box: they check the specification and say nothing about the Rust.
[Model and program](model-and-program.md) follows one rule along one arrow, and [`spec/README.md`](../../spec/README.md#one-rule-from-the-definition-to-the-rust-test) follows another through every file that mentions it.

## The executable specification

The specification is the authority, and a rule changes there first.

Three checks give the specification its weight.
Lean proves theorems about the definitions, 161 of them, such as that the first end of a run stands.
A script plants 176 faults in the specification, one at a time, and each has to be noticed.
The definitions print test cases, 22,903 lines in eleven files, which the Rust tests replay and have to answer alike.

The theorems are about the Lean definitions, and the Rust is tied to them by the cases: differential testing, not a proof about the Rust.
The transactions, the HTTP handlers and the workflow provider are outside the comparison and have Rust tests of their own.

More: [How the Rust is held to the specification](../../crates/README.md#how-the-rust-is-held-to-the-specification), [The specification](../../spec/README.md).

## Crates that come apart

The crates are in layers, and theorems in the specification state which layer may depend on which.
The event store, sign-in with sessions and API keys, the workflow store and the live pages do not depend on the application, and another program can take each of them.

More: [Crates and dependencies](../../crates/README.md#crates-and-dependencies), [Building your own program on these crates](../../crates/README.md#building-your-own-program-on-these-crates).

## Further reading

- [Decisions](../decisions.md): why each library was chosen, and what was rejected.
- [Status and known limits](../reference/status.md): where each pattern ends today.
- [Durability under power loss](../reference/durability.md): what a commit guarantees, and the test behind it.
