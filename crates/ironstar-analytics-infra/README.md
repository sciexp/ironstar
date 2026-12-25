# ironstar-analytics-infra

The tables that ironstar keeps, and queries on them.
A table is a folder `name.lance` in the folder that `IRONSTAR_DATA_DIR` names, in the format of [Lance](https://lance.org); [DataFusion](https://datafusion.apache.org) runs the queries.
Both libraries, and Arrow beneath them, are used in this crate only: what goes in and out are its own types.

- `Tables::open` opens the folder.
- `Tables::create` makes a table with what is to be said about it and about each column, and refuses a name that is there.
- `Tables::keep` makes a table or leaves the one of that name that is there, so that a step which is done twice changes nothing.
- A new table is written into a folder `.unfinished-…` and gets its name when it is whole. If the program is killed meanwhile, that folder stays. Nobody reads it, and it can be deleted.
- `Readable::count`, `Readable::rows` and `Readable::columns` run a query on the tables that `Tables::only` names.
- `Worker::work` gives rows to a program and takes rows from it. The program is started for each job, without the settings of the server, and ends when nobody waits for it.

A query reads those tables of this folder that its caller names, each in the version that he names, and nothing else on the machine: naming a file, writing, and settings are refused.
It writes nothing to disk, and `rows` answers with at most 10,000 rows.
Queries run on four threads of their own with a large stack, because DataFusion walks through long expressions by recursion and would otherwise end the program.

## What the limits hold, and what not

- **Time:** whoever asks has an answer after 60 seconds at the latest. The work itself ends at its next pause, which is between two batches of rows. The same holds for cancelling, which drops the future of the query.
- **Memory:** sorting, grouping and joining take at most 1 GiB for all queries together.
- **One call of a function on one value keeps neither.** It does not pause, and its memory is not counted: `select length(repeat('x', 1500000000))` took 6 GB, and `replace` on a text of 800 MB went on computing after it was cancelled. Only a process of its own, which can be ended, would hold such a call. That is open.

A table is opened in its version for every query.
The connector between the folder and DataFusion is therefore our own (`NamedTables`): the one that Lance 15 brings stands still for ever once a table it has kept gets a new version.

See the [crate DAG](../README.md) for how this crate fits into the workspace, and [the domain](../ironstar-analytics/README.md) for what a query session is.
