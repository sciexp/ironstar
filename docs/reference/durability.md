# Power loss and crashes

After a power failure, every command that ironstar acknowledged as successful is in the event log, and every dataset version that the event log names has all its rows.
A test simulated power failures at 100 points while commands were sent, and at 100 points while dataset versions were published. Nothing that had been acknowledged or published was lost at any of them.

The claim covers ext4, on a disk that honors flushes.
Earlier versions did not flush the tables; [Data published by earlier versions](#data-published-by-earlier-versions) says what to check for older data.

## What is stored where

| Store | Contents | On a commit |
|---|---|---|
| The database file and its write-ahead log, `<file>-wal` | the event log, sessions, permissions, and the state of every unfinished workflow | The response to a command is sent after the commit, and the commit waits until the data are flushed to disk. |
| The directory of Lance tables | the rows of every dataset version and of every computed table | A table is written and flushed to disk first, and its entry in the catalog second. The event that names it is committed last. |

The database is [Turso](https://github.com/tursodatabase/turso), in SQLite's file format, at its default durability settings.

## Power-loss test

ironstar runs in a virtual machine on an ext4 file system whose block device records every write, in order, with `dm-log-writes`.
The test sends 120 commands that each create a to-do entry and writes a mark into the recorded log of block writes after each response.
Halfway, `ironstar copy` makes a backup onto the same file system.

The test then reconstructs the disk contents after a power failure at each of 100 points spread evenly over the recorded log of block writes, from the first to the last acknowledged command, and opens the database from each.
Three conditions must hold at every point:

1. A copy that `ironstar copy` makes of the database passes SQLite's integrity check.
2. It contains every event whose command was acknowledged before the power failure, and at most one more: the one whose response the power failure prevented.
3. If the backup was complete before the power failure, the backup passes the integrity check too.

All three held at all 100 points.

The test for the tables uses the same virtual disk.
A small program publishes 40 versions of a dataset, each with about 2,000 rows that differ from those of every other version, and writes a mark into the recorded log after each one.
After a power failure at each of 100 points between the first and the last mark, these conditions must hold:

1. The event log names every version that was published before the power failure, and at most one more.
2. The table of every version that the log names can be opened, and its rows are the published ones, compared value by value.
3. An SQL query on the dataset succeeds.

They held at all 100 points.
The tables of the three bundled datasets are compared in the same way in the first test, where the server ingests them while the commands arrive.

## The test fails when durability is broken

A durability test that cannot fail is no evidence, so the same procedures also run with injected faults, at 20 power-failure points each.
For the event log there are two faults, with 40 commands.
With the file system's flushes turned off (`barrier=0`), acknowledged commands were lost at 20 of 20 points.
With a build of ironstar whose database does not flush to disk at each commit (`PRAGMA synchronous = NORMAL`), they were lost at 20 of 20 as well.
For the tables there are two faults: a build of ironstar that writes the rows with Lance's default settings, which flush nothing, and one that writes only the catalog in that way. Published data were lost at 20 of 20 points with the first and at 20 of 20 with the second.

The fault `barrier=0` shows the assumption: a disk, a controller or a hypervisor that reports a flush as complete before the data are on stable storage loses acknowledged commands, whatever ironstar does.

## Scope of the test

- **Tables.** The test publishes dataset versions one after the other, never two at the same moment. The table that an analysis program computes is written by the same function and has no test of its own.
- **Commands.** The test sends one kind of command, creating a to-do entry. Other commands commit through the same write transaction of the database layer and were not tested.
- **File system.** ext4. No other was tested. On ext4 one flush also writes the names of all other new files, so this test cannot show whether a directory was flushed. The Rust test `a_table_that_the_disk_does_not_take_is_not_made` shows that ironstar asks for it.
- **Failing disks.** If the disk reports an error during a flush, Linux can report success the next time although the data are lost. ironstar publishes nothing after such an error, but a second attempt that finds the same table does not notice the loss.
- **Code.** The result holds for the database layer, the event store, the crate that writes the tables and the dependencies that the test ran with. [The power-failure test](../../modules/README.md#the-power-failure-test) records the last run with the hashes of that code and the versions of Turso, Lance and Tokio. It also has the commands that compare a checkout with them and the command that runs the test again.

## Lance tables

The rows of a dataset version are a Lance table, and the event log names the table in an event that is committed after the table is on disk.
Lance does not flush files on a local disk unless its storage option `local_fsync` is set, and ironstar sets it for every table and for the catalog.
A write then returns only after the files, their directory entries and those of new parent directories are flushed.
On macOS this is the system call `F_FULLFSYNC`, which also empties the disk's own cache; a plain `fsync` does not do that there.
Publishing a dataset of about 2,000 rows takes longer for it: 130 ms instead of 25 ms on a Mac with an SSD, as the median of 40 versions with a debug build.
A table that a killed server left behind, or that another process has just written, is flushed before an event names it.

A crash between the two leaves a table that no query reads, because a query can access only the tables that the event log names; publishing the same dataset again finds the table, compares its rows and continues.
A table that a run computes is written in the same order.

A query rejects a table that is missing, that lacks the Lance version the event names, or whose stored description differs from the event's.
It does not compare rows: a table with the same description and version but different rows is read without an error or a warning.
Nothing in the directory of tables may therefore be changed or deleted by hand, and every backup must include the directory together with the database file.

### Data published by earlier versions

ironstar versions without the commit "fix(ironstar): flush Lance tables to disk before publishing" did not flush the files of a table.
This command prints that commit if your checkout contains it:

```sh
git log --oneline --grep 'flush Lance tables to disk before publishing'
```

If the machine lost power within about a minute after such a version had published a dataset or finished an analysis, the event can name a table whose rows are missing.
With its default settings, Linux writes files to disk by itself within about that time.
Tables that were published longer before a power failure are therefore not affected, and ironstar does not flush existing tables after an update.

If the machine lost power while such a version ran, read each dataset once.
This query reads every column of the newest version of `chemostat`:

```sh
curl -H 'content-type: application/json' -d '{"sql": "select * from chemostat"}' localhost:3000/analytics/api/queries
curl localhost:3000/analytics/api/queries
```

The second command lists the queries with their outcome, `Completed` with the number of rows or `Failed` with the error.
On a server with sign-in, both requests need the session of a signed-in user.
Then open each computed table under `/runs`; one that cannot be read shows no rows.
A damaged table causes these errors:

| Error contains | What is lost |
|---|---|
| `failed to fill whole buffer` | the rows |
| `corrupt file`, with the path of the table | the table's own metadata |
| `was not found` | the whole table |
| `corrupt file`, with a path that contains `__manifest`, in the application log at the start | the catalog; charts and queries are then switched off |

The page of a bundled dataset whose table is damaged answers with status 500.

To replace a damaged table of a dataset:

1. Stop ironstar.
2. Move the table's directory, whose name ends with the dataset and its version, such as `_chemostat-1`, out of the directory of tables. Do not delete it.
3. Start ironstar. With `--local` or `IRONSTAR_BUNDLED_DATASETS`, a bundled dataset is published again as a new version. If its page says that it could not be brought in, restart ironstar once more. For a dataset of your own, run the program that loads it again; it also becomes a new version.

These steps were tried with `chemostat`, once with its rows and once with all files of its table emptied. In the second case the additional restart was needed.
Results that were computed from the damaged version keep their own tables, but nothing can be computed from that version again.
If the catalog is damaged, restore a [backup](../running/backup-and-restore.md).

## Process crashes

Killing the server process is a less severe failure than a power failure, and separate tests cover it.
Unfinished runs resume at the next start: the interrupted attempt is repeated, and the run ends with exactly one computed table.
A run ends as failed, or as canceled if a cancellation had been requested, when the server is killed ten times during its attempt.
The bundled datasets are ingested by workflows too: after kills at different points each dataset has one version, one table and one event that ends its ingestion request ([`ingested.rs`](../../crates/ironstar/tests/all/ingested.rs)).
[Crash recovery](../../crates/README.md#crash-recovery) follows one such run step by step and names the tests.

## Backups

`ironstar copy <new file>` writes a consistent snapshot of the database while the server runs, checks its integrity, and calls `fsync` on it before it is renamed to its final name.
A file with that name is therefore always a complete copy.
It contains the database only; [Backup and restore](../running/backup-and-restore.md) has the procedure that includes the tables, and the restore procedure.
