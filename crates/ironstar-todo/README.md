# ironstar-todo

The rules of the to-do list: one aggregate, one read model, and nothing else.
The crate exists as the smallest complete instance of the Decider pattern in this workspace, and it is the one to copy for an aggregate of your own.
It does no I/O, reads no clock and depends on `ironstar-core` only; [`../README.md`](../README.md) explains the pattern and follows one of its commands from the form to the page.

The crate holds no page.
The to-do page, its routes and its queries are in `ironstar`: `src/presentation/todo.rs`, `src/presentation/todo_templates.rs` and `src/application/todo/queries.rs`; the page of [`ironstar`](../ironstar/README.md) says how they fit together.
An aggregate of your own begins one step earlier than this crate, in the Lean specification: "Making a change" on [`../README.md`](../README.md) has the order.
Nothing forces rules that live in an existing crate to be specified; a new crate does not pass the checks until the specification's crate graph names it.

## What to copy

| File | Holds | In your aggregate |
|---|---|---|
| `src/commands.rs` | `TodoCommand`, with `Identifier` (the stream id) and `DeciderType` (the aggregate type, `"Todo"`) | The aggregate type string is what queries and feeds search by. Commands carry raw input and the time; the handler supplies `Utc::now()` and a new id. |
| `src/events.rs` | `TodoEvent`, with `EventType`, `DeciderType`, `Identifier` and `IsFinal` | `IsFinal` marks the event after which the event store appends nothing more to the stream; here `Deleted`. A command on such a stream is still decided, and is harmless only if `decide` answers it with no events, as `Delete` on a deleted entry does. The serde form of this type is the stored form. |
| `src/values.rs` | `TodoId` and `TodoText`, a text that is trimmed, not empty and at most 500 characters | Validation is done in the constructor of the value, and `decide` calls it, so an event can only hold a valid text. `TodoText` also validates when it is deserialized. |
| `src/state.rs` | `TodoState` and `TodoStatus` | The state is never stored, so its fields can change freely. |
| `src/decider.rs` | `todo_decider()`, with `decide` and `evolve` | The state is `Option<TodoState>`, and `None` is the stream without events. |
| `src/view.rs` | `todo_view()` and `TodoViewState`, the list with its counts | A `View` folds the events of all streams of the type into what a page shows. |
| `src/errors.rs` | `TodoError` and `TodoErrorKind` | The refusals. `ironstar` maps them to HTTP status codes. |
| `tests/todo_cases.rs`, `tests/todo-cases.jsonl` | the comparison with the specification | See below. |

One stream is one entry, not one list.
The list exists only in the read model, so no rule can relate two entries, such as a limit on their number.

```mermaid
flowchart LR
  %% names: TodoCommand::Create, TodoCommand::Complete, TodoCommand::Uncomplete, TodoCommand::Delete, TodoCommand::Clear, TodoStatus::Active, TodoStatus::Completed, TodoStatus::Deleted
  none(("no events")) -- "TodoCommand::Create" --> active["TodoStatus::Active"]
  active -- "TodoCommand::Complete" --> completed["TodoStatus::Completed"]
  completed -- "TodoCommand::Uncomplete" --> active
  active -- "TodoCommand::Delete" --> deleted["TodoStatus::Deleted, final"]
  completed -- "TodoCommand::Delete, TodoCommand::Clear" --> deleted
```

`UpdateText` changes the text of an entry that is not deleted and leaves its status.

Three choices in `decide` and `evolve` should be taken over on purpose, or not.

- A command that asks for what already holds returns no events and no error: `Complete` on a completed entry, `Uncomplete` on an active one, `Delete` on a deleted one, `Clear` on an active or deleted one. This is what makes a repeated request harmless, since a command carries no idempotency key. `Create` cannot be made harmless this way: the handler gives every `Create` a new id, so the same form sent twice creates two entries.
- `evolve` matches every event variant, without a catch-all arm, so a new variant does not compile until it is handled. An event that does not fit the state, such as `Completed` before `Created`, leaves the state as it was.
- `TodoErrorKind` has four kinds that `decide` never returns: `AlreadyCompleted`, `NotCompleted`, `Deleted` and `InvalidTransition`. Do not copy them.

`UpdateText` is specified, decided and tested here, and `ironstar` has no route that gives it: a text cannot be changed in the program, and a route for it would need no change in this crate.

## What guards it

The specification of this aggregate is `../../spec/Ironstar/Todo.lean`.
`tests/todo-cases.jsonl` holds 3,602 cases that the specification printed: sequences of one to four commands with the expected events or refusal at each step, the state at the end and what the view shows, and sequences of one to four events with the expected state.
`answers_as_the_lean` in `tests/todo_cases.rs` replays them through `decide`, `evolve` and the view and requires the same answers.
[`../README.md`](../README.md) says how far this goes: the comparison is exhaustive over short sequences of a small alphabet, no fault is planted in the Rust, and the theorems are about the Lean definitions.

Two limits are particular to this file.
Every case uses one id and one time, so the view is compared only for lists of one entry, and no case looks at a timestamp; the view's handling of several entries has only the unit tests in `src/view.rs`.
And the test compares `say_state`, a summary of status and text, not the fields `completed_at` and `deleted_at`.

The unit tests in `src/decider.rs` use the given-when-then helper `DeciderTestSpecification` that `ironstar-core` re-exports from fmodel-rust.
For a new aggregate they are the quickest tests to write, and they compare with nothing but your own expectation.

To change a rule here, or to start an aggregate from this one, follow "Making a change" on [`../README.md`](../README.md).
