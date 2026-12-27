# ironstar-workflow

Carries workflows on, also after the program was killed. [duroxide](https://github.com/microsoft/duroxide) does it; this crate gives it a place in ironstar's one database.

- **`start_in`** writes the start of a workflow in a transaction of the caller.
- **`Workflows::carry_on`** takes up every workflow that has not ended.
- **`WorkflowStore`** is duroxide's own store for SQLite with its SQL, on `ironstar-database`.

The caller of `start_in` writes the event that asks for the workflow in the same transaction, so both are saved, or neither.

A workflow is a sequence of steps, and the caller of `carry_on` says what a step is. What a step leaves behind is saved, and the next one begins with it. A step that was broken off is done again, so it has to be safe to repeat.

`tests/duroxide.rs` runs duroxide's 234 tests for stores on `WorkflowStore`. A new version of duroxide can bring other tables; they come as a new migration.

When the program starts it frees everything that is locked: only one program has the database open, so whoever held it is gone.
