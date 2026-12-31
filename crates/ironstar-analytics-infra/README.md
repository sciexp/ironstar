# ironstar-analytics-infra

This crate is the adapter for the two things in ironstar that are not events: the rows of tables, and the analysis program that computes a new table from them.
Rows are kept as [Lance](https://github.com/lance-format/lance) tables in one folder, read with SQL through [DataFusion](https://datafusion.apache.org), and handed to the analysis program as an [Arrow IPC stream](https://arrow.apache.org/docs/format/Columnar.html#ipc-streaming-format) on its standard input.

It exists to keep two promises that the [crates README](../README.md) makes for the whole application.
A result can be traced to what it was computed from, so a table is written once under a name and never changed, and a query reads only the tables and versions that its caller names.
Anybody who may send a query can send any SQL, so a query cannot write and cannot read a file, and it is bounded in time and, for sorting, grouping and joining, in memory; [Limits](#limits) says what escapes.

The crate decides nothing about datasets, runs or people.
Which tables a query may read, when the analysis program is started, how often and for how long are decided in [`ironstar`](../ironstar/README.md).

## The analysis program

[Analysis programs](../../docs/guides/analysis-programs.md) is the guide for whoever writes one: what it reads and returns, a complete one in Python, how a run treats failure, and what is kept of the result.
Three things concern whoever changes this crate:

- At the time limit only the process that ironstar started is killed; processes that the program started itself go on.
- Standard error of a program that exits with 0 is discarded. With another status its last 2,000 bytes are in the server's log.
- The SQL endpoint cannot read a computed table: it is given only the newest published version of each dataset.

## Tables and queries

Lance, DataFusion and Arrow types appear in no public signature; what goes in and out are the types of this crate, named here with their established terms.

| Identifier | Established term |
|---|---|
| `Worker`, `Worker::work` | the analysis program as a child process; one invocation of it |
| `Brought` | what one invocation returned: the schema metadata of its output and its columns |
| `worker::stream` | serialization of columns to one Arrow IPC stream |
| `Tables` | the Lance directory catalog of one folder, with a DataFusion runtime that all its queries share |
| `Tables::create`, `Tables::keep` | create a table, failing if the name exists; create it, or leave the one that exists |
| `Tables::place` | the folder in which a table lies, to be told to a person |
| `Tables::find`, `Found` | look up a table; its current Lance version with its schema metadata and field metadata |
| `Tables::holds` | compare one version of a table with given columns, value by value |
| `Tables::only`, `Readable`, `Named` | restrict a query session to named tables at pinned versions; that session; one such table with a predicate on its schema metadata |
| `Readable::count`, `rows`, `columns` | run one read-only SQL statement and return the number of rows, the rows as JSON values, or the rows as columns |
| `Limits` | the resource limits of queries: wall-clock time, memory pool, rows returned |
| `NewColumn`, `Values` | one column with its field metadata; its values in one of three types |
| `Stored`, `Take` | the trait by which a row type says how each column is taken from a row |
| `about` (a field of several types) | Arrow metadata: on a schema for the table as a whole, on a field for one column |

The source and the pages of the program call the analysis program "the worker".

### Immutability

`Tables` has no operation that changes a table: there is `create`, `keep`, `find`, `holds`, `put_aside` and the queries, and nothing that appends, updates or deletes.
`create` writes the Lance dataset into a folder of its own, `{uuid}_{name}`, and then registers the name in the catalog, which is one commit to the table `__manifest`.
The commit fails if the name is taken, so of two writers of one name one gets it, and the other gets an error from `create`, or silence from `keep`; its files are removed.
`put_aside` renames the folder of a table to `<folder>.<uuid>.aside`, one rename; the name stays on the list without a folder, and `create` takes such a name again. Whether a table may be moved is for the caller to know.
A name is lowercase ASCII letters, digits, `_` and `-` (`Tables::is_a_name`), which also keeps it inside the folder.

Immutability therefore rests on three things, and only the third is enforced when a table is read.

- This crate offers no write to an existing table.
- A caller pins the Lance version: `Named::version` is the version a query reads, whatever versions were added later.
- A caller can attach a predicate to the schema metadata (`Named::is_meant`), which `NamedTables::table` evaluates every time the table is opened. `ironstar` uses it to require that a table carries the description stored in the event by which it was published.

Lance itself permits new versions, and the folder is an ordinary directory.
A table replaced by hand is refused when its description differs or when it lacks the pinned version.
One with the same description and the same version number and other rows is served without notice: nothing stores a checksum of the rows.
`Tables::holds` compares rows, and `ironstar` calls it only when a dataset is admitted again.

A process killed during `create` can leave a folder that no name leads to.
It is no table: nothing lists it and no query reads it, and creating the table again writes a new folder.
Nothing removes such a folder, because another process could still be writing it.

### The catalog

The folder is a [Lance directory catalog](https://lance.org/format/catalog/dir/) of version 2 without its compatibility mode: the table `__manifest` in it holds one row for each table, with its name and its folder, and the folders themselves are never searched for tables.
It is created with the first table.

`Tables::open` requires that the folder exists.
It writes into it in one case: ironstar versions before this catalog kept each table in a folder `{name}.lance` and no list, and `carry_over` registers those that are not on the list, where they lie.
It registers one name at a time and leaves out what is there, so a start that was cut off is made good by the next one.
Where a name is on the list already, the listed folder stays, and the log warns if a newer ironstar made it.
An older ironstar does not read the list: it sees the tables it made itself and none that was made since.

Every new name rewrites `__manifest`, and Lance keeps each earlier version of it.
At every hundredth version `create` removes all but the last twenty.

A name whose folder was removed by hand is still on the list; `find` answers that there is no table, and `create` may give the name again.

### What a query may do

`Readable::count`, `rows` and `columns` each take one SQL string.
For every call, `Readable::ask` builds a new DataFusion session whose only catalog is `ironstar` with the only schema `data`, registered as the default, so a table is written `days` or `data.days`.
The schema is a `SchemaProvider` of this crate, `NamedTables`, that knows exactly the names the caller gave and opens each at its pinned version.
No other table and no other version in the folder can be named.

The statement is planned with `SQLOptions` that allow no DDL, no DML and no other statement.
The test `a_query_reads_the_folder_and_changes_nothing` sends `COPY … TO`, `CREATE EXTERNAL TABLE`, `SET`, a `SELECT` from a file path, `INSERT`, `DELETE`, `UPDATE`, `DROP TABLE`, `CREATE TABLE AS` and two statements in one string, requires an error for each, and compares the list of files before and after.

Every built-in function of DataFusion remains available, `generate_series` and `repeat` among them.
That is why the limits matter.

Who may send a query, and which tables are named, is the caller's business.
In `ironstar` the event log names them: for the SQL endpoint the newest published version of each dataset under the dataset's name, for a run the one version it was requested on.
A run's own table is the exception; it is taken as the folder has it, and has to state in its metadata what it was made from.

`rows` converts values to JSON: booleans and numbers as such, `uint64` and everything else as text.
`columns` returns only the three types of `Values` and fails on any other.

### Limits

`Limits::default()` is what `ironstar` uses, and no setting changes it.

| Limit | Default | Applies to | Mechanism |
|---|---|---|---|
| `time` | 60 s | one call of `count`, `rows` or `columns` | The query runs as a task on a runtime of its own (`QUERIES`, four threads). The caller stops waiting at the limit and the task is aborted. |
| `memory` | 1 GiB | all queries of one `Tables` together | DataFusion's memory pool, with spilling to disk switched off: what does not fit is refused. |
| `rows` | 10,000 | the answer of `rows` and `columns` | Counted batch by batch; the query fails when the count passes the limit. `count` has no such limit. |

What the limits do not cover:

- **A single large value.** The memory pool accounts for what sorting, grouping and joining hold. One call of a function on one value is not counted, so `select repeat('x', 1000000000)` takes the memory it needs.
- **A call that does not yield.** An aborted task stops at its next await point, which lies between two batches. One function call on one value has none. The caller gets its error after 60 seconds, and the computation goes on and holds one of the four query threads until it returns. It follows that four such queries occupy all four threads and every later query waits out its own 60 seconds; this was not tried.
- **The analysis program.** Its limits are the 256 MiB per output in `worker.rs` and the 15 minutes in `ironstar`. Its memory and its processor time are not limited.
- **`Tables::holds`, `create` and `find`.** They read and write outside the query runtime, without a time limit.
- **Disk.** Nothing limits the size or the number of tables.

The query threads have a stack of 512 MiB each, because DataFusion walks an expression recursively and a query of the longest accepted length overflows the usual stack, which would end the whole process.
`the_longest_queries_leave_the_program_alive` sends such queries.
A panic inside a query ends that query only (`a_fault_in_a_query_ends_only_that_query`).

### The child process

`Worker::work` starts the program with `env_clear` and three pipes, and drives all three at once, so a program that writes before it has read everything does not deadlock with the server.
The child is created with `kill_on_drop`: dropping the future of `work` kills it, and that is the only way a caller stops it; the timeout in `ironstar` works by dropping.
The constants `MOST` (256 MiB, for standard output and for standard error) and `SAID` (2,000 bytes of standard error kept) are in `worker.rs`.
`to_rows` and `from_rows` in `tables.rs` are the two directions between `NewColumn` and an Arrow record batch, used for the stream and for tables alike.

### Tests

Everything here is Open in the sense of the [crates README](../README.md#conformance-to-the-specification): the tests pass, and none was seen to fail on a planted fault, except the one on loss of power below.
They run against real Lance tables in a temporary folder and real child processes.
`a_query_ends_at_a_limit` covers all three limits.
When `create`, `keep` or `flush` has answered, the table is on disk with its rows and its name, so it survives a loss of power.
Lance flushes nothing on a local disk by itself, so `tables.rs` sets its option `local_fsync` in one function, `waiting`, which `write` (new tables), `list_of` (the catalog) and `opened` (existing tables) use; `clippy.toml` refuses the functions of Lance that would write without it.
`create` then flushes the directories of the new versions once more, because Lance does flush them, but when that fails after the new version has got its name, it finds the version and reports success.
`flush` is for a table that was found and not made: a caller calls it before it records the table anywhere.
Tested is that ironstar asks for it: `a_table_that_the_disk_does_not_take_is_not_made` was seen to fail when the option was left out for new tables, when it was left out for the catalog, and when `create` did not flush the directories again.
That the rows are there after a loss of power is Tested, for published dataset versions on ext4, by the power-failure test described in [`modules/README.md`](../../modules/README.md#the-power-failure-test), which lost rows when the option was left out for the tables or for the catalog.
`ironstar copy` does not include the tables.

### Making a change

| What changes | Where | Also |
|---|---|---|
| A limit of queries | `Limits::default` in `tables.rs` | `a_query_ends_at_a_limit`. The 10,000 rows are also the largest dataset an analysis program can be given; raising one raises the other. |
| The size an analysis program may return, the kept tail of standard error | `MOST`, `SAID` in `worker.rs` | `a_program_that_fails_brings_nothing` |
| The time of an attempt, the number of attempts, which failures are tried again | `Question::limit` and `FirstPlan` in `ironstar/src/application/runs.rs` | not this crate |
| A further column type | `Values`, `Take`, `to_rows`, `from_rows` here; `fits` in `ironstar/src/application/data.rs`; `Kind` in `ironstar-run` | Tables written before stay as they are. |
| What SQL is allowed | `SQLOptions` in `Readable::ask` | Add the statement to `a_query_reads_the_folder_and_changes_nothing`. |
| The metadata keys a program is asked for | `Says::from` in `ironstar/src/application/runs.rs` | not this crate |

Nothing guards these:

- the protocol of the analysis program as a whole. No test runs a program written in Python or R, and the stream is described only by the code that writes it.
- a new built-in function of a later DataFusion that reads a file or the network. The test names statements, not functions.
- agreement between `to_rows` and `from_rows`. A type added to one and not the other compiles; `rows_go_out_and_come_back_as_they_were` covers two of the three types.
- `NamedTables`. It replaces the connector `lance-namespace-datafusion`, whose version 15.0.0 blocks forever when a cached table has a new version; the comment on `NamedTables` says when it can go.

[`../../docs/decisions.md`](../../docs/decisions.md) says why Lance and DataFusion were chosen.
