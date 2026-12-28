# Model and program

The rules of the application are written twice: as a model in a dependently typed functional language, and by hand as a program in a systems programming language.
At present these are Lean 4 and Rust.
Neither is generated from the other, because two texts of which one is derived from the other always agree, and their agreement says nothing.

The model is a separate statement of the rules, and three kinds of evidence come from it.

| Evidence | About | Says |
|---|---|---|
| A proof | the model | an invariant holds for every input |
| Test vectors exported from the model and replayed by the program's tests | the program | the program answers as the model does, on the exported inputs |
| A fault planted in the model | the model's own examples | an example would notice that mistake |

A proof says nothing about the program, and a test says nothing beyond its inputs.
This page follows one rule through all three.

## The rule

A dataset is refused when the unit of a column is not stated; "no unit" is a valid statement ([Domain types](domain-types.md) has the type).
In the model the rule is one line of `Column.lacks` in [`spec/Ironstar/Data.lean`](../../spec/Ironstar/Data.lean):

```lean
unless_ (c.unit.any fun | .unit name => filledIn name | .none => true) (.unit c.name) ++
```

`c.unit` is an `Option`, and `Option.any` is false for a value that is absent, so an absent unit is reported as lacking.

## A fault that types and one test let pass

Write `all` for `any`.
`Option.all` is true for a value that is absent, so a column whose unit nobody stated is now accepted.
The change is one word, it type-checks, and a test in which every column has a unit still passes.
The same slip is as easy in the Rust, where the rule is a `match` with an arm `None => false`.

## What catches it

**In the model, an example.**
[`spec/Ironstar/DataTried.lean`](../../spec/Ironstar/DataTried.lean) has a scenario for a column without unit and meaning:

```lean
#guard (withLayout { layout with columns := [⟨"day", .wholeNumber, none, ""⟩] }).lacks = [.unit "day", .meaning "day"]
```

With the fault, the model no longer builds.
That this example notices this fault is itself checked: [`spec/check.sh`](../../spec/check.sh) holds a list of planted faults, among them

```sh
broken "a column without a unit is taken" DataTried $D 'unless_ (c.unit.any fun' 'unless_ (c.unit.all fun'
```

and `just spec check faults` plants each one in a fresh copy and fails unless the fault makes its examples fail, here those of `DataTried`.

**In the program, a test vector.**
The model prints inputs with its answers as lines of JSON, and the file is committed as [`crates/ironstar-run/tests/data-cases.jsonl`](../../crates/ironstar-run/tests/data-cases.jsonl).
One of its 1,026 lines:

```json
{"answer":"unit of day","layout":{"columns":[{"kind":"text","meaning":"m","name":"day","unit":null}],"key":["day"],"version":1}}
```

The test `answers_as_the_lean` in [`crates/ironstar-run/tests/data_cases.rs`](../../crates/ironstar-run/tests/data_cases.rs) gives each input to the Rust and compares its answer with the model's.
A program with the fault would answer nothing lacking where the file says "unit of day".
`just spec check source` fails when the committed file is not what the model prints, so the vectors cannot drift from the model.

**For every input, a proof.**
[`spec/Ironstar/DataLaws.lean`](../../spec/Ironstar/DataLaws.lean) proves that whatever is in the log, a dataset version that a query may use is completely described:

```lean
theorem Log.usable_complete (log : Log MayBeUsed) (d : DataRef) (h : d ∈ log.usable) :
    ∃ r ∈ log.events, r.stream = d.data.stream ∧ r.version = d.version ∧ r.event.description.lacks = [] := by
```

The proof covers logs of any length and content, which no list of cases can.
It is a statement about the model's `Log.usable`, and the program's `usable` is tied to it by the test vectors.

## What this does not establish

The test vectors are enumerated and chosen inputs, not random ones.
No fault has been planted in this part of the Rust to see the replay fail, so the page above says what a faulty program would answer, not what was observed.
[`crates/README.md`](../../crates/README.md) lists every check with what it covers and whether it is a proof, a test that was seen to fail, or neither.

## Why these two languages, and what could change

The model needs a language in which rules can be run, so that it can export test vectors, and in which invariants can be proved.
The program needs performance and the libraries for storage, queries and the web.
Another pair that serves both needs would do; the division into a model and a program would stay.

## Commands

Inside the development shell, in the repository root:

| Command | Does |
|---|---|
| `just spec build` | type-checks the model, its examples and its proofs |
| `just spec check source` | compares the committed test vectors, diagrams and names with the model |
| `just spec check faults` | plants the faults; takes from under a minute to some minutes |
| `just rust test -p ironstar-run` | replays the vectors of this crate |

[`spec/README.md`](../../spec/README.md) follows another rule the same way and describes each list and script in detail.
