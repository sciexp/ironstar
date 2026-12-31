# Adding a command and its event

What ironstar allows and refuses is written first in Lean and then in Rust.
These are the steps for each kind of change, what stops you when a step is forgotten, and what nothing guards.
[Adding a button for a command](adding-a-command.md) is the easier beginning: there the command exists already.

Paths are given from the root of the repository, and a file without a path is in the crate that the step names.

The dependency direction gives the order: specification, domain crate, then `ironstar`.
When the Rust and the specification differ, decide which is wrong; never regenerate one from the other to make them agree.
Every recipe ends the same way: `just rust test -p <crate>` for the crate you changed (the arguments go to cargo-nextest), `just spec check source`, which is quick, then `just rust check` and `just spec check faults`, which takes minutes and does not read the Rust.

## A new field in an existing command and event

The example is an optional due date on a to-do entry.

1. Add the field in the Lean definition of the command and of the event, and to their printers in `spec/Cases.lean`, with at least one command in the alphabet that sets it. `Realization.lean` needs no entry: it lists types and functions, not fields.
2. Print the case file again and add the field to the Rust types, to the parser and the printers in the crate's `*_cases.rs`, and to `decide`, `evolve` and each `View` that should show it.
3. In the stored event the field must be absent-tolerant: old events do not have it. Use an `Option` that is left out of the JSON when empty; the schema version of the event (`EventType::FORM`) stays.
4. In the crate `ironstar`, take the field in the request type of the handler and show it in the template.

The test in `ironstar/tests/all/kept_file.rs` reads recorded events of an earlier version through today's types, so it fails if the new field is required or if an absent field is written back as `null`.
[`ironstar`](../../crates/ironstar/README.md) says how a recording is extended to cover events with the new field.

Nothing guards what the absence of the field means: that rule is in `evolve` and the views, and changing it later changes what old events fold to.

## A new command or a new rule in an existing aggregate

1. Change the definition in the aggregate's file under `spec/Ironstar/`, and state what must hold as an example in its `*Tried.lean`, or as a theorem in its `*Laws.lean` where the area has one.
2. A new declaration must be entered in one of the lists in `Realization.lean`, with the Rust path it will have.
3. If the command or event is new, add it to the alphabet and the JSON printer of its area in `spec/Cases.lean`, and print the case file again; `check.sh` names the command to run when a file differs.
4. Change the Rust until the crate's `*_cases.rs` test passes. That test has a parser for commands and events and printers for events and refusals (`say_event`, `say_refusal` in `todo_cases.rs`), and each needs the new case. A new event also needs its arm in `EventType::event_type`, in `IsFinal`, in `evolve` and in every `View`.
5. Add a `broken` line to `spec/check.sh` with the fault that would undo your rule.
6. In the crate `ironstar`, write the handler: it takes `Mine<…>` of its state, builds the command with the time and any new id, and calls `application::give`. Add its route to the `list()` of its module in `presentation`, with a name and the right an API key would need, and the line to `tests/all/commands.txt`.
7. A new kind of refusal gets its HTTP status and its words in `From<CommandPipelineError> for AppError` in `ironstar/src/presentation/error.rs`, where each kind of refusal is matched by name.

The compiler or a check stops you at step 2 (the specification does not compile), at step 3 if you forget to print the file (the comparison fails), at step 4 (the Rust test fails, if the cases reach the rule), at a new event variant where a `match` is exhaustive, and at step 6 for the list of commands (the test `every_command_stands_here_with_its_right`).

Nothing guards these:

- a theorem or example you did not write;
- an alphabet in `Cases.lean` that never produces the new command, in which case every comparison passes without having tested it;
- a new event variant in an aggregate whose `evolve` ends in a catch-all arm: it compiles and changes no state;
- a fault you did not add to `check.sh`, without which the new rule is not known to be tested even in the specification;
- the Rust side of the comparison as such: no fault is ever planted there;
- a rule that depends on a concurrent or outdated request, since a command carries no expected version.

## A new aggregate with a page

Take `ironstar-todo` and the modules `todo` of `ironstar` as the template.
Together they are about 3,900 lines, tests and comments included: 2,500 in the crate, and 1,400 in `application/todo/queries.rs`, `presentation/todo.rs` and `presentation/todo_templates.rs`.

A new crate pays when the rules have a specification file and a case file of their own, or when another program may take them; it costs step 3.
Otherwise add a module to an existing domain crate, as `ironstar-workspace` holds five aggregates.
No SQL migration is needed either way: the table `events` takes events of any aggregate type.

1. Specify it in a new file under `spec/Ironstar/` with its examples, import it in `Realization.lean` and list its declarations; add its cases to `Cases.lean` and the pair of area and crate to the loop in `check.sh`.
2. Write the rules in an existing domain crate or a new one: commands, events, state, the `Decider`, and a `View` for each read model. The event type implements `EventType`, `DeciderType`, `IsFinal` and `Identifier`; `Identifier::identifier` of a command is the id of the stream it goes to.
3. A new crate needs an entry in the workspace `Cargo.toml`, a case in the type `Crate` of `CrateGraph.lean` with its name, layer, `uses` and `rank` (the lists in `Realization.lean` accept only paths that begin with a crate named there), an entry in `Crate.today`, a regenerated `Cargo.nix` (`just nix cargo-nix`), and for a new external package a line in [Design decisions](../decisions.md).
4. In the crate `ironstar`: one line in the `commands!` macro in `application/give.rs`, the type of its refusals in `application/error.rs` and `presentation/error.rs`, a repository in `AppState` with a `FromRef` for the handler's state, the query functions in `application`, and handlers, templates and a `list()` in `presentation`, mounted in `presentation::list()`.
5. For a live page, add a feed route that calls `live` in `ironstar/src/presentation/live.rs` with the aggregate type and a `look` function that returns the fragments, and open it from the template with `data-init`. `live` subscribes to the notifications of that aggregate type and hands them to `ironstar_live::feed`.
6. Publishing is done by `application::give` after the commit, for every command registered in `commands!`. Code that calls `EventRepository::give` or `write` itself must publish itself, as `Runs::tell` does.

Checks stop you at: a declaration in no list, manifests that differ from `Crate.today`, a stale `Cargo.nix`, a package missing from [Design decisions](../decisions.md), a command missing from `commands.txt` or standing there in another order than the routes, two commands with one name (a panic at startup), and an unclosed tag in a template (hypertext checks at compile time).

Nothing guards these:

- whether the handler uses `Mine<T>`. A handler that takes the unscoped repository from `AppState` reads and writes without ownership.
- whether the aggregate type string of the command equals the one the queries and the feed use. A mismatch stores events that no query finds.
- whether the page shows what the view computes; the pages have tests of their own and a few browser tests under `e2e/`, and none is derived from the specification.
- whether the new crate keeps to its layer, beyond the edges between these crates.
- the stored form of the new events: `kept_file.rs` covers only the event kinds `Account`, `Data`, `Rights`, `Run`, `Session` and `Todo`.
- a missing publication. The page then still updates, up to 15 seconds late, at the look that `follow` makes without a notification, so a test or a glance can pass.

## A new stored column

Three different things are stored in columns, and each has its own rule.

| What | Where | Rule | What nothing guards |
|---|---|---|---|
| A field of a stored event | the event type in its domain crate | There is no upcasting. A new field must be optional with a default for old events, or the type's `EventType::FORM` is raised, after which the program refuses every older event of that type until a conversion is written in `event_from`. Never rename or remove a stored field. | For kinds other than the six in `kept_file.rs`, a rename compiles and old events then fail to deserialize at the first read. What the absence of an optional field means is decided in code and not recorded. |
| A column or table in the database file | a new SQL script in the owning crate | Append the script to `MIGRATIONS` in `ironstar/src/infrastructure/mod.rs` and its hash to the test below it. Never edit a script that exists. The table `events` rejects `UPDATE`, so existing rows cannot be backfilled. | The order and content of scripts for a program other than `ironstar` that assembles its own list. |
| A column of a dataset | the `Shape`, its `Layout` and the `Stored` implementation of the row type in the program that admits the data | Changed rows or a changed description make a new version of the dataset with a table of its own; older versions and the tables computed from them stay as they are. `accept` refuses a column that says nothing about its unit or its meaning; "no unit" is an accepted statement. | Whether the unit and meaning stated are true. |

## A change of a page only

HTML is in `ironstar/src/presentation/*_templates.rs` and beside the handlers, the style sheets and the browser script in `ironstar/web/`, built with `bun run build` in that directory.
Neither the specification nor a domain crate is involved.
A fragment sent over SSE replaces the element with the same `id`, so an element that a feed patches must exist in the first rendering of the page with that `id`; the footer of the to-do list is always rendered for this reason.
Nothing compares a page with the specification.
The pictures under `spec/flows/` are generated from the specification and show what a page is meant to show at each moment, and `check.sh` compares them only with the Lean that draws them.
