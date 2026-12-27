# ironstar-core

Whether a command is allowed, and what follows from it, should be testable without a web server or a database.
This crate has what such rules are built from. A `Decider` turns a command and the state so far into new events, or refuses it. A `View` turns events into what is shown.
You need it when you write the rules for a new area of ironstar.

Both types come from the library fmodel-rust. The other crates take them from here, so its version is set in one place.
The [specification](../../spec/Ironstar/Decider.lean) says what they do, and the [overview of the crates](../README.md) shows who uses this one.

## What it holds

| File | What is in it |
|------|---------------|
| `lib.rs` | `Decider`, `View` and `Identifier` from fmodel-rust. For tests also `EventComputation`, `ViewStateComputation` and `DeciderTestSpecification`. |
| `traits.rs` | `DeciderType` names the kind of thing that a command or an event is about, such as `Todo`. `EventType` names the event, and has the number of the form in which it is stored. `IsFinal` marks the events after which the log takes no more in the same stream. |
| `error.rs` | `ValidationError` is for a value that is not allowed, such as a text that is too long. `DomainError` is for something that the present state does not allow. Each error gets a UUID of its own. |
| `error_code.rs` | `ErrorCode` is the kind of error that an answer names, each with its HTTP status. |
| `values.rs` | `BoundedString`, described below. |

## Correspondence to spec

The Lean has a `Decider` and a `View` too. A `Decider` consists of `decide`, `evolve` and the initial state, and a `View` is the same without `decide`.
`IsFinal` is the trait of the same name.
When an event asks for further work, a workflow does it: see [Workflow.lean](../../spec/Ironstar/Workflow.lean).

This crate does not keep the log or wake its readers: [ironstar-event-store](../ironstar-event-store/README.md) keeps it, and [ironstar-event-bus](../ironstar-event-bus/README.md) wakes them.

## BoundedString

`BoundedString<MIN, MAX>` is a text whose length is checked when it is made.

```rust
let title: BoundedString<1, 200> = BoundedString::new("  Sales Overview  ", "title")?;
assert_eq!(title.as_str(), "Sales Overview");
```

`new` removes the blanks around the text and counts characters, not bytes. If the length is outside the bounds, it gives a `ValidationError` with the name of the field, the bound and the length.
`DashboardTitle`, `TabTitle` and `QueryName` in [ironstar-workspace](../ironstar-workspace/README.md) are built on it. Their length is also checked when they are read from JSON.
