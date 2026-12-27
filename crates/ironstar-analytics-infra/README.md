# ironstar-analytics-infra

Scientific tables should stay as they were loaded, and whoever sends a query must not get at anything else on the machine.
This crate keeps the tables, runs SQL queries that can only read them, and hands rows to a program that computes.
The program [ironstar](../ironstar/README.md) uses it for charts, queries and runs. The [overview of the crates](../README.md) shows where this one belongs.

A table is a folder `name.lance` in the folder that `IRONSTAR_DATA_DIR` names, in the format of [Lance](https://lance.org); [DataFusion](https://datafusion.apache.org) runs the queries.
Both libraries, and Arrow beneath them, are used in this crate only: what goes in and out are its own types.

- `Tables::open` opens the folder.
- `Tables::create` makes a table, with metadata for the table and for each column. It refuses a name that is taken.
- `Tables::keep` makes a table, or leaves the one of that name unchanged, so that a step can be repeated.
- `Readable::count`, `Readable::rows` and `Readable::columns` run a query on the tables that `Tables::only` names.
- `Worker::work` gives rows to a program and takes rows from it.

A new table is written into a folder `.unfinished-…`, which gets the name of the table when the table is complete.
If the program is killed before that, the folder stays. Nobody reads it, and it can be deleted.

The program of a `Worker` is started anew for each job. It does not get the settings of the server, and it is ended when nobody waits for its rows any more.

A query reads only the tables of this folder that its caller names, each in the version that the caller names.
It can read nothing else on the machine: a query that names a file, writes, or changes a setting is refused.
A query does not write to disk. `rows` and `columns` fail when the answer has more than 10,000 rows.
Queries run on four threads of their own. These have a large stack, because DataFusion walks through long expressions by recursion and would otherwise end the program.

## What the limits hold, and what not

**Time:** whoever asks has an answer or an error after 60 seconds at the latest. The work itself ends at its next pause, which is between two batches of rows. A query is canceled by dropping its future, and then too the work goes on until that pause.

**Memory:** sorting, grouping and joining take at most 1 GiB for all queries together.

**One call of a function on one value keeps neither limit.** It does not pause, and its memory is not counted. `select length(repeat('x', 1500000000))` took 6 GB, and `replace` on a text of 800 MB went on computing after it was canceled. Only a process of its own, which can be ended, would keep such a call within the limits. ironstar does not run queries in such a process.

For every query, a table is opened anew, in the version that was asked for.
The connector between the folder and DataFusion is therefore our own (`NamedTables`). The one that comes with Lance 15 keeps the tables it has opened, and waits forever once such a table gets a new version.

Which query may start, and what is recorded of it, is decided in [ironstar-analytics](../ironstar-analytics/README.md).
