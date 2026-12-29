# ironstar-database

This crate is the one database file of ironstar: it opens the file, lends connections to it, begins and ends write transactions, runs migrations, and makes a consistent copy while the program runs.
The database library is [Turso](https://github.com/tursodatabase/turso), which is written in Rust, runs inside the process and reads and writes SQLite's file format; [`../../docs/decisions.md`](../../docs/decisions.md) says why it was chosen over SQLite and why it is taken from one commit of its main branch.

The crate is small because it holds one decision: exactly one process has the file open, and inside that process exactly one transaction writes at a time.
Three things follow from it that the rest of ironstar is built on.
[`ironstar-event-store`](../ironstar-event-store/README.md) can decide a command and append its events as one step without optimistic concurrency control.
The workflow engine and the session tables live in the same file, so a request and the start of its workflow are committed together.
And there is one file to copy.

The decision ends at the process boundary.
A second server on the same file is refused, a command-line tool has to ask the running server to act for it, and every write of the process waits for the one before it, whatever stream or table it concerns.

## Names on this page

The identifiers avoid the usual words; this table gives them.

| Identifier | Established term |
|---|---|
| `Database` | handle to the open file with its connection pool; a clone is the same pool |
| `CONNECTIONS`, `Lent` | pool size, 5; a pooled connection that is checked out |
| `TURN` | busy timeout, five seconds, set on every connection |
| `Database::rows`, `row`, `change` | run a query and collect all rows; the first row; run one statement in autocommit mode and return the number of changed rows |
| `Database::write`, `Writing` | `BEGIN IMMEDIATE`; the write transaction |
| `Writing::commit`, `undo`, `script` | `COMMIT`; `ROLLBACK`; run several statements as a batch |
| `Database::bring_up_to_date` | run the pending migrations |
| `DatabaseError::Later` | the file has run more migrations than the program knows |
| `DatabaseError::InUse` | another process holds Turso's lock on the file |
| `DatabaseError::breaks_a_rule` | whether the error is a constraint violation |
| `Database::copy` | online backup with `VACUUM INTO`, verified |
| `keep_name` | `fsync` of the directory that contains a file |
| `get`, `Column` | typed access to one column of a row, for `i64`, `String` and `Option` of these |
| `commands` | a Unix domain socket beside the file through which another process asks the owner to act |

The interface in full, where `Result<T>` is `Result<T, DatabaseError>`:

```rust
impl Database {
    pub async fn open(place: &Path) -> Result<Self>          // creates the file, not its folder
    pub async fn in_memory() -> Result<Self>                 // for tests, one connection
    pub async fn bring_up_to_date(&self, scripts: &[&str]) -> Result<()>
    pub async fn rows(&self, sql: &str, with: impl IntoParams) -> Result<Vec<Row>>
    pub async fn row(&self, sql: &str, with: impl IntoParams) -> Result<Option<Row>>
    pub async fn change(&self, sql: &str, with: impl IntoParams) -> Result<u64>
    pub async fn write(&self) -> Result<Writing<'_>>
    pub async fn copy(&self, place: &Path) -> Result<()>
}
impl Writing<'_> {
    pub async fn rows(&self, sql: &str, with: impl IntoParams) -> Result<Vec<Row>>
    pub async fn row(&self, sql: &str, with: impl IntoParams) -> Result<Option<Row>>
    pub async fn change(&self, sql: &str, with: impl IntoParams) -> Result<u64>
    pub async fn script(&self, sql: &str) -> Result<()>
    pub async fn undo(self)
    pub async fn commit(self) -> Result<()>
}
pub fn get<T: Column>(row: &Row, column: usize) -> Result<T>  // columns count from 0
```

`IntoParams`, `Row` and `Value` are Turso's and are re-exported; `()` stands for no parameters, and an array or a tuple for several.
[`ironstar-event-store`](../ironstar-event-store/README.md) has a complete small program that opens a file and brings it up to date.

A crate that uses this one may have to raise the compiler's recursion limit.
`#![recursion_limit = "256"]` stands at the root of `ironstar-database`, `ironstar-door`, `ironstar-live`, `ironstar-workflow`, `ironstar-event-bus` and `ironstar`, because the futures of the database and of Zenoh are nested deeper than the default allows when the compiler checks that a request can move between threads.
That a dependent's own crate needs it is inferred from the test crates `ironstar-door/tests/mark.rs`, `ironstar-workflow/tests/duroxide.rs` and `ironstar/tests/all/main.rs`, which set it too; `ironstar-event-store`, whose tests spawn nothing, does not.

## One process, and what it cannot prevent

`Database::open` opens or creates the file and runs one query to see that it is a database.
Turso takes a lock on the file, and a second process that opens it through Turso gets an error, which `From<turso::Error>` recognizes by its text, `locked by another process`, and returns as `DatabaseError::InUse`.
Turso has no error variant for this, so a reworded message would arrive as a plain `DatabaseError::Turso`; the test `the_commands_work_beside_a_server_and_without_one` in `ironstar/tests/all/one_program.rs` starts a second program and looks for `InUse`, and would then fail.

That is all the code does.
The lock is Turso's own, and the crate comment says of every other tool, `sqlite3` included, that it and the program "would write as if they were alone".
Nothing in this crate stops such a tool, and nothing tests what happens when one is used on an open file.
The crate also sets no permissions on the database file; it restricts only what it creates beside it, the socket and the copies, to the owner.
So the protection against a second writer is the file's Unix permissions and the rule, which this page can only state: do not open the file with anything else while the program runs, not even to read.
To look inside a running system, make a copy with `ironstar copy` and open that.
A file that the program has closed is an ordinary SQLite file; the check `modules/database/sqlite.nix` has `sqlite3` create one, lets ironstar copy it, and reads both with `sqlite3` afterwards.

## Connections and transactions

A `Database` hands out at most five connections at a time, counted by a semaphore, and whoever needs a sixth waits.
A connection is created on first need with the busy timeout `TURN` and `PRAGMA foreign_keys = ON`, and goes back to the pool only after its work succeeded.
If a statement run through `Database::rows` or `Database::change` fails, or the future that holds a connection is dropped, the connection is closed, which rolls back whatever transaction was open on it.
That is how a `Writing` that goes out of scope without `commit` is undone, and how a request that the client abandoned leaves nothing behind.
`Writing::undo` rolls back explicitly and keeps the connection.

`Database::write` begins with `BEGIN IMMEDIATE` and not with a plain `BEGIN`.
A deferred transaction would read first and take the write lock at its first write, where it can be refused because another transaction wrote in between; taking the lock at the start means that what is read inside the transaction is still true when something is written on account of it.

The crate sets no `synchronous` pragma and no journal mode, so a commit is as durable as Turso's defaults make it.
The power-failure test shows that this matters: its planted fault adds `PRAGMA synchronous = NORMAL` to this crate, and that build loses answered commands.
Turso keeps a write-ahead log beside the file, `<file>-wal`, which belongs to the database as much as the file does.

Limits, by reading the source; none was measured:

- `rows` collects the whole result in memory. There is no cursor and no streaming.
- A `Writing` occupies one of the five connections from before it gets the lock until it ends. One writer and four commands that wait for the lock leave no connection for a read, so reads queue behind waiting writers.
- A read through `Database::rows` while the same task holds a `Writing` uses another connection and does not see the transaction's own writes; read through the `Writing` instead. On `Database::in_memory`, which has one connection, such a read waits forever.
- That the busy timeout bounds the wait of `BEGIN IMMEDIATE` between two connections of one process is what the constant is for; no test shows it.
- `get` knows integers, text and `NULL`. A `REAL` or `BLOB` column is an error.

## Migrations

A migration is an SQL script, and the schema version of a file is the number of scripts it has run, kept in `PRAGMA user_version`.
`bring_up_to_date(scripts)` takes the program's whole ordered list, skips as many as the file has run, runs the rest and sets the new number, all in one write transaction, so a failing script leaves the file as it was.
A file whose number is larger than the list is refused with `DatabaseError::Later`: it was written by a newer program.
A file that an earlier ironstar made with sqlx, which has a table `_sqlx_migrations` and `user_version` 0, is taken on from the number of rows in that table.

Because only a count is stored, the list is append-only: a script is never edited, moved or removed, and a new one goes at the end.
This crate does not hold the list.
Each crate that owns tables exports its script as a constant, and the program assembles them; for ironstar that is `MIGRATIONS` in `ironstar/src/infrastructure/mod.rs`.

To add a migration to ironstar:

1. Write the script as a new file in the crate that owns the table and export it with `include_str!`, as `EVENTS_MIGRATION_SQL` is.
2. Append it to `MIGRATIONS`, and append its SHA-256 to the list in the test `no_script_has_changed_since_it_was_published` below it.
3. For a change to the table `events`: its triggers reject `UPDATE` and `DELETE`: existing rows cannot be backfilled, so a new column is `NULL` or a default for every old event.

The hash test stops an edit to a published script, and `a_file_with_four_scripts_gets_the_fifth_and_keeps_its_content` in `ironstar/tests/all/kept_file.rs` runs the current list on a recorded file of an earlier version.
Nothing guards a script inserted in the middle of the list other than the same hash test failing on the shifted positions.

A program other than ironstar does the same with a list of its own: one constant with all scripts in the order they were added, the scripts of the ironstar crates it uses among them, passed whole to `bring_up_to_date` at every start.
A script that a later ironstar adds for one of its tables goes at the end of that list, after the program's own.
Nothing guards such a list unless the program copies the hash test, and the rule about `events` in step 3 holds for it too.
There is no downgrade: a script has no inverse, and the way back is a copy made before the upgrade.

## A copy while the program runs, and putting it back

Copying the file as it stands is not safe, because a transaction can be written during the copy and the write-ahead log is a second file.
`Database::copy(place)` has the database write the copy itself, with `VACUUM INTO`, as one snapshot.
It refuses a `place` that exists, by asking `exists()` at the start and renaming at the end, so a file that appears under that name in between is replaced.
`copy` writes into a directory `<place>.unfinished` with mode 0700, opens the result as a database and runs `PRAGMA integrity_check` on it, sets the file to mode 0600, calls `fsync` on it, renames it to `place` and calls `fsync` on the directory.
A file under the final name is therefore always a complete, checked copy, and only its owner can read it, which matters because it contains everything every user wrote.

The process that owns the file has to make the copy, so a command-line tool cannot do it alone.
The module `commands` is the way around: the server listens on a Unix domain socket `<file>.socket` with mode 0600, reads one JSON request of at most 16 MiB, and answers with a JSON `Result<String, String>`.
What the requests are is the program's choice; the crate only carries them.

| Function | Does |
|---|---|
| `listen`, `answer` | the server's side: bind the socket, replacing one left by a killed process, and answer each request with the function passed in |
| `ask` | the client's side: `Ok(None)` if no server listens, otherwise the server's answer |
| `copy_beside` | make a copy next to the database under `<file>.copy-<uuid>` and return its absolute path |
| `take` | move such a copy to the place the user named and `fsync`; it makes a hard link, which fails if the name is taken, so unlike `Database::copy` it has no moment in which it could replace a file |
| `remove_left_copies` | at startup, delete copies under exactly those names that a killed process left; other files are not touched |
| `is_answered` | whether a server listens at the socket; a socket that this account may not use counts as one, because its server can be running. Nothing in this repository calls it |

`ironstar copy <new file>` is built from these: it asks the running server, or opens the file itself when none runs, and then takes the copy.
The module uses Unix sockets and permissions without a fallback, so the crate builds only for Unix.

To put a copy back, stop the program, move the database file and its `-wal` file away, copy the copy to the database's path, and start the program.
The `-wal` file has to go with the old file because it holds transactions of the old database, and a database opened beside a write-ahead log takes it for its own.
The test `a_copy_that_is_put_back_is_what_it_was` does exactly this and then opens, reads and writes the restored file three times; it does not try what a `-wal` left in place does.
A directory `<place>.unfinished` that a killed copy left is removed by the next copy to the same place, and can be deleted by hand.

What a restore does not do:

- It discards every event appended after the copy was made, and nothing in the file records that this happened. The counter behind the column `id` is restored with the file, so the global positions above the copy's last one are given out again, to other events; this follows from `AUTOINCREMENT` and was not tried. A client that still holds a position or an identifier from the discarded part is not detected; the specification plans an identity of the log that changes with a restore, and the Rust has none.
- The copy holds only this file. The Lance tables of `IRONSTAR_DATA_DIR` are a second store that `ironstar copy` does not include, so a restored log can name tables that are missing or lack tables that exist.
- Sessions that were ended after the copy are live again in the restored log. [`ironstar`](../ironstar/README.md) has a command for that and the full procedure.

## Evidence

*Tested* means a check that was seen to fail on a planted fault; *Open* means a test that passes and was not.

| What must hold | Check | Evidence |
|---|---|---|
| After loss of power the file opens, passes SQLite's integrity check, and holds every command that was answered with success and at most one more | `modules/database/power-cut.nix`, described in [`modules/README.md`](../../modules/README.md#the-power-failure-test) | Tested with two planted faults, for commands that create to-do entries, on ext4 |
| A copy that was complete before the cut passes SQLite's integrity check after it | the same test, which makes one copy halfway through | Open: neither planted fault concerns the copy |
| A dropped `Writing` leaves nothing and frees its connection; a failed statement does not block the database | `what_is_not_committed_never_was`, `a_statement_that_fails_leaves_the_database_free` | Open |
| Each script runs once; a failing script undoes the whole call; a newer file is refused | `each_script_is_run_once_and_not_by_an_older_program`, `a_file_that_was_made_with_sqlx_goes_on` | Open |
| A copy made during writes is one snapshot with whole transactions, has mode 0600, and is refused when the file exists already | `a_copy_is_one_moment_of_a_database_that_is_written` | Open |
| A copy put back is what it was | `a_copy_that_is_put_back_is_what_it_was` | Open |
| A second process is refused; the commands work with and without a server; leftover copies are removed and a person's own files are kept | `the_commands_work_beside_a_server_and_without_one` in `ironstar/tests/all/one_program.rs` | Open |
| A file that `sqlite3` made is read and copied, and `sqlite3` reads the copy and the closed file | the check `sqlite` in `modules/database/sqlite.nix` | Open |

`docs/decisions.md` records that with Turso's last pre-release a copy made while the program writes could be wrong, which is why Turso is pinned to a later commit; the copy test above passes on that commit.

### The power-failure test covers this source

The test starts the program `ironstar` and sends it commands that create to-do entries, one after the other.
Its result covers ironstar's own use of this crate and no other program; a program of your own that opens a file through this crate has no such evidence until the test is adapted to it.

The result holds for one state of `crates/ironstar-database/src`, `crates/ironstar-event-store/src` and `Cargo.lock`, which [`modules/README.md`](../../modules/README.md#the-power-failure-test) identifies by three hashes, and the rule there is that a change of any of the three ends it.
Whoever changes a file under this crate's `src`, or under that of [`ironstar-event-store`](../ironstar-event-store/README.md), or lets `Cargo.lock` change, which includes a new Turso revision, has to run the test again and replace the date, the Turso version and the hashes there.
The rule is by hash and makes no exception for a comment or an unrelated package.
The test also patches this crate: it finds the line `connection.pragma_update("foreign_keys", "ON").await?;` in `src/lib.rs` by its exact text to plant the fault, so an edit to that line makes the test fail to build until the module is adjusted.
It needs an x86_64 Linux machine with KVM, and continuous integration does not run it:

```sh
nix build .#legacyPackages.x86_64-linux.power-cut
```

It does not cover a file system other than ext4, a disk that reports a flush it did not perform, commands that arrive at the same moment, or the Lance tables.
