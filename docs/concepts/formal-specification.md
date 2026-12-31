# Formal specification

The rules of ironstar are written twice, in Lean and in Rust, each time by hand.
A rule changes in the specification first; where the two differ, you decide which of them is wrong.

- [Event model](event-model.md): the application on a timeline, written as part of the specification in Lean.
- [Verification](verification.md): what is proved about the specification, and how the implementation is compared with it.

## Specification and implementation

The rules exist twice: as a specification in Lean 4 under [`spec/Ironstar/`](../../spec/README.md), and as an implementation in Rust under [`crates/`](../../crates/README.md).
The diagram shows which module of the specification corresponds to which crate of the implementation, and which check connects them:

```mermaid
flowchart LR
  %% names: Todo.lean, Session.lean, Door.lean, People.lean, Keys.lean, Workspace.lean, Analytics.lean, Data.lean, Run.lean, Workflow.lean, Path.lean, Log.lean, Ingestion.lean, CrateGraph.lean, ironstar, ironstar-todo, ironstar-session, ironstar-workspace, ironstar-analytics, ironstar-run, ironstar-event-store
  subgraph spec["Specification: spec/Ironstar/, in Lean 4"]
    todoL["Todo.lean"]
    sessionL["Session.lean, Door.lean,<br/>People.lean, Keys.lean"]
    workspaceL["Workspace.lean"]
    analyticsL["Analytics.lean"]
    dataL["Data.lean"]
    runL["Run.lean, Workflow.lean,<br/>Path.lean"]
    logL["Log.lean"]
    ingestionL["Ingestion.lean"]
    graphL["CrateGraph.lean"]
  end
  subgraph impl["Implementation: crates/, in Rust"]
    todoR["ironstar-todo"]
    sessionR["ironstar-session"]
    workspaceR["ironstar-workspace"]
    analyticsR["ironstar-analytics"]
    runR["ironstar-run"]
    storeR["ironstar-event-store"]
    serverR["ironstar"]
    manifests["Cargo.toml<br/>of every crate"]
  end
  todoL -- "todo-cases.jsonl" --> todoR
  sessionL -- "session-, door-,<br/>key-cases.jsonl,<br/>without stream ownership" --> sessionR
  workspaceL -- "workspace-,<br/>name-cases.jsonl" --> workspaceR
  analyticsL -- "analytics-cases.jsonl" --> analyticsR
  dataL -- "data-cases.jsonl" --> runR
  runL -- "run-cases.jsonl,<br/>rules and next action only" --> runR
  logL -- "sent-cases.jsonl,<br/>repeated commands only" --> storeR
  ingestionL -- "ingestion-cases.jsonl" --> serverR
  graphL -- "check.sh source,<br/>list of dependencies" --> manifests
```

Each arrow is a check.
The Lean modules on the left export test vectors, inputs with the specification's results, into the file named on the arrow, and a test in the crate on the right requires the same results from the Rust code.
For three of the arrows the test vectors cover only a part, as their labels say.
Those of `Run.lean`, `Workflow.lean` and `Path.lean` test the rules of a run and the choice of its next action, not how a table is stored or how an attempt is executed.
Those of `People.lean` omit stream ownership, which is implemented in `ironstar-event-store` and has Rust tests there.
Those of `Log.lean` test only the handling of a repeated command.
The last arrow is different: a script compares the crates of this repository that each `Cargo.toml` lists under `[dependencies]` with the list in `CrateGraph.lean`.

Not shown, because they have no test vectors of their own: on the left `Area.lean`, `Feed.lean`, `Known.lean`, `Layouts.lean`, `Verdict.lean`, `Compare.lean` and `Papers.lean`, most of which describe planned features, and the files that contain proofs, examples and diagrams; on the right the pages and HTTP handlers of the server crate `ironstar`, and the crates for shared types, the database, sessions, workflows, tables, the event bus, sign-in and live pages, which have Rust tests of their own, and telemetry, which is tested in the crate `ironstar`.

The theorems, the examples and the mutation tests of the specification concern only the left box: they check the specification and establish nothing about the Rust code.
[Verification](verification.md) traces one rule along one arrow, and [`spec/README.md`](../../spec/README.md#example-from-a-lean-definition-to-a-rust-test) traces another through every file that mentions it.

## The executable specification

Three checks support the specification.
Lean checks the proofs of 166 theorems about the definitions, for example that the first recorded end of a run is final.
A script injects 181 faults into the specification, one at a time, and each has to be detected.
The definitions export test vectors, 23,363 lines in eleven files, which the Rust tests replay and for which the Rust code must give the same results.

The theorems are about the Lean definitions, and the Rust code is related to them by the test vectors: this is differential testing, not a proof about the Rust code.
The HTTP handlers, the workflow storage provider and the transactions, except those that ingest the bundled datasets, are outside the comparison and have Rust tests of their own.

More: [Conformance to the specification](../../crates/README.md#conformance-to-the-specification), [The specification](../../spec/README.md).
