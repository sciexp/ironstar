# Storage formats

A storage format is lossless for a type when every value of the type round-trips: written and read back, it is the same value.
This page explains how that is assessed, and which parts of it are checked today.

To refine a specification is to write something more concrete that preserves what the specification guarantees.
A program refines a specification when, for every input that the specification allows, the program gives a result, and the result is one that the specification permits.
[Verification](verification.md) shows how ironstar tests this for its rules.
The same relation holds between a type and its storage format.

## Data refinement

A storage format represents a type.
The representation is correct when two conditions hold [[1,2]](#references):

- every value of the type, written and read back, is the same value; and
- each operation on the stored representation gives the result that the same operation gives on the values.

The proof uses an abstraction function, which maps each valid stored value to the value of the type that it represents, and shows that each operation on the representation has the effect of the abstract operation.
The original example is a set represented as an array in memory.
For data formats there is a calculus, with laws by which a format such as a database schema is derived from a type [[2]](#references).
Refining programs and their data together, operation by operation, is an established method [[3]](#references).

ironstar does not derive its formats by calculation.
They are written by hand, like the rest of the implementation, and compared with the specification.
What it takes from the method is the refinement question, asked of everything that is stored:

| Subject of data engineering | As a refinement |
|---|---|
| Schema, serialization format | represents a type: every value round-trips, and the reader rejects stored data that represent no value of the type |
| Query that contains a rule | an operation on the stored representation: gives the same result as the specification's function |
| Migration | a function from the values of an old type to those of a new one that preserves the results of all retained operations |
| Ingestion | maps each external record to a value or to a rejection with its reason |

Data engineering thus follows the same algebraic, type-safe, functional approach as the domain model: the correctness of each of its subjects is defined with respect to a type.

## Example: a lossy format

In the specification a cell of a table is either a value or missing with a reason, so that "not measured" and "cannot exist" remain distinct.
A nullable column represents both as null.
The [README](../../README.md#principles) gives the same case for a column's unit; the loss described here exists in ironstar today: its tables store a missing value as null, and the reason is lost at ingestion.
The Rust implementation defines a type that preserves the reason, but no table uses it yet.

## Example: the description of a dataset

The specification defines each type once, and every other representation of that type must conform to it.
Here is one type, the description of a dataset, in its four representations: the Lean specification (labeled "Model" in the diagram), the Rust type, an event in the log and the metadata of a table.
Each step names the check that would detect a difference, and says where that check is still missing.
Of the stored types, `Description` is the only one that is traced through all of these representations today.

One column suffices as an example: `algae` of the bundled dataset `chemostat`, a decimal number in 10⁶ cells/ml.

```mermaid
flowchart TB
  S["<b>Model</b> (Lean)<br>structure Column, Description<br>Description.lacks = [ ]"]
  R["<b>Rust</b><br>struct Column, Description<br>accept: a DataSet or a rejection"]
  E["<b>Event in the log</b><br>MayBeUsed, as JSON<br>in events.payload"]
  L["<b>Lance table</b><br>description in the schema's metadata<br>unit and meaning on each Arrow field"]
  S -- "translated by hand;<br>1,026 test vectors" --> R
  R -- "one writer;<br>validated again on reading" --> E
  R -- "one writer;<br>opened only if its description<br>equals the event's" --> L
  E -. "names the table and its version" .-> L
```

### The specification

In [`spec/Ironstar/Data.lean`](../../spec/Ironstar/Data.lean) a column is a structure, and its unit is the sum type with three variants shown in [Domain types](domain-types.md#a-sum-type-the-unit-of-a-column):

```lean
structure Column where
  name : String
  kind : Kind
  unit : Option InUnit
  meaning : String
  deriving DecidableEq, Repr
```

The rule is a function, `Description.lacks`, which lists every required fact that is not stated.
The smart constructor [[4]](#references) is `Shape.accept`: it is the only way to construct a `DataSet` from files, and a `DataSet` carries the proof `description.lacks = []` as a field.

**Check.** Two theorems are proved in [`DataLaws.lean`](../../spec/Ironstar/DataLaws.lean): the event that publishes a dataset is completely described (`Allow.event_complete`), and so is every version that a log makes usable (`Log.usable_complete`).
Both are about the specification, and establish nothing about the Rust code.

### The Rust type

[`crates/ironstar-run/src/description.rs`](../../crates/ironstar-run/src/description.rs) defines the same types, translated by hand:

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

**Check.** The specification exports 1,026 test vectors, each with its expected result, and [`tests/data_cases.rs`](../../crates/ironstar-run/tests/data_cases.rs) requires the same results from the Rust code.
A fault injected into the specification is detected by the specification's examples.
This part of the Rust code has no mutation tests that confirm that the comparison can fail, so the project classifies the comparison as "Open" ([Verification](verification.md)).

### The event

Publishing appends one event, `MayBeUsed`, whose JSON payload contains the description ([Data storage](data-storage.md)).
Serialized, the column is:

```json
{ "name": "algae", "kind": "decimal", "unit": { "unit": "10⁶ cells/ml" }, "meaning": "density of the prey, a single-celled alga" }
```

"No unit" would be `"unit": "none"` and "not stated" `"unit": null`, so the three variants remain distinct.
But the column `payload` accepts any valid JSON: the database schema is less strict than the type.
Two measures compensate for this.
Only the event store inserts this event, and only when a `decide` function returned it.
And the reader does not trust stored rows: `usable` calls `lacks()` on every description it reads and omits a version whose description is incomplete, whichever program wrote it.

| What must hold | Check today |
|---|---|
| A stored event round-trips | A recorded database of 15 events is read, and each event, serialized again, equals what was stored ([`kept_file.rs`](../../crates/ironstar/tests/all/kept_file.rs)). No test round-trips generated values through the real store. |
| Stored data that are not a valid value of the type are rejected when read | The reader rejects what cannot be deserialized as the type and omits incomplete descriptions. No test covers every combination. |
| `usable` computes what the specification computes | Compared on the same test vectors as the Rust type. |
| Events with an older schema version keep their meaning | Every event carries its schema version, the constant `EventType::FORM` in the code, and an event with any other schema version is rejected. No upcasting exists; every type has schema version 1. |

### The table

The rows are stored in a [Lance](https://github.com/lance-format/lance) table, and the description is stored with them twice: complete, as JSON, in the metadata of the Arrow schema under the key `description`, and per column in the metadata of its Arrow field:

```text
algae: Float64    unit = "10⁶ cells/ml"    meaning = "density of the prey, a single-celled alga"
```

Lance enforces only the column types and has no key constraint.
Every other rule is enforced by `accept` before anything is written, and by `table_for`, the one function that writes the table of a dataset, before the event is appended.

| What must hold | Check today |
|---|---|
| The table is the one that the event names | A query opens it only at the version the event names and only if its stored description equals the event's (`describes` in [`data.rs`](../../crates/ironstar/src/application/data.rs)). |
| The stored type fits the column's kind | `fits` compares the two. A count and an estimate differ in the description and not in the Arrow type. |
| The rows round-trip | `Tables::holds` compares every value with the table on disk when the same dataset is published again. A newly written table is not read back before the event is appended. |
| "No unit" is distinct from "not stated" | In the JSON, yes. An Arrow field has a `unit` entry only for a named unit; its absence means "no unit" only because no table is created for a dataset with an unstated unit. |
| A missing value keeps its reason | In the specification ([`Known.lean`](../../spec/Ironstar/Known.lean)); a table stores it as null without the reason. |
| Data in an older layout (the columns and key of a dataset) keep their meaning | The specification defines the rules ([`Layouts.lean`](../../spec/Ironstar/Layouts.lean)); they are not implemented in Rust. |

### Summary

The column is defined once, and the Rust type, the JSON and the Arrow field are three representations of that definition; the rows above name the check between each and the specification, or say that it is missing.
The usual subjects of data engineering are then cases of one relation: a schema and its validation correspond to the round trip, a query is an operation that must give the same result on the stored representation as on the values, and a migration must preserve the meaning of old rows.
Where a row above says that a check is missing, adding it is the next step, and [the crates' README](../../crates/README.md#conformance-to-the-specification) has the list for the whole program.

## What is checked today

The description of a dataset, above, is the one type that is traced from the specification to the table.
For the other types, the same four questions give:

| Check | Events in the log | Rows in tables |
|---|---|---|
| Round trip | selected values of some event types, and a recorded database of earlier events, deserialized with the current types | when the same data are ingested again, columns, types, order and every value are compared with the table |
| Only valid representations are written and accepted on reading | the reader rejects an event with another schema version or one that cannot be deserialized; both functions that insert events write only what a `decide` function returned | a query rejects a missing table, a table that lacks the Lance version the event names, and a table whose description differs from the event's |
| Operation in the store agrees with the specification | the SQL lookup that recognizes a repeated command, on 584 test vectors | none: the dashboard's SQL queries, which compute averages and counts, have no counterpart in the specification |
| Older data keep their meaning | an event with another schema version is rejected, not interpreted by guessing; no type has changed its schema version yet | a dataset version is never rewritten; conversion between layouts exists only in the specification |

Ingestion accepts or rejects a dataset as a whole; per-record results, each a value or a rejection, with totals that reconcile, are planned.
No check uses randomly generated values, as in property-based testing or fuzzing.
[The crates' README](../../crates/README.md#conformance-to-the-specification) lists every check.

## Terminology

**Refinement-driven development** is the working procedure.
Where the implementation or a store disagrees with the specification:

1. Record the difference as one test case: the input, the result of the specification, the result of the implementation or the store.
2. Decide which side is wrong. Neither takes precedence by default; if the rule itself changes, it changes in the specification before it does in the implementation.
3. Correct that side, and never regenerate one side from the other.
4. Add a check that detects this difference, and confirm once that it fails.
5. Look for the same error in related code.

**Regulated contract refinement** is the structure that this procedure maintains. It has three terms:

- A *contract* is what is guaranteed: the types and rules of the specification.
- A *realization* is what implements the contract: the Rust code, or a storage format. It is not trusted and may be replaced; what must be preserved are the contracts and the facts that cannot be recomputed.
- A *regulator* is a check bound to one type or rule of the contract that can detect a violation: a type, a proof, a test, or a runtime check. The word comes from cybernetics, where a regulator keeps another part of a system at its setpoint.

The strength of the evidence is a property of the regulator, not of the contract: replacing a test by a proof leaves the contract unchanged.

## Source code

- [`crates/ironstar/tests/all/kept_file.rs`](../../crates/ironstar/tests/all/kept_file.rs): earlier events deserialized with the current types.
- [`crates/ironstar-event-store/tests/sent_cases.rs`](../../crates/ironstar-event-store/tests/sent_cases.rs): the SQL rule compared with the specification.
- [`crates/ironstar/src/application/data.rs`](../../crates/ironstar/src/application/data.rs): `table_for`, which creates the table of a dataset version or compares an existing one with it.
- [`spec/Ironstar/Layouts.lean`](../../spec/Ironstar/Layouts.lean) and [`spec/Ironstar/Known.lean`](../../spec/Ironstar/Known.lean): conversion between layouts and reasons for missing values, in the specification.

## References

1. Hoare CAR. Proof of correctness of data representations. *Acta Informatica*. 1972;1(4):271–281. <https://doi.org/10.1007/BF00289507>
2. Oliveira JN. Transforming Data by Calculation. In: *Generative and Transformational Techniques in Software Engineering II*. Lecture Notes in Computer Science, vol 5235. Springer; 2008:134–195. <https://doi.org/10.1007/978-3-540-88643-3_4>
3. Jones CB. *Systematic Software Development Using VDM*. Prentice Hall; 1986; 2nd ed. 1990.
4. Wlaschin S. *Domain Modeling Made Functional: Tackle Software Complexity with Domain-Driven Design and F#*. Pragmatic Bookshelf; 2018. ISBN 9781680502541.
