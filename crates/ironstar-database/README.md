# ironstar-database

The one file with the log and the sign-ins. This crate alone knows that [Turso](https://github.com/tursodatabase/turso) keeps it.

- **`Database`** is the open file: `rows` for a question, `change` for one change by itself, `write` for a transaction in which nobody else writes. A transaction that is dropped before `commit` has changed nothing.
- **`bring_up_to_date`** runs the scripts that make the tables, each once. A file that was made by a later version of the program is refused.
- **`copy`** writes a copy of one moment to a new file and reads it through, while the program goes on.

One program has the file open at a time. Whoever else wants something asks that program, over the socket of `commands`: `copy` does it, so a copy can be made while the program runs.

The commit of Turso stands in the workspace's `Cargo.toml`. Before it is moved, what was tried with this one has to be tried with the next: killing the program while it writes, a full disk, copies while it writes, and going back to SQLite and forth.
