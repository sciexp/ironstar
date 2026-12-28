# ironstar-core

This crate holds what the domain crates and the event store have to agree on without knowing each other.
[`ironstar-event-store`](../ironstar-event-store/README.md) stores events of any type, and a domain crate such as [`ironstar-todo`](../ironstar-todo/README.md) defines events without a database; the three traits here are the whole contract between them.
The crate does no I/O and depends on fmodel-rust, serde and uuid only.
[`../README.md`](../README.md) describes the patterns these items serve; this page says what stands here and why.

## What is shared

**The contract with the event store.**
An event or command type implements these traits, and beyond them the store asks of an event type only serde's `Serialize` and `DeserializeOwned`.

| Trait | On | Gives the store |
|---|---|---|
| `EventType` | the event type | `event_type()`, written to the column `event_type`; and the constant `FORM`, the version number of the type's JSON form, 1 unless overridden, written to `schema_version` and compared on every read |
| `IsFinal` | the event type | whether this event closes its stream; the table rejects any later append to it |
| `DeciderType` | the command type and the event type, despite its name | from the command, the aggregate type string under which its events are stored; from the event, the same string for [`ironstar-event-bus`](../ironstar-event-bus/README.md), which builds the key of its notification from it |

```rust
pub trait EventType {
    const FORM: i64 = 1;
    fn event_type(&self) -> String;
}
pub trait IsFinal {
    fn is_final(&self) -> bool;
}
pub trait DeciderType {
    fn decider_type(&self) -> String;
}
```

The store itself asks `DeciderType` of the command only; a program without the event bus need not implement it on its events.
[`ironstar-event-store`](../ironstar-event-store/README.md) has a complete small program with an implementation of each and a `Decider` value.
The traits stand here and not in the event store so that a domain crate can implement them without depending on an adapter, which the layering forbids.
The error and value types below are not part of this contract, and the store needs none of them from its user.

**fmodel-rust, re-exported.**
`Decider`, `View` and `Identifier`, the traits `EventComputation` and `ViewStateComputation` that fold events through them, and `DeciderTestSpecification`, the given-when-then helper that the domain crates' unit tests use.
No other crate names [fmodel-rust](https://github.com/fraktalio/fmodel-rust) in its manifest, so its version is set in one place.
Only these items are used; fmodel-rust's repository traits and its event-sourced aggregate are not.

**Error types.**
`ValidationError` for a rejected field and `DomainError` for a broken rule, each a kind plus a random UUID that identifies the occurrence in logs.
`ErrorCode` is a closed list of error categories with `http_status()`, which the adapters' error types and `ironstar` map their errors to.

**One value type.**
`BoundedString<MIN, MAX>` is a smart constructor for a trimmed string whose length in characters lies between two const generic bounds.

## Where it ends

- The shared error and value types are less shared than the crate comment says. Among the domain crates, `BoundedString` and `ValidationError` are used by `ironstar-workspace` alone and `DomainError` by three; `ironstar-run` and `ironstar-analytics` use none of them.
- `DomainErrorKind::InsufficientFunds` and `DomainErrorKind::VersionConflict` are produced by nothing. The second is documented as optimistic locking, which ironstar does not have.
- `ErrorCode` puts HTTP status numbers into the lowest layer. It is a convenience for the one program that exists, not a boundary.
- The specification assigns this crate much that it does not contain. `spec/Ironstar/Realization.lean` lists under planned, with paths that begin `ironstar_core::`, the append with an expected version (`Append`, `LogStore`), the page model (`Page`), `Area`, `Actor` and `UserId`. Today `Actor` is in `ironstar-event-store` and `UserId` in [`ironstar-shared-kernel`](../ironstar-shared-kernel/README.md).

## Changing it

Eleven of the fifteen other crates name this one in their manifest, all but `ironstar-database`, `ironstar-workflow`, `ironstar-shared-kernel` and `ironstar-live`, so a change here is a change nearly everywhere.

Raising `FORM` on an event type is done in the domain crate, not here, and its effect is in the event store: the program then refuses every stored event of that type with the old number until a conversion exists.
Nothing checks that `event_type()` equals the serde tag of the variant.
Nothing checks either that three strings agree: `DeciderType` on the command, `DeciderType` on the event, and the aggregate type its queries pass to the store.
If the command's differs from the queries', events are stored that no query finds; if the event's differs, the events are stored correctly and an open page hears nothing of them until its 15 seconds pass.
A new fmodel-rust version arrives through the workspace `Cargo.toml` and this crate's re-exports, and the comparison with the specification in each domain crate is the check that the deciders still answer the same.
