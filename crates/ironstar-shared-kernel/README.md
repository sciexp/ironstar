# ironstar-shared-kernel

A workspace has to say whose it is, without knowing anything about signing in.
This crate therefore has the one type that both need: `UserId`, the number by which ironstar knows a person.
[ironstar-session](../ironstar-session/README.md) uses it for who has signed in, and [ironstar-workspace](../ironstar-workspace/README.md) for who owns a workspace.

The [specification](../../spec/Ironstar/Names.lean) has the type as `UserId` too. The [overview of the crates](../README.md) shows where this one belongs.

## The type

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct UserId(Uuid);
```

`UserId` wraps a UUID and stands in JSON as its text.
`UserId::new()` makes a new random one (version 4), and `UserId::from_uuid(uuid)` takes one that is there already.

## Who somebody is

`UserId` is an identifier of ironstar's own, and what a person does is written under it only. Whose an account at a sign-in server is, the log says in one stream for each account. So another account can be linked to a person without changing any event that was written.
