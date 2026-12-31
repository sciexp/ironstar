# Getting started

This guide starts ironstar from a clone and follows one of the three bundled datasets, counts of algae and of the rotifers that eat them, from the source files to a figure on a page.
In the exercises you change the code at both ends: you add a data series to the line charts and remove a unit from the description of the dataset.
It assumes basic knowledge of Rust and SQL.

## Prerequisites

- x86_64 Linux, or a Mac with Apple silicon.
- Git.
- [Nix](https://nixos.org) with flakes enabled. If Nix is not installed, `bash scripts/bootstrap.sh`, run in the clone, installs it with flakes enabled. In an existing Nix installation, this line in `~/.config/nix/nix.conf` enables them:

  ```
  extra-experimental-features = nix-command flakes
  ```

Nix builds everything, compilers included, from the versions pinned in the repository.
It asks whether to use two binary caches, `nix-community.cachix.org` and this project's own, `cache.scientistexperience.net`; answer yes. If the Nix daemon trusts your operating-system user, as it does after a yes to the first question of `scripts/bootstrap.sh`, it downloads prebuilt binaries from them instead of compiling.
Without the caches, a first build on a 4-core Linux machine takes 28 minutes and 23 GB of disk.

## Build and start it

```sh
git clone https://github.com/sciexp/ironstar && cd ironstar
bash scripts/bootstrap.sh   # only where there is no Nix; then open a new terminal here
nix develop
```

`nix develop` opens the development shell, with the Rust toolchain, `bun` and `just`.
Every command from here on runs in that shell.

To try ironstar without changing it, `just look` is enough: Nix builds or downloads the finished program and starts it, with its data stored in `~/.local/state/ironstar/look`.
Sign-in is disabled there, so while it runs, every operating-system user on this machine can open it.

```sh
just rust serve
```

`just rust serve` first builds the CSS and JavaScript bundles of the pages if they are missing, because the crate `ironstar` does not compile without them.
Then it runs `cargo run --package ironstar -- --local`: the server listens on <http://127.0.0.1:3000>, disables sign-in, and stores its state in the directory `data`: the event log in `data/ironstar.db`, the tables in `data/tables`.

Open <http://127.0.0.1:3000/dashboard>.
On the first start, the server accepts requests before its datasets are ingested; the page then shows that its dataset "is being brought in", and shows the figures as soon as ingestion finishes.
It shows ten experiments as time series, as plots of rotifers against algae, and in a table, with the SQL query below each.
Links lead to the two other datasets, eight green algae in pairs at `/dashboard/pairs` and bacteria with their predator at `/dashboard/disturbed`; the steps below are the same for them.

## Code walkthrough: the dataset

| Step | Where |
|---|---|
| The source files, with their authors and license | `crates/ironstar/datasets/chemostat/` |
| The meaning of the columns, and the parser of the files | `crates/ironstar/src/application/chemostat.rs` |
| The validation that accepts or rejects a dataset | `accept` in `crates/ironstar-run/src/data_set.rs` |
| The table and the event | `Ingestions` in `crates/ironstar/src/application/ingestion.rs`, with `table_for` in `data.rs` in the same directory |
| Lines and points from a query result | `crates/ironstar/src/presentation/plot.rs` |
| The page | `crates/ironstar/src/presentation/dashboard.rs` |

### The description

A dataset is described before its files are parsed.
`Chemostats` in `chemostat.rs` implements the trait `Shape`, whose `layout` gives the name, kind, unit and meaning of each column:

```rust
number(
    "algae",
    "10⁶ cells/ml",
    "density of the prey, a single-celled alga",
),
```

`experiment` and `day` together are the primary key, so each row must have a unique pair of them.
For each of the ten files, a `SourceFile` states the origin, the SHA-256, the license and the download date.

### Reading

`read` parses the text of the files into rows, or returns an error with the line that it cannot parse.
The files contain `NaN` where nothing was counted; `sample` converts that to `None`, and the table stores it as a missing value and never as a zero.

### Validation

`accept` is the only function that constructs a `DataSet`.
It checks that the required metadata is present, compares the checksums of the files with the stated ones and parses the files, and it rejects the whole dataset with the reason if metadata is missing, a checksum differs, a line cannot be parsed or a key is duplicated.
Its rules are also specified in Lean 4, in `spec/Ironstar/Data.lean`; the specification exports 1,026 test vectors with the expected results, and `crates/ironstar-run/tests/data_cases.rs` tests that the Rust code returns the same results.

### The table and the event

A durable workflow, in `crates/ironstar/src/application/ingestion.rs`, writes the rows into a new [Lance](https://github.com/lance-format/lance) table, `chemostat-1`, in its own subdirectory of `data/tables`, with the whole description in its metadata.
Then, in one transaction, it appends two events to the event log: `MayBeUsed`, with the description, the name of the table and the checksum of the program that parsed the files, and the event that marks the ingestion request as finished.
Until the event `MayBeUsed` is stored, no query can read the table.
You can inspect the event log while the server is stopped; never open the database file while ironstar runs.
The development shell does not include `sqlite3`; `nix shell nixpkgs#sqlite` provides it.

```sh
sqlite3 data/ironstar.db "select aggregate_type, aggregate_id, event_type from events where aggregate_type = 'Data'"
```

```
Data|chemostat|MayBeUsed
Data|algae_pairs|MayBeUsed
Data|disturbances|MayBeUsed
```

The three datasets are ingested concurrently, so their order can differ.

`ironstar --local` requests ingestion of the datasets on its first start, and again when the ironstar executable has changed: it then compares the rows and the description with those of the newest version, and creates a new version only if they differ.
Restarting the same build resumes an interrupted ingestion.
It requests a dataset again only if its ingestion failed, its table is missing, or a newer version was published by another build or program.
A missing table is ingested again as a new version, even if the content is the same.

### From a query to a figure

The page queries the table in SQL, through [DataFusion](https://datafusion.apache.org).
This is the query for one figure, as the page shows it under "SQL":

```sql
select day, algae, rotifers, nitrogen
from chemostat
where experiment = 'C1'
order by day
```

`Lines` in `plot.rs` converts the query result into an option object for [Apache ECharts](https://echarts.apache.org): one line per column, in vertically stacked plots, interrupted where a value is missing.
It takes the name and the unit of each axis from the description, so they are stated in one place.
`common_ends` gives the small figures the same axis ranges, so that their heights can be compared.
The option object is embedded in the page as an attribute of the element `ds-echarts`, and the browser renders the chart.

## Exercises

Start the development server instead of `just rust serve`:

```sh
just develop
```

It rebuilds and restarts the server after each saved Rust file, which takes some 20 seconds, and the open page reloads automatically.
After a change to a style sheet, reload the page yourself. Stop the development server with Ctrl-C.

**1. Plot the eggs too.**
The files also contain counts of the rotifers' eggs, and the table stores them in the column `eggs`.
In `dashboard.rs`, add the column to the query in `drawn`:

```rust
"select day, algae, rotifers, eggs, nitrogen\nfrom {CHEMOSTAT}\nwhere experiment = '{experiment}'\norder by day"
```

and plot it, a few lines below:

```rust
let over_time_config = config(ChartType::Line, "day", &["algae", "rotifers", "eggs"]);
```

Reload the page: each time-series figure has a third line, "eggs (eggs/ml)", with its unit from the description.

**2. Remove a unit.**
In `chemostat.rs`, replace `"10⁶ cells/ml"` with `""`.
The page now reports above the figures that the dataset "could not be brought in", with the time and the reason, "not known: unit of algae".
The figures are still there, because version 1 was accepted with its unit and remains available.
Stop the server, move the directory `data` away and start again: now there is no accepted version, and the page shows the error and no figures.
Restore the unit when you are done.

Before a commit, `just rust check` runs the formatting check, lints and all tests.

## Next steps

- [Loading data](loading-data.md): a dataset of your own, from a CSV file.
- [Analysis programs](analysis-programs.md): a durable run that passes a table to a program and stores the table it returns.
- [Tutorial: to-do list](to-do-list.md): the other half of ironstar, shown on the to-do list: business rules, events and a live page.
- [Architecture](../concepts/architecture.md): the names of the design patterns, and how the event log, the workflows and the pages fit together.

To uninstall ironstar, leave the shell, delete the clone, and run `nix-collect-garbage`.
