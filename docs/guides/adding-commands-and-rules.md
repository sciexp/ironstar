# Adding commands and rules

The business rules of ironstar are specified first in Lean and then implemented in Rust.
An application of your own may [omit the Lean specification](your-own-application.md#forking-ironstar), and then starts with the Rust steps.
This page lists the steps for each kind of change, which check fails when a step is omitted, and what no check covers.
[Tutorial: to-do list](to-do-list.md) is an easier introduction, because its command already exists.

Paths are relative to the root of the repository, and a file without a path is in the crate that the step names.

The order of the steps follows the dependency direction: specification, domain crate, then `ironstar`.
When the Rust code and the specification differ, decide which is wrong; never regenerate one from the other to make them agree.
Every procedure ends with the same commands: `cargo nextest run -p <crate>` for the crate you changed, `just spec check source`, which is fast, then `just rust check` and `just spec check faults`, which runs the mutation tests of the specification, takes minutes and does not read the Rust code.

## A new field in an existing command and event

The example is an optional due date on a to-do entry.

1. Add the field in the Lean definition of the command and of the event, and to their JSON printers in `spec/Cases.lean`. At least one command in the alphabet, the list from which the test sequences are enumerated, must set the field. `Realization.lean` needs no entry: it lists types and functions, not fields.
2. Regenerate the test vectors and add the field to the Rust types, to the parser and the formatters in the crate's `*_cases.rs`, and to `decide`, `evolve` and each `View` that should show it.
3. In the stored event the field must be optional, because old events do not contain it. Use an `Option` that is omitted from the JSON when it is `None`; the schema version of the event (`EventType::FORM`) does not change. If the event type has the attribute `deny_unknown_fields`, an older version of ironstar cannot read an event with the new field, so add a migration script as [for a new event](#a-new-command-or-a-new-rule-in-an-existing-aggregate).
4. In the crate `ironstar`, add the field to the request type of the handler and show it in the template.

The test in `ironstar/tests/all/kept_file.rs` deserializes recorded events of an earlier ironstar version with the current types, so it fails if the new field is required or if an absent field is serialized as `null`.
[`ironstar`](../../crates/ironstar/README.md) describes how to extend a recording to cover events with the new field.

No check covers what an absent field means: `evolve` and the views define that, and changing it later changes the state computed from old events.

## A new command or a new rule in an existing aggregate

1. Change the definition in the aggregate's file under `spec/Ironstar/`, and state the expected behavior as an example in its `*Tried.lean`, or as a theorem in the corresponding `*Laws.lean` file if there is one.
2. Add each new declaration to one of the lists in `Realization.lean`, with the Rust path it will have.
3. If the command or event is new, add it to the alphabet and the JSON printer of its aggregate in `spec/Cases.lean`, and regenerate the test vectors; `check.sh` prints the command to run when a file differs.
4. Change the Rust code until the crate's `*_cases.rs` test passes. That test has a parser for commands and events and formatters for events and rejections (`say_event`, `say_refusal` in `todo_cases.rs`), and each needs the new case. A new event also needs a match arm in `EventType::event_type`, in `IsFinal`, in `evolve` and in every `View`. It also needs a migration script, even if the script contains no SQL statement: append it to `MIGRATIONS` in `ironstar/src/infrastructure/mod.rs`, increase the length of that array, and add the script's hash to the test below it. ironstar counts the scripts that a database has run, and an older version refuses to open a database that has run more scripts than it knows.
5. Add a mutation test for the rule: a `broken` line in `spec/check.sh` with an injected fault that violates the rule.
6. In the crate `ironstar`, write the handler: it takes `Mine<…>` of its state, builds the command with the time and any new ID, and calls `application::give`. Add its route to the `list()` of its module in `presentation`, with a name and the permission that an API key would need, and add the line to `tests/all/commands.txt`.
7. Map a new kind of rejection to its HTTP status and error message in `From<CommandPipelineError> for AppError` in `ironstar/src/presentation/error.rs`, where each kind of rejection is matched by name.

The compiler or a check reports an omission at step 2 (the specification does not compile), at step 3 if you do not regenerate the file (the comparison fails), at step 4 (the Rust test fails, if the test vectors exercise the rule), at a new event variant where a `match` is exhaustive, and at step 6 for the list of commands (the test `every_command_stands_here_with_its_right`).

No check covers these:

- a theorem or example you did not write;
- a missing migration script for a new event type;
- an alphabet in `Cases.lean` that never produces the new command, in which case every comparison passes without having tested it;
- a new event variant in an aggregate whose `evolve` ends in a catch-all arm: it compiles and changes no state;
- a fault you did not add to `check.sh`: without it, there is no evidence that the new rule is tested even in the specification;
- the Rust side of the comparison as such: no script injects faults into the Rust code to confirm that the comparison can fail; this was done once by hand, for the handling of repeated commands in the event store;
- a rule that needs optimistic concurrency control, such as rejecting a command that is based on stale state: a command carries no expected version.

## A new aggregate with a page

Use `ironstar-todo` and the modules `todo` of `ironstar` as the template.
Together they are about 3,900 lines, tests and comments included: 2,500 in the crate, and 1,400 in `application/todo/queries.rs`, `presentation/todo.rs` and `presentation/todo_templates.rs`.

A new crate is worthwhile when the rules have their own specification file and test vectors, or when another application may depend on it; it requires step 3.
Otherwise add a module to an existing domain crate, as in `ironstar-workspace`, which contains five aggregates.
No table has to be added either way: `events` stores events of any aggregate type.
A new event type still needs a migration script, which may be empty, appended to `MIGRATIONS` in `ironstar/src/infrastructure/mod.rs` with its hash in the test below it: the number of applied scripts is how an older version of ironstar detects that it cannot read the file.

1. Specify it in a new file under `spec/Ironstar/` with its examples, import it in `Realization.lean` and list its declarations; add its test vectors to `Cases.lean` and the pair of crate and test-vector file, such as `todo:todo` for `ironstar-todo` and `todo-cases.jsonl`, to the loop in `check.sh`.
2. Write the rules in an existing domain crate or a new one: commands, events, state, the `Decider`, and a `View` for each read model. The event type implements `EventType`, `DeciderType`, `IsFinal` and `Identifier`; `Identifier::identifier` of a command returns the ID of its target stream.
3. A new crate needs an entry in the workspace `Cargo.toml`, a case in the type `Crate` of `CrateGraph.lean` with its name, layer, `uses` and `rank` (the lists in `Realization.lean` accept only paths that begin with a crate named there), an entry in `Crate.today`, a regenerated `Cargo.nix` (`just nix cargo-nix`), and for a new external package a line in [Library choices](../decisions.md) and one in [Dependencies](../reference/dependencies.md), unless `STANDARD` in `modules/checks/decisions.py` lists it.
4. In the crate `ironstar`, add one line in the `commands!` macro in `application/give.rs`, the type of its rejections in `application/error.rs` and `presentation/error.rs`, a repository in `AppState` with a `FromRef` for the handler's state, the query functions in `application`, and handlers, templates and a `list()` in `presentation`, mounted in `presentation::list()`.
5. For a live page, add a feed route that calls `live` in `ironstar/src/presentation/live.rs` with the aggregate type and a `look` function that reads the log and returns the fragments, and open it from the template with `data-init`. `live` subscribes to the notifications of that aggregate type and passes them to `ironstar_live::feed`.
6. `application::give` publishes the notifications after the commit, for every command registered in `commands!`. Code that calls `EventRepository::give` or `write` directly must publish them itself, as `Runs::tell` does.

Checks fail for:

- a Lean declaration in none of the lists of `Realization.lean`;
- `Cargo.toml` manifests whose dependencies on other ironstar crates differ from the list `Crate.today`;
- a stale `Cargo.nix`;
- a package missing from [Library choices](../decisions.md), or from both [Dependencies](../reference/dependencies.md) and `STANDARD`;
- a command missing from `commands.txt` or listed there in a different order than the routes;
- two commands with one name (a panic at startup);
- an unclosed tag in a template (hypertext checks at compile time).

No check covers these:

- whether the handler uses `Mine<T>`. A handler that takes the unscoped repository from `AppState` acts for no user: it does not find the streams of signed-in users, and what it creates belongs to nobody, so all users of that handler share it.
- whether the aggregate type string of the command equals the one the queries and the feed use. A mismatch stores events that no query finds.
- whether the page shows what the view computes; the pages have their own tests and a few browser tests under `e2e/`, and none is derived from the specification.
- whether the new crate respects its layer, beyond its dependencies on the other ironstar crates.
- the serialized representation of the new events: `kept_file.rs` covers only events of the aggregate types `Account`, `Data`, `Rights`, `Run`, `Session` and `Todo`.
- a missing notification. The page then still updates, up to 15 seconds late, when `follow` reads the event log as a fallback, so an automated test or a quick manual check can pass.

## A new stored column

Three different kinds of data are stored in columns, and each has its own rule.

| What | Where | Rule | What no check covers |
|---|---|---|---|
| A field of a stored event | the event type in its domain crate | There is no upcasting, the conversion of a stored event to a newer schema version. A new field must be optional with a default for old events, or the type's `EventType::FORM` is incremented, after which ironstar rejects every older event of that type until you write an upcaster in `event_from`. Incrementing `FORM` also needs a migration script, which may be empty, so that an older version of ironstar refuses to open the database. Never rename or remove a stored field. | For aggregate types other than the six in `kept_file.rs`, a rename compiles; at the first read, old events then fail to deserialize or, if the field is optional, can lose its value without an error. The meaning of an absent optional field is defined in code and not recorded. |
| A column or table in the database file | a new SQL migration script in the owning crate | Append the script to `MIGRATIONS` in `ironstar/src/infrastructure/mod.rs` and its hash to the test below it. Never edit an existing script. The table `events` rejects `UPDATE`, so existing rows cannot be backfilled. | The order and content of scripts for a program other than `ironstar` that assembles its own list. |
| A column of a dataset | the `Shape`, its `Layout` (the columns and the key) and the `Stored` implementation of the row type in the program that ingests the data | Changed rows or a changed description create a new version of the dataset with its own table; older versions and the tables computed from them remain unchanged. `accept` rejects a column whose unit or meaning is not stated; "no unit" is a valid statement. | Whether the unit and meaning stated are true. |

## A change of a page only

HTML is in `ironstar/src/presentation/*_templates.rs` and next to the handlers; the style sheets and the browser script are in `ironstar/web/`, built with `bun run build` in that directory.
Neither the specification nor a domain crate is involved.
A fragment sent over SSE replaces the element with the same `id`, so an element that a feed patches must exist in the first rendering of the page with that `id`; the footer of the to-do list is always rendered for this reason.
No check compares a page with the specification.
The diagrams under `spec/flows/` are generated from the specification and show what a page is meant to show at each step, and `check.sh` compares them only with the Lean code that generates them.
