# ironstar-database

The one file with the log and the sign-ins. This crate alone knows that [Turso](https://github.com/tursodatabase/turso) keeps it.

- **`Database`** is the open file: `rows` is for a question, and `change` for one change by itself.
- **`Database::write`** begins a transaction, in which nobody else writes. If it is dropped before `commit`, it is undone.
- **`bring_up_to_date`** runs the scripts that make the tables, each once. It refuses a file from a later version of the program.
- **`copy`** writes a copy of one moment to a new file and reads it through, while the program goes on.

One program has the file open at a time. Whoever else wants something asks that program, over the socket of `commands`: `copy` does it, so a copy can be made while the program runs.

The workspace's `Cargo.toml` names the commit of Turso that is used. Before another one is taken, what was tried with this one has to be tried with that one:

- killing the program while it writes,
- a full disk,
- copying while the program writes,
- going back to SQLite, and forth again.
