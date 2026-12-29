# ironstar-run

The rules for two things that an analysis result must be traceable to: the dataset it was computed from, and the run that computed it.
A third set of rules is for the requests by which a program brings in the datasets that come with it.
A dataset can only be constructed by a function that refuses files without stated provenance, and a run can only be requested on a dataset version that the event log names as published.
Everything here is a pure function: no I/O, no clock, no `async`.
The crate depends on `ironstar-core`, `serde`, `sha2` and `thiserror`.

The crate is generic where an application differs.
A kind of table is described by implementing `Shape`, and the life of a run by implementing `Plan`; the crate knows neither CSV nor what is computed.
The use cases that join these rules to the event log, the Lance tables and the workflow engine are on the page of [`ironstar`](../ironstar/README.md).

[`../README.md`](../README.md) gives the patterns (Decider, smart constructor, process manager) and one run followed through a kill of the server.
This page has the types, each refusal, and what the checks cover.

## Names for datasets

| Identifier | Established term |
|---|---|
| `Shape` | the application's description of one kind of table: schema, key, parser |
| `Layout`, `Column`, `Kind`, `InUnit` | schema with a unit and a meaning per column |
| `SourceFile`, `License`, `Day` | provenance of one source file: origin, SHA-256, license terms, day of download |
| `Description` | provenance metadata of a dataset: owner, source files, schema |
| `Download` | the text of a file as received, with the SHA-256 the crate computed from it |
| `accept`, `DataSet`, `Refused`, `Lacking` | smart constructor; the validated dataset; its error; one missing fact |
| `Allow`, `MayBeUsed`, `allow_decider` | command and event that publish a dataset version, and their Decider |
| `DataRef`, `TableRef` | a dataset version (id and number); the table that holds its rows, with the storage's own version number |
| `usable` | query: the published versions, folded from the log |

## Describing a table of your own

`crates/ironstar/tests/all/days.rs` is the complete example, a table of three rows, and `crates/ironstar/examples/first_table.rs` admits it.
The example opens the database file itself, so the server must be stopped while it runs: only one process can have the file open.

Before you begin, three properties of the program as it is decide whether your table fits.

- An analysis program is given at most 10,000 rows, and the limit is fixed in the program (`Limits::default()`), not a setting. A larger table is admitted, can be counted, and can be queried with SQL for answers of up to 10,000 rows; a computation on all its rows fails with "the data cannot be read". There is no way around it short of changing the program.
- A stored column is one of three things: `u32`, which is never missing; `f64`, which may be missing; text, which may be missing. There is no date type, so a date goes in as text, and no type for negative or larger whole numbers, which go in as decimals.
- A file is a `String`, so it is UTF-8 text, and everything is held in memory at once: every text, every row, every key. `accept` itself has no size limit.

Where your code lives: the example is in a clone of this repository, under `crates/ironstar/examples/`, and that is the way that was tried.
A program of your own outside the clone would need git dependencies on a named commit for this crate, `ironstar` (for `application::data::let_be_used`, `config` and `infrastructure::MIGRATIONS`), `ironstar-analytics-infra` and `ironstar-database`, since none is on crates.io; this was never tried.
To describe and validate a table, without storing it, this crate alone is enough.

You write these things, in this order.

1. A row type, and `Shape` for a marker type:

   ```rust
   pub trait Shape {
       type Row;
       type Key: Clone + Eq + Hash + Display + Debug;
       fn layout(&self) -> Layout;
       fn key(&self, row: &Self::Row) -> Self::Key;
       fn expected(&self) -> Option<Vec<Self::Key>>;
       fn read(&self, texts: &[&str]) -> Result<Vec<Self::Row>, Unreadable>;
   }
   ```

   `read` is the parser, and it is yours: the crate contains no CSV reader, and the example splits lines by hand.
   It receives the texts of all files in the order they were described and reports a problem as `Unreadable::NoColumn` or `Unreadable::Cell` with a line number.
   `expected` returns the complete list of keys where it is known beforehand, such as every day of a period, and `None` otherwise.
   `Key` must be hashable, so a decimal cannot be part of it.
   `Layout::key` must name columns, so data without a natural key need a column added for it, such as the number of the line in the file; say in its meaning that it is one.

   The layout is built from these types:

   ```rust
   pub struct Layout { pub version: u32, pub columns: Vec<Column>, pub key: Vec<String> }
   pub struct Column { pub name: String, pub kind: Kind, pub unit: Option<InUnit>, pub meaning: String }
   pub enum Kind { WholeNumber, Decimal, Text, Count, Estimate, Code(Release) }
   pub enum InUnit { Unit(String), None }
   ```

   `Count` and `Estimate` are numbers like `WholeNumber` and `Decimal` and exist to say which of the two a number is.
   `version` is a number you choose and raise when the columns change; nothing in this crate reads it.

2. One `SourceFile` per file:

   ```rust
   pub struct SourceFile {
       pub origin: String,            // where it comes from, so that it can be fetched again
       pub checksum: String,          // SHA-256, 64 lowercase hexadecimal digits
       pub license: Option<License>,  // Stated(terms) or NoneStated
       pub downloaded: Option<Day>,   // year, month, day
   }
   ```

   The code asks only that `origin` is not blank and that the day exists in the calendar.
   For measurements of your own, which were never downloaded, the source gives no rule; the place where the file is kept and the day it was written out answer the question the fields are there for.
   `Download::new(text).checksum()` returns the checksum, and so does `shasum -a 256` on a file that is read without change.

3. One `Download::new(text)` per file.
   The checksum is computed from the text and cannot be supplied, so the checksum stated in a `SourceFile` is that of a text that was given to `accept`.
   That the rows come from that text is up to your `read`, which may return anything.

4. The call `accept(&shape, owner, files, &arrived)`, where `owner` is the person to ask about the data.

5. `Stored` of [`ironstar-analytics-infra`](../ironstar-analytics-infra/README.md) for the row type: for each column name, a function from a row to `u32`, `Option<f64>` or `Option<String>`.
   A missing value is `None`; `Cell` of this crate is not needed for it and nothing uses it.

6. The call `let_be_used(&tables, &log, name, &set)`, as in `first_table.rs`.
   The name should be non-empty and consist of lowercase letters, digits, `_` and `-` (`Tables::is_a_name`); nothing in this crate checks it, and `let_be_used` refuses other characters when it creates the table, but not an empty name, because it checks the table name `<name>-<n>`.

Nothing counts or reports how many values are missing.

The checksum is that of the string's bytes, so a file re-encoded on the way in no longer matches the checksum of the file on disk.

## What `accept` refuses

`accept` returns the first of these that applies, in this order.

| `Refused` | When | Carries |
|---|---|---|
| `Lacking` | the description is incomplete | every missing fact at once |
| `OtherFiles` | the checksums of the texts, in order, are not the checksums stated in the files; a different number of files is also this | nothing |
| `Unreadable` | `Shape::read` failed | its error |
| `Twice` | two rows have the same key | each such key once |
| `LeftOut` | `expected` names keys that no row has | those keys |
| `NotExpected` | rows have keys that `expected` does not name | those keys |

The last two are skipped when `expected` returns `None`.

`Description::lacks` produces the list of `Lacking`, in this order:

| `Lacking` | The description lacks it when |
|---|---|
| `Owner` | the owner is empty or blank |
| `AnyFile` | there is no file |
| `Origin(i)` | the origin of file `i` is blank; files count from 0 |
| `Checksum(i)` | the checksum is not 64 lowercase hexadecimal digits |
| `License(i)` | `license` is `None`, or `Stated` with blank text |
| `Downloaded(i)` | `downloaded` is `None` or not a day of the calendar |
| `AnyColumn` | the layout has no column |
| `Key` | the key is empty or names something that is not a column |
| `Unit(name)` | `unit` is `None`, or `Unit` with blank text |
| `Meaning(name)` | the meaning is blank |
| `Release(name)` | the column is `Kind::Code` and the ontology or the name of its release is blank, or the release's checksum is not 64 lowercase hexadecimal digits |

Blank means consisting only of space, tab, carriage return and line feed.

`Some(License::NoneStated)` and `Some(InUnit::None)` are accepted answers: the source states no terms, the column has no unit.
`None`, a field left out, is refused.

What `accept` does not check:

- whether the origin, license, unit or meaning is true;
- whether a column name is blank or occurs twice;
- whether `Layout::version` was raised when the columns changed;
- whether the rows have the columns of the layout. `let_be_used` compares in one direction: it asks the `Stored` implementation for every column the layout names and refuses when one is absent or of another kind. A column that `Stored` offers and the layout does not name is dropped without a word.
- whether `Shape::key` and `Layout::key` speak of the same columns. Uniqueness is tested with the function, and the names in `Layout::key` only for being columns. If the two differ, the table states a key by which its rows are not unique.
- whether `read` returned the rows of the texts, all of them and unaltered.

`Cell`, `Release` and `Kind::Code` are declared for columns with missing values and coded values. `ironstar` admits no table that uses them; one test there, `a_column_takes_what_its_description_says`, uses `Kind::Code`.

## Publishing a version

`DataSet` has private fields, and `Allow::new` takes a `&DataSet`, so a command to publish exists only for data that `accept` returned.
`allow_decider` is the Decider of one dataset's stream; its state is the number of versions so far.
Given the table name in the command, it answers:

| Table name in the command | Answer |
|---|---|
| that of the next version, `<id>-<n+1>` | one event `MayBeUsed` |
| that of the newest version, `<id>-<n>`, when `n` is not 0 | no events: publishing the same again changes nothing |
| anything else | `AllowRefusal::OtherTable` |

The Decider cannot see rows.
Whether a repeated admission is the same data or a new version is decided before it, in `let_be_used`, which compares the description and the rows with the newest table and asks for a new version when either differs.
Versions are never withdrawn: `MayBeUsed` is never final, and no command removes one.

`usable` folds a log of `MayBeUsed` events into the published versions.
The version number is the position of the event among the events of its dataset, starting at 1.
It checks `Description::lacks` again on every event, because `MayBeUsed` has public fields and derives `Deserialize`, so a log can hold one that never passed `accept`; such an event takes its number and is left out.

## The run

| Identifier | Established term |
|---|---|
| `Run`, `RunCommand`, `RunEvent`, `RunRefusal`, `run_decider` | aggregate state, commands, events, domain error and Decider of one run |
| `Outcome` | how a run ended: `Finished`, `Failed`, `Canceled` |
| `Analysis<Question>`, `UsesData` | the input of a run on one dataset version; the trait by which any input names the versions it reads |
| `Plan`, `Plan::next`, `Step` | workflow definition; the next step as a pure function of the run's state; one step |
| `Carried`, `Attempted` | the state the workflow engine carries between steps: number of attempts and the result of the last |
| `Run::broken_off` | the step that remains for a run whose workflow the engine has given up |

A run is one aggregate with four states.

```rust
pub enum Run<I, T, F> {
    Absent,
    Waiting { input: I, cancel_asked: bool },
    Running { input: I, cancel_asked: bool },
    Ended(Outcome<T, F>),
}
```

`I` is the input, `T` the result, `F` the kind of failure; the application chooses all three.
`Run::decide` answers every pair of command and state:

| Command | `Absent` | `Waiting` | `Running` | `Ended` |
|---|---|---|---|---|
| `Request` | `Requested`, or `DataNotUsable` | `ExistsAlready` | `ExistsAlready` | `ExistsAlready` |
| `Start` | `NoSuchRun` | `Started` | no events | `HasEnded` |
| `AskCancel` | `NoSuchRun` | `CancelAsked`, or no events if already asked | the same | `HasEnded` |
| `Finish(outcome)` | `NoSuchRun` | `NotStarted` | `Ended`; `NotAskedToCancel` for `Canceled` when nobody asked | no events for the same outcome, `HasEnded` for another |

Three properties of this table carry the rest of the design.

- `Request` is refused with `DataNotUsable` unless every version that `UsesData::uses` returns is in the list given to `run_decider`.
  The list is a fact from other streams, read by the caller before the write transaction; this is safe because versions are never withdrawn.
  Only `Request` reads it, and `Runs` passes an empty list for the other commands.
- A repeated `Start` and a repeated `Finish` with the same outcome succeed without events.
  The workflow gives these two commands, and its steps are executed at least once.
- A request to cancel is recorded and ends nothing.
  `Request` and `AskCancel` come from a person; `Start` and `Finish` come from the workflow, and only they move the run forward.

`RunEvent::Ended` is the final event of the stream.
`Run::evolve` ignores an event that does not fit the state, so the first end stands; [`../README.md`](../README.md#decider) names the cost of that catch-all arm.

## Implementing `Plan`

`Plan` is what an application says about its runs, and `Plan::next` turns the state of a run into the next step.
These items are yours:

| Item | Says |
|---|---|
| `Input`, `Result`, `Failure` | the `I`, `T`, `F` of the run |
| `Made`, `Table` | what an attempt returns unchecked, and the same once checked |
| `retries()` | how many attempts may follow the first |
| `again(&failure)` | whether to try again after this failure |
| `timeout()` | the failure that stands for an attempt that took too long |
| `check(input, made)` | validate what an attempt returned; what is refused here must never be kept |
| `conclude(input, table)` | the result recorded in `Ended`; it cannot fail |

`next` and `concluded` are provided, and an implementation should not override them, since they are what is compared with the specification.
`FirstPlan` in `crates/ironstar/src/application/runs.rs` and the plan of `ingestion.rs` beside it are the implementations outside the tests.

`Plan::next(carried, run)` returns:

| Run | `carried.last` | Step |
|---|---|---|
| `Absent`, `Ended` | any | `Done` |
| `Waiting` | any | `Start` |
| `Running` | `None`, cancel asked | `Finish(Canceled)` |
| `Running` | `None` | `Work`, attempt 1 |
| `Running` | `Made(result)` | `Finish(Finished(result))`, also when a cancel was asked meanwhile |
| `Running` | `Failed(f)` or `TimedOut`, cancel asked | `Finish(Canceled)` |
| `Running` | `Failed(f)`, `again(f)`, attempts left | `Work`, next attempt |
| `Running` | `Failed(f)` otherwise | `Finish(Failed(f))` |

`TimedOut` is treated as `Failed(timeout())`.
Attempts are left while `carried.tried` is at most `retries()`, so a run makes at most `retries() + 1` attempts.
A cancel takes effect between attempts and never interrupts one.

The executor that you write around `next` has four duties, which `Runs::step` shows.
It folds the run's stream anew before every call, so that a cancel is seen and an event that is already stored is not asked for again.
It keeps `Carried` as the saved state of the workflow (the `memory` of [`ironstar-workflow`](../ironstar-workflow/README.md)) and replaces it with `carried.after(attempted)` after each attempt and at no other time.
It measures the time: `Plan::timeout` only names the failure, and `Runs::step` wraps the attempt in `tokio::time::timeout` and records `Attempted::TimedOut` when it elapses.
And it makes `Work` safe to repeat, because an attempt that was cut off by a stop or a kill of the server is made again.
`Plan` offers `concluded` to turn the raw answer of an attempt into an `Attempted` through `check` and `conclude`; `Runs` calls `check` itself before it writes the table and then reads the answer from the stored table, and calls `conclude` only for a count, which writes no table.

An attempt that was cut off has two counts, and they differ.
`Carried::tried` does not count it, because `Carried` changes only when a step's result is saved, so it does not use up `retries()`.
duroxide counts it when the server was killed, and not when it was stopped in order: after the tenth kill during one step the engine gives the workflow up, and [`ironstar-workflow`](../ironstar-workflow/README.md) then tells the application.

For that case the crate has a second pure function beside `Plan::next`.
`Run::broken_off(failure)` says what is left to do for a run whose workflow goes on no more:

| Run | Step |
|---|---|
| `Absent`, `Ended` | `Done` |
| `Waiting` | `Start`, since only a run that has begun can end |
| `Running`, cancel asked | `Finish(Canceled)` |
| `Running` | `Finish(Failed(failure))` |

It never returns `Work`.
The executor gives the command, reads the run again and asks again until the answer is `Done`, which takes two steps at most; `Runs::broken_off` in `ironstar` does this with the failure `Failure::BrokenOff`.

## Requests to bring in a dataset

| Identifier | Established term |
|---|---|
| `Ingest` | the input: the dataset, the description it has to have, and the SHA-256 of the program that asks |
| `Ingestion`, `IngestionCommand`, `IngestionEvent` | `Run`, `RunCommand` and `RunEvent` with this input, a `DataRef` as result and `NotIngested` as failure; stored under the aggregate type `Ingestion` |
| `NotIngested` | why it failed: `Refused`, `NotKept`, `OtherProgram`, `BrokenOff`; `again()` holds for `NotKept` only |
| `Books` | read model of all requests and all published versions |
| `Books::decide` | the rules of a run, and two more |
| `Books::settled` | whether a program that starts has nothing to ask for |

`Books::decide` adds two refusals to those of `Run::decide`.
`Another` keeps a dataset to one request without an end, and `OtherVersion` refuses an end that names a version of another dataset, with another description, or that may not be used.
Both read more than the stream of the request, so the caller reads the `Books` inside the write transaction that saves the answer.

`crates/ironstar/src/application/ingestion.rs` is the caller, and has the `Plan`.

## What the checks cover

The crate has two tests, both named `answers_as_the_lean`.
Each reads a file of cases that the Lean specification printed and requires the Rust to give the same answer on every line.

| File | Lines | Compares |
|---|---|---|
| `tests/run-cases.jsonl` | 6581 | `Run::decide` and `Run::evolve` on sequences of commands and of events; `Plan::next`, `concluded` and `Carried::after` on sequences of attempt results and cancels, with a `Plan` of two retries; `Run::broken_off`, in 341 of the lines, on a run in every state that up to four events lead to |
| `tests/data-cases.jsonl` | 1026 | `accept` on descriptions and texts, `Description::lacks` on layouts, `allow_decider` and `usable` on sequences of admissions |

The cases of the requests are in `ironstar`, `tests/ingestion-cases.jsonl`, because they are played on a database.

The evidence is Open in the sense of [`../README.md`](../README.md#how-the-rust-is-held-to-the-specification): the cases are enumerated, not random, and no fault is planted in the Rust to see a test fail.
The specification itself has planted faults for these rules, for example "a column without a unit is taken", "a later end replaces the first" and "a run that was given up stays open because it only waited", which show that its own examples notice them.

Proved, about the Lean definitions and not about this crate:

- `Run.end_stands`: after an end, no later event changes the state.
- `Analysis.needs_data`: an accepted request names a published version.
- `Log.usable_complete` and `Log.usable_stays`: nothing incompletely described is usable, and what is usable stays so.
- `Allow.event_complete`: a published version lacks no fact.
- `Plan.every_run_ends`: a run has an end once a bounded number of workflow steps has been completed, from a request `retries + 3`.
  Its model has no kill and no failing step.
- `Run.broken_off_ends`: a run that exists and whose workflow was given up is ended after two steps of `Run.brokenOff` at most, as canceled where a cancel was asked for and otherwise with the failure; an end it already has stands.

- `finished_is_right`, `adds_at_most_one`, `added_is_the_end`, `failed_added_none` and `one_at_a_time`: a request that has finished names a published version of what it asked for, it adds at most one, one that failed adds none, and a dataset has one request at a time.

`Plan.every_run_ends` and `Run.broken_off_ends` together cover a run whose steps complete and a run whose workflow the engine gives up.
Neither covers a step that returns an error every time: in the Rust it is repeated every five seconds without limit, so such a run need not end.
That the engine gives a workflow up after ten kills, and that the application is then told, is tested in `ironstar-workflow` and `ironstar` and is no part of the model.

Nothing guards these:

- an implementation of `Plan::check` that accepts everything;
- an overridden `next`;
- the stored form of `RunEvent` and `MayBeUsed`. Both are stored as JSON, there is no upcasting, and only `kept_file.rs` in `ironstar` reads a recorded database with events of the kinds `Run` and `Data`; there is no recording of `Ingestion`. A renamed field of `Description` changes every stored `MayBeUsed`.

## Changing something here

The specification comes first: `Data.lean`, `Run.lean`, `Workflow.lean` and `Path.lean` under `spec/Ironstar/`.
Change the definition there, print the case files again, and change the Rust until both tests pass; [`../README.md`](../README.md#making-a-change) has the steps and what stops you at each.
A new `RunRefusal` or a new `Step` also needs its text form in the parser of `tests/run_cases.rs`; the text form of a new `Lacking` variant is its `Display` in `src/description.rs`.
