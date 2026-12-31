# Durability under power loss

Every command that ironstar answers with success is in the event log after a loss of power.
A test cuts power at 100 points of a recorded write stream, and at every one of them every acknowledged command is present and a copy of the database passes the integrity check.

The claim covers the event log on ext4, on a disk that honors flushes.
The Lance tables have the ordering described below and were not tested under power loss.

## What is stored where

| Store | Holds | On a commit |
|---|---|---|
| The database file and its write-ahead log, `<file>-wal` | the event log, sessions, rights, and the state of every unfinished workflow | The answer to a command is sent after the commit, and the commit waits for the disk. |
| The folder of Lance tables | the rows of every dataset version and of every computed table | A table is written first; the event that names it is committed second. |

The database is [Turso](https://github.com/tursodatabase/turso), in SQLite's file format, at its default durability settings.

## The test

ironstar runs in a virtual machine on an ext4 file system whose block device records every write, in order, with `dm-log-writes`.
The test sends 120 commands that each create a to-do entry and places a mark in the record after each answer.
Halfway, `ironstar copy` makes a backup onto the same file system.

The test then rebuilds the disk as it stands after a power cut at each of 100 points spread evenly over the record, and opens the database from each.
Three things must hold at every point:

1. A copy that `ironstar copy` makes of the database passes SQLite's integrity check.
2. It holds every event whose command was answered before the cut, and at most one more: the one whose answer the cut prevented.
3. Where the backup was complete before the cut, the backup passes the integrity check too.

All three held at all 100 points.

## The test fails when durability is broken

A durability test that cannot fail shows nothing, so the same procedure, with 40 commands and 20 cut points, runs against two planted faults.
With the file system's flushes turned off (`barrier=0`), acknowledged commands were lost at 20 of 20 cut points.
With a build of ironstar whose database does not wait for the disk at a commit (`PRAGMA synchronous = NORMAL`), they were lost at 20 of 20 as well.

The first fault states the assumption: a disk, a controller or a hypervisor that reports a flush as done before the data are on stable storage loses acknowledged commands, whatever ironstar does.

## What the result covers

- **Commands.** The test sends one kind, creating a to-do entry. Other commands commit through the same write transaction of the database layer and were not sent.
- **File system.** ext4. No other was tested.
- **Code.** The result holds for the database layer, the event store and the dependencies it ran on. [The power-failure test](../../modules/README.md#the-power-failure-test) records the last run with the hashes of that code and the versions of Turso and Tokio, and has the commands that compare a checkout with them and the command that runs the test again.

## The tables

The rows of a dataset version are a Lance table, and the log names the table in an event that is committed after the table is written.
A crash between the two leaves a table that no query reads, because a query is given only the tables the log names; repeating the admission finds the table, compares its rows and continues.
A table that a run computes follows the same order.

A query refuses a table that is missing, that lacks the Lance version the event names, or whose stored description differs from the event's.
It does not compare rows: a table with the same description and version and other rows is served without notice.
Nothing under the folder of tables may therefore be changed or deleted by hand, and the folder belongs in every backup together with the database file.

## A killed process

A kill of the server is a smaller failure than a power cut, and tests of its own cover it.
Unfinished runs are resumed at the next start: the interrupted attempt is made again, and the run ends with exactly one computed table.
A run whose attempt the server does not survive ten times ends as failed.
The bundled datasets are brought in by workflows too: after kills at different points each dataset has one version, one table and one end of its request ([`ingested.rs`](../../crates/ironstar/tests/all/ingested.rs)).
[One run through a kill of the server](../../crates/README.md#one-run-through-a-kill-of-the-server) follows one such run step by step and names the tests.

## Backups

`ironstar copy <new file>` writes a consistent snapshot of the database while the server runs, checks its integrity, and calls `fsync` on it before it appears under its final name.
A file under that name is therefore always a complete copy.
It contains the database only; [Backup and restore](../running-ironstar.md#backup-and-restore) has the procedure that includes the tables, and the restore.
