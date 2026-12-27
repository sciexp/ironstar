# ironstar-todo

This is the smallest example of how an area of ironstar is built: a to-do list.
The crate decides what may be done with an entry, such as completing or deleting it, and builds the list that is shown.
Read it before you write an area of your own. The program [ironstar](../ironstar/README.md) uses it for its page `/todos`.

The [specification](../../spec/Ironstar/Todo.lean) has the same rules in Lean. The [overview of the crates](../README.md) shows where this one belongs.

## Where to find what

| File | What is in it |
|------|---------------|
| `values.rs` | `TodoId`, and `TodoText`, which is never empty and has at most 500 characters |
| `commands.rs` | `TodoCommand`: what somebody can ask for |
| `events.rs` | `TodoEvent`: what has happened, as the log keeps it |
| `state.rs` | `TodoState`: what an entry is after its events |
| `errors.rs` | `TodoError`: why a command is refused |
| `decider.rs` | `todo_decider`: which events follow from a command, and what they change |
| `view.rs` | `todo_view`: the list, built from the events |

## Specification

`spec/Ironstar/Todo.lean` says what each command and event does, and `AreaLaws.lean` has its laws. `tests/todo_cases.rs` compares `todo_decider`, `TodoText` and `todo_view` with it. The cases in `tests/todo-cases.jsonl` are printed by the Lean.

The Rust types carry an identifier and times. In the Lean these belong to the stream and the log.

The types `Decider` and `View` come from [ironstar-core](../ironstar-core/README.md).
