# Log and catalog

ironstar keeps its state in two stores that grow for different reasons.
The event log records decisions, and grows with what users and programs do.
The catalog holds the rows of every dataset and of every computed table, and grows with the amount of data.
Neither is a copy of the other: a row is never in the log, and the catalog alone cannot say which of its tables may be read.

| | Event log | Catalog |
|---|---|---|
| Holds | events: a version was published, a run ended, a to-do entry was added | tables: the rows of one dataset version each, or the result of one run |
| One more of it | one row of the table `events`, written once, never changed | one folder with its files and one line in the catalog's list, written once, never changed |
| Where | the database file, `data/ironstar.db` with `--local` | the folder `IRONSTAR_DATA_DIR`, `data/tables` with `--local` |
| Tool today | [Turso](https://github.com/tursodatabase/turso), in SQLite's file format | [Lance](https://github.com/lance-format/lance) tables in a [Lance directory catalog](https://lance.org/format/catalog/dir/) |
| Code | [`ironstar-event-store`](../../crates/ironstar-event-store/README.md) | [`ironstar-analytics-infra`](../../crates/ironstar-analytics-infra/README.md), `src/tables.rs` |

The database file also holds the state of durable workflows and the sign-in sessions ([Durability](../reference/durability.md)).

## What the event of a dataset holds

Publishing a version appends one event, `MayBeUsed`, in [`crates/ironstar-run/src/usable.rs`](../../crates/ironstar-run/src/usable.rs):

```rust
pub struct MayBeUsed {
    pub data: DataSetId,
    pub description: Description,
    pub table: TableRef,
    /// SHA-256 of the program that read the files, as 64 hexadecimal digits. Two versions of the
    /// same files differ by it when that program was corrected.
    pub read_by: String,
}
```

The description names whom to ask about the data, the origin, SHA-256, license and download day of each source file, and the kind, unit and meaning of every column ([One contract](one-contract.md)).
`table` is a name and the version number that Lance gave the table when it was written, not a path.
The event has no rows and no count of them.
For the dataset `chemostat` it describes ten files and eight columns, and the table it names has 1,953 rows; were there a billion, the event would be the same size.

## When a version is published

`let_be_used` in [`crates/ironstar/src/application/data.rs`](../../crates/ironstar/src/application/data.rs) does it in this order:

1. `accept` has already validated the dataset as a whole; a refused dataset never reaches this function ([Domain types](domain-types.md)).
2. The rows are written as a new table called after the dataset and its next version, `chemostat-1`. Its files are written into a folder of their own first, and then the catalog gives that folder the name, in one commit; of two writers of one name one gets it and the other gets an error.
3. The command `Allow` goes to the decider of the dataset's stream, which answers with the event or refuses a table that is not called after the next version (the table on the [front page](../../README.md#principles)).

The two stores share no transaction, so the order matters.
The catalog's list says which tables there are, and the log says which of them may be read.
If the process stops between steps 2 and 3, a table lies in the folder that no event names, and no query can read it; publishing the same dataset again finds it, compares its rows and continues with step 3.
Each version is a table of its own, so version 1 and every result computed from it stay as they were when version 2 is published.

## When a user queries

A query is SQL, run by [DataFusion](https://datafusion.apache.org), and it sees only what the log releases.

1. `usable` folds the events of all datasets into the list of versions that may be used. It checks every description again and leaves out one that is incomplete, whoever wrote it.
2. For each query, ironstar builds a new DataFusion catalog in memory that holds, under the dataset's plain name, the newest of those versions and nothing else. `from chemostat` therefore means the table `chemostat-1` at the Lance version the event names.
3. The table is opened when the query first names it. It repeats the description in its own metadata, and the query fails if that differs from the event's.

A table that lies in the folder without an event does not exist for SQL.
What step 3 does not catch is a table with the same description, the same version number and other rows: no checksum of the rows is stored anywhere.

## The catalog, today and intended

Today the catalog is a folder on the machine that runs ironstar.
It is a Lance directory catalog of version 2: a table `__manifest` in the folder is the list of all tables, and says for each name in which subfolder it lies. A subfolder that is not on the list is no table, and no catalog server runs.

The intention is the same kind of catalog in object storage, [Cloudflare R2](https://developers.cloudflare.com/r2/) first, so that the tables can outgrow one machine while the log stays a small local database.
ironstar cannot do it yet.
What has to change:

- **The build.** Lance is compiled without its object-store features.
- **Opening.** `Tables::open` resolves a local path.
- **One writer for a name.** In object storage Lance commits with a conditional write, which R2 documents; nobody has tried the two together here.
- **Reading and passing on.** Ingestion reads each source file into memory whole, and an analysis program is given at most 10,000 rows.

So the front page's "a version with a billion rows" is a statement about what the log holds, and not a measurement of ironstar.

## What is never removed

Triggers refuse every statement that would change, remove or replace a row of `events`, and ironstar removes no table.
Both stores only grow; [Running ironstar](../running-ironstar.md) says what to do when the disk fills.
