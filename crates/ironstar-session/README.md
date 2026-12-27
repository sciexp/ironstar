---
title: ironstar-session
---

# ironstar-session

Rust implementation of the Session bounded context using the fmodel-rust Decider pattern.
This crate contains pure domain logic. It does not depend on infrastructure, and the only crates of this workspace that it uses are `ironstar-core` and `ironstar-shared-kernel`.
See the [specification](../../spec/Ironstar/Session.lean) in Lean, and the [crate DAG](../README.md) for the place of this crate in the workspace dependency graph.

## Module structure

Commands, events, state, decider, errors and values stand in a file each. Besides them, `people.rs` says whose an account is and what he may do, and `door.rs` what passes between ironstar and the sign-in server.

Every device has a session of its own:

<picture>
  <source media="(max-width: 600px)" srcset="../../spec/flows/session-3.narrow.svg">
  <img src="../../spec/flows/session-3.svg" alt="The server says of two devices that it is ada, and each has a session with its own end. She signs out of the first: it is signed out, and the second goes on.">
</picture>

`lib.rs` re-exports the primary public types (`SessionCommand`, `SessionEvent`, `SessionState`, `SessionStatus`, `SessionDecider`, `session_decider`, `SessionError`, `SessionErrorKind`, `SessionId`, `UserId`, `Account`) for ergonomic imports.

## Specification

`spec/Ironstar/Session.lean` says what each command and event does. `tests/session_cases.rs` compares `session_decider` with it on the cases in `tests/session-cases.jsonl`, which the Lean prints. The session's identifier stands in the Lean in the stream.

`People.lean` and `Door.lean` say who somebody is, what he may do, and what is taken from a sign-in server; `tests/door_cases.rs` compares `people.rs` and `door.rs` with them.

One thing of the specification is not in this crate yet: the command `expire`, which says that a session's time is over. Without it, the event `Expired` is never written. `SessionState::user_at` does not need that event: it no longer counts a session whose time is over.

## Cross-links

- [ironstar-session-store](../ironstar-session-store/README.md) for what is kept of it outside the log.
- [ironstar-door](../ironstar-door/README.md) for the pages and for what stands before every other page.
- [Specification](../../spec/Ironstar/Session.lean) in Lean of this domain.
