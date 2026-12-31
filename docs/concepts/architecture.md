# Architecture

ironstar is a single process that owns one database file and one directory of tables, on one machine.
The database file stores the event log, the sessions and the state of every running workflow; the directory stores the rows of every dataset version as [Lance](https://github.com/lance-format/lance) tables.
There is no database server, no message broker and no workflow orchestrator.

Every pattern follows from that constraint or is simplified by it.
Because one process owns the file, a single write lock replaces optimistic concurrency control, a workflow starts in the transaction of the event that requests it, and nothing is distributed.

[The crates](../../crates/README.md) describes each pattern in depth, with the identifiers in the source code.

## The patterns

| Pattern | Purpose | Page |
|---|---|---|
| Event sourcing, deciders, one write transaction for each command | the rules are pure functions, and the event log is the only record of what was decided | [Event sourcing](event-sourcing.md) |
| Versioned tables, written before the event that names them | a result can always be traced to its data | [Data storage](data-storage.md#publishing-a-version) |
| A specification separate from the implementation | theorems about the rules can be proved and the implementation compared with the rules | [Formal specification](formal-specification.md) |
| Durable workflows in the same database file | a run resumes after a restart | [below](#durable-workflows-in-the-same-file) |
| Live pages | an open page is updated when the event log changes | [Live updates](live-updates.md) |

## How a run works

A user publishes a dataset version and requests a computation on it.
The diagram follows that run through the page, the workflow, the analysis program and the event log.
It is generated from the specification, and a check fails when the two differ.

<picture>
  <source media="(max-width: 600px)" srcset="../../spec/flows/run-1.narrow.svg">
  <img src="../../spec/flows/run-1.svg" alt="One run in four events. The dataset version is published and the log records that it may be used. The user requests a computation, the workflow starts the run, the analysis program returns a table in one attempt, and the workflow ends the run. The log records requested, started and finished in turn, and the page goes from waiting to running to finished with the table and the dataset version it came from.">
</picture>

[Crash recovery](../../crates/README.md#crash-recovery) follows the same run when the process is killed during the attempt.

## Durable workflows in the same file

A run is a [duroxide](https://github.com/microsoft/duroxide) workflow, and ironstar implements a duroxide storage provider on its own database file.
The event `Requested` and the start of its workflow are committed in one transaction, so neither exists without the other.
This is a transactional outbox in which the outbox is the workflow engine's queue and the consumer is the same process.

The workflow is a process manager with one kind of step: read the run's stream, fold it into a state, call a pure function for the next action, and execute that action.
An *attempt* is a step that computes the result of the run; every other step appends at most one event, that the run has started or how it has ended.
Steps are executed at least once.
Repeating a step is safe, because the next action is a function of the stream and of the attempts recorded in the workflow's history, and a repeated command yields no events.
A repeated attempt can run the analysis program again, so the program must be idempotent.
After the process is killed, the next start resumes every unfinished workflow at the interrupted step; a workflow whose process is killed ten times during one step is abandoned, and its run ends as failed, or as canceled if a cancellation had been requested.

More: [Durable execution, and the workflow as a process manager](../../crates/README.md#durable-execution-and-the-workflow-as-a-process-manager).

## Reusing the crates

The crates are organized in layers, and theorems in the specification state which layer may depend on which.
The event store, sign-in with sessions (and API keys, which ironstar itself does not issue), the workflow store and the live pages do not depend on the application and are meant to be used by other applications too; some of them bring others with them, and this use has not been tested yet.

More: [Crates and dependencies](../../crates/README.md#crates-and-dependencies), [Depending on individual crates](../guides/your-own-application.md#depending-on-individual-crates).

## Further reading

- [Library choices](../decisions.md): why each library was chosen, and what was rejected.
- [Dependencies](../reference/dependencies.md): the Rust crates that ironstar is built on.
- [Known limitations](../reference/known-limitations.md): the current limits of each pattern.
- [Power loss and crashes](../reference/durability.md): what a commit guarantees, and the test that supports it.
