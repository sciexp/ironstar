# Commands and events

Everything that changes something in ironstar is a command, and what it changed is stored as events.
A pure function decides: it takes the command and the current state, and answers with new events or with a refusal.

```mermaid
flowchart TB
  command["Command"] --> decide["decide"]
  state["State"] --> decide
  decide --> refusal["Refusal: nothing is stored"]
  decide --> events["Events, in the log"]
  events --> evolve["evolve"]
  evolve --> state
```

| What happens if | What ironstar does |
|---|---|
| a rule forbids the command | It answers with the reason and stores nothing. |
| the same command arrives twice with the same key | It answers with the events of the first time and stores nothing new. |
| two commands arrive at once | The second waits, and is decided on the state that the first has left. |

- [Event model](event-model.md): the application on a timeline, from which the pages, commands and events are designed.
- [Domain types](domain-types.md): how a type rules out a state that must not occur.
- [Adding a button for a command](../guides/adding-a-command.md): an existing command, from the rule to two open windows.
- [Adding a command and its event](../guides/changing-the-rules.md): the steps for a new rule, first in Lean, then in Rust.

## Deciders

The rules of each aggregate are a decider: `decide` maps a command and the state to new events or a refusal, `evolve` applies one event to the state, and an initial state starts the fold.
The struct is `Decider` of [`ironstar-core`](../../crates/ironstar-core/README.md).

The rules are therefore pure, synchronous functions that run without a database or a clock; time and new identifiers arrive inside the command.
The specification has the same three parts, so the Lean definitions and the Rust functions run on the same cases.
A refused command is an error and stores nothing: the log holds what happened.

More: [Decider](../../crates/README.md#decider), [Functional core, imperative shell](../../crates/README.md#functional-core-imperative-shell).

## Event sourcing

What users and the program did is stored as events in one append-only table, and triggers reject `UPDATE`, `DELETE` and `INSERT OR REPLACE`.
Current state is never stored: it is a left fold over the events of one stream.

The history is the product.
The questions ironstar answers are which version of a dataset was admitted with which description, who requested a run, and how it ended, and a log answers them without a second record that could disagree.
Sessions and rights are streams in the same log, so it also says who was allowed to do what, and when.

There are no snapshots and no stored projections: every command replays its stream, and every page folds its read model on request.
There is nothing to rebuild and no projector position to keep.

More: [Event sourcing](../../crates/README.md#event-sourcing), [Read models folded on every request](../../crates/README.md#read-models-folded-on-every-request).

## One write transaction per command

A command handler opens a transaction with `BEGIN IMMEDIATE`, which takes the database's single write lock, reads the stream, runs `decide`, appends the events and commits.
Two commands are never decided on the same state: the second waits for the lock and sees what the first stored.
All events of one command are stored or none.

This replaces optimistic concurrency control.
A command carries no expected version, so no conflict is ever reported, and a command composed on an outdated page is decided on the current state.
A command sent again under its idempotency key is answered with the events stored the first time.

The price is one writer for all streams: a slow command delays every other.

More: [One write transaction per command](../../crates/README.md#one-write-transaction-per-command-and-no-optimistic-concurrency-control), [How a command is processed](../../crates/README.md#how-a-command-is-processed).
