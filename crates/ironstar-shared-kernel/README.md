---
title: ironstar-shared-kernel
---

# ironstar-shared-kernel

Foundation crate providing cross-context identity types for the ironstar workspace.
These types form the shared kernel in DDD terms, imported by Session, Workspace, and Analytics contexts without coupling them to each other.
`spec/Ironstar/Session.lean` specifies both types.

## Types

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(transparent)]
pub struct UserId(Uuid);
```

`UserId` wraps a UUID v4 as the canonical user identity reference, serializing transparently as a UUID string.
Construction uses `UserId::new()` for fresh identities or `UserId::from_uuid(uuid)` when deserializing from storage.

It derives `TS` for TypeScript type generation via ts-rs.

## Who somebody is

`UserId` is an identifier of ironstar's own, and what he does is written under it only. Whose an account at a sign-in server is, the log says in one stream for each account. So another account can be linked to a person without changing any event that was written.

## Cross-links

- [Specification](../../spec/Ironstar/Session.lean) in Lean.
- [ironstar-session](../ironstar-session/README.md) for session aggregate consuming `UserId`.
- [ironstar-workspace](../ironstar-workspace/README.md) for workspace ownership consuming `UserId`.
