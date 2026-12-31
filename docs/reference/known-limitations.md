# Known limitations

**ironstar is not ready for production.**
It has no release, it runs on one machine, and there is no page to upload a file.
Sign-in has not run on a server open to the internet, the installation steps have never been run as a whole, and events stored by an earlier version are not upcast, that is, not converted to a newer schema version.

The event-sourced foundation, the versioned tables, durable runs of one analysis program and the live pages work.

## What works today

- **Tables with provenance.** A dataset is validated and ingested with its origin, the SHA-256 of each source file, its license, the download date, a contact person, and the unit and meaning of every column. Each ingested version is an immutable Lance table. See [Loading data](../guides/loading-data.md).
- **Three pages of figures.** The page `/dashboard` shows the first of the three bundled datasets, counts of algae and rotifers in ten chemostats, as lines, points and a table, each from an SQL query on its Lance table. The page `/dashboard/pairs` shows the second, eight green algae alone and in 28 pairs, with a small figure for each. The page `/dashboard/disturbed` shows the third, bacteria and their predator under two disturbances, from a source file that is ingested with a correction, which the page states.
- **Durable ingestion of the bundled datasets.** The server serves requests before its datasets are ingested, and ingests each in a durable workflow. If the server is killed during ingestion, the workflow resumes at the next start, and each dataset has one version in the end. The pages show running and failed ingestions. This applies to the bundled datasets and not to a dataset of your own. See [Data storage](../concepts/data-storage.md#bundled-datasets).
- **Durable runs.** A run passes a table to an analysis program and stores the table it returns, with the dataset version and the checksum of the program. A run resumes after the server is stopped or killed, retries a failed attempt, and can be canceled. See [Analysis programs](../guides/analysis-programs.md).
- **Analysis programs in other languages.** The analysis program is any executable that reads and writes an Arrow IPC stream. It was run in Python with pyarrow.
- **Live pages.** An open page updates through server-sent events as the event log grows, without a reload: an entry added to the to-do list in one window appears in the other, and the list of runs shows the status of each run from waiting to finished. Charts of a table are web components.
- **The event-sourced foundation.** Event store, deciders, idempotent commands, a consistent backup of the database while the server runs, and durability of acknowledged commands and published datasets after a power failure. See [Architecture](../concepts/architecture.md) and [Power loss and crashes](durability.md).
- **Sign-in.** OpenID Connect with sessions and permissions, or `--local` for one user on the machine itself. See [Running a server](../running-ironstar.md).
- **The specification.** The business rules in Lean 4, with 166 theorems and the test vectors that the Rust code has to reproduce. See [The specification](../../spec/README.md).

## Known limits

### Data import

| Limit | Number or consequence | More |
|---|---|---|
| A dataset of your own needs Rust code. | There is no upload page and no import command. Each dataset needs a program in Rust, about 170 lines for a file with three columns, run while the server is stopped. A Parquet or Excel file must first be converted to a text format, such as CSV. | [Loading data](../guides/loading-data.md) |
| Only a dataset with a single-column key gets a chart. | A dataset whose rows are identified by two columns, such as sample and time, needs a figure of its own in Rust, as the bundled datasets have. | [Charts and tables](../concepts/charts-and-tables.md) |
| Three column types. | An unsigned 32-bit integer without missing values, a 64-bit float, and text. Negative and larger integers are stored as floats, dates and times as text. | [`ironstar-run`](../../crates/ironstar-run/README.md) |
| Only bundled datasets are ingested by a workflow. | An ingestion cannot be requested or canceled on a page, and a failed one is requested again at the next start. | [Data storage](../concepts/data-storage.md#bundled-datasets) |
| Each source file is read into memory as a whole. | The memory of the machine limits the size of a file. | [`ironstar-run`](../../crates/ironstar-run/README.md) |

### Analysis programs

| Limit | Number or consequence | More |
|---|---|---|
| One program per server, started without arguments. | A run cannot choose among programs or pass parameters. | [Analysis programs](../guides/analysis-programs.md) |
| Input | At most 10,000 rows; a larger table fails the run with "the data cannot be read". | [Settings and limits](../running/settings-and-limits.md#tables-analysis-programs-and-sql) |
| Output | At most 256 MiB. | same |
| Time | 15 minutes per attempt, three attempts. | same |
| Concurrency | Five workflow steps at a time, attempts of runs and ingestions of bundled datasets together; a sixth waits. So up to five analysis programs share the memory of the machine. | same |
| No limit on runs per user. | One user can request any number of runs, and long ones delay the runs of everyone else. | same |
| At-least-once execution. | An interrupted or failed attempt starts again from the beginning, so all side effects of the program must be idempotent. | same |
| No sandbox. | The program runs as the server's operating-system user, with an empty environment, and can read everything that user can, the database included. | same |

### Data export

| Limit | Number or consequence | More |
|---|---|---|
| No export. | The page of a finished run shows at most 100 rows. For more, open the Lance table directly, [in Python](../guides/analysis-programs.md#read-the-result-in-python). | [Analysis programs](../guides/analysis-programs.md) |
| SQL returns a count. | `POST /analytics/api/queries` returns the number of rows of the result and never the rows. A query ends after 60 seconds. | [Settings and limits](../running/settings-and-limits.md#tables-analysis-programs-and-sql) |

### Operation

| Limit | Number or consequence | More |
|---|---|---|
| One process per database file. | A second ironstar cannot open the same file. `sqlite3` is not prevented from opening it, and must never do so while ironstar runs. | [Backup and restore](../running/backup-and-restore.md) |
| The backup command copies the database only. | `ironstar copy <new file>` does not include the directory of Lance tables; a database restored without that directory refers to missing tables. | [Backup and restore](../running/backup-and-restore.md) |
| No upcasting. | An event is stored with its schema version, and an ironstar version that expects another schema version cannot read it. An update can be rolled back only by restoring a backup made before it. | [Updating](../running/installation.md#updating) |
| Nothing is deleted. | The event log is append-only, so all data stored from a request stay in the database file. Decide before the first entry whether personal data may be entered. | [Event sourcing](../../crates/README.md#event-sourcing) |
| No snapshots and no cache. | Every command and every page replays its events. The performance was not measured on a large log. | [Read models folded on every request](../../crates/README.md#read-models-folded-on-every-request) |
| One writer at a time. | A slow command delays every other command; a command that waits five seconds for the write lock fails and stores nothing. | [One write transaction per command](../../crates/README.md#one-write-transaction-per-command-and-no-optimistic-concurrency-control) |
| No optimistic concurrency control. | A command sent from an outdated page is decided on the current state. A client that retries a command must send its idempotency key again, or the command is decided twice. | same |
| One owner per stream. | Two users cannot work on the same aggregate. | [Stream ownership](../../crates/README.md#stream-ownership) |
| Every user with permission to use ironstar sees every dataset. | One SQL query can also use all the memory of the machine. | [Running a server](../running-ironstar.md#before-you-begin) |
| Sign-in has not run on a server open to the internet. | It runs behind nginx and Caddy with one real provider, Rauthy, in a private network. The tests in this repository use a test provider. | [Sign-in and permissions](../running/sign-in-and-permissions.md#identity-provider) |
| Durability after a power failure was tested on ext4 only. | The test covers the event log and published dataset versions. Computed tables are written in the same way and were not tested. Earlier versions did not flush table files to disk, so check the datasets if the machine lost power while one of them ran. | [Power loss and crashes](durability.md#data-published-by-earlier-versions) |
| No rate limit on sign-in. | Anyone who reaches the server can start sign-ins without limit. Each one writes to the database, and its row stays until the browser returns from the provider or, if it never does, for at least ten minutes. Limit requests to `/sign-in` and `/callback` in the reverse proxy. | [Threats](../../crates/ironstar-door/README.md#threats) |
| A logout token can be used more than once. | Until it expires, a repeated back-channel logout message also ends matching sessions that began after it was first sent. This takes a token signed by the provider, and it can only end sessions. | [Threats](../../crates/ironstar-door/README.md#threats) |
| Some security checks have no test. | They are implemented, but no automated test would notice if a change broke them. Among them are the rejection of a chart added to another user's workspace, the `Secure` attribute and the `__Host-` prefix of the session cookie, and the ending of an earlier session at sign-in. | [Threats](../../crates/ironstar-door/README.md#threats) names only the last of these |
| One query per user at a time through `POST /analytics/api/queries`. | A second one is rejected until the first has finished, failed or been canceled. Charts and dashboards are not affected. | [Tables, analysis programs and SQL](../running/settings-and-limits.md#tables-analysis-programs-and-sql) |
| The application log is text only. | There is no JSON format. ironstar writes to standard output; rotation and retention are left to the systemd journal. | [Monitoring and maintenance](../running/monitoring.md) |
| An event does not contain the ID of its request. | The request ID is in the application log and in the trace, but not in the event log, so a stored event cannot be matched to its entries in the application log by ID. | [Monitoring and maintenance](../running/monitoring.md) |
| Responses are not compressed. | Compression has to be configured in the reverse proxy, which was not tested with live updates. | [Installation](../running/installation.md) |
| No metrics for open pages or the event bus. | The metrics cover request duration, the duration of the SQL queries sent to `POST /analytics/api/queries`, and the number of stored events, without those of the ingestion of bundled datasets. About live updates, `/health` reports only whether they are available. | [Monitoring and maintenance](../running/monitoring.md) |
| A workflow step that cannot read or write the event log is repeated without limit. | ironstar tries it again every five seconds, and the run stays unfinished, for example when one of its events has an unknown schema version. Failed attempts of an analysis program are not affected; they are limited to three. The reason is logged by `duroxide`, which a filter that names only `ironstar` hides, the default included; use `ironstar=info,duroxide=warn`. | [`ironstar-workflow`](../../crates/ironstar-workflow/README.md#the-interface) |

## Depending on ironstar

There is no release and no tag.
Every crate has the version `0.0.0`, none is on crates.io, and interfaces change without notice.

An application that depends on the crates specifies a commit of the repository as a Git dependency.
It must use the nightly toolchain pinned in [`rust-toolchain.toml`](../../rust-toolchain.toml) and the Turso commit specified in the workspace [`Cargo.toml`](../../Cargo.toml), and set `#![recursion_limit = "256"]` at the root of its crate.
Using the crates as Git dependencies has not been tested yet.
[Depending on individual crates](../guides/your-own-application.md#depending-on-individual-crates) lists which crates to use for which need.

The database library, [Turso](https://github.com/tursodatabase/turso), is a pre-release pinned to one commit; [Library choices](../decisions.md) gives the reason.

The code is licensed under the Apache License 2.0.
The process for accepting contributions is not decided yet.

## Platforms

| Platform | Status |
|---|---|
| x86_64 Linux | Built and run. The power-failure test runs here only, and needs KVM. |
| macOS on Apple silicon | Built and run. |
| Windows | Not supported: the database crate uses Unix domain sockets and file permissions. |

The build is a Nix flake with a pinned nightly Rust; the JavaScript of the pages is bundled with Rolldown.
A first build from an empty Nix store without the binary caches took 28 minutes, 23 GB of disk and 5.5 GB of memory on a 4-core Ubuntu machine; [Running a server](../running-ironstar.md#before-you-begin) lists the other requirements.
