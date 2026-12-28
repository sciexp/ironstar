# ironstar-analytics-infra

This crate is the adapter for the two things in ironstar that are not events: the rows of tables, and the analysis program that computes a new table from them.
Rows are kept as [Lance](https://github.com/lance-format/lance) tables in one folder, read with SQL through [DataFusion](https://datafusion.apache.org), and handed to the analysis program as an [Arrow IPC stream](https://arrow.apache.org/docs/format/Columnar.html#ipc-streaming-format) on its standard input.

It exists to keep two promises that the [crates page](../README.md) makes for the whole application.
A result can be traced to what it was computed from, so a table is written once under a name and never changed, and a query reads only the tables and versions that its caller names.
Anybody who may send a query can send any SQL, so a query cannot write and cannot read a file, and it is bounded in time and, for sorting, grouping and joining, in memory; [Limits](#limits) says what escapes.

The crate decides nothing about datasets, runs or people.
Which tables a query may read, when the analysis program is started, how often and for how long are decided in [`ironstar`](../ironstar/README.md), and the first half of this page describes that combined behavior, because the author of an analysis program meets only the combination.

- [Writing an analysis program](#writing-an-analysis-program) is for whoever writes one, in any language, and needs no Rust.
- [Tables and queries](#tables-and-queries) is for whoever changes this crate.

## Writing an analysis program

An analysis program is an executable file that reads one table from standard input and writes one table to standard output.
ironstar gives it no arguments, no environment and no name of the dataset, keeps what it returns as the result of one run, and records the SHA-256 of the file.
It may be started more than once for one run, so it has to be a pure function of its input; nothing enforces that.
The server is told where the file is with the setting `IRONSTAR_WORKER`, and there is one program per server: every run of the kind `compute`, on whichever dataset, goes to it.
The setting must be the absolute path of an existing file; otherwise the server logs a warning and runs without an analysis program.

Writing the program needs no Rust.
Getting a table into ironstar does: a dataset is admitted by a small Rust program that describes its columns, as the root [`README`](../../README.md) shows, so a program is of use only on tables that somebody has admitted that way.

### What the program is given

| | |
|---|---|
| Arguments | None. A run of the kind `compute` carries no parameters, so there is nothing to pass. A parameter has to be part of the program, which then has another checksum. |
| Environment | Empty. Not `PATH`, not `HOME`, not a locale, and none of the server's settings. |
| Working directory | That of the server. |
| Standard input | One Arrow IPC stream (the streaming format, not the file format called Feather), uncompressed, with one record batch that holds every row of one dataset version. |
| User and access | Those of the server. Nothing confines the program: it can read the server's files and use the network. |

The rows arrive ordered by the key of the dataset.
A column has one of three types.

| Arrow type | Missing values | Comes from |
|---|---|---|
| `uint32` | none | whole numbers |
| `float64` | null, not NaN | decimal numbers |
| `utf8` (`string` in pyarrow) | null | text |

Whether an empty field of the source file became a null or an empty text was decided by the Rust program that admitted the dataset.

Units and meanings travel as Arrow field metadata, in both directions.
Each field of the input carries what the dataset was admitted with: the key `meaning`, and the key `unit` only where the column has one.
In pyarrow that is `rows.schema.field("count").metadata`, a dictionary with the byte strings `b"unit"` and `b"meaning"` as keys.

The program cannot learn which table it was given.
The schema-level metadata of the input is empty by design, there are no arguments and no environment, so neither the name of the dataset nor its version reaches the program.
It can recognize a table only by the names, types and metadata of its columns, and a program meant for one table should check those and exit with an error on anything else.

A table may have no rows; the stream then has one batch of length zero.

A dataset version with more than 10,000 rows cannot be given to a program.
The rows are read by a query, the query refuses an answer above that number, and the run ends with "the data cannot be read" after three attempts that never start the program.
No setting raises the number, and ironstar as built offers no way around it.

### What the program must return

Standard output must hold exactly one Arrow IPC stream, and the program must exit with status 0.
The table may be split over any number of record batches.

| Requirement | Otherwise |
|---|---|
| At least one column, and no two columns with the same name | the run fails with "what the worker has brought is no table", and is not tried again |
| Every column is `uint32` without a null value, `float64` or `utf8` | the attempt fails. `int64`, `int32`, a `uint32` column that contains a null, `string_view`, `large_string`, dictionary-encoded and every other type are refused. What counts for `uint32` is the values, not whether the field is declared nullable. In `float64`, null and NaN are both accepted and kept as they are. |
| Nothing before or inside the stream on standard output | the attempt fails, because the bytes are not a stream. What follows the stream's end marker is ignored. Keep Python's `print()` off standard output; print to `sys.stderr`. |
| At most 256 MiB on standard output | the pipe is closed at that point, a program that goes on writing receives `SIGPIPE`, and what was read is not a complete stream |
| Exit status 0 | the attempt fails, whatever was written |
| Standard input read to its end | a program that exits without reading input larger than the pipe's buffer fails the attempt |

The program states what it is and what its columns mean in Arrow metadata.

| Where | Key | Kept as |
|---|---|---|
| schema | `worker` | the name the program gives itself, trimmed, at most 200 characters; shown on the page of the result as "The worker calls itself …" |
| schema | `worker_version` | its version, under the same rule; kept only if `worker` is there |
| schema | any other key | discarded |
| field | `unit` | field metadata of the stored table; shown beside the column name on the page of the result |
| field | `meaning` | field metadata of the stored table; no page shows it |
| field | any other key | field metadata of the stored table |

None of this is required, and none of it is checked.
A column without a unit leaves the key out.
A dataset is refused at admission when a column lacks a unit or a meaning ([`ironstar-run`](../ironstar-run/README.md)); a computed table is kept with whatever its program says, or with nothing, and a wrong unit or a wrong number is stored as a success.
The name and version are the program's own claim; what ironstar has seen for itself is the checksum.

The person who asked sees one of six messages, listed below, and never the reason.
For a failure of the program, of the query that reads the rows or of the table store, the reason is in the server's log, as a warning "An attempt of a run failed" with the error: the exit status and the last 2,000 bytes of standard error when the program exited with another status than 0, or the refused column and its type, such as "column n of Int64 cannot be used here", when it exited with 0.
A changed program file is logged as "The worker's file was changed while it computed"; the time limit, "no table", a missing program, a missing folder of tables, an unpublished version and a table made from other input log nothing.
Standard error of a program that exits with 0 is thrown away.

### A complete program in Python

The program adds a running total to the example table `days`, which has the columns `day` and `count`.

```python
#!/opt/analysis/venv/bin/python
"""Adds to the table `days` a running total of its column `count`."""
import sys

import pyarrow as pa
import pyarrow.compute as pc

# Standard input holds one Arrow IPC stream. Read it to its end.
rows = pa.ipc.open_stream(sys.stdin.buffer).read_all()

day = rows.schema.field("day")
count = rows.schema.field("count")

# pyarrow's own counts and sums are int64, which ironstar refuses.
# This function keeps uint32, and fails rather than overflow.
total = pc.cumulative_sum_checked(rows["count"])

meta = {"meaning": "sum of count over this day and all days before it"}
unit = (count.metadata or {}).get(b"unit")  # the key is absent for a column without a unit
if unit is not None:
    meta["unit"] = unit.decode()

schema = pa.schema(
    [
        day,  # as it came: uint32, with its "unit" and "meaning"
        pa.field("total", pa.uint32(), metadata=meta),
    ],
    metadata={"worker": "running-total", "worker_version": "1.0.0"},
)
result = pa.Table.from_arrays([rows["day"], total], schema=schema)

# Standard output gets one Arrow IPC stream, and nothing else.
with pa.ipc.new_stream(sys.stdout.buffer, schema) as writer:
    writer.write_table(result)
```

The first line matters most.
The file is started directly, so it needs the execute permission and an interpreter line, and because the environment is empty that line names the interpreter by its full path.
`#!/usr/bin/env python3` searches only the system's default path, and a Python found there seldom has pyarrow.
The interpreter of a virtual environment finds the packages installed in that environment without any variable, so a virtual environment that contains pyarrow, as above, is enough.
A program that needs a variable sets it itself; the shell scripts in the tests of this crate begin with `PATH='…'` for that reason.

An uncaught exception ends Python with status 1 and a traceback on standard error, which is what a failure should look like.
Do not catch an error and exit with 0.
A result that pyarrow computed as `int64`, such as a count, is cast before it is written: `pc.cast(n, pa.uint32())`.

This program ran under ironstar with pyarrow 27.0.0 on macOS, with the interpreter line of that machine, and its table was kept; the three lines that tolerate a missing unit were added after that run.
A table with a text and a decimal column was tried the same way: text arrives as `utf8` with its nulls and its `meaning`, and is kept when it is returned as `utf8`.

Other libraries:

- polars (tried with 2.2.0) reads the input. Its text columns are written as `string_view` by default and `large_string` with `compat_level=CompatLevel.oldest()`, both refused, and its whole numbers are `int64` unless cast to `UInt32`; a polars table of `float64` columns alone was kept. Write a result that has a text column with pyarrow, with the type `string`.
- R was not tried. Its `arrow` package reads and writes the streaming format; R's integers are `int32`, which is refused, so a whole-number column has to be cast to `uint32`.

To try a program without the server, write an input stream with pyarrow, run the program the way ironstar does, and look at the types of what comes back:

```python
# make_input.py: a stream shaped like the table `days`
import sys, pyarrow as pa
f = lambda name, unit, meaning: pa.field(name, pa.uint32(), nullable=False, metadata={"unit": unit, "meaning": meaning})
schema = pa.schema([f("day", "day of the month", "the day that was counted on"), f("count", "things", "how many there were")])
table = pa.table([pa.array([1, 2, 3], pa.uint32()), pa.array([100, 200, 300], pa.uint32())], schema=schema)
with pa.ipc.new_stream(sys.stdout.buffer, schema) as writer:
    writer.write_table(table)
```

```sh
python make_input.py | env -i /full/path/to/program > out.arrows; echo "exit $?"
python -c 'import sys, pyarrow as pa; print(pa.ipc.open_stream(open(sys.argv[1], "rb")).read_all().schema)' out.arrows
```

`env -i` empties the environment as ironstar does.
Every type in the printed schema must be `uint32`, `double` or `string`.

### When the program is started, and how a run ends

A person requests a run of the kind `compute` on one dataset version (`POST /runs/api`, a route that needs the right `compute`; see [`ironstar`](../ironstar/README.md)).
One attempt then goes through these steps, all within 15 minutes.

1. The rows of the dataset version are read, which itself may take at most 60 seconds.
2. The SHA-256 of the program file is computed.
3. The program is started, its input is written and its two outputs are read at the same time, and its exit is awaited.
4. The SHA-256 is computed again. If the file changed while the program ran, the attempt fails.
5. The output is checked, written as the table `run-{id}` in the folder of tables, and read back.

When the 15 minutes pass, the attempt is abandoned and the program is killed.
Only the process that ironstar started is killed; processes that the program started itself go on.
A request to cancel the run does not interrupt an attempt: it takes effect before the next one, and a table that an attempt made still counts.

A run makes at most three attempts, one after the other.

| The run ends as failed with | When | Tried again |
|---|---|---|
| "it took too long" (`TooSlow`) | an attempt passed 15 minutes | yes |
| "the data cannot be read" (`Unreadable`) | no folder of tables, the dataset version is not published, its table is gone or is not the one that was published, or it has more than 10,000 rows | yes |
| "the worker has failed" (`WorkerFailed`) | the program could not be started (no execute permission, a wrong interpreter line), exited with another status than 0, wrote something that is not a stream of the three types, or its file changed meanwhile; the server's log says which | yes |
| "what the worker has brought is no table" (`NoTable`) | no column, or two columns of one name | no |
| "no worker is configured" (`NoWorker`) | the server was started again without `IRONSTAR_WORKER`, or with a path that is not an existing file | no |
| "the result could not be kept" (`NotKept`) | the table could not be written, or a table `run-{id}` exists that was made from other input | yes |

An attempt of the same run is repeated with the same input, so a program that fails for a reason in the data fails three times.
The file is read anew for every attempt, so a replaced program is used from the next attempt on without a restart.

The program can run more than once for one run, and two copies can run at the same time.
If the server is killed during an attempt, the program goes on computing, its next write to standard output fails because nobody reads the pipe any more, and its output is lost; the next server starts the program again for that run ([One run through a kill of the server](../README.md#one-run-through-a-kill-of-the-server)).
A program that writes files or calls a service has to make that safe to repeat by itself, and it is not told the id of its run.

### What is kept of the result

The table `run-{id}` holds the columns as the program returned them.
Its schema metadata says which dataset version and which question it was made from (`made_from`) and by which program (`made_by`: the checksum, and the name and version if given).
There is no second output: a plot is drawn afterwards from the table.

The checksum covers the one file that was started.
For a script that is the script, and not the interpreter, the packages it imports or any file it reads.
ironstar keeps the checksum and not the file, so keep the script and a record of its environment yourself.

The page `/runs/{id}` shows at most 100 rows of the table, in no promised order.
The SQL endpoint cannot read a computed table: it is given only the newest published version of each dataset.
ironstar never changes or deletes the table, and it stores no checksum of the rows, so it would not notice a table that somebody replaced in the folder by one with the same metadata.

## Tables and queries

Lance, DataFusion and Arrow types appear in no public signature; what goes in and out are the types of this crate, named here with their established terms.

| Identifier | Established term |
|---|---|
| `Worker`, `Worker::work` | the analysis program as a child process; one invocation of it |
| `Brought` | what one invocation returned: the schema metadata of its output and its columns |
| `worker::stream` | serialization of columns to one Arrow IPC stream |
| `Tables` | the Lance directory namespace of one folder, with a DataFusion runtime that all its queries share |
| `Tables::create`, `Tables::keep` | create a table, failing if the name exists; create it, or leave the one that exists |
| `Tables::find`, `Found` | look up a table; its current Lance version with its schema metadata and field metadata |
| `Tables::holds` | compare one version of a table with given columns, value by value |
| `Tables::only`, `Readable`, `Named` | restrict a query session to named tables at pinned versions; that session; one such table with a predicate on its schema metadata |
| `Readable::count`, `rows`, `columns` | run one read-only SQL statement and return the number of rows, the rows as JSON values, or the rows as columns |
| `Limits` | the resource limits of queries: wall-clock time, memory pool, rows returned |
| `NewColumn`, `Values` | one column with its field metadata; its values in one of three types |
| `Stored`, `Take` | the trait by which a row type says how each column is taken from a row |
| `about` (a field of several types) | Arrow metadata: on a schema for the table as a whole, on a field for one column |

The source and the pages of the program call the analysis program "the worker".

### What is immutable, and by which means

`Tables` has no operation that changes a table: there is `create`, `keep`, `find`, `holds` and the queries, and nothing that appends, updates or deletes.
`create` writes the Lance dataset into a folder `.unfinished-{uuid}` and renames it to `{name}.lance`.
The rename fails if the name is taken, so of two writers of one name the first stays and the other gets an error from `create`, or silence from `keep`; Lance alone would have made the second writer's rows version 2 of the same table.
A name is lowercase ASCII letters, digits, `_` and `-` (`Tables::is_a_name`), which also keeps it inside the folder.

Immutability therefore rests on three things, and only the third is enforced when a table is read.

- This crate offers no write to an existing table.
- A caller pins the Lance version: `Named::version` is the version a query reads, whatever versions were added later.
- A caller can attach a predicate to the schema metadata (`Named::is_meant`), which `NamedTables::table` evaluates every time the table is opened. `ironstar` uses it to require that a table carries the description stored in the event by which it was published.

Lance itself permits new versions, and the folder is an ordinary directory.
A table replaced by hand is refused when its description differs or when it lacks the pinned version.
One with the same description and the same version number and other rows is served without notice: nothing stores a checksum of the rows.
`Tables::holds` compares rows, and `ironstar` calls it only when a dataset is admitted again.

A process killed during `create` leaves its `.unfinished-…` folder behind.
The folder is removed when the `Unfinished` value is dropped, which a kill prevents, and nothing removes leftovers at the next start.
They are not listed as tables.

`Tables::open` requires that the folder exists and writes nothing into it; the namespace's own manifest is switched off for that reason.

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

### Evidence

Everything here is Open in the sense of the [crates page](../README.md#how-the-rust-is-held-to-the-specification): the tests pass, and none was seen to fail on a planted fault.
They run against real Lance tables in a temporary folder and real child processes.
`a_query_ends_at_a_limit` covers all three limits.
The power-failure test described in [`modules/README.md`](../../modules/README.md#the-power-failure-test) did not cover Lance tables, and `ironstar copy` does not include them.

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
