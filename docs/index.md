# ironstar

![A data file is validated and stored. Commands are decided by rules and recorded as events. Queries on the stored tables feed charts and tables, and analysis programs read a table and return one. Below all of it are the formal specification in Lean and the tests that compare the Rust implementation with it.](images/overview.svg)

ironstar is a reference web application for scientific data, written in Rust, to run, to read and to fork.
A dataset is validated before it is stored, every figure shows its units, the figures on the dashboards also show their SQL query, and your own analysis programs can compute on the tables.
It includes three example datasets, so it has data to show from the first start.

**Is it ready for production? No.**
It has no release, it runs on one machine, and data enter it through a Rust program that you write: there is no page to upload a file.
[Known limitations](reference/known-limitations.md) has the full list.

## Try it

With [Nix](https://nixos.org) on x86_64 Linux or a Mac with Apple silicon:

```sh
nix run github:sciexp/ironstar -- --local
```

Then open <http://127.0.0.1:3000/dashboard>.
`--local` disables sign-in, so use it on your own machine only.
[Getting started](guides/getting-started.md) covers the installation of Nix, the duration of the first build, and a first change to the code.

## What it looks like

![The dashboard: the longest experiment, algae above and rotifers below, over 374 days, each with its unit at the axis and the query in a collapsed section.](images/dashboard.png)

Pages are rendered on the server, and their layout adapts to narrow windows, such as on a phone.

## What it adds to a web framework

ironstar is an [axum](https://github.com/tokio-rs/axum) server whose pages update themselves with [Datastar](https://data-star.dev), a hypermedia library comparable to htmx.
It adds:

- **Datasets with metadata.** A dataset is rejected unless its origin, license and checksum and the unit and meaning of each column are stated. Most axis labels are taken from this metadata, some figures of two example datasets have fixed ones, and earlier versions are preserved.
- **Long-running computations.** An analysis program in any language reads a table and returns one. The run survives a restart of the server, and its result records the dataset version and the program that it was computed from.
- **An event log.** Each accepted change is stored as events, a request repeated with the same idempotency key is executed once, and a page that shows a list, such as the to-do list, updates live when the same user changes the list in another window.
- **Sign-in and permissions,** with an identity provider that you already have.
- **A formal specification** of the rules in Lean, their implementation in Rust, and tests that compare the two.

The costs: Nix, a nightly Rust toolchain, and code for each new table.
Events are stored with [Turso](https://github.com/tursodatabase/turso) in one file, tables with [Lance](https://github.com/lance-format/lance); [DataFusion](https://datafusion.apache.org) executes the SQL queries.

## What it takes to run

- **One machine:** one process, one database file and one directory of tables. No separate database server is needed.
- **Memory:** about 80 MB with the three example datasets, for the release build on Linux after each page was opened a few dozen times. A large query or an analysis program needs more, and [Settings and limits](running/settings-and-limits.md#tables-analysis-programs-and-sql) says how much.
- **The first build:** about half an hour on a machine with four cores, and 23 GB of disk, unless Nix can download it from a binary cache.
- **After a stop or a power failure:** no command that the server has acknowledged with success is lost, every published dataset still has its rows, and unfinished runs and ingestions resume at the next start; an SQL query that was running is recorded as failed. [Power loss and crashes](reference/durability.md) says what is tested and what is not.

## Where to begin

| You want to | Page |
|---|---|
| see how a file becomes a figure | [Data pipeline](concepts/data-pipeline.md) |
| ingest your own data | [Loading data](guides/loading-data.md) |
| run your own analysis program on a table | [Analysis programs](guides/analysis-programs.md) |
| know what is proved and what is tested | [Verification](concepts/verification.md) |
| start an application of your own | [Building your own application](guides/your-own-application.md) |
| add a feature | [Tutorial: to-do list](guides/to-do-list.md) |
| deploy it for several users, with sign-in | [Running a server](running-ironstar.md) |
| restore data from a backup | [Backup and restore](running/backup-and-restore.md) |

The design principles, with references to the literature, are in the [README](../README.md#principles) of the repository.
