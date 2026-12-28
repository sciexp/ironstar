<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="crates/ironstar/web/mark/name.dark.svg">
    <img src="crates/ironstar/web/mark/name.light.svg" alt="ironstar" height="40">
  </picture>
</h1>

ironstar is a self-hosted web application, written in Rust, for keeping scientific tables together with their provenance and for running analysis programs on them.
A table is admitted only when its origin, the SHA-256 checksum of each source file, its license terms (or the statement that none are given), the day it was downloaded, a person to ask, and the unit and meaning of every column are stated.
You state these in Rust code, which also parses your files.
Every admitted version is immutable.
An analysis program is an executable of your own in any language, one for each server, which ironstar starts with the rows of one table (at most 10,000 today) and whose output it stores as a new table, together with the version of the dataset it was computed from and the checksum of the executable file.
Such a computation, called a run, continues after the server is restarted or killed.

It is one program, and it keeps its state in two places on one machine: a single database file and a folder of tables in [Lance](https://github.com/lancedb/lance), a columnar file format in which every table keeps its versions.
There is no database server and no message broker.
The pages are HTML rendered by the server; the browser loads one bundled script, which applies the server's updates and draws the charts, and holds no application state.

## What it keeps about a table

This is what the page `/data` shows for the example table `days`, which has three rows; the checksums are shortened here.

```text
days, version 1
Origin: made up for ironstar. Fetched on 2026-12-26. License: CC0.
SHA-256 of the file: 9eb1eb22c501…
Whom to ask: you@example.org.
SHA-256 of the program that read it: (64 hexadecimal digits)

Column  What          Unit              Meaning
day     whole number  day of the month  the day that was counted on
count   whole number  things            how many there were
```

And this is the part of the Rust that states the columns, from [`crates/ironstar/tests/all/days.rs`](crates/ironstar/tests/all/days.rs):

```rust
fn layout(&self) -> Layout {
    let column = |name: &str, unit: &str, meaning: &str| Column {
        name: name.to_owned(),
        kind: Kind::WholeNumber,
        unit: Some(InUnit::Unit(unit.to_owned())),
        meaning: meaning.to_owned(),
    };
    Layout {
        version: 1,
        columns: vec![
            column("day", "day of the month", "the day that was counted on"),
            column("count", "things", "how many there were"),
        ],
        key: vec!["day".to_owned()],
    }
}
```

The whole description of this table is that file of 98 lines: a row type, the columns above, which column is the key, a function that parses the text of the CSV file into rows, and the origin, checksum, license and download day of the file.
Where the complete set of rows is known beforehand, as the three days are here, you also list the keys that must be present; otherwise you list none.
A column is described as a whole number, a decimal number (the page calls it "number"), a text, a count, an estimate, or a code from a named release of an ontology.
It is stored as one of three types: an unsigned 32-bit whole number, which is never missing, or a 64-bit floating-point number or a text, either of which may be missing.
So negative and larger whole numbers go in as decimals, and there is no type for dates or times, which go in as text.
A second file of 52 lines, [`crates/ironstar/examples/first_table.rs`](crates/ironstar/examples/first_table.rs), admits it.
So a CSV is parsed by a function you write; ironstar then refuses the file if its checksum is not the stated one, if a key occurs twice, if a field of the description is empty, or, where you listed the expected keys, if one of them is missing or another one is there.
Your code can live in a clone of this repository, as the example does, or in a program of your own that depends on ironstar's crates by Git commit; the second was not tried.
Each source file is read into memory whole, as text.
The code has no limit on the number of rows at admission; the largest table that was admitted was not measured.

## For whom

The first reader is a scientist or a small group who write software, are willing to write the Rust above, and want one server that answers, for any result, which version of which data it came from and the checksum of the executable file that produced it.
The analysis itself can be in any language, but every table enters through a small Rust program, so someone who writes only Python needs a colleague for that part.
The second is a developer who wants to read or reuse a complete event-sourced application in Rust: the crates for the event store, sign-in and live pages are separate from the application, and the business rules are checked against an executable specification in Lean 4.

It is not for you if you need any of the following.

- A release to depend on. There is none.
- More than one server process on the same data.
- An upload page or an import command. A table enters through Rust code only.
- SQL that returns rows. The query endpoint reports today only whether a query runs and how many rows it has; see [Getting rows out](#getting-rows-out).
- An interactive analysis environment. ironstar starts your program and stores what it returns; it is not a notebook.
- Windows. It was never tried there.

## State and risks

No release and no tag exist, every crate has the version `0.0.0`, and none is on crates.io.
Whoever builds on ironstar names a commit.
The development happens in another repository, which is not public, and this one is published from it; how contributions are taken is not decided.

The pages include a to-do list.
It is there as the smallest complete example of how the program is built, and it is the only part whose durability under power loss was tested; see [The power-failure test](#the-power-failure-test).
The path of your own data, through the Lance tables, was not tested in that way.

Three limits matter to anyone who brings data:

- **An analysis program cannot be given a table of more than 10,000 rows.** The run then fails with "the data cannot be read". Counting rows, the one computation that is built in, has no such limit.
- **The backup command does not include the tables.** `ironstar copy <new file>` copies the database file while the server runs. The folder of Lance tables has to be copied as well, and a database restored without it names tables that are missing; [`docs/running-ironstar.md`](docs/running-ironstar.md) has the order and the restore.
- **Stored records are not converted when the program changes.** ironstar's own record of what was done is a log of events, each stored with the version number of its format. A program that expects another number refuses to read the event, and no conversion of old events (upcasting) exists yet.

| Area | What is known |
|---|---|
| Platforms | Built and run on x86_64 Linux and on macOS on Apple silicon. |
| Toolchain | A pinned nightly Rust. The database library, [Turso](https://github.com/tursodatabase/turso), reads and writes SQLite's file format and is a pre-release, taken from one commit; [`docs/decisions.md`](docs/decisions.md) says why. |
| The database file | It is in SQLite's format, and a tool such as `sqlite3` must not open it while ironstar runs: nothing stops it, and both would write as if they were alone. A second ironstar on the same file is refused. |
| Deletion | Nothing is ever removed from the event log, so the text of a deleted to-do entry, like everything else a request carried, stays in the database file. Decide before you start whether personal data may go in. |
| Analysis programs | Your program runs as the server's operating-system user and is not sandboxed. |
| Running it for others | Without sign-in settings, ironstar accepts only a loopback address and treats every request as the same user. Sign-in through OpenID Connect was tried against a test provider only, never on a public server. |
| Scale | Nothing is cached, and current state is recomputed from the event log on every request. This was not measured on a large log. |
| Older documentation | The site under `packages/docs` describes earlier plans and will be replaced. |

## Trying it

There is no quick look: no hosted instance, no screenshots, no binary to download.
Both ways below compile ironstar on your machine, which takes about half an hour.
Take the first if you only want to see the pages and the to-do list.
Take the second if you want to judge it for your own data; it includes everything the first shows, so there is no reason to do both.

Both need [Nix](https://nixos.org/download/), a package manager that builds everything, compilers included, from the versions this repository pins.
The commands use Nix's flakes, which a default installation has switched off: add the line `experimental-features = nix-command flakes` to `~/.config/nix/nix.conf`.
Nix asks whether to allow two binary caches, which are servers that deliver finished builds: `nix-community.cachix.org` and `cache.scientistexperience.net`.
With "yes" you run binaries that those servers built and signed; with "no", or under an account that the Nix daemon does not trust, the same things are compiled on your machine and nothing else changes.
Whether ironstar builds without Nix was never tried: the source is an ordinary Cargo workspace with a pinned toolchain, and the pages' script is built with bun, but every recipe here assumes the Nix shell.

### The pages only

```sh
mkdir ironstar-trial && cd ironstar-trial
nix run github:sciexp/ironstar
```

From an empty Nix store and without the caches this took about half an hour on a fast Linux machine; on a Mac it was not measured.
This command runs the development build; the optimized one is the package `ironstar-release`, which [`docs/running-ironstar.md`](docs/running-ironstar.md) installs.
The program creates `./data/ironstar.db` in the current directory and listens on <http://127.0.0.1:3000>.
It has no tables, so the to-do list at <http://127.0.0.1:3000/todos> is the only page with something to do.
Open it in two windows and add an entry in one: the other shows it without a reload.
Stop the program with Ctrl-C and start it again: the entries are still there.

### With a first table

This way also needs Git.
On a clean Ubuntu machine with 4 cores and no caches it took 28 minutes to the first table, 23 GB of disk and at most 5.5 GB of memory.

```sh
git clone https://github.com/sciexp/ironstar && cd ironstar
nix develop
```

`nix develop` opens a new shell with the compilers and tools, so paste the rest only once its prompt is there.
Entering that shell installs a Git hook in the clone, which checks commits made there; it matters only if you commit.

```sh
(cd crates/ironstar/web && bun install --frozen-lockfile && bun run build)
IRONSTAR_DATA_DIR=data/tables cargo run --example first_table you@example.org
IRONSTAR_DATA_DIR=data/tables just rust serve
```

The first line builds the style sheet and the script of the pages.
The second admits the example table and prints `days, version 1, may be used`.
Its argument is the person to ask about the data, and any text will do; a second run with the same argument changes nothing, and with another person it admits version 2.
The third starts the server.
`IRONSTAR_DATA_DIR` names the folder for the Lance tables.
Without it the example refuses to run, and the server starts without tables, as on the first way.
The database file is `data/ironstar.db` in the clone, unless `IRONSTAR_DATABASE` names another.
Run the example while the server is stopped: a second ironstar process on the same database file is refused.

Then look at two pages.

- <http://127.0.0.1:3000/data> shows what the first section of this page quotes, and links to a bar chart of the table.
- <http://127.0.0.1:3000/runs> offers to count the rows of `days` over a number of seconds. Start a run of 20 seconds, stop the server with Ctrl-C while the page says "runs", and start it again: the run is taken up and finishes with 3 rows.

To remove it all again, leave the shell, delete the clone, and run `nix-collect-garbage`, which deletes what Nix built and nothing else refers to.

### Your own analysis program

Set `IRONSTAR_WORKER` to the full path of an executable, and the runs page offers to hand a table to it.
A server has exactly one such program, and it is started without arguments, so a run cannot choose among programs or pass parameters.
A table of more than 10,000 rows cannot be handed to it.
It reads all rows of the table from standard input and writes its result to standard output, both as an [Arrow IPC stream](https://arrow.apache.org/docs/format/Columnar.html#serialization-and-interprocess-communication-ipc).
pyarrow was tried in both directions; R's arrow reads and writes the format and was not tried; a table with text written by polars is refused.
Its environment is empty, so a Python script has to name the `python` of a virtual environment by full path in its first line; it then imports that environment's packages, as tried on macOS and on Ubuntu.
The checksum that ironstar records is that of the file it starts: for a script that is the script, and neither the interpreter nor the packages.
A run "continues" after a restart by starting the interrupted attempt anew, and a failed attempt is repeated, so the program can run more than once for one run: keep it free of side effects that must not happen twice.
A run whose attempt the server does not survive ten times is ended as failed with "it could not be carried on; ask for it again". Only kills count: an orderly restart adds none, and one between two kills takes none back.
[`docs/running-ironstar.md`](docs/running-ironstar.md) has the limits and what happens on failure, and [`crates/ironstar-analytics-infra/README.md`](crates/ironstar-analytics-infra/README.md) has a complete program in Python and how units and meanings travel.

### Getting rows out

ironstar does not yet hand rows to a caller.
The page of a finished run shows at most 100 rows of its table.
For more, open the Lance table yourself; a result was read in Python with `lance.dataset("<IRONSTAR_DATA_DIR>/run-<id>.lance").to_table()`.
There is an endpoint for SQL, `POST /analytics/api/queries`, but it reports only how many rows a query has, on the newest version of each dataset, so `select count(*) …` answers "1 row"; [`docs/running-ironstar.md`](docs/running-ironstar.md) has the rest.

## How it is built

This section is for the reader who wants to read, change or reuse the code; to use ironstar you can skip it.
[`crates/README.md`](crates/README.md) explains each of these patterns, with the identifiers of the source, which are plain English words and seldom the established terms.

- **Event sourcing.** What was done is stored as events in one append-only table, and current state is computed by replaying the events of one stream. There are no snapshots and no stored projections: every command and every page replays.
- **Decider.** The rules of each aggregate are pure functions `decide` and `evolve` in the `Decider` struct of [fmodel-rust](https://github.com/fraktalio/fmodel-rust); its code for loading and saving is not used.
- **One write transaction per command.** Writes are serialized by the database's write lock. This is not optimistic concurrency control: a command carries no expected version, so a command composed from an outdated page is decided on the current state. A command that arrives again under the idempotency key it was sent with is answered with the events that were stored the first time; one that is sent twice without a key is decided twice.
- **Commands and queries on separate paths,** without a separate store for reading.
- **Hypermedia with server-sent events.** The server renders HTML, and [Datastar](https://data-star.dev) replaces fragments of an open page. A notification inside the process only tells a page to read the event log again, so there is no outbox.
- **Durable execution.** A run is a workflow in [duroxide](https://github.com/microsoft/duroxide), stored in the same database file and started in the same transaction as the event that requests it. Its steps are executed at least once.
- **Versioned tables.** Each version of a dataset is a Lance table that is never rewritten. The table is written first and the event that names it second, which is an ordering between two stores and not a transaction. SQL runs in [DataFusion](https://datafusion.apache.org).

The picture shows one run across the five places where something happens.
It is generated from the specification, and a check fails when the two differ.

<picture>
  <source media="(max-width: 600px)" srcset="spec/flows/run-1.narrow.svg">
  <img src="spec/flows/run-1.svg" alt="A person admits the dataset days and asks for a computation on it. The workflow starts the run, makes one attempt in which the analysis program returns a table, and ends the run. The event log receives four events in turn: data may be used, requested, started, finished. The page shows no run, waiting, running, and then finished with the table and the dataset version it came from.">
</picture>

[`spec/`](spec/README.md) holds a specification in Lean 4, a functional language that is also a proof assistant.
The Lean definitions print test cases, which the Rust tests replay and must answer alike, and a script plants 165 hand-written faults in the specification, each of which must be noticed.
What this does not show: the theorems are about the Lean definitions and prove nothing about the Rust, the comparison covers only the inputs in the case files, and the specification lists a large part of itself as planned and not yet implemented.

## The power-failure test

The claim tested is this: every command that ironstar answered with success is in the event log after power is cut at any moment.

The test (`modules/database/power-cut.nix`) runs ironstar in a virtual machine on an ext4 file system whose block device records every write (`dm-log-writes`).
It sends 120 commands that each create a to-do entry, marks the record after each answer, and has `ironstar copy` make a backup halfway.
It then rebuilds the disk as it would be after a power cut at 100 points spread over the record and opens the database from each.
The database must pass SQLite's integrity check and hold every answered event and at most one more, the one whose answer the cut prevented: never fewer, never two more.
Where the backup was complete before the cut, it must pass the integrity check as well.

Last run: 28 December 2026, with Turso 0.9.0-pre.10 at its commit `c1021adcf0f9`.
Every answered event was present after each of the 100 cuts.
The test was also seen to fail when it should: with the file system's flushes turned off (`barrier=0`), and with a build of ironstar whose database does not wait for the disk at a commit (`PRAGMA synchronous = NORMAL`), data was lost in 20 of 20 cuts each.

What it does not cover: any command other than creating a to-do entry, the Lance tables, and any file system other than ext4.

The result holds for the code it ran on.
Compare your checkout with it:

```sh
git rev-parse HEAD:crates/ironstar-database/src HEAD:crates/ironstar-event-store/src HEAD:Cargo.lock
```

The three hashes of the tested code begin with `9a84fbd648fb`, `312985923688` and `17299fe7ec52`.
If one of yours differs, the database layer, the event store or a dependency has changed since, and the result above does not cover your code until the test is run again.
It needs an x86_64 Linux machine with KVM:

```sh
nix build .#legacyPackages.x86_64-linux.power-cut
```

## Where to go next

| You want to | Open |
|---|---|
| Run it for other people: installation, settings, sign-in, backup and restore, updating | [`docs/running-ironstar.md`](docs/running-ironstar.md) |
| Load your own data | "Loading a table" on [`crates/ironstar/README.md`](crates/ironstar/README.md), which has the steps; the types a table is described with are on [`crates/ironstar-run/README.md`](crates/ironstar-run/README.md) |
| Connect your own analysis program | [`docs/running-ironstar.md`](docs/running-ironstar.md) for the setting and the limits; [`crates/ironstar-analytics-infra/README.md`](crates/ironstar-analytics-infra/README.md) for what a program reads and writes, with a complete one in Python |
| Change the code, or reuse a crate | [`crates/README.md`](crates/README.md), then the README of the crate |
| Change a rule, or understand the checks against the specification | [`spec/README.md`](spec/README.md) |
| Change the build, the checks or the development shell; keep a fork | [`modules/README.md`](modules/README.md); [`.github/workflows/README.md`](.github/workflows/README.md) says what GitHub runs in a fork |
| Change how the pages look and behave | [`DESIGN.md`](DESIGN.md) |
| Know why a library was chosen | [`docs/decisions.md`](docs/decisions.md) |

In the development shell, `just` lists the recipe groups; `just rust test` runs the Rust tests, `just spec check` the checks of the specification, and `just nix check` everything the continuous integration runs.

## License

Apache License 2.0; see [`LICENSE`](LICENSE).
[`THIRD-PARTY.md`](THIRD-PARTY.md) lists the files that come from other projects and keep their own licenses.
