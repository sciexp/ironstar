# Analysis programs

An analysis program is an executable file of yours that reads one table from standard input and writes one table to standard output, both as an [Arrow IPC stream](https://arrow.apache.org/docs/format/Columnar.html#ipc-streaming-format).
A run passes it every row of one dataset version, retries it when it fails, starts it again after the server was stopped or killed, and stores what it returns as a new table together with the dataset version it was computed from and the SHA-256 of the program file.

The program can be written in any language with an Arrow library and needs no Rust.
This guide writes one in Python, tests it without the server, runs it on the example table `days`, admitted in [Loading a table](loading-a-table.md#loading-the-example-table), and reads the result back in Python.
The pages and the source call the analysis program "the worker".

## A complete program

It adds a running total to `days`, which has the columns `day` and `count`.
Make its folder in the root of the clone:

```sh
mkdir analysis && cd analysis
python3 -m venv venv
venv/bin/pip install pyarrow pylance
echo "#!$PWD/venv/bin/python"
```

The last command prints the first line for the program.
ironstar starts the file directly and with an empty environment, so that line names the interpreter of the virtual environment by its full path; `#!/usr/bin/env python3` does not find pyarrow.

Save this as `running_total.py`, with your own first line, and make it executable with `chmod +x running_total.py`.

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

`make_input.py` writes a stream shaped like `days`:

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

Run the program the way ironstar does, with `env -i` for the empty environment, and print what came back:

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

A program passes when the exit status is 0 and every type in the schema is `uint32`, `double` or `string`.

## Run it under ironstar

Back in the clone, name the program in the setting `IRONSTAR_WORKER`, as a full path, and start the server:

```sh
export IRONSTAR_DATA_DIR=data/tables
IRONSTAR_WORKER=$PWD/analysis/running_total.py just rust serve
```

<http://127.0.0.1:3000/runs> now has a second form, **Give the same data to the worker**.
Choose `days, version 1` in the first form and press **Compute**.
The run appears as `days, version 1 computed by the worker`, then `a table with 3 rows` and the link **Look at it**.

The page behind the link, `/runs/<id>`, shows the table with the unit beside each column name, `day (day of the month)` and `total (things)`, the line "The worker calls itself running-total, version 1.0.0.", and the SHA-256 of `running_total.py`.

A server has one analysis program, and a run passes it no parameters: a parameter is part of the program, which then has another checksum.

## Read the result in Python

The result is the Lance table `run-<id>`, where `<id>` is the last part of the page's address.
The table `__manifest` in the folder of tables says in which subfolder each table lies.

```python
import lance

folder = "data/tables"
names = lance.dataset(f"{folder}/__manifest")
[row] = names.to_table(filter="object_id = 'run-<id>'").to_pylist()
table = lance.dataset(f"{folder}/{row['location']}").to_table()
print(table.to_pydict())      # {'day': [1, 2, 3], 'total': [100, 300, 600]}
print(table.schema.metadata)  # made_from and made_by
```

The columns are as the program returned them, with their field metadata.
The schema metadata holds two keys, both JSON: `made_from` names the dataset and its version, and `made_by` holds the checksum of the program file with the name and version the program gave itself.
Admitted tables open the same way; version 1 of `days` has the name `days-1`.

ironstar never changes or deletes the table.
The checksum covers the one file that was started: for a script that is the script, without the interpreter and the packages it imports.
ironstar keeps the checksum and not the file, so keep the script and a record of its environment under version control.

## Input and environment

| | |
|---|---|
| Standard input | One uncompressed Arrow IPC stream (the streaming format, not the file format) with one record batch that holds every row of the dataset version, ordered by its key. A table without rows is one batch of length zero. |
| Arguments | None. |
| Environment | Empty: no `PATH`, no `HOME`, no locale. A program that needs a variable sets it itself. |
| Working directory, user, access | Those of the server. Nothing confines the program: it reads the server's files and uses the network. |

A column arrives as one of three Arrow types.

| Arrow type | Missing values | Comes from |
|---|---|---|
| `uint32` | none | a number admitted as a whole number |
| `float64` | null; a NaN that the parser of the dataset let through arrives as NaN | a number admitted as a decimal |
| `utf8` (`string` in pyarrow) | null | text |

Units and meanings travel as Arrow field metadata.
Each field carries the key `meaning`, and the key `unit` where the column has one, exactly as the table was admitted.
In pyarrow, `rows.schema.field("count").metadata` is `{b"unit": b"things", b"meaning": b"how many there were"}`.

The schema-level metadata of the input is empty, so neither the name of the dataset nor its version reaches the program.
It recognizes its table by the names, types and metadata of the columns, and exits with an error on anything else, as the program above does.

A dataset version of more than 10,000 rows cannot be handed to a program: the run fails with "the data cannot be read".

## Output requirements

Exit status 0, and on standard output exactly one Arrow IPC stream, in any number of record batches.

| Requirement | Otherwise |
|---|---|
| At least one column, and no two with the same name | the run fails with "what the worker has brought is no table", without another attempt |
| Every column is `uint32` without a null, `float64`, or `utf8` | the attempt fails. `int32`, `int64`, `large_string`, `string_view`, dictionary-encoded and all other types are refused. In `float64`, null and NaN are both kept as they are. |
| Nothing on standard output before the stream | the attempt fails. Print diagnostics to standard error: `print(..., file=sys.stderr)`. |
| At most 256 MiB of output | the pipe is closed and the attempt fails |
| Standard input read to its end | a program that exits early on a large input fails the attempt |

Cast before writing where a library computes in another type: `pc.cast(n, pa.uint32())` in pyarrow.
polars writes text as `string_view` by default and whole numbers as `int64`; cast whole numbers to `UInt32`, and write a result that has a text column with pyarrow.

The program describes itself and its columns in Arrow metadata of its output.
ironstar stores all of it unchecked: the program's name and version are its own claim, the checksum is what ironstar saw.

| Where | Key | Effect |
|---|---|---|
| schema | `worker` | the program's name, at most 200 characters, shown on the page of the result |
| schema | `worker_version` | its version, kept only beside `worker` |
| field | `unit` | stored with the column and shown beside its name |
| field | `meaning` | stored with the column |
| field | any other key | stored with the column |

## Failure and restart

One attempt reads the rows, computes the SHA-256 of the program file, starts the program, computes the checksum again, and stores the output.
An attempt has 15 minutes; then the program is killed.
A run makes at most three attempts, and the program file is read anew for each, so a corrected program is used from the next attempt on.

| The run ends as failed with | When | Tried again |
|---|---|---|
| "the worker has failed" | the program could not be started, exited with a status other than 0, returned something that is not a stream of the three types, or its file changed while it ran | yes |
| "it took too long" | an attempt passed 15 minutes | yes |
| "the data cannot be read" | the table is gone or has more than 10,000 rows | yes |
| "the result could not be kept" | the table could not be written | yes |
| "what the worker has brought is no table" | no column, or two columns of one name | no |
| "no worker is configured" | the server was started without a valid `IRONSTAR_WORKER` | no |

The page shows the message and never the reason.
For a program that failed, the reason is in the server's log, as the warning "An attempt of a run failed" with the exit status and the last 2,000 bytes of the program's standard error, or with the refused column and its type, such as "column n has the unsupported type Int64".
So let an uncaught exception end the program: Python exits with status 1 and a traceback on standard error.
Never catch an error and exit with 0; a wrong number returned with status 0 is stored as a success.

Execution is at least once.
When the server stops or is killed during an attempt, the next server process makes that attempt again from the beginning; after a kill, the interrupted copy of the program may still be computing beside the new one.
Such an attempt is not one of the run's three. Kills have a limit of their own: after the tenth during one attempt the run ends as failed with "it could not be carried on; ask for it again".
The program therefore has to be a pure function of its input: a program that writes files or calls a service makes that safe to repeat itself, and it is not told the id of its run.

**Stop** on the runs page cancels a run before its next attempt; it does not interrupt an attempt, and a table that the attempt makes still counts.

## Julia and other languages

The contract is the Arrow IPC stream and nothing else, so the Python above translates line for line: read one stream from standard input to its end, compute, write one stream to standard output, exit with 0.
What differs between languages is the default types.
In Julia with Arrow.jl, `Arrow.Table(stdin)` reads the input and `Arrow.write(stdout, result)` writes the streaming format; `Int` is `Int64` there, so a whole-number column is converted to `UInt32` before it is written, and `Union{Missing, Float64}` and `String` map to nullable `float64` and `utf8`.
`Arrow.getmetadata` returns the unit and meaning of an input column, and the keywords `metadata` and `colmetadata` of `Arrow.write` set those of the output.
In R, the arrow package's integers are `int32` and need the same cast.
The executable that `IRONSTAR_WORKER` names can be a script with an interpreter line or a compiled binary; a script that needs `JULIA_PROJECT` or `PATH` sets it in a small shell wrapper, and the recorded checksum is then that of the wrapper.
The Python program on this page is the one that ran under ironstar; check a program in another language with the two commands under [Try it without the server](#try-it-without-the-server) before a run depends on it.

## Next steps

- [Loading a table](loading-a-table.md): admit the table your program is meant for.
- [Settings and limits](../running/settings-and-limits.md#tables-analysis-programs-and-sql): the setting and the limits on an installed server, where at most five attempts compute at a time.
- [`crates/README.md`](../../crates/README.md#crash-recovery): one run followed through a kill of the server, event by event.
