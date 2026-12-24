---
title: ironstar-session
---

# ironstar-session

Rust implementation of the Session bounded context using the fmodel-rust Decider pattern.
This crate contains pure domain logic with no infrastructure dependencies beyond `ironstar-core` and `ironstar-shared-kernel`.
See the [specification](../../spec/lean/Ironstar/Session.lean) in Lean and the [crate DAG](../README.md) for where this crate sits in the workspace dependency graph.

## Module structure

```mermaid
graph TD
    lib[lib.rs — re-exports] --> commands[commands.rs — SessionCommand enum]
    lib --> events[events.rs — SessionEvent enum]
    lib --> state[state.rs — SessionState, SessionStatus]
    lib --> values[values.rs — SessionId, SessionMetadata]
    lib --> decider[decider.rs — session_decider factory]
    lib --> errors[errors.rs — SessionError, SessionErrorKind]
    values -->|re-exports| sk[ironstar-shared-kernel — UserId, OAuthProvider]
    decider --> commands
    decider --> events
    decider --> state
    decider --> errors
```

`lib.rs` re-exports the primary public types (`SessionCommand`, `SessionEvent`, `SessionState`, `SessionStatus`, `SessionDecider`, `session_decider`, `SessionError`, `SessionErrorKind`, `SessionId`, `UserId`, `OAuthProvider`, `SessionMetadata`) for ergonomic imports.

## Specification

`spec/lean/Ironstar/Session.lean` says what each command and event does. `tests/session_cases.rs` compares `session_decider` with it on the cases in `tests/session-cases.jsonl`, which the Lean prints. The session's identifier stands in the Lean in the stream.

Two things of the specification are not in this crate yet: the command that says a session's time is over (`expire`; without it nothing writes `Expired`), and who is signed in at a given time (`userAt`).

## Cross-links

- [ironstar-session-store](../ironstar-session-store/README.md) for SQLite persistence of session state.
- [Specification](../../spec/lean/Ironstar/Session.lean) in Lean of this domain.
