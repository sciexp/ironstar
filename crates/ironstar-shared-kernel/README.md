---
title: ironstar-shared-kernel
---

# ironstar-shared-kernel

Foundation crate providing cross-context identity types for the ironstar workspace.
These types form the shared kernel in DDD terms, imported by Session, Workspace, and Analytics contexts without coupling them to each other.
`spec/lean/Ironstar/Session.lean` specifies both types.

## Types

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(transparent)]
pub struct UserId(Uuid);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum OAuthProvider {
    GitHub,
    Google,
}
```

`UserId` wraps a UUID v4 as the canonical user identity reference, serializing transparently as a UUID string.
Construction uses `UserId::new()` for fresh identities or `UserId::from_uuid(uuid)` when deserializing from storage.

`OAuthProvider` enumerates authentication providers, serializing as lowercase strings (`"github"`, `"google"`).

Both types derive `TS` for TypeScript type generation via ts-rs.

## Who somebody is

`UserId` is an identifier of ironstar's own, and events name only it. The pair of provider and the provider's identifier belongs in a separate table that finds the `UserId` at sign-in. So another way of signing in can be added without changing any event that was written.

## Cross-links

- [Specification](../../spec/lean/Ironstar/Session.lean) in Lean.
- [ironstar-session](../ironstar-session/README.md) for session aggregate consuming `UserId`.
- [ironstar-workspace](../ironstar-workspace/README.md) for workspace ownership consuming `UserId`.
