# ironstar-workflow

Carries workflows on, also after the program was killed. [duroxide](https://github.com/microsoft/duroxide) does it; this crate gives it a place in ironstar's one database.

- **`start_in`** writes the start of a workflow in a transaction of the caller, with the event that asks for it. Both are saved, or neither.
- **`Workflows::carry_on`** takes up every workflow that has not ended. A workflow is a row of steps, and whoever starts it says what a step is. What a step leaves behind is saved, and the next one begins with it. A step that was broken off is done again, so it has to bear that.
- **`WorkflowStore`** is duroxide's own store for SQLite with its SQL, on `ironstar-database`. `tests/duroxide.rs` runs duroxide's 234 tests for stores on it. A new version of duroxide can bring other tables; they come as a new migration.

When the program starts it frees everything that is locked: only one program has the database open, so whoever held it is gone.
