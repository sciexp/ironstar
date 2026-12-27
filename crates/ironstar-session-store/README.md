# ironstar-session-store

What ironstar keeps of a sign-in outside the log, in two tables of the same database.

The log says that a person has a session, from when, until when, and when it ended. It is never erased, so three things do not belong there:

- the text in the browser's cookie (table `sessions`),
- the name of the sign-in server's own session (table `sessions`),
- what was asked of the sign-in server (table `asked`), while somebody is there.

The text in the cookie has 256 random bits. The database holds only its hash, so whoever reads a copy of the database cannot sign in with it.

When somebody signs out at the sign-in server, the server names its session, and ironstar ends the one that came from it. At some servers this name is all it takes to use that session.

What was asked is taken out of its table by the first answer, so a second answer to the same question is refused.

What is over is removed whenever something new is written.

What makes a sign-in valid is decided in [ironstar-session](../ironstar-session/README.md), as [Door.lean](../../spec/Ironstar/Door.lean) and [People.lean](../../spec/Ironstar/People.lean) say. See the [crate DAG](../README.md) for how this crate fits in.
