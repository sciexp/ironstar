---
title: ironstar-todo
---

# ironstar-todo

Rust implementation of the Todo bounded context, realizing the Decider and View patterns from the [specification](../../spec/lean/Ironstar/Todo.lean).
This is a domain crate in the ironstar workspace; see the [crate DAG](../README.md) for its position in the dependency graph.

## Module structure

```mermaid
flowchart TD
    lib["lib.rs\n(re-exports)"]
    val["values.rs\n(TodoId, TodoText)"]
    cmd["commands.rs\n(TodoCommand)"]
    evt["events.rs\n(TodoEvent)"]
    st["state.rs\n(TodoState, TodoStatus)"]
    err["errors.rs\n(TodoError, TodoErrorKind)"]
    dec["decider.rs\n(TodoDecider, decide, evolve)"]
    vw["view.rs\n(TodoView, TodoViewState, TodoItemView)"]

    lib --> val
    lib --> cmd
    lib --> evt
    lib --> st
    lib --> err
    lib --> dec
    lib --> vw

    cmd --> val
    evt --> val
    st --> val
    dec --> cmd
    dec --> evt
    dec --> st
    dec --> val
    dec --> err
    vw --> evt
```

## Specification

`spec/lean/Ironstar/Todo.lean` says what each command and event does. `tests/todo_cases.rs` compares `todo_decider`, `TodoText` and `todo_view` with it on the cases in `tests/todo-cases.jsonl`, which the Lean prints. The identifier and the times that the Rust types carry stand in the Lean in the stream and in the log.

## Cross-links

- [Specification](../../spec/lean/Ironstar/Todo.lean) -- commands, events, states, refusals and the list page, in Lean; its laws are in `AreaLaws.lean`
- [Crate DAG](../README.md) -- workspace dependency graph showing `ironstar-todo` depends on `ironstar-core`
- [ironstar-core](../ironstar-core/) -- foundation crate providing `Decider`, `View`, `DeciderType`, `EventType`, `IsFinal` traits
