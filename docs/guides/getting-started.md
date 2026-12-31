# Getting started

This guide starts ironstar from a clone and follows one of the three datasets that come with it, counts of algae and of the rotifers that eat them, from the published files to a figure on a page.
At the end you change both ends yourself: a line more in the figures, and a unit less in the description.
It assumes some Rust and SQL.

## Prerequisites

- x86_64 Linux, or a Mac with Apple silicon.
- Git.
- [Nix](https://nixos.org) with flakes. Where there is no Nix, `bash scripts/bootstrap.sh`, run in the clone, installs it with flakes switched on. In a Nix that you have already, this line in `~/.config/nix/nix.conf` switches them on:

  ```
  extra-experimental-features = nix-command flakes
  ```

Nix builds everything, compilers included, from the versions the repository pins.
It asks whether to use two binary caches, `nix-community.cachix.org` and `cache.scientistexperience.net`, which is this project's own; answer yes, and if the Nix daemon trusts your account, as it does after a yes to the first question of `scripts/bootstrap.sh`, it downloads finished builds from them instead of compiling.
Without the caches, a first build on a 4-core Linux machine takes 28 minutes and 23 GB of disk.

## Build and start it

```sh
git clone https://github.com/sciexp/ironstar && cd ironstar
bash scripts/bootstrap.sh   # only where there is no Nix; then open a new terminal here
nix develop
```

`nix develop` opens the development shell, with the Rust toolchain, `bun` and `just`.
Every command from here on runs in that shell.

To look at ironstar without changing it, `just look` is enough: Nix builds or downloads the finished program and starts it, and its data lie in `~/.local/state/ironstar/look`.
Nobody has to sign in there, so while it runs every account of this machine can open it.

```sh
just rust serve
```

`just rust serve` first builds the style sheet and the script of the pages if they are missing, because the crate `ironstar` does not compile without them.
Then it runs `cargo run --package ironstar -- --local`: the server listens on <http://127.0.0.1:3000>, asks nobody to sign in, and keeps its state in the folder `data`: the log in `data/ironstar.db`, the tables in `data/tables`.

Open <http://127.0.0.1:3000/dashboard>.
At the first start the server answers before its datasets are in; the page then says that its dataset is being brought in, and shows the figures as soon as it is there.
It shows ten experiments: over time, rotifers against algae, and in a table, with the SQL below each.
Links lead to the two other datasets, eight green algae in pairs at `/dashboard/pairs` and bacteria with their predator at `/dashboard/disturbed`; the steps below are the same for them.

## Code walkthrough: the dataset

| Step | Where |
|---|---|
| The published files, with their authors and license | `crates/ironstar/datasets/chemostat/` |
| What the columns mean, and how the files are read | `crates/ironstar/src/application/chemostat.rs` |
| The check that accepts or refuses a dataset | `accept` in `crates/ironstar-run/src/data_set.rs` |
| The table and the event | `Ingestions` in `crates/ironstar/src/application/ingestion.rs`, with `table_for` in `data.rs` beside it |
| Lines and points from the answer of a query | `crates/ironstar/src/presentation/plot.rs` |
| The page | `crates/ironstar/src/presentation/dashboard.rs` |

### The description

A dataset is described before it is read.
`Chemostats` in `chemostat.rs` implements the trait `Shape`, whose `layout` names each column with its kind, its unit and its meaning:

```rust
number(
    "algae",
    "10⁶ cells/ml",
    "density of the prey, a single-celled alga",
),
```

`experiment` and `day` together are the key, so each row must have its own pair of them.
For each of the ten files a `SourceFile` states the origin, the SHA-256, the license and the day of the download.

### Reading

`read` turns the text of the files into rows, or answers with the line that it cannot read.
The files write `NaN` where nothing was counted; `sample` makes that `None`, and in the table it is a missing value and never a zero.

### Validation

`accept` is the only function that makes a `DataSet`.
It compares the files with the stated checksums, reads them, and refuses the whole dataset with the reason if a fact is lacking, a line cannot be read or a key is there twice.
Its rules are written a second time in Lean 4, in `spec/Ironstar/Data.lean`; the specification prints 1,026 cases with the right answers, and `crates/ironstar-run/tests/data_cases.rs` requires the same answers of the Rust.

### The table and the event

A durable workflow, in `crates/ironstar/src/application/ingestion.rs`, writes the rows into a new [Lance](https://github.com/lance-format/lance) table, `chemostat-1`, in a folder of its own under `data/tables`, with the whole description in its metadata.
Then it appends the event `MayBeUsed` to the log, with the description, the name of the table and the checksum of the program that read the files, and in the same transaction the end of the request that asked for the dataset.
Until that event is stored no query can read the table.
With the server stopped you can look at it; never open the file while ironstar runs.
The development shell has no `sqlite3`; `nix shell nixpkgs#sqlite` brings one.

```sh
sqlite3 data/ironstar.db "select aggregate_type, aggregate_id, event_type from events where aggregate_type = 'Data'"
```

```
Data|chemostat|MayBeUsed
Data|algae_pairs|MayBeUsed
Data|disturbances|MayBeUsed
```

The three come in beside each other, so their order can differ.

`ironstar --local` asks for the datasets at its first start, and again when the program has changed: it then compares the rows and the description with those of the newest version, and makes a new one only if they differ.
A start of the same program asks for nothing.
### From a query to a figure

The page asks the table in SQL, through [DataFusion](https://datafusion.apache.org).
This is the query of one figure, as the page shows it under "SQL":

```sql
select day, algae, rotifers, nitrogen
from chemostat
where experiment = 'C1'
order by day
```

`Lines` in `plot.rs` turns the answer into the drawing instructions of [Apache ECharts](https://echarts.apache.org): a line for each column, below each other, broken where a value is missing.
It takes the name and the unit of each axis from the description, so they are stated in one place.
`common_ends` gives the small figures the same scale, so that their heights can be compared.
The instructions stand in the page as an attribute of the element `ds-echarts`, and the browser draws them.

## Exercises

Start the edit loop in place of `just rust serve`:

```sh
just develop
```

It builds and starts the server again after each saved Rust file, which takes some 20 seconds, and the open page loads again.
A changed style sheet is there when you load the page again. Stop it with Ctrl-C.

**1. Draw the eggs too.**
The files also count the rotifers' eggs, and the table has them in the column `eggs`.
In `dashboard.rs`, ask for the column in the query of `drawn`:

```rust
"select day, algae, rotifers, eggs, nitrogen\nfrom {CHEMOSTAT}\nwhere experiment = '{experiment}'\norder by day"
```

and draw it, a few lines below:

```rust
let over_time_config = config(ChartType::Line, "day", &["algae", "rotifers", "eggs"]);
```

Load the page again: each figure over time has a third line, "eggs (eggs/ml)", with its unit from the description.

**2. Take a unit away.**
In `chemostat.rs`, replace `"10⁶ cells/ml"` by `""`.
The page now says above the figures that the dataset could not be brought in, "not known: unit of algae", and when.
The figures are still there, because version 1 was accepted with its unit and stays.
Stop the server, move the folder `data` away and start again: now there is no accepted version, and the page has that line and no figures.
Put the unit back when you are done.

`just rust check` runs formatting, lints and all tests before a commit.

## Next steps

- [Loading a table](loading-a-table.md): a dataset of your own, from a CSV file.
- [Analysis programs](analysis-programs.md): a durable run that passes a table to a program and stores the table it returns.
- [Adding a button for a command](adding-a-command.md): the other half of ironstar, on the to-do list: rules, events and a live page.
- [Architecture](../concepts/architecture.md): the patterns by their names, and how the log, the workflows and the pages fit together.

To remove everything again, leave the shell, delete the clone, and run `nix-collect-garbage`.
