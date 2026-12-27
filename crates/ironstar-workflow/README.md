# ironstar-workflow

A computation that somebody has asked for should be finished even if the program is killed meanwhile.
This crate saves how far such work is, and carries it on when the program starts again. [ironstar](../ironstar/README.md) uses it for its runs.

The library [duroxide](https://github.com/microsoft/duroxide) carries the work on, and this crate gives it a place in ironstar's one database. The rules are in the [specification](../../spec/Ironstar/Workflow.lean). The [overview of the crates](../README.md) shows where this one belongs.

- **`start_in`** writes the start of a workflow in a transaction of the caller.
- **`Workflows::carry_on`** takes up every workflow that has not ended, and each one that is started later.
- **`WorkflowStore`** is duroxide's own store for SQLite with its SQL, on `ironstar-database`.

The caller of `start_in` writes the event that asks for the workflow in the same transaction, so both are saved, or neither.

A workflow is a sequence of steps, and the caller of `carry_on` says what a step is. What a step leaves behind is saved, and the next one begins with it. A step that failed or was broken off is done again, so it has to be safe to repeat.

`tests/duroxide.rs` runs duroxide's 234 tests for stores on `WorkflowStore`. A new version of duroxide can bring other tables; they come as a new migration.

Seven of these tests have limits of time that duroxide has written into them. When the machine is overloaded or stands still for some seconds, `cargo test` can report one of them as failed. Run that one again by itself: `cargo test -p ironstar-workflow --test duroxide -- --exact <its name>`. The check in Nix does this without being asked.

When the program starts it frees everything that is locked: only one program has the database open, so whoever held it is gone.
