# Example: one type from model to table

The model states each type once, and every other form of that type is held to it.
This page follows one type, the description of a dataset, through its four forms: the Lean model, the Rust type, an event in the log and the metadata of a table.
At each step it names the check that would show a difference, and says where that check is still missing.
[Checking storage formats](refinement.md) has the definitions this page uses; of the stored types, `Description` is the only one that goes the whole way today.

One column is enough to follow: `algae` of the bundled dataset `chemostat`, a decimal number in 10⁶ cells/ml.

```mermaid
flowchart TB
  S["<b>Model</b> (Lean)<br>structure Column, Description<br>Description.lacks = [ ]"]
  R["<b>Rust</b><br>struct Column, Description<br>accept: a DataSet or a refusal"]
  E["<b>Event in the log</b><br>MayBeUsed, as JSON<br>in events.payload"]
  L["<b>Lance table</b><br>description in the schema's metadata<br>unit and meaning on each Arrow field"]
  S -- "translated by hand;<br>1,026 test vectors" --> R
  R -- "one writer;<br>validated again on reading" --> E
  R -- "one writer;<br>opened only if its description<br>equals the event's" --> L
  E -. "names the table and its version" .-> L
```

## 1. The model

In [`spec/Ironstar/Data.lean`](../../spec/Ironstar/Data.lean) a column is a structure, and its unit is the sum type with three variants that the [README](../../README.md#principles) describes:

```lean
/-- That a column has no unit is an answer, too. -/
inductive InUnit where
  | unit (name : String)
  | none
  deriving DecidableEq, Repr

structure Column where
  name : String
  kind : Kind
  unit : Option InUnit
  meaning : String
  deriving DecidableEq, Repr
```

The rule is a function, `Description.lacks`, which lists every fact that is not stated.
The smart constructor [[1]](#references) is `Shape.accept`: it is the only way from files to a `DataSet`, and a `DataSet` carries the proof `description.lacks = []` as a field.

**Check.** Lean proves two theorems in [`DataLaws.lean`](../../spec/Ironstar/DataLaws.lean): the event that publishes a dataset is completely described (`Allow.event_complete`), and so is every version that a log calls usable (`Log.usable_complete`).
Both are about the model, and say nothing yet about the Rust.

## 2. The Rust type

[`crates/ironstar-run/src/description.rs`](../../crates/ironstar-run/src/description.rs) has the same types, translated by hand:

```rust
/// That a column has no unit is an answer, too.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InUnit {
    Unit(String),
    None,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Column {
    pub name: String,
    pub kind: Kind,
    pub unit: Option<InUnit>,
    pub meaning: String,
}
```

`DataSet` has private fields and one constructor, `accept`, which returns a dataset or a `Refused` with its reason.

**Check.** The model exports 1,026 test vectors with the answer to each, and [`tests/data_cases.rs`](../../crates/ironstar-run/tests/data_cases.rs) requires the same answers of the Rust.
A fault planted in the model is noticed by its examples.
No fault has been planted in the Rust to see this test fail, so the project counts the comparison as open ([Lean model and Rust program](model-and-program.md)).

## 3. The event

Publishing appends one event, `MayBeUsed`, whose JSON holds the description ([Event log and data catalog](log-and-catalog.md)).
Serialized, the column is:

```json
{ "name": "algae", "kind": "decimal", "unit": { "unit": "10⁶ cells/ml" }, "meaning": "density of the prey, a single-celled alga" }
```

"No unit" would be `"unit": "none"` and "not stated" `"unit": null`, so the three variants survive.
But the column `payload` accepts any valid JSON: the store is looser than the type.
Two things close the difference.
One function writes the table, and it writes only what a decision returned.
And the reader trusts no row: `usable` calls `lacks()` on every description it reads and leaves out a version that is incomplete, whoever wrote it.

| What must hold | Check today |
|---|---|
| A stored event round-trips | A recorded database of 15 events is read, and each event, serialized again, equals what was stored ([`kept_file.rs`](../../crates/ironstar/tests/all/kept_file.rs)). Generated values through the real store are not tried. |
| The reader accepts no more than the type | It refuses what its type cannot parse and leaves out what is incomplete. No test gives it every combination. |
| `usable` computes what the model computes | Compared on the test vectors of step 2. |
| Events of an older form keep their meaning | Every event carries its schema version, called form in the code, and another one is refused. No conversion exists; every type has version 1. |

## 4. The table

The rows go into a [Lance](https://github.com/lance-format/lance) table, and the description goes with them twice: whole, as JSON, in the metadata of the Arrow schema under the key `description`, and for each column on its Arrow field:

```text
algae: Float64    unit = "10⁶ cells/ml"    meaning = "density of the prey, a single-celled alga"
```

Lance refuses only what does not fit the column types, and knows no key.
Every other rule rests on `accept` before anything is written, and on `table_for`, the one function that writes the table of a dataset, before the event is appended.

| What must hold | Check today |
|---|---|
| The table is the one the event means | A query opens it only at the version the event names and only if its stored description equals the event's (`describes` in [`data.rs`](../../crates/ironstar/src/application/data.rs)). |
| The stored type fits the column's kind | `fits` compares the two. A count and an estimate differ in the description and not in the Arrow type. |
| The rows round-trip | `Tables::holds` compares every value with the table on disk when the same dataset is published again. A table just written is not read back before the event. |
| "No unit" is told from "not stated" | In the JSON, yes. An Arrow field has a `unit` entry only for a named unit; its absence means "no unit" only because a dataset with a unit not stated never gets a table. |
| A missing value keeps its reason | In the model ([`Known.lean`](../../spec/Ironstar/Known.lean)); a table stores it as null without the reason. |
| An older layout keeps its meaning | The model has the rules ([`Layouts.lean`](../../spec/Ironstar/Layouts.lean)); the Rust for them does not exist. |

## Summary

The column is stated once, and the Rust type, the JSON and the Arrow field are three forms of that statement; the rows above name the check between each and the model, or say that it is missing.
The usual subjects of data engineering are then cases of one relation: a schema and its validation are the round trip, a query is an operation that must give on the stored form what it gives on the values, and a migration must keep the meaning of old rows.
Where a row above says that a check is missing, that is the next work, and [the crates' README](../../crates/README.md#conformance-to-the-specification) has the list for the whole program.

## References

1. Wlaschin S. *Domain Modeling Made Functional: Tackle Software Complexity with Domain-Driven Design and F#*. Pragmatic Bookshelf; 2018. ISBN 9781680502541.
