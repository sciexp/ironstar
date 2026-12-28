<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="crates/ironstar/web/mark/name.dark.svg">
    <img src="crates/ironstar/web/mark/name.light.svg" alt="ironstar" height="48">
  </picture>
</h1>

ironstar is a web application that you run yourself. It keeps scientific tables together with their origin, license and units. It shows them as charts and runs a program of your own on them.

It is at an early stage. You load data by writing a small Rust program; the web pages have no upload.

## What works today

| Page | What it does |
|---|---|
| Data, `/data` | Lists the tables you have loaded, each with its source, license, checksum and contact person, and the unit and meaning of each column. If you correct a table and load it again, it becomes a new version, and the older one stays. |
| Chart, `/charts/<name>` | Draws the numeric columns of a table as bars. The table needs one column that identifies its rows, another column of numbers, and at most 10,000 rows. |
| Runs, `/runs` | Hands a table of at most 10,000 rows to your program and stores the table it returns. With that table it keeps the version of the data it came from and the checksum of your program. With more rows the run fails, and the page does not name the cause. The program can be in any language that reads and writes [Arrow](https://arrow.apache.org). The setting `IRONSTAR_WORKER` names it, with its full path. Without a program you can still let ironstar count the rows of a table on this page. |
| To-do list, `/todos` | A small example for developers. It uses the same event log and page updates as the runs. |

The runs and the to-do list update in the open page without a reload. A run goes on when you close the page. After a restart ironstar takes the run up again, so your program can be started more than once for one run.

Workspaces, which group dashboards and saved queries, can so far only be stored and read, through HTTP requests. ironstar cannot run a saved query yet. You can send an SQL query over HTTP, but the answer is only the number of rows. None of these has a page.

If several people use one ironstar, they can sign in through an OpenID Connect server that you provide. Each person then has their own runs and to-do entries.

## What is missing

**It is not ready for the open internet.** Signing in has not been tried in public, and nothing limits how often somebody can start to sign in. Until both are settled, let only a network of your own reach ironstar.

**A costly SQL query can use up the machine's memory.** ironstar answers or stops a query after 60 seconds at the latest. But a call such as `repeat('x', 1000000000)` is not covered by the memory limit and can go on after that time. Everybody who may use ironstar can send queries, so give access only to people you trust.

**People cannot edit a workspace together.** It has one owner; others can read it once it is made public, but cannot change it.

**A power failure was tried only while to-do entries were written.** In [the test](#the-power-failure-test) every confirmed entry was kept. The runs use the same log. What happens to the stored scientific tables has not been tried.

**There are no versions yet.** If you build on ironstar, name the commit you use.

## Start it

You need [Nix](https://nixos.org/download) with [flakes](https://wiki.nixos.org/wiki/Flakes) enabled, on Linux (x86_64) or on a Mac with Apple silicon.

### With a first table

ironstar comes without data. The repository has an example program that loads a table of three made-up days. Get the repository and open its development shell:

```sh
git clone https://github.com/sciexp/ironstar
cd ironstar
nix develop
```

`nix develop` first asks about the binary caches that ironstar names: servers with programs that are already compiled. With `y` to the questions that begin "do you want to allow", Nix downloads what these servers hold, if it trusts your account (`trusted-users` in its settings). Otherwise, and with `n`, it compiles everything. If you answer `n` to "permanently mark this value as trusted", Nix asks again the next time.

The first time this takes several minutes or longer, because Nix fetches and builds the tools. Then it opens a new shell and installs a git hook in the clone, which checks your commits.

In that shell, build the scripts and styles of the web pages, without which the program does not compile. Then load the table and start ironstar:

```sh
(cd crates/ironstar/web && bun install --frozen-lockfile && bun run build)
export IRONSTAR_DATA_DIR=data/tables
cargo run --example first_table "<your name>"
cargo run --package ironstar
```

The first `cargo run` compiles ironstar and all libraries it uses, so it takes much longer than later ones. Your name is stored as the person to ask about the data.

Open <http://localhost:3000/data> to see the table's description, and <http://localhost:3000/charts/days> to see its numbers as a chart. Ctrl-C stops ironstar.

`IRONSTAR_DATA_DIR` names the folder that holds the tables. Set it again in each new terminal: without it, ironstar starts and still lists the table, but has no charts and no queries. The list of loaded tables, the runs and the to-do entries are in a separate file, `data/ironstar.db`. Both paths start from the directory in which you start ironstar.

To load your own data, begin with [the example program](crates/ironstar/examples/first_table.rs) and [its description of the table](crates/ironstar/tests/all/days.rs). [A first table](crates/ironstar/README.md#a-first-table) explains what ironstar checks before it accepts a file, and [Runs](crates/ironstar/README.md#runs) how to connect a program that computes.

### Without the repository

```sh
nix run github:sciexp/ironstar
```

This starts ironstar in the current directory with an empty database and no folder for tables, so only the to-do list has something to try. Open <http://localhost:3000>.

Nix asks the same questions about the binary caches. They help only if they hold this version, and the same condition holds. Otherwise Nix compiles everything. From nothing it took about half an hour on a fast Linux machine; on a Mac expect longer.

### For other people in your network

Started as above, ironstar does not ask who you are. It therefore accepts connections only from the machine it runs on, and refuses to start if you configure it to accept others.

To open it to others, you need two things:

- an OpenID Connect server, where people [sign in](crates/ironstar/README.md#signing-in);
- a proxy that gives ironstar an `https://` address, because ironstar itself speaks only HTTP.

After that, a new person can do nothing until somebody grants them access. [Looking after it](crates/ironstar/README.md#looking-after-it) covers backups, health checks and stopping.

## How it is built

ironstar is written in Rust. It records what people and their runs do as events in a log, and never changes or deletes an event. So the text of a deleted to-do entry stays in the log. The lists on the pages are computed from these events; charts and results are read from the stored tables.

The picture shows one run in five steps. For each step it shows the event that is written and what the page then shows.

<picture>
  <source media="(max-width: 600px)" srcset="spec/flows/run-1.narrow.svg">
  <img src="spec/flows/run-1.svg" alt="An analysis in five steps. A person allows the use of the data and asks to compute with it: the page shows that it waits. The workflow starts the run, a worker gives the rows, and the workflow ends the run: the page shows the result, with the version of the data.">
</picture>

In the picture, the worker is your program. The workflow is the part of ironstar that starts it and saves how far the run is.

[Turso](https://github.com/tursodatabase/turso) keeps the events in one database file. ironstar uses a pre-release of it, 0.9.0-pre.10. The scientific tables are stored in [Lance](https://lance.org) and read with [DataFusion](https://datafusion.apache.org). The server renders the pages, and [Datastar](https://data-star.dev) updates them in the browser.

Many of the rules for what ironstar accepts and refuses are also written as a [specification](spec/README.md) in [Lean](https://lean-lang.org). Lean is a programming language in which such rules can be proved. The specification generates test cases for the Rust code. It also draws the picture above, and a check fails if the picture no longer matches it.

### The power-failure test

The test needs a Linux machine with KVM. It adds to-do entries and simulates a power failure at 100 moments. For each moment it replays the recorded disk writes up to that point and nothing after it. Every entry that ironstar had confirmed by then must still be there. Stored scientific tables are not tested.

To show that the test can find a loss, it is repeated with two deliberate faults. In one, the file system does not wait for the disk. In the other, ironstar confirms an entry before the disk has it.

It last ran on 27 December 2026, with Turso 0.9.0-pre.10. ironstar kept every confirmed entry in all 100 cuts. Each deliberate fault lost data in 20 of 20 cuts.

The result covers the code that was tested. This command shows whether you have the same code:

```sh
git rev-parse HEAD:crates/ironstar-database/src HEAD:crates/ironstar-event-store/src HEAD:Cargo.lock
```

For the tested code its three lines begin with `9a84fbd648fb`, `e23bbc2745f9` and `0c97b94bb115`. Other values mean that the code which writes the log, or a library, has changed since.

## Work on the code

Work in `nix develop`. Build the web pages' scripts and styles as above, and again whenever you change something in `crates/ironstar/web/`. Set `IRONSTAR_DATA_DIR` as above too, or there are no charts and no queries. Then:

```sh
just rust serve   # compile and start ironstar
just rust test    # run the Rust tests
just nix check    # run the checks for your kind of machine, without the power-failure test
just              # list the areas; `just rust` lists the commands of one
```

The power-failure test needs a Linux machine with KVM: `nix build .#legacyPackages.x86_64-linux.power-cut`.

ironstar is developed in another repository and published here from it.

## Read more

- [Running ironstar](crates/ironstar/README.md): signing in, backups, data and runs. Most settings are listed in [config.rs](crates/ironstar/src/config.rs).
- [Decisions](docs/decisions.md): which libraries ironstar uses, and why.
- [Specification](spec/README.md): the rules in Lean, with pictures of the to-do list, signing in, workspaces, queries and runs.
- [Crates](crates/README.md): how the Rust code is divided.
- [Reporting a vulnerability](.github/SECURITY.md).

The [guides](packages/docs/src/content/docs/guides) cover development, tests, secrets and deployment. The [older notes](docs/notes) are out of date. Most of them describe an earlier form of this repository or plans that were not carried out.

## License

[Apache License 2.0](LICENSE). Files taken from other projects keep their own licenses, listed in [THIRD-PARTY.md](THIRD-PARTY.md).
