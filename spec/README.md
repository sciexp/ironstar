# Ironstar specification

What ironstar does is specified in Lean, in this folder: the log, data sets, runs, the to-do list, sign-in, workspaces, and queries. `check.sh` tries the specification, plants faults in it, and compares the cases it prints with those that the tests of the crates read.

## Bounded context classification

Each bounded context is classified per DDD strategic design.

| Context | Classification | Rationale |
|---------|---------------|-----------|
| Data and runs | Core domain | Keeps scientific tables together with their origin, license and units, and runs a program of your own on them |
| Analytics | Core domain | Shows the tables as charts. A query can be sent over HTTP, and its answer is only the number of rows |
| Session | Supporting | Signing in by a trusted server, who somebody is, and what he may do |
| Workspace | Supporting | User organization: dashboards, saved queries, preferences (user-scoped and workspace-scoped) |
| Todo | Generic (example) | Canonical CQRS/ES demonstration validating the infrastructure works for any domain |

## Flows

A flow is a short story that the specification plays. Its picture has a column for each step and a row for each who acts, for the log, and for what the page then shows. This one shows what is refused, and what is answered without writing an event:

<picture>
  <source media="(max-width: 600px)" srcset="flows/todo-2.narrow.svg">
  <img src="flows/todo-2.svg" alt="Six steps with one entry of a to-do list. An entry without text is refused, and so is a second one with the same identifier. Saying &quot;not done&quot; of an open entry changes nothing. After it is deleted, saying &quot;done&quot; is refused, because it is not there.">
</picture>

`.lake/build/bin/flows flows` draws them all, and `check.sh` fails when one of them is not what the Lean plays. Each is drawn twice; the one whose name ends in `.narrow.svg` has the steps below each other, for a phone. Look at a new picture once in both forms: no check sees a word that is too long for its box.

- **To-do list:** [one is done, the other is deleted](flows/todo-1.svg), [refused, or nothing to do](flows/todo-2.svg), [a text is changed](flows/todo-3.svg), [what is done is cleared](flows/todo-4.svg)
- **Sign-in:** [in and out](flows/session-1.svg), [the time is over](flows/session-2.svg), [two devices](flows/session-3.svg)
- **Workspaces:** [made, renamed, shown to all](flows/workspace-1.svg), [a dashboard with a chart and a tab](flows/workspace-2.svg), [a saved query](flows/workspace-3.svg), [the settings of a user](flows/workspace-4.svg), [the usual catalog](flows/workspace-5.svg)
- **Queries:** [a catalog is chosen](flows/analytics-1.svg), [one after the other](flows/analytics-2.svg), [canceled, and the answer comes too late](flows/analytics-3.svg), [the program stops meanwhile](flows/analytics-4.svg)
- **Runs:** [asked for and answered](flows/run-1.svg), [the data may not be used yet](flows/run-2.svg), [too slow, then bad rows, then done](flows/run-3.svg), [somebody stops it](flows/run-4.svg), [the program is killed](flows/run-5.svg)

## Where to find what

| Subject | Lean | Rust |
|---------|------|------|
| Deciding and building a state from events | [Decider.lean](Ironstar/Decider.lean) | `ironstar-core` (from fmodel-rust) |
| The log, and what a program that keeps it owes | [Log.lean](Ironstar/Log.lean) | `ironstar-event-store` |
| What a page shows, whatever is lost, repeated or late | [Feed.lean](Ironstar/Feed.lean) | `ironstar-event-bus`, the feeds in `ironstar` |
| Work that follows from an event | [Workflow.lean](Ironstar/Workflow.lean) | `ironstar-workflow`, `ironstar-run` |
| What all areas have in common | [Area.lean](Ironstar/Area.lean) | the handlers in `ironstar` |
| To-do list | [Todo.lean](Ironstar/Todo.lean) | `ironstar-todo` |
| Sign-in, people and rights | [Session.lean](Ironstar/Session.lean), [People.lean](Ironstar/People.lean), [Door.lean](Ironstar/Door.lean) | `ironstar-session` |
| The number by which a person is known | `UserId` in [Names.lean](Ironstar/Names.lean) | `ironstar-shared-kernel` |
| Keys that act as their person | [Keys.lean](Ironstar/Keys.lean) | `ironstar-session`, `ironstar-door`; the program `ironstar` does not offer them yet |
| Workspaces | [Workspace.lean](Ironstar/Workspace.lean) | `ironstar-workspace` |
| Catalogs and queries | [Analytics.lean](Ironstar/Analytics.lean) | `ironstar-analytics` |
| Data sets and runs | [Data.lean](Ironstar/Data.lean), [Known.lean](Ironstar/Known.lean), [Layouts.lean](Ironstar/Layouts.lean), [Run.lean](Ironstar/Run.lean) | `ironstar-run` |

What each Lean name is in the Rust, and what is only planned, is listed in [Realization.lean](Ironstar/Realization.lean) and checked. The laws are in the files whose names end in `Laws`. For example, a state built in steps is the state built at once (`View.resume_replay`), and a second decision on the same events is not saved (`second_decision_not_saved`).
