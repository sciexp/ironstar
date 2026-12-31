# Specification and tests

The rules of ironstar are written twice, in Lean and in Rust, and by hand each time.
The specification in Lean decides which answer is right.

**What is known, and how.** "Seen to fail" means that a mistake was planted on purpose and the check noticed it. Without that, a passing test may be one that notices nothing.

| Statement | How it is known |
|---|---|
| An invariant of the rules holds for every input, such as that a usable dataset version is completely described. | Proved, for the specification in Lean. |
| The program in Rust answers as the specification does. | Compared on 23,363 test vectors, inputs with the right answer, that the specification prints. Mistakes were planted in one function of the Rust only, `decide_once`, and noticed. No proof covers the Rust. |
| The examples and theorems of the specification notice a mistake in it. | Seen to fail, for each of 181 planted mistakes. |
| What was answered with success is still there after a loss of power. | Seen to fail, for creating to-do entries. |
| Transactions, web requests and the storage of tables are right. | Tests in Rust pass; no mistake was planted to see them fail. |
| A stored form keeps every value of its type. | Tests pass for the description of a dataset, with some checks missing; nothing is checked for most other types. |
| The HTML pages show what the event model says. | Nothing compares them. |

[The crates' README](../../crates/README.md) lists the single checks. It calls "Tested" only what was seen to fail, and "Open" everything else that is not proved.

- [Lean model and Rust program](model-and-program.md): one rule, one mistake in it, and how each side notices it.
- [Checking storage formats](refinement.md): when a stored form loses something that the type can say.
- [Example: one type from model to table](one-contract.md): the description of a dataset, through every form it has.

## Specification and implementation

The rules exist twice: as a specification in Lean 4 under [`spec/Ironstar/`](../../spec/README.md), and as an implementation in Rust under [`crates/`](../../crates/README.md).
This is which module of the one answers to which crate of the other, and what joins them:

```mermaid
flowchart LR
  %% names: Todo.lean, Session.lean, Door.lean, People.lean, Keys.lean, Workspace.lean, Analytics.lean, Data.lean, Run.lean, Workflow.lean, Path.lean, Log.lean, CrateGraph.lean, ironstar-todo, ironstar-session, ironstar-workspace, ironstar-analytics, ironstar-run, ironstar-event-store
  subgraph spec["Specification: spec/Ironstar/, in Lean 4"]
    todoL["Todo.lean"]
    sessionL["Session.lean, Door.lean,<br/>People.lean, Keys.lean"]
    workspaceL["Workspace.lean"]
    analyticsL["Analytics.lean"]
    dataL["Data.lean"]
    runL["Run.lean, Workflow.lean,<br/>Path.lean"]
    logL["Log.lean"]
    graphL["CrateGraph.lean"]
  end
  subgraph impl["Implementation: crates/, in Rust"]
    todoR["ironstar-todo"]
    sessionR["ironstar-session"]
    workspaceR["ironstar-workspace"]
    analyticsR["ironstar-analytics"]
    runR["ironstar-run"]
    storeR["ironstar-event-store"]
    manifests["Cargo.toml<br/>of every crate"]
  end
  todoL -- "todo-cases.jsonl" --> todoR
  sessionL -- "session-, door-,<br/>key-cases.jsonl,<br/>not who owns a stream" --> sessionR
  workspaceL -- "workspace-,<br/>name-cases.jsonl" --> workspaceR
  analyticsL -- "analytics-cases.jsonl" --> analyticsR
  dataL -- "data-cases.jsonl" --> runR
  runL -- "run-cases.jsonl,<br/>rules and next step only" --> runR
  logL -- "sent-cases.jsonl,<br/>repeated commands only" --> storeR
  graphL -- "check.sh source,<br/>list of dependencies" --> manifests
```

Each arrow is a check.
The Lean modules on the left export test vectors, inputs with the specification's answers, into the file on the arrow, and a test in the crate on the right requires the same answers of the Rust.
For three of them the vectors cover a part only, as their labels say.
Those of `Run.lean`, `Workflow.lean` and `Path.lean` try the rules of a run and which step comes next, not how a table is kept or one attempt is made.
Those of `People.lean` leave out who owns a stream, which is implemented in `ironstar-event-store` and has Rust tests there.
Those of `Log.lean` try only a command that arrives again.
The last arrow is different: a script compares which of these crates each `Cargo.toml` names under `[dependencies]` with the list in `CrateGraph.lean`.

Not drawn, because they have no test vectors of their own: on the left `Area.lean`, `Feed.lean`, `Known.lean`, `Layouts.lean`, `Verdict.lean`, `Compare.lean` and `Papers.lean`, most of which describe what is planned, and the files that hold proofs, examples and pictures; on the right the program `ironstar` with its pages, and the crates for shared types, the database, sessions, workflows, tables, notifications, sign-in and live pages, which have Rust tests of their own.

The theorems, the examples and the planted faults stay inside the left box: they check the specification and say nothing about the Rust.
[Lean model and Rust program](model-and-program.md) follows one rule along one arrow, and [`spec/README.md`](../../spec/README.md#example-from-a-lean-definition-to-a-rust-test) follows another through every file that mentions it.

## The executable specification

The specification is the authority, and a rule changes there first.

Three checks give the specification its weight.
Lean proves theorems about the definitions, 166 of them, such as that the first end of a run stands.
A script plants 181 faults in the specification, one at a time, and each has to be noticed.
The definitions print test cases, 23,363 lines in eleven files, which the Rust tests replay and have to answer alike.

The theorems are about the Lean definitions, and the Rust is tied to them by the cases: differential testing, not a proof about the Rust.
The transactions, the HTTP handlers and the workflow provider are outside the comparison and have Rust tests of their own.

More: [Conformance to the specification](../../crates/README.md#conformance-to-the-specification), [The specification](../../spec/README.md).
