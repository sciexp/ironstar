# Ironstar specification

What ironstar does is specified in Lean, in [lean/](lean/): the log, data sets, runs, the to-do list, sign-in, workspaces, and queries. `lean/check.sh` tries the specification, plants faults in it, and compares the cases it prints with those that the tests of the crates read.

## Bounded context classification

Each bounded context is classified per DDD strategic design.

| Context | Classification | Rationale |
|---------|---------------|-----------|
| Analytics | Core domain | Primary value proposition: DuckLake catalog selection, query execution, chart visualization |
| Session | Supporting | Enables OAuth authentication and provides user identity to other contexts via shared kernel |
| Workspace | Supporting | User organization: dashboards, saved queries, preferences (user-scoped and workspace-scoped) |
| Todo | Generic (example) | Canonical CQRS/ES demonstration validating the infrastructure works for any domain |

## Where to find what

| Subject | Lean | Rust |
|---------|------|------|
| Deciding and building a state from events | [Decider.lean](lean/Ironstar/Decider.lean) | `ironstar-core` (from fmodel-rust) |
| The log, and what a program that keeps it owes | [Log.lean](lean/Ironstar/Log.lean) | `ironstar-event-store` |
| What a page shows, whatever is lost, repeated or late | [Feed.lean](lean/Ironstar/Feed.lean) | `ironstar-event-bus`, the feeds in `ironstar` |
| Work that follows from an event | [Workflow.lean](lean/Ironstar/Workflow.lean) | not realized yet |
| What all areas have in common | [Area.lean](lean/Ironstar/Area.lean) | the handlers in `ironstar` |
| To-do list | [Todo.lean](lean/Ironstar/Todo.lean) | `ironstar-todo` |
| Sign-in | [Session.lean](lean/Ironstar/Session.lean) | `ironstar-session`, `ironstar-shared-kernel` |
| Workspaces | [Workspace.lean](lean/Ironstar/Workspace.lean) | `ironstar-workspace` |
| Catalogues and queries | [Analytics.lean](lean/Ironstar/Analytics.lean) | `ironstar-analytics` |
| Data sets and runs | [Data.lean](lean/Ironstar/Data.lean), [Run.lean](lean/Ironstar/Run.lean) | `ironstar-run`, `ironstar-predator-prey` |

What each Lean name is in the Rust, and what is only planned, is listed in [Realization.lean](lean/Ironstar/Realization.lean) and checked. The laws are in the files whose names end in `Laws`; for example, a state built in steps is the state built at once (`View.resume_replay`), and a second decision on the same events is not saved (`second_decision_not_saved`).
