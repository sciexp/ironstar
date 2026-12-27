# ironstar-session-store

When a browser comes back, ironstar has to recognize its session. What proves the session must not stand in the log, which is never erased.
This crate keeps such things in tables of their own in the same database, where they can be deleted.
[ironstar-door](../ironstar-door/README.md) uses it for signing in and for keys.

The log says that a person has a session, from when, until when, and when it ended. The tables hold:

- the hash of the text in the browser's cookie (`sessions`),
- the name of the sign-in server's own session (`sessions`),
- what was asked of the sign-in server, while somebody is there (`asked`),
- when a key was last used (`keys_used`).

The text in the cookie has 256 random bits. Whoever reads a copy of the database finds only its hash, and cannot sign in with it.

When somebody signs out at the sign-in server, the server names its session, and ironstar ends the one that came from it. At some servers this name is all it takes to use that session.

What was asked is taken out of its table by the first answer, so a second answer to the same question is refused.

Whenever a session or a question to the server is added, those whose time is over are removed.

What makes a sign-in valid is decided in [ironstar-session](../ironstar-session/README.md), as [Door.lean](../../spec/Ironstar/Door.lean) and [People.lean](../../spec/Ironstar/People.lean) say. The [overview of the crates](../README.md) shows where this one belongs.
