# ironstar-session

Before ironstar shows somebody a page, it has to know whether he is still signed in and may use the program.
This crate has the rules for that: how long a session lasts, whose an account is, who may give rights, what a key may do.
It uses neither a database nor the network. [ironstar-door](../ironstar-door/README.md) does, and asks these rules.

The [specification](../../spec/Ironstar/Session.lean) has the rules in Lean. The [overview of the crates](../README.md) shows where this one belongs.

## Where to find what

A session has a file each for its commands, events, state, decider, errors and values. The decider says which events follow from a command. Besides these:

- `people.rs` says whose an account is and what a person may do.
- `keys.rs` says what may be done with a key, which a person makes and gives to a program.
- `door.rs` says what passes between ironstar and the sign-in server.

Every device has a session of its own:

<picture>
  <source media="(max-width: 600px)" srcset="../../spec/flows/session-3.narrow.svg">
  <img src="../../spec/flows/session-3.svg" alt="The server says of two devices that it is ada, and each has a session with its own end. She signs out of the first: it is signed out, and the second goes on.">
</picture>

## Specification

`spec/Ironstar/Session.lean` says what each command and event does. `tests/session_cases.rs` compares `session_decider` with it on the cases in `tests/session-cases.jsonl`, which the Lean prints. The session's identifier stands in the Lean in the stream.

[People.lean](../../spec/Ironstar/People.lean) and [Door.lean](../../spec/Ironstar/Door.lean) say who somebody is, what he may do, and what is taken from a sign-in server. `tests/door_cases.rs` compares `people.rs` and `door.rs` with them. `tests/key_cases.rs` does the same for `keys.rs` and [Keys.lean](../../spec/Ironstar/Keys.lean).

The command `expire` of the specification, which says that a session's time is over, is not in this crate yet. Without it, the event `Expired` is never written. `SessionState::user_at` does not need that event: it no longer counts a session whose time is over.

What is kept of a sign-in outside the log is in [ironstar-session-store](../ironstar-session-store/README.md).
