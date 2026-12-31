# Verification

Theorems are proved only about the specification in Lean.
The Rust implementation is compared with the specification on test vectors that the specification exports.

**What is established, and how.** "Fault injection" means that a fault was introduced on purpose and the check detected it, which confirms that the check can fail. Without that, a passing test may be one that detects nothing.

| Statement | Evidence |
|---|---|
| An invariant of the rules holds for every input, such as that a usable dataset version is completely described. | Proved, for the specification in Lean. |
| The Rust implementation gives the same results as the specification. | Compared on 23,363 test vectors, inputs with their expected results, that the specification exports. In the compared Rust code, faults were injected only by hand and only into the handling of repeated commands: the comparison detected five of eight, other tests the rest. No proof covers the Rust code. |
| The checks of the specification detect a fault in it. | Mutation testing: each of 181 injected faults was detected, 172 by examples, 8 by theorems about the crates' dependencies and 1 by the lists of names. The theorems about the rules were not tested in this way. |
| A command that was acknowledged as successful is still stored after a power failure. | Tested with fault injection, for creating to-do entries. |
| A published dataset version still has its rows after a power failure. | Tested with fault injection, for versions published one after the other. |
| Transactions, HTTP request handling and the storage of tables are correct. | Tests in Rust pass; no fault was injected to confirm that they can fail. |
| A storage format preserves every value of its type. | Tests pass for the description of a dataset, with some checks missing; most other types are unchecked. |
| The HTML pages show what the event model specifies. | Unchecked. |

[The crates' README](../../crates/README.md) lists the individual checks. It uses "Tested" only for a check that failed when a fault was injected, and "Open" for everything else that is not proved.

## Specification and implementation

The rules of the application are written twice: as a specification in a dependently typed functional language, and by hand as an implementation in a systems programming language.
At present these are Lean 4 and Rust.
Neither is generated from the other: if one were derived from the other, they would always agree, and their agreement would be no evidence of correctness.

The specification is a separate statement of the rules, and it provides three kinds of evidence.

| Evidence | About | Establishes |
|---|---|---|
| A proof | the specification | an invariant holds for every input |
| Test vectors exported from the specification and replayed by the implementation's tests | the implementation | the implementation gives the same results as the specification, on the exported inputs |
| A fault injected into the specification | the specification's own examples | an example would detect that fault |

A proof establishes nothing about the implementation, and a test establishes nothing beyond its inputs.
The sections below trace one rule through all three.

## Example rule

A dataset is rejected when the unit of a column is not stated; "no unit" is a valid statement ([Domain types](domain-types.md) has the type).
In the specification the rule is one line of `Column.lacks` in [`spec/Ironstar/Data.lean`](../../spec/Ironstar/Data.lean):

```lean
unless_ (c.unit.any fun | .unit name => filledIn name | .none => true) (.unit c.name) ++
```

`c.unit` is an `Option`, and `Option.any` is false for `none`, so an unstated unit is reported as missing.

## Example fault

Replace `any` with `all`.
`Option.all` is true for `none`, so a column whose unit is not stated is now accepted.
The change is one word, it type-checks, and a test in which every column has a unit still passes.
The same error is as easy to make in the Rust code, where the rule is a `match` with an arm `None => false`.

## How the fault is detected

**In the specification, an example.**
[`spec/Ironstar/DataTried.lean`](../../spec/Ironstar/DataTried.lean) has an example of a column with neither a unit nor a meaning:

```lean
#guard (withLayout { layout with columns := [⟨"day", .wholeNumber, none, ""⟩] }).lacks = [.unit "day", .meaning "day"]
```

With the fault, the specification no longer builds.
That this example detects this fault is itself checked by a mutation test: [`spec/check.sh`](../../spec/check.sh) contains a list of faults to inject, among them

```sh
broken "a column without a unit is taken" DataTried $D 'unless_ (c.unit.any fun' 'unless_ (c.unit.all fun'
```

and `just spec check faults` injects each one into a fresh copy of the specification and fails unless the examples meant to detect the fault fail, here those of `DataTried`.

**In the implementation, a test vector.**
The specification prints inputs with their expected results as lines of JSON, and the file is committed as [`crates/ironstar-run/tests/data-cases.jsonl`](../../crates/ironstar-run/tests/data-cases.jsonl).
One of its 1,026 lines:

```json
{"answer":"unit of day","layout":{"columns":[{"kind":"text","meaning":"m","name":"day","unit":null}],"key":["day"],"version":1}}
```

The test `answers_as_the_lean` in [`crates/ironstar-run/tests/data_cases.rs`](../../crates/ironstar-run/tests/data_cases.rs) passes each input to the Rust code and compares the result with the specification's.
An implementation with the fault would report nothing missing where the file says "unit of day".
`just spec check source` fails when the committed file differs from the output of the specification, so the test vectors cannot drift from the specification.

**For every input, a proof.**
[`spec/Ironstar/DataLaws.lean`](../../spec/Ironstar/DataLaws.lean) contains a proof that, whatever the event log contains, a dataset version that a query may use is completely described:

```lean
theorem Log.usable_complete (log : Log MayBeUsed) (d : DataRef) (h : d ∈ log.usable) :
    ∃ r ∈ log.events, r.stream = d.data.stream ∧ r.version = d.version ∧ r.event.description.lacks = [] := by
```

The proof covers logs of any length and content, which no finite set of test cases can.
It is a statement about the specification's `Log.usable`; the implementation's `usable` is related to it only by the test vectors.

## Limitations

The test vectors are enumerated and selected inputs, not randomly generated ones; there is no property-based testing or fuzzing.
This part of the Rust code has no mutation tests that confirm that the replay can fail, so the section above says what a faulty implementation would return, not what was observed.
[`crates/README.md`](../../crates/README.md) lists every check with what it covers and whether it is a proof, a test that failed when a fault was injected, or neither.

## Choice of languages

The specification needs a language in which rules are executable, so that it can export test vectors, and in which invariants can be proved.
The implementation needs performance and the libraries for storage, queries and the web.
Another pair of languages that meets both needs would also work; the division into a specification and an implementation would stay.

## Commands

Inside the development shell, in the repository root:

| Command | Does |
|---|---|
| `just spec build` | type-checks the specification, its examples and its proofs |
| `just spec check source` | compares the committed test vectors, diagrams and names with the specification |
| `just spec check faults` | runs the mutation tests of the specification; takes from under a minute to several minutes |
| `cargo nextest run -p ironstar-run` | replays the test vectors of this crate |

[`spec/README.md`](../../spec/README.md) traces another rule in the same way and describes each list and script in detail.
