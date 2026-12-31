# Data storage

The data that ironstar must not lose are in two stores: an append-only event log, which records decisions, and a catalog of immutable tables, which contain the data.
Both only grow, and nothing in them is ever changed.
The database file with the log also contains the sign-in sessions and the state of unfinished runs, which do change.
Neither store duplicates the other: the log never contains rows of a dataset, and the catalog alone cannot say which of its tables may be read.

| | Event log | Data catalog |
|---|---|---|
| Contents | events: a version was published, a run ended, a to-do entry was added | tables: the rows of one dataset version each, or the result of one run |
| Grows with | the activity of users and programs | the amount of data |
| Unit of growth | one row of the table `events`, written once, never changed | one directory with its files and one entry in the catalog's table `__manifest`, written once, never changed |
| Location | the database file, `data/ironstar.db` with `--local`, and its write-ahead log in the same directory, `ironstar.db-wal` | the directory `IRONSTAR_DATA_DIR`, `data/tables` with `--local` |
| Current implementation | [Turso](https://github.com/tursodatabase/turso), in SQLite's file format | [Lance](https://github.com/lance-format/lance) tables in a [Lance directory catalog](https://lance.org/format/catalog/dir/) |
| Code | [`ironstar-event-store`](../../crates/ironstar-event-store/README.md) | [`ironstar-analytics-infra`](../../crates/ironstar-analytics-infra/README.md), `src/tables.rs` |

A table is written first, and then an event in the log publishes it, which makes it readable.
If the server stops between the two, there is a table that no query can see, and the next attempt finds it and resumes from there.

- [Power loss and crashes](../reference/durability.md): what is guaranteed after a power failure, and the test behind it.
- [Backup and restore](../running/backup-and-restore.md): a backup must include both stores, never one alone.

## Contents of the publication event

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

The description names the contact person for the data, the origin, SHA-256, license and download date of each source file, and the kind, unit and meaning of every column ([Storage formats](storage-formats.md)).
`table` is a name and the version number that Lance assigned to the table when it was written, not a path.
The event contains neither the rows nor their number.
For the dataset `chemostat` it describes ten files and eight columns, and the table it names has 1,953 rows; with a billion rows, the event would be the same size.

## Publishing a version

`let_be_used` in [`crates/ironstar/src/application/data.rs`](../../crates/ironstar/src/application/data.rs) does this in the following order:

1. `accept` has already validated the dataset as a whole; a rejected dataset never reaches this function ([Domain types](domain-types.md)).
2. The rows are written as a new table named after the dataset and its next version, `chemostat-1`. Its files are first written into a directory of their own, and then the catalog registers that directory under the name, in one commit; of two concurrent writers of one name, one succeeds and the other gets an error.
3. The command `Allow` goes to the decider of the dataset's stream, which returns the event or rejects a table whose name is not that of the next version (see the example of this decider in the [README](../../README.md#principles)).

The two stores do not share a transaction, so the order matters.
The catalog lists the tables that exist, and the event log determines which of them may be read.
If the process stops between steps 2 and 3, the directory of tables contains a table that no event names, and no query can read it; publishing the same dataset again finds it, compares its rows and description, and continues with step 3.
Each version is a separate table, so version 1 and every result computed from it are unchanged when version 2 is published.

A dataset is validated when it is constructed: only the smart constructor `accept` can create a `DataSet`, and it rejects missing metadata, a file whose SHA-256 differs from the stated one, rows that cannot be parsed and duplicate keys.
The command that publishes data can be constructed only from the result of `accept`, so no such command can exist for rejected data.

A table computed by a run is stored the same way, with the dataset version it came from and the checksum of the program that made it.

More: [A dataset is constructed, not validated afterwards](../../crates/README.md#a-dataset-is-constructed-not-validated-afterwards), [Two stores, ordered and not transactional](../../crates/README.md#two-stores-ordered-and-not-transactional).

## Bundled datasets

With `--local`, and with the setting `IRONSTAR_BUNDLED_DATASETS`, the three bundled datasets need no separate loading program: the server ingests them itself, in the background, while it already serves requests.
It stores a request for each dataset, and the start of a workflow in the same transaction.
The workflow reads the files, writes the table as above, and commits the event `MayBeUsed` and the end of the request in one transaction.
So if the server is killed at any point, the request resumes at the next start, and the two events cannot be separated: a version is never published without the end of its request, and a request never finishes with a version that is not published.

The rules are in [`spec/Ironstar/Ingestion.lean`](../../spec/Ironstar/Ingestion.lean), and [`IngestionLaws.lean`](../../spec/Ironstar/IngestionLaws.lean) proves four properties of them for every order of commands:

1. When a request has finished, the version it names is published, belongs to the dataset named in the request and has the description given there (`finished_is_right`).
2. A request publishes at most one version. If it publishes one, that is the version it finishes with (`adds_at_most_one`, `added_is_the_end`).
3. A failed request has added no version (`failed_added_none`).
4. A dataset has at most one open request at a time (`one_at_a_time`).

The theorems apply to the Lean definitions, not to the Rust code.
[`ingestion.rs`](../../crates/ironstar/src/application/ingestion.rs) is compared with the definitions on 1,224 test vectors, each with a separate database.

- **One open request.** A dataset has at most one open request, and each step checks inside its write transaction that its request is still open. A step that comes after the end of its request commits nothing to the event log.
- **Requests of different builds.** A request identifies the build of ironstar that made it by the SHA-256 of the executable. At its start, a server ends the open ingestion requests of other builds before it makes its own, since another build may parse the same files differently. It makes no request if a request of the same build finished with the newest version and the table of that version exists.
- **Orphaned tables.** A server that was killed can leave a table that no event names. If its rows and its description equal those of the dataset that was read, it is used. If not, its directory is renamed with the suffix `.aside`, and the table is written again.
- **Retries.** A file that `accept` rejects is not read again. Writing a table is attempted three times in total, with three seconds between attempts. If the server crashes or is killed ten times during the same step, the request ends as failed. In all three cases the next start makes a new request.

## Querying the data

A query is SQL, executed by [DataFusion](https://datafusion.apache.org), and it sees only versions that the event log has published.

1. `usable` folds the events of all datasets into the list of published versions. It checks every description again and omits a version whose description is incomplete, whichever program wrote it.
2. For each query, ironstar builds a new in-memory DataFusion catalog that contains, under the plain name of each dataset, the newest of those versions and nothing else. `from chemostat` therefore means the table `chemostat-1` at the Lance version that the event names.
3. The table is opened when the query first references it. Its own metadata contains a copy of the description, and the query fails if that differs from the event's.

A table in the directory of tables that no event names does not exist for SQL.
Step 3 does not detect a table with the same description and version number but different rows: no checksum of the rows is stored anywhere.

## Current and planned catalog

Today the catalog is a directory on the machine that runs ironstar.
It is a Lance directory catalog of format version 2: a table `__manifest` in the directory lists all tables and maps each name to its subdirectory. A subdirectory that is not listed is not a table, and there is no catalog server.

The intention is to use the same kind of catalog in object storage, [Cloudflare R2](https://developers.cloudflare.com/r2/) first, so that the tables can outgrow one machine while the log stays a small local database.
ironstar does not support this yet.
The following has to change:

- **The build.** Lance is compiled without its object-store features.
- **Opening the catalog.** `Tables::open` resolves a local path.
- **Concurrent writers of one name.** In object storage Lance commits with a conditional write, which R2 documents; this combination has not been tested here.
- **Size limits.** Ingestion reads each source file into memory whole, and an analysis program receives at most 10,000 rows.

So "a version with a billion rows" in the [README](../../README.md#principles) is a statement about the contents of the log, and not a measurement of ironstar.

## What is never removed

Database triggers reject every statement that would change, remove or replace a row of `events`, and ironstar deletes no table.
A directory that was renamed with the suffix `.aside`, or whose table was not yet listed in the catalog when the server was killed, also remains on disk, and nothing reads it.
Both stores only grow; [Monitoring and maintenance](../running/monitoring.md) says what to do when the disk fills up.
