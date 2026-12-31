# Architecture

ironstar is one process that owns one database file and one folder of tables, on one machine.
The database file holds the event log, the sessions and the state of every running workflow; the folder holds the rows of every dataset version as [Lance](https://github.com/lance-format/lance) tables.
There is no database server, no message broker and no workflow orchestrator.

Every pattern follows from that constraint or is made simple by it.
One owner of one file means that a single write lock replaces optimistic concurrency control, that a workflow starts in the transaction of the event that requests it, and that nothing is distributed.

[The crates](../../crates/README.md) has each pattern in depth, with the identifiers of the source.

## The patterns

| Pattern | What it is for | Page |
|---|---|---|
| Event sourcing, deciders, one write transaction for each command | the rules are pure functions, and the log is the only record | [Commands and events](commands-and-events.md) |
| Versioned tables, ordered before the event that names them | a result can always be traced to its data | [Data storage](data-storage.md#versioned-tables) |
| A specification beside the program | the rules can be proved and the program compared with them | [Specification and tests](specification-and-tests.md) |
| Durable workflows in the same file | a run survives a restart | [below](#durable-workflows-in-the-same-file) |
| Live pages | an open page follows the log | [below](#live-pages-notification-then-re-read) |

## How a run works

A person admits a dataset and asks for a computation on it.
The picture follows that run through the page, the workflow, the analysis program and the event log.
It is generated from the specification, and a check fails when the two differ.

<picture>
  <source media="(max-width: 600px)" srcset="../../spec/flows/run-1.narrow.svg">
  <img src="../../spec/flows/run-1.svg" alt="One run in four events. The dataset is admitted and the log records that it may be used. The person requests a computation, the workflow starts the run, the analysis program returns a table in one attempt, and the workflow ends the run. The log records requested, started and finished in turn, and the page goes from waiting to running to finished with the table and the dataset version it came from.">
</picture>

[Crash recovery](../../crates/README.md#crash-recovery) follows the same run when the process dies during the attempt.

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

## Reusing the crates

The crates are in layers, and theorems in the specification state which layer may depend on which.
The event store, sign-in with sessions (and API keys, which ironstar itself does not give out), the workflow store and the live pages do not depend on the application, and another program can take each of them.

More: [Crates and dependencies](../../crates/README.md#crates-and-dependencies), [Building on single crates](../guides/your-own-application.md#building-on-single-crates).

## Further reading

- [Design decisions](../decisions.md): why each library was chosen, and what was rejected.
- [Dependencies](../reference/dependencies.md): the Rust crates that ironstar is built on.
- [Known limitations](../reference/status.md): where each pattern ends today.
- [Power loss and crashes](../reference/durability.md): what a commit guarantees, and the test behind it.
