# Power loss and crashes

Every command that ironstar acknowledges as successful is in the event log after a power failure.
A test simulates a power failure at 100 points of a recorded write stream; at every point every acknowledged command is present and a copy of the database passes the integrity check.

The claim covers the event log on ext4, on a disk that honors flushes.
The Lance tables are written in the order described below and were not tested under power failure.

## What is stored where

| Store | Contents | On a commit |
|---|---|---|
| The database file and its write-ahead log, `<file>-wal` | the event log, sessions, permissions, and the state of every unfinished workflow | The response to a command is sent after the commit, and the commit waits until the data are flushed to disk. |
| The directory of Lance tables | the rows of every dataset version and of every computed table | A table is written first; the event that names it is committed second. |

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

## The test fails when durability is broken

A durability test that cannot fail is no evidence, so the same procedure, with 40 commands and 20 power-failure points, runs with each of two injected faults.
With the file system's flushes turned off (`barrier=0`), acknowledged commands were lost at 20 of 20 points.
With a build of ironstar whose database does not flush to disk at each commit (`PRAGMA synchronous = NORMAL`), they were lost at 20 of 20 as well.

The first fault shows the assumption: a disk, a controller or a hypervisor that reports a flush as complete before the data are on stable storage loses acknowledged commands, whatever ironstar does.

## Scope of the test

- **Commands.** The test sends one kind of command, creating a to-do entry. Other commands commit through the same write transaction of the database layer and were not tested.
- **File system.** ext4. No other was tested.
- **Code.** The result holds for the database layer, the event store and the dependencies that the test ran with. [The power-failure test](../../modules/README.md#the-power-failure-test) records the last run with the hashes of that code and the versions of Turso and Tokio. It also has the commands that compare a checkout with them and the command that runs the test again.

## Lance tables

The rows of a dataset version are a Lance table, and the event log names the table in an event that is committed after the table is written.
A crash between the two leaves a table that no query reads, because a query can access only the tables that the event log names; publishing the same dataset again finds the table, compares its rows and continues.
A table that a run computes is written in the same order.

A query rejects a table that is missing, that lacks the Lance version the event names, or whose stored description differs from the event's.
It does not compare rows: a table with the same description and version but different rows is read without an error or a warning.
Nothing in the directory of tables may therefore be changed or deleted by hand, and every backup must include the directory together with the database file.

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
