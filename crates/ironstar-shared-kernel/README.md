# ironstar-shared-kernel

One type, `UserId`: the identifier of a person, a UUID in a newtype.

It is a shared kernel in the sense of domain-driven design, a type that two bounded contexts both use and neither owns.
`ironstar-session` decides which person an OpenID Connect account belongs to, and `ironstar-workspace` records who owns a workspace; with the type here, neither depends on the other.
The crate comment also names the analytics context, and `ironstar-analytics` does not depend on this crate.

`UserId` serializes as the bare UUID string (`#[serde(transparent)]`), and in that form it stands in stored events, so changing its representation changes the stored form of every event that carries one.
The same string is the principal under which [`ironstar-door`](../ironstar-door/README.md) scopes an `EventRepository`, and so the owner recorded in a stream's first event.
`UserId::new()` draws a random UUID v4, and `Default` does the same, so a defaulted `UserId` is a new person and not an empty value.
`UserId::from_uuid` takes any UUID; the one person there is when ironstar runs without sign-in has the nil UUID.

The specification plans for the type to move.
The planned dependency graph in `spec/Ironstar/CrateGraph.lean` has no such crate, and `spec/Ironstar/Realization.lean` lists `UserId` as planned under the path `ironstar_core::UserId`.
[`../README.md`](../README.md) says how the planned graph and today's manifests are compared.
