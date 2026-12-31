# Domain types

The domain is written as algebraic data types and pure functions [[1,2]](#references).
A value with alternatives is a sum type with one variant for each, so that the compiler can require exhaustive matching in the code that handles the value.
A value that must satisfy an invariant can be created only by a smart constructor, which checks the invariant.
A business rule is a pure function: it reads no clock and no database, so it can be tested on any input, and theorems about it can be proved.

The same types are written in the Lean specification and in the Rust implementation; [Verification](verification.md) describes how the two are compared.
The examples here are from dataset ingestion.

## A sum type: the unit of a column

A column of a dataset either has a named unit, or is stated to have none, or its unit is not stated.
The second and third are different facts, and only the third is an omission.
In the specification ([`spec/Ironstar/Data.lean`](../../spec/Ironstar/Data.lean)) the column has the field `unit : Option InUnit`:

```lean
/-- That a column has no unit is an answer, too. -/
inductive InUnit where
  | unit (name : String)
  | none
  deriving DecidableEq, Repr
```

The implementation has the same type, and the rule that uses it matches all three cases ([`crates/ironstar-run/src/description.rs`](../../crates/ironstar-run/src/description.rs)):

```rust
let unit = match &self.unit {
    Some(InUnit::Unit(name)) => filled_in(name),
    Some(InUnit::None) => true,
    None => false,
};
```

A column for which this is `false` is reported as `Lacking::Unit`, and a dataset with any missing metadata is rejected.

## A smart constructor: the dataset

A `DataSet` consists of rows that passed every validation check, together with their description.
In the specification the checks are fields of the structure, as proofs:

```lean
structure DataSet (shape : Shape Row Key) where
  description : Description
  rows : List Row
  itsLayout : description.layout = shape.layout
  allKnown : description.lacks = []
  noneTwice : (rows.map shape.key).Nodup
  noneLeftOut : ∀ key ∈ shape.expected.getD [], key ∈ rows.map shape.key
  noneBeyond : ∀ key ∈ rows.map shape.key, key ∈ shape.expected.getD (rows.map shape.key)
```

Rust cannot express proofs as fields, so the implementation keeps the fields of `DataSet` private and offers one function that constructs it, `accept` in [`crates/ironstar-run/src/data_set.rs`](../../crates/ironstar-run/src/data_set.rs).
It returns the dataset or a `Refused` with the reason: missing metadata, a checksum mismatch between the files and the description, a file that cannot be parsed, a duplicate key, a missing row, or an unexpected row.
Code that receives a `DataSet` therefore does not need to validate it again.

## A decider

The rules of one stream of events form a decider [[3]](#references).
It has three parts, here as the specification declares them ([`spec/Ironstar/Decider.lean`](../../spec/Ironstar/Decider.lean)):

```lean
structure Decider (Command State Event Refusal : Type) where
  decide : Command → State → Except Refusal (List Event)
  evolve : State → Event → State
  initial : State
```

- `decide` takes a command and the current state, and returns new events or a rejection. It may return no events, when there is nothing to do.
- `evolve` folds one event into the state. It cannot reject the event, because the event has already happened.
- `initial` is the state of a stream without events.

The state is never stored: it is `evolve` folded over the stream's events, starting from `initial`.
A rejection is not an event, because nothing happened.

The decider for publishing a dataset version, which the [README](../../README.md#principles) shows as a table, is defined in the specification as follows; its state is the number of versions so far:

```lean
def Allow.decider (shape : Shape Row Key) : Decider (Allow shape) Nat MayBeUsed AllowRefusal where
  decide command many :=
    if many ≠ 0 ∧ command.table.name = ⟨command.data, many⟩ then .ok []
    else if command.table.name = ⟨command.data, many + 1⟩ then
      .ok [⟨command.set.description, command.table, command.readBy⟩]
    else .error .otherTable
  evolve many _ := many + 1
  initial := 0
```

And in the implementation ([`crates/ironstar-run/src/usable.rs`](../../crates/ironstar-run/src/usable.rs)):

```rust
pub fn allow_decider<'a>() -> Decider<'a, Allow, u64, MayBeUsed, AllowRefusal> {
    Decider {
        decide: Box::new(|Allow(event), many| {
            let of = |version| {
                let data = event.data.clone();
                DataRef { data, version }.table_name()
            };
            let (newest, next) = (of(*many), of(many + 1));
            if *many != 0 && event.table.name == newest {
                Ok(vec![])
            } else if event.table.name == next {
                Ok(vec![event.clone()])
            } else {
                Err(AllowRefusal::OtherTable {
                    needed: next,
                    given: event.table.name.clone(),
                })
            }
        }),
        evolve: Box::new(|many, _| many + 1),
        initial_state: Box::new(|| 0),
    }
}
```

With two versions recorded, submitting the table `days-2` again produces no event, the table `days-3` produces the event `MayBeUsed`, and any other table is rejected with the name that was expected.
The state matters: depending on the number of versions, the same command is accepted, has no effect, or is rejected.

The type `Decider` in Rust is a struct of `ironstar-core`, so a domain crate needs no external library for deciders; `ironstar-run` and `ironstar-todo` depend on `ironstar-core` alone.
A read model is a `View`, which has only `evolve` and `initial`.
[`crates/README.md`](../../crates/README.md) describes how a command reaches its decider and how the events are stored.

## Source code

- [`spec/Ironstar/Data.lean`](../../spec/Ironstar/Data.lean): the description of a dataset, `Shape.accept`, `Allow.decider`.
- [`crates/ironstar-run/`](../../crates/ironstar-run/README.md): the same types and rules in Rust.
- [`crates/ironstar-todo/`](../../crates/ironstar-todo/README.md): the smallest complete decider with a page, usable as a template.

## References

1. Wlaschin S. *Domain Modeling Made Functional: Tackle Software Complexity with Domain-Driven Design and F#*. Pragmatic Bookshelf; 2018. ISBN 9781680502541.
2. Ghosh D. *Functional and Reactive Domain Modeling*. Manning; 2016. ISBN 9781617292248.
3. Chassaing J. Functional Event Sourcing Decider. 2021. <https://thinkbeforecoding.com/post/2021/12/17/functional-event-sourcing-decider>
