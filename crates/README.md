# The crates of ironstar

ironstar is divided into crates, so that its rules can be tested without a database or a network.
Some crates decide, others keep, send or compute, and the program joins them.
Look here to find where something is, or where something new belongs.

An arrow means "uses". The names stand without `ironstar-` in front.

```mermaid
flowchart LR
  workspace --> analytics & shared["shared-kernel"]
  session --> shared
  stores["event-store<br/>session-store"] --> database
  workflow --> database
  live --> door
  door --> session & stores
  others["todo<br/>event-bus<br/>analytics-infra"] --> core
  analytics --> core
  run --> core
```

Two things are left out of the drawing, because they would hide the rest:

- `workspace`, `session`, `event-store`, `session-store` and `door` also use `core`, and `door` uses `database` itself.
- The program, [ironstar](ironstar/README.md), puts all of them together. It uses every crate but `shared-kernel`, which reaches it through the others.

| Crate | What it holds | Specification |
|-------|---------------|---------------|
| **What others build on** | | |
| [core](ironstar-core/README.md) | how a command is decided and a state is built from events; errors | [Decider.lean](../spec/Ironstar/Decider.lean) |
| [shared-kernel](ironstar-shared-kernel/README.md) | the number by which a person is known | [Names.lean](../spec/Ironstar/Names.lean) |
| [run](ironstar-run/src/lib.rs) | what must be known about data before anyone uses them, and how a run goes from its request to its end | [Data.lean](../spec/Ironstar/Data.lean), [Run.lean](../spec/Ironstar/Run.lean) |
| **What is decided, without files or network** | | |
| [todo](ironstar-todo/README.md) | the to-do list | [Todo.lean](../spec/Ironstar/Todo.lean) |
| [session](ironstar-session/README.md) | signing in, people and rights | [Session.lean](../spec/Ironstar/Session.lean) |
| [analytics](ironstar-analytics/README.md) | the catalog in use, and queries | [Analytics.lean](../spec/Ironstar/Analytics.lean) |
| [workspace](ironstar-workspace/README.md) | workspaces, dashboards, saved queries, settings | [Workspace.lean](../spec/Ironstar/Workspace.lean) |
| **What keeps, sends and computes** | | |
| [database](ironstar-database/README.md) | the one file with the log, the sign-ins and the state of the runs, kept by Turso | none: the specification says what is kept, not by what |
| [event-store](ironstar-event-store/README.md) | the log | [Log.lean](../spec/Ironstar/Log.lean) |
| [session-store](ironstar-session-store/README.md) | which browser has which session, and when a key was last used | none |
| [event-bus](ironstar-event-bus/README.md) | telling the open pages, by Zenoh | [Feed.lean](../spec/Ironstar/Feed.lean) |
| [workflow](ironstar-workflow/README.md) | work that goes on after the program was killed, by duroxide | [Workflow.lean](../spec/Ironstar/Workflow.lean) |
| [analytics-infra](ironstar-analytics-infra/README.md) | tables in Lance, and queries by DataFusion | none |
| **What serves the pages of a program** | | |
| [door](ironstar-door/README.md) | signing in with a sign-in server, who may come in, the pages for both, and the one list of what a program answers | [Door.lean](../spec/Ironstar/Door.lean) |
| [live](ironstar-live/README.md) | the stream of an open page | [Feed.lean](../spec/Ironstar/Feed.lean) |

No crate that keeps, sends or computes uses one of those that decide, and none of those uses one that keeps. Only the program brings the two together, and `door` for signing in.

`spec/check.sh` compares these dependencies with [CrateGraph.lean](../spec/Ironstar/CrateGraph.lean), where that rule is proven, so a new one has to be entered there too.
