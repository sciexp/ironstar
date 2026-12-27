# ironstar-database

ironstar keeps what people enter, their sign-ins and the state of their runs in one file, so there is one file to save.
This crate opens that file, brings its tables up to date, and copies it while the program runs.
You need it when you write a crate that stores something in that file, as [ironstar-event-store](../ironstar-event-store/README.md) does.

This crate alone knows that [Turso](https://github.com/tursodatabase/turso) keeps the file. The [overview of the crates](../README.md) shows who uses it.

- **`Database`** is the open file: `rows` is for a question, and `change` for one change by itself.
- **`Database::write`** begins a transaction, in which nobody else writes. If it is dropped before `commit`, it is undone.
- **`bring_up_to_date`** runs the scripts that make the tables, each once. It refuses a file from a later version of the program.
- **`copy`** writes a copy of one moment to a new file and reads it through, while the program goes on.

One program has the file open at a time. Whoever else wants something, such as a copy, asks that program over the socket of `commands`.

The workspace's `Cargo.toml` names the commit of Turso that is used. Before another one is taken, what was tried with this one has to be tried with that one:

- killing the program while it writes,
- a full disk,
- copying while the program writes,
- going back to SQLite, and forth again.
