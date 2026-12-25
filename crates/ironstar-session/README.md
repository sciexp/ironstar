---
title: ironstar-session
---

# ironstar-session

Rust implementation of the Session bounded context using the fmodel-rust Decider pattern.
This crate contains pure domain logic with no infrastructure dependencies beyond `ironstar-core` and `ironstar-shared-kernel`.
See the [specification](../../spec/Ironstar/Session.lean) in Lean and the [crate DAG](../README.md) for where this crate sits in the workspace dependency graph.

## Module structure

```mermaid
graph TD
    lib[lib.rs — re-exports] --> commands[commands.rs — SessionCommand enum]
    lib --> events[events.rs — SessionEvent enum]
    lib --> state[state.rs — SessionState, SessionStatus]
    lib --> values[values.rs — SessionId]
    lib --> decider[decider.rs — session_decider factory]
    lib --> people[people.rs — whose an account is, rights, entry]
    lib --> door[door.rs — what passes between ironstar and the sign-in server]
    lib --> errors[errors.rs — SessionError, SessionErrorKind]
    values -->|re-exports| sk[ironstar-shared-kernel — UserId]
    decider --> commands
    decider --> events
    decider --> state
    decider --> errors
```

`lib.rs` re-exports the primary public types (`SessionCommand`, `SessionEvent`, `SessionState`, `SessionStatus`, `SessionDecider`, `session_decider`, `SessionError`, `SessionErrorKind`, `SessionId`, `UserId`, `Account`) for ergonomic imports.

## Specification

`spec/Ironstar/Session.lean` says what each command and event does. `tests/session_cases.rs` compares `session_decider` with it on the cases in `tests/session-cases.jsonl`, which the Lean prints. The session's identifier stands in the Lean in the stream.

`People.lean` and `Door.lean` say who somebody is, what he may do, and what is taken from a sign-in server; `tests/door_cases.rs` compares `people.rs` and `door.rs` with them.

One thing of the specification is not in this crate yet: the command that says a session's time is over (`expire`; without it nothing writes `Expired`). `SessionState::user_at` needs no such event: a session whose time is over counts no more.

## Cross-links

- [ironstar-session-store](../ironstar-session-store/README.md) for SQLite persistence of session state.
- [Specification](../../spec/Ironstar/Session.lean) in Lean of this domain.
