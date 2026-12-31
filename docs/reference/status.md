# Known limitations

**ironstar is not ready for production.**
It has no release, it runs on one machine, and there is no page to upload a file.
Sign-in was tried with a test provider only, the steps for installing it were never run as a whole, and records of an earlier version are not converted.

The foundation, the versioned tables, durable runs of one analysis program and the live pages work.

## What works today

- **Tables with provenance.** A dataset is admitted with its origin, the SHA-256 of each source file, its license, the day it was downloaded, a person to ask, and the unit and meaning of every column. Each admitted version is an immutable Lance table. See [Loading a table](../guides/loading-a-table.md).
- **Three pages of figures.** The page `/dashboard` shows the first of the three datasets that come with ironstar, counts of algae and rotifers in ten chemostats, as lines, points and a table, each from an SQL query on its Lance table. The page `/dashboard/pairs` shows the second, eight green algae alone and in 28 pairs, a small figure for each. The page `/dashboard/disturbed` shows the third, bacteria and their predator under two disturbances, from a published file that is accepted with a correction, which the page states.
- **Durable ingestion of the bundled datasets.** The server answers before its datasets are in and brings each in by a durable workflow. A server that is killed meanwhile goes on at its next start, and each dataset has one version in the end. The pages say what goes on and what has failed. This is so for the datasets that come with ironstar and not for a table of your own. See [Log and catalog](../concepts/log-and-catalog.md#bundled-datasets).
- **Durable runs.** A run passes a table to an analysis program and stores the table it returns, with the dataset version and the checksum of the program. A run resumes after the server is stopped or killed, retries a failed attempt, and can be canceled. See [Analysis programs](../guides/analysis-programs.md).
- **Dispatch across languages.** The analysis program is any executable that reads and writes an Arrow IPC stream. It was run in Python with pyarrow.
- **Live pages.** An open page updates as the log grows, without a reload: an entry added to the to-do list in one window appears in the other, and the list of runs follows each from waiting to finished. Charts of a table are web components.
- **The event-sourced foundation.** Event store, deciders, idempotent commands, a consistent backup of the database while the server runs, and durability of acknowledged commands under power loss. See [Architecture](../concepts/architecture.md) and [Power loss and crashes](durability.md).
- **Sign-in.** OpenID Connect with sessions and rights, or `--local` for one person on the machine itself. See [Running a server](../running-ironstar.md).
- **The specification.** The business rules in Lean 4, with 166 theorems and the cases the Rust has to reproduce. See [The specification](../../spec/README.md).

## Known limits

### Data import

| Limit | Number or consequence | More |
|---|---|---|
| A table of your own enters through Rust code. | There is no upload page and no import command. Each table needs a program in Rust, about 170 lines for a file with three columns, run while the server is stopped. A Parquet or Excel file has to be written out as text first, such as CSV. | [Loading a table](../guides/loading-a-table.md) |
| Only a key of one column gets a chart. | A table whose rows are named by two columns, such as sample and time, needs a figure of its own in Rust, as the included datasets have. | [Charts and tables](../concepts/data-presentation.md) |
| Three storage types. | An unsigned 32-bit whole number that is never missing, a 64-bit float, and text. Negative and larger whole numbers go in as floats, dates and times as text. | [`ironstar-run`](../../crates/ironstar-run/README.md) |
| Only bundled datasets come in by a workflow. | A request cannot be made or canceled on a page, and a failed one is asked for again by the next start. | [Log and catalog](../concepts/log-and-catalog.md#bundled-datasets) |
| Each source file is read into memory whole. | The memory of the machine bounds the size of a file. | [`ironstar-run`](../../crates/ironstar-run/README.md) |

### Analysis programs

| Limit | Number or consequence | More |
|---|---|---|
| One program per server, started without arguments. | A run cannot choose among programs or pass parameters. | [Analysis programs](../guides/analysis-programs.md) |
| Input | At most 10,000 rows; a larger table fails the run with "the data cannot be read". | [Settings and limits](../running/settings-and-limits.md#tables-analysis-programs-and-sql) |
| Output | At most 256 MiB. | same |
| Time | 15 minutes per attempt, three attempts. | same |
| Concurrency | Five steps at a time, of runs and of the ingestion of bundled datasets together; a sixth waits. So up to five analysis programs share the memory of the machine. | same |
| At-least-once execution. | An interrupted or failed attempt starts again from the beginning, so the program must have no side effect that may not happen twice. | same |
| No sandbox. | The program runs as the server's operating-system user, with an empty environment, and can read what that user can, the database included. | same |

### Data export

| Limit | Number or consequence | More |
|---|---|---|
| No export. | The page of a finished run shows at most 100 rows. For more, open the Lance table directly, [in Python](../guides/analysis-programs.md#read-the-result-in-python). | [Analysis programs](../guides/analysis-programs.md) |
| SQL returns a count. | `POST /analytics/api/queries` answers with the number of rows of the result and never the rows. A query ends after 60 seconds. | [Settings and limits](../running/settings-and-limits.md#tables-analysis-programs-and-sql) |

### Operation

| Limit | Number or consequence | More |
|---|---|---|
| One process per database file. | A second ironstar on the same file is refused. `sqlite3` is not refused and must never open the file while ironstar runs. | [Backup and restore](../running/backup-and-restore.md) |
| The backup command copies the database only. | `ironstar copy <new file>` leaves out the folder of Lance tables; a database restored without that folder names tables that are missing. | [Backup and restore](../running/backup-and-restore.md) |
| No upcasting. | An event is stored with the version of its format, and a program that expects another version refuses to read it. An update has no way back except a backup made before it. | [Updating](../running/installation.md#updating) |
| Nothing is deleted. | The log is append-only, so everything a request carried stays in the database file. Decide before the first entry whether personal data may go in. | [Event sourcing](../../crates/README.md#event-sourcing) |
| No snapshots and no cache. | Every command and every page replays its events. This was not measured on a large log. | [Read models folded on every request](../../crates/README.md#read-models-folded-on-every-request) |
| One writer. | A slow command delays every other command; a command that waits five seconds for the write lock fails and stores nothing. | [One write transaction per command](../../crates/README.md#one-write-transaction-per-command-and-no-optimistic-concurrency-control) |
| No optimistic concurrency control. | A command composed on an outdated page is decided on the current state. A client that repeats a command must send its idempotency key, or the command is decided twice. | same |
| One owner per stream. | Two people cannot work on the same aggregate. | [Stream ownership](../../crates/README.md#stream-ownership) |
| Everyone with the right to use ironstar sees every dataset. | One SQL query can also use all the memory of the machine. | [Running a server](../running-ironstar.md#before-you-begin) |
| Sign-in was run against a test provider only. | It has not run on a public server or behind a reverse proxy. | [Sign-in and people](../running/sign-in-and-people.md#identity-provider) |
| Power loss was tested for the event log on ext4. | The Lance tables were not tested in that way. | [Power loss and crashes](durability.md) |

## Depending on ironstar

There is no release and no tag.
Every crate has the version `0.0.0`, none is on crates.io, and interfaces change without notice.

A program that builds on the crates names a commit of the repository as a Git dependency.
It takes over the nightly toolchain pinned in [`rust-toolchain.toml`](../../rust-toolchain.toml) and the Turso commit named in the workspace [`Cargo.toml`](../../Cargo.toml), and sets `#![recursion_limit = "256"]` at the root of its crate.
As Git dependencies the crates were not tried yet.
[Building on single crates](../guides/your-own-application.md#building-on-single-crates) lists which crates to take for which need.

The database library, [Turso](https://github.com/tursodatabase/turso), is a pre-release taken at one commit; [Design decisions](../decisions.md) says why.

The code has the Apache License 2.0.
How contributions are taken is not decided yet.

## Platforms

| Platform | State |
|---|---|
| x86_64 Linux | Built and run. The power-failure test runs here only, and needs KVM. |
| macOS on Apple silicon | Built and run. |
| Windows | Not supported: the database crate uses Unix domain sockets and file permissions. |

The build is a Nix flake with a pinned nightly Rust; the pages' script is bundled with Rolldown.
A first build from an empty Nix store without the binary caches took 28 minutes, 23 GB of disk and 5.5 GB of memory on a 4-core Ubuntu machine; [Running a server](../running-ironstar.md#before-you-begin) has the rest.
