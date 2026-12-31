# ironstar

![A data file is checked and stored. Commands decide what happens to it. From the storage, queries feed charts and tables, and analysis programs read a table and return one. Below all of it stand the specification in Lean and the tests that compare it with the program.](images/overview.svg)

ironstar is a web application for scientific data, written in Rust, to run, to read and to fork.
A published dataset is checked before it is stored, every figure shows its units and the query that it comes from, and programs of your own can compute on the tables.
It comes with three datasets, so it shows something from the first start.

**Is it ready for production? No.**
It has no release, it runs on one machine, and data enter it through a program in Rust that you write: there is no page to upload a file.
[Known limitations](reference/status.md) has the whole list.

## Try it

With [Nix](https://nixos.org) on x86_64 Linux or a Mac with Apple silicon:

```sh
nix run github:sciexp/ironstar -- --local
```

Then open <http://127.0.0.1:3000/dashboard>.
`--local` means without sign-in, so use it on your own machine only.
[Getting started](guides/getting-started.md) has the installation of Nix, how long the first build takes, and a first change to the code.

## What it looks like

![The dashboard: the longest experiment, algae above and rotifers below, over 374 days, each with its unit at the axis and the query one click away.](images/dashboard.png)

A page is made by the server and also fits a narrow window, such as a phone's.

## What it adds to a web framework

ironstar is an [axum](https://github.com/tokio-rs/axum) server whose pages update themselves with [Datastar](https://data-star.dev), as others do with htmx.
To that it adds:

- **Data that say what they are.** No table gets in without its origin, license and checksum and the unit and meaning of each column. Axes take their names from there, and earlier versions stay.
- **Long computations.** A program in any language reads a table and returns one. The run survives a restart of the server, and its result names the data and the program it came from.
- **A history.** What somebody decided is stored as an event, the same request sent twice is carried out once, and an open list follows what the same person does in another window.
- **Sign-in with rights,** at a provider that you have already.
- **Rules written twice,** as a specification in Lean and as a program in Rust, and tests that compare the two.

The price: Nix, a nightly Rust, and code for each new table.
Events are stored with [Turso](https://github.com/tursodatabase/turso) in one file, tables with [Lance](https://github.com/lance-format/lance); [DataFusion](https://datafusion.apache.org) answers the SQL.

## What it takes to run

- **One machine:** one process, one database file and one folder of tables. There is no database server to run beside it.
- **Memory:** about 80 MB with the three included datasets, for the release build on Linux after each page was opened a few dozen times. A large query or an analysis program needs more, and [Settings and limits](running/settings-and-limits.md#tables-analysis-programs-and-sql) says how much.
- **The first build:** about half an hour on a machine with four cores, and 23 GB of disk, unless Nix can download it.
- **When it stops or the power fails:** nothing that it had answered with success is lost, and work that was under way goes on at the next start. [Power loss and crashes](reference/durability.md) says what is tested and what is not.

## Where to begin

| You want to | Page |
|---|---|
| see how a file becomes a figure | [From file to figure](concepts/from-file-to-figure.md) |
| bring in data of your own | [Loading a table](guides/loading-a-table.md) |
| have a program of your own compute on a table | [Analysis programs](guides/analysis-programs.md) |
| know what is proved and what is tested | [Specification and tests](concepts/specification-and-tests.md) |
| begin an application of your own | [Starting your own application](guides/your-own-application.md) |
| add a feature | [Adding a button for a command](guides/adding-a-command.md) |
| deploy it for several people, who log in | [Running a server](running-ironstar.md) |
| get yesterday's data back | [Backup and restore](running/backup-and-restore.md) |

The principles behind the design, with their literature, are in the [README](../README.md#principles) of the repository.
