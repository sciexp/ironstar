# The specification of ironstar

This directory holds the business rules of ironstar as an executable specification in [Lean 4](https://lean-lang.org), and the script that ties the Rust in [`../crates/`](../crates/README.md) to it.
A rule changes here first, and the Rust is then changed by hand until it answers as the specification does.
Nothing generates one side from the other.

How much the word "specification" means here depends on the rule, and there are four cases.
[`../crates/README.md`](../crates/README.md#how-the-rust-is-held-to-the-specification) defines the three words of evidence used below: *Proved*, *Tested* (a check that was seen to fail on a planted fault) and *Open*.

- Theorems about the Lean definitions are Proved, by Lean's kernel. They say nothing about the Rust.
- That an example would notice a wrong definition is Tested for 167 hand-written faults in the definitions: each, planted alone, makes an example fail. This is mutation testing of the specification with a fixed list of mutants.
- That the Rust answers as the definitions do is compared on enumerated and chosen inputs, for the rules of six crates and for the event store's recognition of a repeated command. No script plants a fault in the Rust, so by the definition above this comparison is Open; faults were planted by hand in the event store only.
- A large part of the specification has no Rust counterpart: the log with an expected version, the model of a live page, the verdict on a fitted model. Theorems about those are results about a design.

[What each list in `Realization.lean` claims](#what-each-list-in-realizationlean-claims) says where the specification itself records which case holds for a declaration, and how far that record can be trusted.

The rest of this page follows one rule of the to-do list, the limit on the text of an entry, through every file that mentions it, and then describes the script, the order of a change, and the pictures.

## Reading a definition

Lean's definitions read much like Rust without lifetimes.
This is the rule, from [`Ironstar/Todo.lean`](Ironstar/Todo.lean):

```lean
/-- At most so many characters. -/
def TodoText.longest : Nat := 500

/-- Without blanks around it, not empty, and not too long. -/
structure TodoText where
  value : String
  deriving DecidableEq, Repr

def TodoText.of (typed : String) : Except TodoRefusal TodoText :=
  let text := trimBlanks typed
  if text.isEmpty then .error .emptyText
  else if longest < text.length then .error (.textTooLong text.length)
  else .ok ⟨text⟩
```

| Lean | Read as |
|---|---|
| `structure`, `inductive` | `struct`, `enum`; the lines beginning with `\|` are the variants |
| `deriving DecidableEq, Repr` | `#[derive(PartialEq, Debug)]`; `DecidableEq` is also what lets an example compare two values |
| `def TodoText.of (typed : String) : Except TodoRefusal TodoText` | an associated function `TodoText::of(typed: String) -> Result<TodoText, TodoRefusal>`; the error type comes first |
| `.ok`, `.error`, `.emptyText` | a variant whose type the context gives: `Ok`, `Err`, `TodoRefusal::EmptyText` |
| `⟨text⟩` | the constructor of the expected structure, here `TodoText { value: text }` |
| `longest` inside `TodoText.of` | `TodoText.longest`; a name is looked up in the namespace of the definition first |
| `A → B → C` | a function of two arguments, curried |
| `fun x => …`, `(·.completed)` | a closure; `·` stands for its argument |
| `do`, `←` | in `Except`, `←` is Rust's `?` |
| `Option`, `some`, `none`, `List`, `[a, b]`, `++` | `Option`, `Some`, `None`, an immutable list, a list literal, concatenation |

`String.length` counts Unicode scalar values, as `chars().count()` does, not bytes.
`trimBlanks` is defined a few lines above with the list of code points that Unicode calls white space, because the rule depends on which characters count as blank.

A function defined by cases lists patterns over all its arguments, one arm per line.
`Todo.decide` in the same file is the `decide` of the [Decider](../crates/README.md#decider) and uses the rule twice:

```lean
def Todo.decide : TodoCommand → Todo → Except TodoRefusal (List TodoEvent)
  | .create typed, .absent => do return [.created (← TodoText.of typed)]
  | .create _, _ => .error .alreadyExists
  | .updateText typed, .active _ | .updateText typed, .completed _ => do
    return [.textUpdated (← TodoText.of typed)]
  | .updateText _, _ => .error .notFound
  …
```

Arms are tried in order, and Lean rejects a definition whose arms do not cover every case.

## One rule, from the definition to the Rust test

```mermaid
flowchart LR
  %% names: TodoText::new
  def["Todo.lean<br/>TodoText.of"]
  law["AreaLaws.lean<br/>TodoText.of_right"]
  tried["TodoTried.lean<br/>#guard examples"]
  fault["check.sh<br/>broken lines"]
  cases["Cases.lean<br/>TodoCases.print"]
  file["ironstar-todo/tests/<br/>todo-cases.jsonl"]
  test["todo_cases.rs<br/>answers_as_the_lean"]
  rust["ironstar-todo<br/>TodoText::new"]
  names["Realization.lean<br/>inForce"]
  def -- "proved at every build" --> law
  def -- "evaluated at every build" --> tried
  fault -- "must make fail" --> tried
  def -- "printed by" --> cases
  cases -- "check.sh source: diff" --> file
  file -- "read by" --> test
  test -- "calls" --> rust
  names -- "check.sh source: grep for the name" --> rust
```

No arrow runs from the theorem or from the faults to the Rust.
The only path from the definition to `TodoText::new` goes through the case file.

### The theorem

Theorems are in the `…Laws.lean` file of the area; for the to-do list that is [`Ironstar/AreaLaws.lean`](Ironstar/AreaLaws.lean).

```lean
/-- **A text that was taken has no blanks around it, is not empty and not too long.** -/
theorem TodoText.of_right (typed : String) (text : TodoText) (h : TodoText.of typed = .ok text) :
    text.value = trimBlanks typed ∧ text.value.isEmpty = false ∧ text.value.length ≤ longest := by
  unfold TodoText.of at h
  …
```

Read a theorem as a function signature.
The arguments in parentheses are universally quantified: for every `typed` and every `text`.
An argument whose type is a proposition, here `h`, is a hypothesis.
What stands between the last colon and `:= by` is the conclusion, with `∧` for and, `∨` for or, `¬` for not, `→` for implies, `∀` and `∃` for the quantifiers.
Everything after `:= by` is the proof, a script of tactics that Lean's kernel checks; a reader of the rule can skip it, because a proof that does not establish the statement does not compile.

So `of_right` says: whenever `TodoText.of` accepts, the accepted value is the trimmed input, is not empty, and has at most 500 characters.
It does not say that a text of 500 characters is accepted.
A definition that refused everything would satisfy it.
Soundness of this kind is what most theorems here state, and it is why the examples exist.

### The examples

Examples are in the `…Tried.lean` file of the area, here [`Ironstar/TodoTried.lean`](Ironstar/TodoTried.lean).
`#guard e` evaluates the Boolean `e` when the file is compiled and is a compile error if it is false; `example : P := by decide`, used in the older files, is an unnamed theorem that Lean settles by evaluating `P`.

```lean
def text (typed : String) : String := match TodoText.of typed with
  | .ok t => "taken: " ++ t.value
  | .error .emptyText => "empty"
  | .error (.textTooLong n) => s!"too long: {n}"
  | .error _ => "another refusal"

def many (n : Nat) (c : Char) := String.ofList (List.replicate n c)
#guard text (many 500 'ä') = "taken: " ++ many 500 'ä'
#guard text (many 501 'a') = "too long: 501"
#guard text (" " ++ many 500 'a' ++ "\n") = "taken: " ++ many 500 'a'
#guard text "\u00a0\u2003 a b \u3000" = "taken: a b"
#guard text "\u00a0" = "empty"
```

`text` is a helper of the examples that runs `TodoText.of` and puts the result into words; `s!"…{n}"` is `format!`.
Its last arm answers "another refusal" for every refusal it does not name, so a new refusal needs an arm of its own there before an example can tell it from the others.
These five examples pin both sides of the limit, that the limit is counted in characters (`ä` is two bytes), that it applies after trimming, and which characters are trimmed.
The numbers 500 and 501 are literals on purpose; they are not computed from `TodoText.longest`.
An expectation written by hand is what notices a limit that was changed by mistake.

### The planted faults

Each `broken` line in [`check.sh`](check.sh) names a fault, the module of examples that must notice it, a file, a text that occurs exactly once in that file, and its replacement:

```sh
broken "blanks count as a text" TodoTried $T 'if text.isEmpty then' 'if typed.isEmpty then'
broken "a text one letter too long is taken" TodoTried $T 'if longest < text.length' 'if longest + 1 < text.length'
```

The second fault would also break the proof of `of_right`.
That is deliberately not counted: the script builds only the named module of examples, which does not import the laws, and accepts only a failed example as notice.
A proof can stop compiling because its tactics no longer fit a reworded definition, which shows nothing about the rule.

A third fault, "a text of just the allowed length is refused", turns the `<` of the length test into `≤`.
`of_right` still holds of that definition, since it speaks only of accepted texts; the first `#guard` above is what fails.

### The cases

[`Cases.lean`](Cases.lean) is a program, built as `.lake/build/bin/cases`, that prints inputs with the answers of the definitions, one JSON object a line.
For the to-do list, `TodoCases.print` prints four groups of lines.
The first is every sequence of one to four commands from a list of seven, 2800 lines.
The second and third take eleven texts at the edges of the text rule, among them texts of `TodoText.longest` and of one more character, computed from the constant: each text once as `[.create t, .updateText t]` and once as `[.create "a", .updateText t]`.
The fourth is every sequence of one to four events from a list of five, 780 lines.

The output, 3602 lines, is committed as `../crates/ironstar-todo/tests/todo-cases.jsonl`.
Its line for `create` and then `updateText` with the same 501 letters, cut here to `aaa…`:

```json
{"answers":[{"refused":"text too long: 501"},{"refused":"not found"}],"commands":[["create","aaa…"],["updateText","aaa…"]],"shown":[],"state":["absent"]}
```

The second answer is the reason for the third group.
The entry does not exist after the refused `create`, so `updateText` is refused with `notFound` before the text is looked at, and this line compares the length refusal only through `create`.
The lines that begin with `create "a"` give `updateText` an existing entry, so the refusal for length is compared there too.

### The Rust test

`answers_as_the_lean` in `../crates/ironstar-todo/tests/todo_cases.rs` reads the file with `include_str!`, runs each case through `todo_decider()` and `todo_view()`, turns the Rust answers into the same words, and collects the lines that differ.

```rust
fn say_refusal(kind: &TodoErrorKind) -> String {
    match kind {
        TodoErrorKind::EmptyText => "empty text".to_owned(),
        TodoErrorKind::TextTooLong { actual, .. } => format!("text too long: {actual}"),
        …
```

The Rust under test is `TodoText::new` in `ironstar-todo/src/values.rs`, which trims with `str::trim`, counts with `chars().count()` and compares with `TODO_TEXT_MAX_LENGTH`.
The test also requires more than 2000 cases, so an empty or truncated file fails.
The translation between the two vocabularies, `command`, `event`, `say_event`, `say_refusal` and `say_state` in the test and their namesakes in `TodoCases`, is written by hand on both sides and is part of what is trusted.
[`ironstar-todo`](../crates/ironstar-todo/README.md) describes the Rust side.

This is differential testing against golden files, as the crates page says: Lean writes inputs and expected outputs, and Rust reads them later.
`check.sh source` connects the two by requiring that the committed file is byte for byte what `cases todo` prints now.

### The names

[`Ironstar/Realization.lean`](Ironstar/Realization.lean) binds each Lean declaration to a Rust path:

```lean
(``TodoText, "ironstar_todo::TodoText"),
(``TodoText.longest, "ironstar_todo::TODO_TEXT_MAX_LENGTH"),
(``TodoText.of, "ironstar_todo::TodoText::new"),
```

The double backquote makes Lean resolve the name, so a renamed or deleted declaration is a compile error in this file.
`trimBlanks` and `isBlank` stand in the list `specOnly` with the reason "Rust's own `str::trim`": the specification spells out what the Rust takes from its standard library, and the cases with `\u00a0`, `\u2003`, `\u3000` and `\u200b` are what compares the two.

## What each list in `Realization.lean` claims

Every `def`, `structure` and `inductive` of the specification must stand in exactly one of four lists.
The file ends with a `run_meta` block, which is Lean code that runs while the file is compiled: it collects the declarations of the specification and fails the build for one that is in no list or in two, or whose Rust path does not begin with a crate of `CrateGraph.lean`.
A new variant of an existing `inductive` needs no entry, because the type is listed and not its variants.
Theorems, instances, private definitions and the definitions in the files of examples are exempt.
The module comment of the file names the four lists and the script.

| List | Its comment claims | What a check enforces |
|---|---|---|
| `inForce` | the Rust gives the same answers and a check compares them | a public item with the last segment of the path exists in the crate's `src` |
| `realized` | the Rust has an item of this name; "that says nothing about what they do" | the same |
| `planned` | the Rust item does not exist yet | for a path with one `::`, that no public item of that name exists in the crate; for longer paths, nothing |
| `specOnly` | there will be no Rust item, with the reason | nothing |

Three consequences follow.

The search is a `grep` for `pub … <name>` or `pub use … <name>`.
It compares no signature and, for a path such as `ironstar_todo::TodoText::new`, not even the type: any `pub fn new` in `ironstar-todo` satisfies it, and `TodoError::new` is one.
`Todo.decide` and `Todo.evolve` are both bound to `ironstar_todo::todo_decider`.

Membership in `inForce` is an assertion by whoever edited the list.
No check connects an entry there to a line of a case file.
In the other direction, the run, `Plan::next` and the admission of dataset versions stand in `realized`, although `run-cases.jsonl` and `data-cases.jsonl` compare their answers; of the run's rules `Run.brokenOff` alone is in `inForce`.

`planned` is about names, not about behavior.
`clearCompleted` and `QuerySession.onStart` stand there with paths of more than one `::`, and the program does both.
For `Log.append`, `Page`, `Area` and everything under `ironstar_analysis` the Rust has no counterpart at all.

## Where a rule is

Each area has its definitions in one or two files, its theorems in a `…Laws.lean`, and its examples in a `…Tried.lean`.
All paths in the first three columns are under `Ironstar/`; the case files are under `../crates/`.

| Area | Definitions | Theorems | Examples | Case file, and the argument of `cases` that prints it | Flow pictures |
|---|---|---|---|---|---|
| to-do list | `Todo.lean` | `AreaLaws.lean` | `TodoTried.lean` | `ironstar-todo/tests/todo-cases.jsonl`, `todo` | `todo-1` to `todo-4` |
| what all areas share: one stream per thing, who may give a command, the list page | `Area.lean` | `AreaLaws.lean` | `TodoTried.lean` | none: planned | |
| browser sessions | `Session.lean` | `SessionLaws.lean` | `SessionTried.lean` | `ironstar-session/tests/session-cases.jsonl`, `session` | `session-1` to `session-3` |
| OpenID Connect sign-in, account links, rights | `Door.lean`, `People.lean` | `DoorLaws.lean` | `DoorTried.lean` | `ironstar-session/tests/door-cases.jsonl`, `door` | |
| API keys | `Keys.lean` | `KeysLaws.lean` | `KeysTried.lean` | `ironstar-session/tests/key-cases.jsonl`, `key` | |
| workspaces, dashboards, saved queries, preferences | `Workspace.lean` | `WorkspaceLaws.lean` | `WorkspaceTried.lean` | `ironstar-workspace/tests/workspace-cases.jsonl`, `workspace`; `name-cases.jsonl`, `name` | `workspace-1` to `workspace-5` |
| catalog choice and the SQL query session | `Analytics.lean` | `AnalyticsLaws.lean` | `AnalyticsTried.lean` | `ironstar-analytics/tests/analytics-cases.jsonl`, `analytics` | `analytics-1` to `analytics-4` |
| datasets: provenance, `accept`, published versions | `Data.lean` | `DataLaws.lean` | `DataTried.lean` | `ironstar-run/tests/data-cases.jsonl`, no argument | |
| requests to bring in datasets | `Ingestion.lean` | `IngestionLaws.lean` | `IngestionTried.lean` | `ironstar/tests/ingestion-cases.jsonl`, `ingestion` | |
| runs and their workflow | `Run.lean`, `Workflow.lean`, `Path.lean` | `Laws.lean` | `Tried.lean`, `Flows.lean` | `ironstar-run/tests/run-cases.jsonl`, `run` | `run-1` to `run-5` |
| the log with expected version and command id; live pages | `Log.lean`, `Feed.lean` | `Laws.lean` | `Tried.lean` | `ironstar-event-store/tests/sent-cases.jsonl`, `sent`, for the recognition of a repeated command id; the rest is planned | |
| reading cells of a file, ontology codes, converting a table between layouts | `Known.lean`, `Layouts.lean` | `KnownLaws.lean` | `KnownTried.lean` | none: planned | |
| the verdict on a fitted model; comparing two models | `Verdict.lean`, `Compare.lean` | `VerdictLaws.lean`, for the verdict only | `VerdictTried.lean` | none: planned for a crate `ironstar-analysis` that does not exist | |
| papers of a project | `Papers.lean` | none | `DataTried.lean` | none: planned for the same crate | |
| which crate may depend on which | `CrateGraph.lean` | in the same file | | the program `crates`; see [The dependency graph](../crates/README.md#the-dependency-graph) | |

`Decider.lean` and `Names.lean` hold what all of these use: the `Decider` and `View` structures, and the types of ids, positions and times.
[`Ironstar.lean`](Ironstar.lean) imports every module and is the library's root, so a new file is built only once it is imported there.

## What is established

The crates page has the table of all checks with their evidence.
This is what its rows mean inside this directory.

**Proved.**
`lake build` checks 161 declarations that begin with `theorem`, helper lemmas included.
They hold for the Lean definitions and for every input.
Two of them are about a command that comes again under its id: it is answered with exactly the events that were stored the first time (`Area.sent_again_is_answered`), and for a run nothing starts again (`File.sent_again_starts_nothing`).
This page does not list them; the table above names the file of each area, and each theorem there has a doc comment that states it in a sentence.
For the to-do list, `AreaLaws.lean` has three: `TodoText.of_right`, `Todo.deleted_stays` (no event brings a deleted entry back) and `Todo.again_nothing` (`complete`, `uncomplete` or `delete` asked a second time writes nothing).
`autoImplicit = false` and `warningAsError = true` in [`lakefile.toml`](lakefile.toml) turn a misspelled variable and any warning, including the one for `sorry`, into a build failure.
`check.sh` additionally searches `Ironstar/` and `Names.lean` for the words `sorry`, `admit`, `axiom`, `native_decide`, `opaque`, `unsafe` and `partial`.
The project has no `require` in its lakefile, so nothing but Lean's own library is trusted.
No check prints the axioms a theorem depends on.

A theorem is only as strong as its statement and its model.
`Plan.every_run_ends` in `Laws.lean` says that a run has an end once a bounded number of workflow steps has been completed; the model it is stated over, at the end of `Path.lean`, has attempts and requests to cancel, and has no killed process and no step that fails; `Run.broken_off_ends` says separately that a run whose workflow was given up is ended after two steps at most.
The module comment of `Workflow.lean` says of its own content that it "holds in every order of events is not proved here".
The five layering theorems of `CrateGraph.lean` are stated twice, over `Crate.uses`, the planned graph, and, with the ending `_today`, over `Crate.today`, the list that `check.sh source` compares with the manifests: `no_circle` (no cycle), `foundations_use_foundations` (a foundation uses foundations only), `adapters_use_foundations` (an adapter uses foundations and, of the adapters, only `ironstar-database`), `domains_use_no_adapter` (a domain uses foundations and other domains only) and `shared_knows_no_program` (`ironstar-door` and `ironstar-live` use no domain except `ironstar-session`).

**Tested, about the specification.**
`check.sh faults` plants 176 faults, one at a time, each in a fresh copy.
167 must make a named module of examples fail.
One adds a declaration to `Names.lean` and must make `Realization.lean` fail with "in no list".
Eight add an edge to a graph of the crates, three to `Crate.uses` and five to `Crate.today`, and each must make one named layering theorem in `CrateGraph.lean` fail and no other. For the planned graph, no fault is aimed at `no_circle` or `domains_use_no_adapter`.
A last change, which swaps the two sides of an `∨` in `Log.lean` and alters nothing, must not be noticed; it guards against a script that reports every change as noticed.
A rule without a `broken` line is not known to be covered by an example.

**Compared with the Rust, and Open.**
Eleven case files in seven crates, 22,903 lines.
For sequences of commands and of events the cases are exhaustive up to a small depth over a small alphabet, as for the to-do list.
The dataset cases, the names of `name-cases.jsonl` and much of `door-cases.jsonl` are chosen values and combinations of chosen facts.
None is random, and no generator explores beyond what `Cases.lean` lists.
No script plants a fault in the Rust to see a `*_cases.rs` test fail.

**A plan.**
Everything in the list `planned`, with the caveat on names above, and the graph `Crate.uses`.
The largest pieces are `Log.append` with an expected version, the `Page` that knows how far it has read, `Area.give`, and the verdict.
The theorems of `Laws.lean` about the log and the page describe a store that `ironstar-event-store` does not implement; [the crates page](../crates/README.md#one-write-transaction-per-command-and-no-optimistic-concurrency-control) says what it does instead.
The exception is `Log.before`, the recognition of a command that comes again under its id: the event store does that, and its theorems are about a definition that is compared with the Rust.

**Not covered by anything here.**
The adapters and the program: HTTP, HTML, the workflow provider, the tables, and transactions apart from those that `ingestion-cases.jsonl` is played on.
Whether the definitions say what is intended is a question for review.

## `check.sh`, part by part

Run it through `just spec check`, `just spec check source` or `just spec check faults` from the repository root, inside the development shell.
It needs bash 5, `python3` and the Lean named in [`lean-toolchain`](lean-toolchain); the shell provides that Lean.
`just spec check` without an argument runs both parts.
`just spec build` is `lake build` alone; it type-checks the library and also builds the four programs `names`, `crates`, `cases` and `flows` under `.lake/build/bin/`.
Every invocation of the script begins with a build and the word search, then runs one or both parts.

### Always: build and word search

| Output | Cause | Mend |
|---|---|---|
| a Lean error at a `#guard`: the expression "did not evaluate to `true`" | a definition no longer gives what an example states | decide which of the two is wrong; this is the examples doing their work |
| a Lean error inside a proof | the definition changed and the tactics no longer close the goal, or the statement is now false | read the remaining goal that Lean prints; if the statement is false, the rule changed and the theorem must be restated |
| `in no list: […]`, `in two lists`, `listed, but no declaration of this project` | `Realization.lean` and the declarations disagree | enter, move or remove the name |
| `…: no such crate: …` | a Rust path begins with something that is not a crate of `CrateGraph.lean` | correct the path, or add the crate there |
| lines of `grep` output, then `something is left unproven` | one of the seven words occurs in `Ironstar/` or `Names.lean`, in code or in a comment | finish the proof, or reword the comment |

### `source`: four comparisons with the repository

1. **Names.** The program `names` prints every path of `inForce`, `realized` and `planned` with its state. `missing in the Rust: <path>` means the item was renamed, removed or made private: rename it in the list, or move the entry to `planned`. `exists already, move it: <path>` means a planned item now exists: move the entry to `realized`, or to `inForce` together with the case that compares it. Success prints `<n> Rust names compared`.
2. **Flow pictures.** The program `flows` draws all pictures into a temporary folder, and each must be identical to the file of the same name in [`flows/`](flows/). `a picture is not what the Lean plays` means a course or a definition it plays changed: run `.lake/build/bin/flows flows` in this directory and look at the difference before committing it. `a picture has no flow` means `flows/` holds a file that is no longer drawn: delete it.
3. **Case files.** `the cases are not what the Lean prints:` is followed by the command that prints the file again, for example `.lake/build/bin/cases todo > ../crates/ironstar-todo/tests/todo-cases.jsonl`. Run it in this directory, then run the Rust test of that crate, which shows whether the two sides differ.
4. **Crates.** A `diff` followed by `the crates of today are not as listed` means a `[dependencies]` table and `Crate.today` differ: lines marked `<` are in the list only, lines marked `>` in a manifest only. `the change of the crates is complete: delete the list \`today\`` appears once `today` equals the planned graph. The crates page explains the two graphs.

`no names were compared` and `no crates were compared` guard against a comparison that passes because it read nothing.

### `faults`: the planted faults

For each `broken` line the script copies this directory, replaces the text, builds the changed module, and then builds the module of examples.

| Output | Cause | Mend |
|---|---|---|
| `noticed: <fault>` | the examples failed with a failed `#guard`, a failed `decide`, a type mismatch or the "in no list" error, at a line of the named module | |
| a Python `AssertionError`: `the text to change occurs 0 times` (or 2) | a definition was reworded and the fault's old text no longer occurs exactly once | update the `broken` line to the new wording; lengthen the text until it is unique |
| `does not compile, so it shows nothing: <fault>` | the replacement is not valid Lean in the changed file | correct the replacement |
| `NOT NOTICED: <fault>` | every example still passes with the fault in place | add an example to the named module that distinguishes the two definitions |
| `failed for another reason: <fault>` with up to three errors | the build of the examples failed, but not at an example, for instance in a definition between the fault and the examples | choose a replacement that keeps the dependent definitions compiling |
| `a harmless change was noticed` | the copy with a change that alters no result did not build, so the mechanism of copying and building is at fault and not a rule | build `Ironstar.Tried` in a copy by hand and read the error |

The faults run in parallel, as many as the machine has processors; the whole part took 59 seconds on a Mac.
The eight faults of the crate graphs have no examples to fail: there `decide` must prove the theorem that the `broken_graph` line names false, and no other theorem of `CrateGraph.lean`. The output is then `noticed by <theorem>: <fault>`.

### In continuous integration

[`../modules/spec/lean-spec.nix`](../modules/spec/lean-spec.nix) defines two flake checks, `lean-spec` for `check.sh source` and `lean-spec-faults` for `check.sh faults`, and shares one build of the specification between them.
It fetches Lean at exactly the version of `lean-toolchain` from Lean's own releases, because proofs can break between versions, and has hashes for `aarch64-darwin` and `x86_64-linux` only; on another system neither check exists.
`lean-spec` is given only the `.rs`, `.toml` and `.jsonl` files of `../crates`.
[`../modules/README.md`](../modules/README.md) describes the flake's modules.

## Changing a rule

The order is: stored events, definition, theorem and examples, lists, cases, Rust, faults, pictures.
When the Rust and the specification differ, decide which is wrong; never print a case file to make a failing Rust test pass without reading what changed in it.

### A rule made stricter: the limit goes from 500 to 280

1. Start with what is stored, because no step below looks at it.
   `TodoText` in `ironstar-todo` deserializes through `TodoText::new` (`#[serde(try_from = "String")]`), and nothing converts old events when they are read.
   After the change, a stored `Created` or `TextUpdated` with a text of 281 to 500 characters is an error when it is read, and `query_all_todos` in `ironstar` returns that error for the whole list, since it folds every to-do event of the person.
   Nothing in this repository searches a log for such events.
   Before a rule is made stricter, establish that no stored event violates it, or keep what is read apart from what is accepted, so that `decide` applies the new limit and deserialization the old one.
   A rule that only widens, such as raising the limit, has no such step.
2. Change `TodoText.longest` in `Ironstar/Todo.lean` and run `just spec build`.
   `of_right` still proves, because it is stated with `longest`.
   The examples in `TodoTried.lean` that expect 500 characters to be taken fail, which is their purpose; restate them by hand at 280.
   The example with 501 stays green, because 501 characters are still too long.
   Restate it at 281 all the same: otherwise nothing pins the new boundary from above, and the gap shows only later, as `NOT NOTICED: a text one letter too long is taken` in the `faults` part.
3. `Realization.lean` and `Cases.lean` need no change: no declaration is new, and the boundary texts of `TodoCases.print` are computed from `TodoText.longest`.
4. Print the case file again with the command given under [`source`](#source-four-comparisons-with-the-repository), and run `just rust test`.
   `answers_as_the_lean` in `ironstar-todo` now fails with the number of differing cases and the first six.
5. Change the Rust, here `TODO_TEXT_MAX_LENGTH`, until it passes.
6. `check.sh` needs no change here, because no text that a `broken` line replaces was reworded.
7. No picture changes, because no course reaches the limit.
8. `just spec check`.

### A new condition with a new refusal

This is the commonest change: a text is refused for a new reason.
The steps are those above, and these come in addition.

- The refusal is a new variant of `inductive TodoRefusal` in `Todo.lean`, and the condition a new branch of `TodoText.of`. The order of the branches decides which refusal a text gets that fails two conditions. A helper `def` for the condition needs an entry in `Realization.lean`: in `inForce` or `planned` with its Rust path, or in `specOnly` with the reason, as `trimBlanks` has.
- Extend the conclusion of `of_right` by what now holds of an accepted text, and add examples on both sides of the new condition, with an arm for the new refusal in the helper `text`.
- In `Cases.lean`, `TodoCases.refusal` needs the word for the new variant; Lean stops you there, because a `match` must cover every variant. Add texts that the condition refuses, and texts just inside it, to the list `typed` in `TodoCases.print`. Nothing stops you if you add none.
- In the Rust, add the variant to `TodoErrorKind`, the check to `TodoText::new`, and the same word to `say_refusal` in `tests/todo_cases.rs`. `say_refusal` ends in a catch-all arm that prints the variant's `Debug` form, so a forgotten word is not a compile error; it shows as differing cases.
- Add a `broken` line that removes the new branch, or weakens its condition, and names `TodoTried`.
- A new condition is a rule made stricter, so step 1 above applies.

For a new command or event, add it to the list that `lists` enumerates in `Cases.lean` and to the functions that print it, and extend `command`, `event` and the `say_…` functions of the Rust test.
[Making a change](../crates/README.md#making-a-change) on the crates page continues into the program, with the HTTP answer for a refusal and the steps for a new aggregate.

### When a proof breaks

A changed constant breaks no proof that is stated with its name.
A new branch in a definition usually does, because the proof takes the definition apart branch by branch.
First find out whether the statement is still true: write it as examples and see them pass.
If it is false, the rule changed, and the statement has to be restated before anything else.
If it is true and you have never written a Lean proof, look at how the proof treats the existing branches; in `of_right` each refusing branch is taken apart by `split at h` and closed by `simp at h`, and one more branch needs the pair once more.
Beyond that, ask somebody who writes Lean.
Do not delete the theorem, and do not close the proof with `sorry`: the word search of `check.sh` fails on it.
Nothing forces a new rule to have a theorem; a rule with examples and a `broken` line and no theorem passes every check, and is then Tested about the specification and not Proved.

### What stops you, and what nothing guards

A check stops you at a false example or theorem, at a declaration in no list, at a `match` in `Cases.lean` that lacks a variant, at a case file that is not what the Lean prints, at a Rust answer that differs on a printed case, at a `broken` line whose text no longer occurs, and at a picture that is not what the Lean plays.
Nothing guards these:

- stored events that a stricter rule no longer accepts;
- a theorem or an example you did not write, and an example that stays green at an old boundary;
- texts in `Cases.lean` that never reach the new condition, or a list there that never produces the new command: every comparison then passes without having tested it;
- a boundary in `Cases.lean` that is written as a literal and not computed from the constant it tests;
- a fault you did not add, without which no example is known to cover the rule;
- the hand-written translation in the Rust test: a refusal that both sides print with the same word compares equal whatever it means;
- the Rust side as such, since no fault is planted there.

## The pictures

[`flows/`](flows/) holds 42 SVG files: 21 flows, each in a wide form and in a narrow form for a small screen (`.narrow.svg`).
They are generated and never edited: [`DrawFlows.lean`](DrawFlows.lean) runs the definitions on a named sequence of commands, a `Course` in a `…Tried.lean` file or a `Flow` in `Flows.lean`, and draws what they return.
A picture therefore cannot show an event or a page that the specification does not produce, and `check.sh source` fails when a committed picture is not the current one.

This is the course `mistakes` of `TodoTried.lean`, whose first command is `.create "   "`:

![What is refused, and what needs nothing: six commands on one to-do entry](flows/todo-2.svg)

Read it by columns, from left to right: one column is one command, in the order given.
The lanes of one column, from top to bottom:

- "a person" (or "the program", where the program gives commands): the command, with the id of its stream in parentheses. "it is done" and "it is not done" are the commands `complete` and `uncomplete`, not states. The text of a `create` is drawn after trimming, so the three blanks of the first command appear as `""`.
- "written in the log", with the heavier outline: the events the command appended. An empty lane means nothing was stored.
- "the answer": `done`, `nothing to do`, `refused:` with the reason, and four answers that the log gives and the rules of the to-do list do not: `was done before` for a repeated command id, `refused: sent before with something else` for an id that came before with another request, `not his to ask`, and `not saved`.
- "the page shows": the list page after this command.

The first column is the empty-text branch of `TodoText.of`: refused, nothing written, an empty list.
No course exercises the length limit, so no picture shows it.

The pictures play `Area.give`, which is in `planned`.
What they show of `Todo.decide` and `todoItems`, the events, the refusals and the list, is what the case file compares with the Rust.
What the specification says of command ids is compared apart, on the cases of `ironstar-event-store/tests/sent-cases.jsonl`.
No to-do picture ends in a repetition, and the `#guard`s below the course `changed` in `TodoTried.lean` keep the repeated command as an example.
One picture shows a command that only the plan has: `session-2.svg` plays `expire`, which the Rust `SessionCommand` lacks.
The five `run-…` pictures have lanes for the workflow and the worker in place of the answer, and include a kill of the program after a table was kept.

[`pictures/`](pictures/) holds two Lean scripts that print a Graphviz graph of the types and functions of the log and of a run, read from the compiled specification.
Their output is not committed, `lake build` does not compile them, and no check runs them.
