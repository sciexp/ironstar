# ironstar-session-store

What ironstar keeps of a sign-in outside the log, in two tables of the same SQLite database.

The log says that a person has a session, from when, until when, and when it ended. It is never erased, so three things do not belong there:

- **The text in the browser's cookie** (table `sessions`). It has 256 random bits, and the database holds only its hash: whoever reads a copy of the database cannot sign in with it.
- **The sign-in server's own session** (table `sessions`). When somebody signs out there, the server names this session, and ironstar ends its own. At some servers this name is all it takes to use that session.
- **What was asked of the sign-in server** (table `asked`), while somebody is there. It is taken once: of two answers to the same question the second finds nothing.

What is over is removed whenever something new is written.

What makes a sign-in valid is decided in [ironstar-session](../ironstar-session/README.md), as [Door.lean](../../spec/Ironstar/Door.lean) and [People.lean](../../spec/Ironstar/People.lean) say. See the [crate DAG](../README.md) for how this crate fits in.
