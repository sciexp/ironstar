# Event sourcing

Every change that the business rules decide starts with a command, and its result is stored as events.
A pure function makes the decision: it takes the command and the current state, and returns new events or a rejection.

```mermaid
flowchart TB
  command["Command"] --> decide["decide"]
  state["State"] --> decide
  decide --> refusal["Rejection: nothing is stored"]
  decide --> events["Events, appended to the log"]
  events --> evolve["evolve"]
  evolve --> state
```

| Situation | What ironstar does |
|---|---|
| a rule forbids the command | It rejects the command with the reason and stores nothing. |
| the same command arrives twice with the same idempotency key | If the command stored events the first time, it stores nothing new and repeats the first response. |
| two commands arrive concurrently | The second waits for the write lock and is decided on the state that results from the first; if it waits five seconds for the lock, it fails and stores nothing. |

- [Event model](event-model.md): a timeline of the application, from which the pages, commands and events are designed.
- [Domain types](domain-types.md): how types make invalid states unrepresentable.
- [Tutorial: to-do list](../guides/to-do-list.md): an existing command, from its rule to the live update in two browser windows.
- [Adding commands and rules](../guides/adding-commands-and-rules.md): the steps for a new rule, first in Lean, then in Rust.
- [Live updates](live-updates.md): how an open page is updated when the log changes.

## Deciders

An aggregate, such as one to-do entry or one run, is the unit that a command acts on; its events form a stream in the log.
The rules of each aggregate are a decider: `decide` maps a command and the state to new events or a rejection, `evolve` applies one event to the state, and the fold starts from an initial state.
The struct is `Decider` of [`ironstar-core`](../../crates/ironstar-core/README.md).

The rules are therefore pure, synchronous functions that run without a database or a clock; the time and new identifiers are passed in with the command.
The specification has the same three parts, so the Lean definitions and the Rust functions run on the same test vectors.
A rejected command returns an error and stores nothing: the log contains only what happened.

More: [Decider](../../crates/README.md#decider), [Functional core, imperative shell](../../crates/README.md#functional-core-imperative-shell).

## The event log

Changes made by users and by ironstar itself are stored as events in one append-only table, and triggers reject `UPDATE`, `DELETE` and `INSERT OR REPLACE`.
The current state is never stored: it is a left fold over the events of one stream.

The event history is the authoritative record of what was decided.
Typical questions are which version of a dataset was published with which description, who requested a run, and how it ended; the log answers them without a second record that could be inconsistent with it.
Sessions and permissions are streams in the same log, so it also records who was allowed to do what, and when.
The exception is the administrator named in the settings, whose permissions are not recorded as events.

There are no snapshots and no stored projections: every command replays its stream, and every page folds its read model on request.
No projection has to be rebuilt, and no projection position has to be stored.

More: [Event sourcing](../../crates/README.md#event-sourcing), [Read models folded on every request](../../crates/README.md#read-models-folded-on-every-request).

## One write transaction per command

A command handler opens a transaction with `BEGIN IMMEDIATE`, which takes the database's single write lock, reads the stream, runs `decide`, appends the events and commits.
Two commands are never decided on the same state: the second waits for the lock and reads what the first stored.
A command that waits five seconds for the lock fails and stores nothing.
The events of one command are stored atomically: all or none.

This replaces optimistic concurrency control.
A command carries no expected version, so no version conflict is ever reported, and a command sent from an outdated page is decided on the current state.
If a command that stored events is sent again with the same idempotency key, the response repeats the first one, for example the same status, ID and number of events for a to-do entry, not the events themselves.
A command that was rejected or changed nothing is decided again.

The trade-off is a single writer for all streams: a slow command delays every other.

More: [One write transaction per command](../../crates/README.md#one-write-transaction-per-command-and-no-optimistic-concurrency-control), [How a command is processed](../../crates/README.md#how-a-command-is-processed).
