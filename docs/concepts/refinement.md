# Checking storage formats

To refine a specification is to write something more concrete that keeps what the specification promises.
A program refines a specification when, for every input that the specification allows, the program gives a result, and the result is one that the specification permits.
[Lean model and Rust program](model-and-program.md) shows how ironstar tests this for its rules.
This page is about the same relation for stored data.

## Data refinement

A storage format represents a type.
The representation is correct when two things hold [[1,2]](#references):

- every value of the type, written and read back, is the same value; and
- each operation on the stored form gives the result that the same operation gives on the values.

The proof uses an abstraction function, from each valid stored value to the value of the type that it stands for, and shows for each operation that it has the effect of the abstract one.
The original example is a set kept as an array in memory.
For formats of data there is a calculus, with laws by which a format such as a database schema is calculated from a type [[2]](#references).
Refining programs and their data together, operation by operation, is an established method [[3]](#references).

ironstar calculates no format.
Its formats are written by hand, like its program, and compared with the model.
What it takes from the method is the question, put to everything that is stored:

| Subject of data engineering | As a refinement |
|---|---|
| Schema, serialization format | represents a type: every value round-trips, and the reader rejects what means nothing in the type |
| Query that contains a rule | an operation on the stored form: gives what the model's function gives |
| Migration | a function from the values of an old type to those of a new one, under which the operations that are kept give the same |
| Ingestion | turns each record from outside into a value or a refusal with its reason |

This is how data engineering comes under the same algebraic, type-safe, functional approach as the domain model: each of its subjects has a type to answer to.

## Example: a lossy format

In the model a cell of a table is a value or is missing with the reason why, so that "not measured" and "cannot exist" stay apart.
A nullable column holds one mark for both.
The [README](../../README.md#principles) gives the same case for a column's unit; this one is ironstar's own, today: its tables store a missing value as null, and the reason does not survive ingestion.
The type for it exists in the program and no table uses it yet.

## What is checked today

The description of a dataset is the one type that is followed from the model to the table; [Example: one type from model to table](one-contract.md) walks through it.
For the rest, by the four questions above:

| Check | Events in the log | Rows in tables |
|---|---|---|
| Round trip | chosen values of some event types, and a recorded database of earlier events read through today's types | when the same data are ingested again, columns, types, order and every value are compared with the table |
| Reader and store accept the same | the reader rejects an event of another schema version or one that its type cannot read; one function writes the table | a query rejects a missing table, another version, and a table whose description differs from the log's |
| Operation in the store agrees with the model | the SQL search for a command that was sent before, on 584 test vectors | none: the dashboard's SQL queries, which average and count, have no counterpart in the model |
| Older data keep their meaning | an event of another form is refused, not guessed; no type has changed its form yet | a version is never rewritten; conversion between layouts is in the model only |

Ingestion accepts or refuses a dataset as a whole; a value or a refusal for each record, with a count that adds up, is intended.
No check uses random values.
[The crates' README](../../crates/README.md#conformance-to-the-specification) lists every check.

## Terminology

**Refinement-driven development** is the working rule.
Where the program or a store disagrees with the model:

1. Write the difference down as one case: the input, what the model says, what the program or the store does.
2. Decide which side is wrong. Neither wins by default; where it is a rule that changes, it changes in the specification before it does in the program.
3. Correct that side, and never regenerate one side from the other.
4. Add a check that shows this difference, and see it fail once.
5. Look for the same mistake nearby.

**Regulated contract refinement** is the arrangement that this rule maintains. It has three terms:

- A *contract* is what is promised: the types and rules of the model.
- A *realization* is what keeps the promise: the program, or a storage format. It is not trusted and may be replaced; what is kept are the contracts and the facts that cannot be computed again.
- A *regulator* is a check bound to one type or rule of the contract that can show a violation: a type, a proof, a test, or a check at run time. The word is that of cybernetics, for the part of a system that holds another part to its set value.

How strong the evidence is belongs to the regulator, not to the contract: a proof in place of a test leaves the contract as it was.

## Source code

- [`crates/ironstar/tests/all/kept_file.rs`](../../crates/ironstar/tests/all/kept_file.rs): earlier events read through today's types.
- [`crates/ironstar-event-store/tests/sent_cases.rs`](../../crates/ironstar-event-store/tests/sent_cases.rs): the SQL rule compared with the model.
- [`crates/ironstar/src/application/data.rs`](../../crates/ironstar/src/application/data.rs): `table_for`, which makes the table of a dataset version or compares an existing one with it.
- [`spec/Ironstar/Layouts.lean`](../../spec/Ironstar/Layouts.lean) and [`spec/Ironstar/Known.lean`](../../spec/Ironstar/Known.lean): conversion between layouts and reasons for missing values, in the model.

## References

1. Hoare CAR. Proof of correctness of data representations. *Acta Informatica*. 1972;1(4):271–281. <https://doi.org/10.1007/BF00289507>
2. Oliveira JN. Transforming Data by Calculation. In: *Generative and Transformational Techniques in Software Engineering II*. Lecture Notes in Computer Science, vol 5235. Springer; 2008:134–195. <https://doi.org/10.1007/978-3-540-88643-3_4>
3. Jones CB. *Systematic Software Development Using VDM*. Prentice Hall; 1986; 2nd ed. 1990.
