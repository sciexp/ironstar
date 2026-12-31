# Analysis programs

An analysis program is an executable that you write: it reads one table from standard input and writes one table to standard output, both as an [Arrow IPC stream](https://arrow.apache.org/docs/format/Columnar.html#ipc-streaming-format).
A run passes it every row of one dataset version, retries it on failure, restarts it after the server was stopped or killed, and stores its output as a new table together with the dataset version it was computed from and the SHA-256 of the program file.

The program can be written in any language with an Arrow library; no Rust is needed.
This guide writes one in Python, tests it without the server, runs it on the example dataset `days`, ingested in [Loading data](loading-data.md#loading-the-example-table), and reads the result back in Python.
The user interface and the source code call the analysis program "the worker".

## A complete program

It computes a running total for `days`, which has the columns `day` and `count`.
Create a directory for it in the root of the clone:

```sh
mkdir analysis && cd analysis
python3 -m venv venv
venv/bin/pip install pyarrow pylance
echo "#!$PWD/venv/bin/python"
```

The last command prints the shebang line (interpreter line) for the program.
ironstar executes the file directly and with an empty environment, so the shebang line gives the full path of the virtual environment's interpreter; with `#!/usr/bin/env python3`, pyarrow is not found.

Save this as `running_total.py`, with your own shebang line, and make it executable with `chmod +x running_total.py`.

```python
#!/home/you/analysis/venv/bin/python
"""Adds to the table `days` a running total of its column `count`."""
import sys

import pyarrow as pa
import pyarrow.compute as pc

# Standard input holds one Arrow IPC stream. Read it to its end.
rows = pa.ipc.open_stream(sys.stdin.buffer).read_all()

# The program is not told which table it gets, so it checks the columns it needs.
expected = {"day": pa.uint32(), "count": pa.uint32()}
found = {field.name: field.type for field in rows.schema}
if found != expected:
    sys.exit(f"expected the columns {expected}, got {found}")

day = rows.schema.field("day")
count = rows.schema.field("count")

# pyarrow's sums and counts are int64 by default, which ironstar refuses.
# cumulative_sum_checked keeps uint32 and fails rather than overflow.
total = pc.cumulative_sum_checked(rows["count"])

meaning = {"meaning": "sum of count over this day and all days before it"}
unit = (count.metadata or {}).get(b"unit")  # absent for a column without a unit
if unit is not None:
    meaning["unit"] = unit.decode()

schema = pa.schema(
    [
        day,  # as it came: uint32, with its unit and meaning
        pa.field("total", pa.uint32(), metadata=meaning),
    ],
    metadata={"worker": "running-total", "worker_version": "1.0.0"},
)
result = pa.Table.from_arrays([rows["day"], total], schema=schema)

# Standard output gets one Arrow IPC stream, and nothing else.
with pa.ipc.new_stream(sys.stdout.buffer, schema) as writer:
    writer.write_table(result)
```

## Try it without the server

`make_input.py` writes a stream with the same schema as `days`:

```python
"""Writes to standard output a stream shaped like the table `days`."""
import sys

import pyarrow as pa


def column(name, unit, meaning):
    return pa.field(name, pa.uint32(), nullable=False, metadata={"unit": unit, "meaning": meaning})


schema = pa.schema(
    [
        column("day", "day of the month", "the day that was counted on"),
        column("count", "things", "how many there were"),
    ]
)
table = pa.table(
    [pa.array([1, 2, 3], pa.uint32()), pa.array([100, 200, 300], pa.uint32())],
    schema=schema,
)
with pa.ipc.new_stream(sys.stdout.buffer, schema) as writer:
    writer.write_table(table)
```

Run the program as ironstar does, with `env -i` for the empty environment, and print its output:

```sh
venv/bin/python make_input.py | env -i ./running_total.py > out.arrows; echo "exit $?"
venv/bin/python -c 'import sys, pyarrow as pa; t = pa.ipc.open_stream(open(sys.argv[1], "rb")).read_all(); print(t.schema); print(t.to_pydict())' out.arrows
```

```
exit 0
day: uint32 not null
  -- field metadata --
  unit: 'day of the month'
  meaning: 'the day that was counted on'
total: uint32
  -- field metadata --
  meaning: 'sum of count over this day and all days before it'
  unit: 'things'
-- schema metadata --
worker: 'running-total'
worker_version: '1.0.0'
{'day': [1, 2, 3], 'total': [100, 300, 600]}
```

The test passes if the exit status is 0 and every type in the schema is `uint32`, `double` or `string`.

## Run it under ironstar

In the root of the clone, set `IRONSTAR_WORKER` to the full path of the program, and start the server:

```sh
export IRONSTAR_DATA_DIR=data/tables
IRONSTAR_WORKER=$PWD/analysis/running_total.py just rust serve
```

<http://127.0.0.1:3000/runs> now has a second form, **Give the same data to the worker**.
Choose `days, version 1` in the first form and press **Compute**.
The run appears as `days, version 1 computed by the worker`, followed by `a table with 3 rows` and the link **Look at it** when it has finished.

The linked page, `/runs/<id>`, shows the table with the unit next to each column name, `day (day of the month)` and `total (things)`, the line "The worker calls itself running-total, version 1.0.0.", and the SHA-256 of `running_total.py`.

A server has one analysis program, and a run passes it no parameters: parameters are hard-coded in the program, so changing one changes its checksum.

## Read the result in Python

The result is the Lance table `run-<id>`, where `<id>` is the last segment of the page's URL.
The table `__manifest` in the directory of tables records the subdirectory of each table.

```python
import lance

folder = "data/tables"
names = lance.dataset(f"{folder}/__manifest")
[row] = names.to_table(filter="object_id = 'run-<id>'").to_pylist()
table = lance.dataset(f"{folder}/{row['location']}").to_table()
print(table.to_pydict())      # {'day': [1, 2, 3], 'total': [100, 300, 600]}
print(table.schema.metadata)  # made_from and made_by
```

The columns are stored as the program returned them, with their field metadata.
The schema metadata has two keys, both with JSON values: `made_from` contains the dataset and its version, and `made_by` contains the checksum of the program file and the name and version that the program reported.
Ingested tables open the same way; version 1 of `days` has the name `days-1`.

ironstar never changes or deletes the table.
The checksum covers only the executed file: for a script that is the script, without the interpreter and the packages it imports.
ironstar stores the checksum but not the file, so put the script and a record of its environment under version control.

## Input and environment

| | |
|---|---|
| Standard input | One uncompressed Arrow IPC stream (the streaming format, not the file format) with one record batch that contains every row of the dataset version, ordered by its key. An empty table is one batch of length zero. |
| Arguments | None. |
| Environment | Empty: no `PATH`, no `HOME`, no locale. A program that needs a variable must set it itself. |
| Working directory, user, access | Those of the server. The program is not sandboxed: it can read the server's files and use the network. |

Each input column has one of three Arrow types.

| Arrow type | Missing values | Source column |
|---|---|---|
| `uint32` | none | a number ingested as an integer (`Take::Whole`) |
| `float64` | null; a NaN that the dataset's parser did not convert remains NaN | a number ingested as a decimal (`Take::Decimal`) |
| `utf8` (`string` in pyarrow) | null | text |

Units and meanings are passed as Arrow field metadata.
Each field has the key `meaning`, and the key `unit` if the column has one, exactly as stated when the dataset was ingested.
In pyarrow, `rows.schema.field("count").metadata` is `{b"unit": b"things", b"meaning": b"how many there were"}`.

The schema-level metadata of the input is empty, so the program receives neither the name of the dataset nor its version.
It must identify its table by the names, types and metadata of the columns, and exit with an error on any other input, as the program above does.

A dataset version of more than 10,000 rows cannot be passed to a program: the run fails with "the data cannot be read".

## Output requirements

The program must exit with status 0 and write exactly one Arrow IPC stream to standard output, in any number of record batches.

| Requirement | If violated |
|---|---|
| At least one column, and unique column names | the run fails with "what the worker has brought is no table", without a retry |
| Every column is `uint32` without a null, `float64`, or `utf8` | the attempt fails. `int32`, `int64`, `large_string`, `string_view`, dictionary-encoded and all other types are rejected. In `float64`, null and NaN are both stored unchanged. |
| Nothing on standard output before the stream | the attempt fails. Print diagnostics to standard error: `print(..., file=sys.stderr)`. |
| At most 256 MiB of output | the pipe is closed and the attempt fails |
| Standard input read to end of file (EOF) | if the program exits before it has read a large input to EOF, the attempt fails |

If a library computes in another type, cast before writing: `pc.cast(n, pa.uint32())` in pyarrow.
By default, polars writes text as `string_view` and integers as `int64`; cast integers to `UInt32`, and write a result that has a text column with pyarrow.

The program describes itself and its columns in the Arrow metadata of its output.
ironstar stores all of it unchecked: the name and version are self-reported by the program, whereas ironstar computes the checksum itself.

| Where | Key | Effect |
|---|---|---|
| schema | `worker` | the program's name, at most 200 characters, shown on the result page |
| schema | `worker_version` | its version, at most 200 characters, stored only if `worker` is present |
| field | `unit` | stored with the column and shown next to its name |
| field | `meaning` | stored with the column |
| field | any other key | stored with the column |

## Failure and restart

One attempt reads the rows, computes the SHA-256 of the program file, starts the program, computes the checksum again, and stores the output.
An attempt has a timeout of 15 minutes, after which the program is killed.
A run makes at most three attempts, and the program file is read again for each, so a corrected program is used from the next attempt on.

| Error message of the failed run | Cause | Retried |
|---|---|---|
| "the worker has failed" | the program could not be started, exited with a nonzero status, returned something that is not a stream of the three types, or its file changed while it ran | yes |
| "it took too long" | an attempt exceeded the timeout of 15 minutes | yes |
| "the data cannot be read" | the table is missing or has more than 10,000 rows | yes |
| "the result could not be kept" | the table could not be written | yes |
| "what the worker has brought is no table" | no columns, or duplicate column names | no |
| "no worker is configured" | the server was started without a valid `IRONSTAR_WORKER` | no |

The page shows only this message.
If a program failed, the cause is in the server's log, as the warning "An attempt of a run failed" with the exit status and the last 2,000 bytes of the program's standard error, or with the rejected column and its type, such as "column n has the unsupported type Int64".
Therefore let an uncaught exception terminate the program: Python exits with status 1 and a traceback on standard error.
Never catch an error and exit with 0; a wrong number returned with status 0 is stored as a success.

Execution is at least once.
If the server is stopped or killed during an attempt, the next server process restarts that attempt from the beginning; after a kill, the interrupted process of the program may still be running at the same time as the new one.
An interrupted attempt does not count toward the limit of three. Kills have a separate limit: after the tenth kill during one attempt, the run fails with "it could not be carried on; ask for it again".
The program should therefore be a pure function of its input.
If it has side effects, such as writing files or calling a service, it must make them idempotent itself, and it does not receive the ID of its run.

**Stop** on the runs page cancels a run before its next attempt; it does not interrupt a running attempt, and if that attempt produces a table, the run still finishes with it as its result.

## Julia and other languages

The interface is the Arrow IPC stream and nothing else, so the Python program above translates line by line: read one stream from standard input to EOF, compute, write one stream to standard output, exit with 0.
Languages differ in their default types.
In Julia with Arrow.jl, `Arrow.Table(stdin)` reads the input and `Arrow.write(stdout, result)` writes the streaming format; `Int` is `Int64` there, so an integer column must be converted to `UInt32` before it is written, and `Union{Missing, Float64}` and `String` map to nullable `float64` and `utf8`.
`Arrow.getmetadata` returns the unit and meaning of an input column, and the keywords `metadata` and `colmetadata` of `Arrow.write` set those of the output.
In R, the arrow package's integers are `int32` and need the same cast.
The executable that `IRONSTAR_WORKER` names can be a script with a shebang line or a compiled binary; if a script needs `JULIA_PROJECT` or `PATH`, set the variable in a small shell wrapper, and the recorded checksum is then that of the wrapper.
Only the Python program on this page was run under ironstar; test a program in another language with the two commands under [Try it without the server](#try-it-without-the-server) before you use it in a run.

## Next steps

- [Loading data](loading-data.md): ingest the dataset that your program analyzes.
- [Settings and limits](../running/settings-and-limits.md#tables-analysis-programs-and-sql): the setting and the limits on an installed server, where at most five attempts run concurrently.
- [`crates/README.md`](../../crates/README.md#crash-recovery): one run traced through a kill of the server, event by event.
