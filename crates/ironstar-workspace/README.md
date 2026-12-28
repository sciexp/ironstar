# ironstar-workspace

This crate holds the rules for the things a person arranges for themselves in [`ironstar`](../ironstar/README.md): workspaces, the dashboards and saved queries in them, and preferences of a workspace and of a person.
It is a domain crate in the sense of the [crates page](../README.md): five aggregates, each a `Decider` of pure functions, and four read models.

Apart from the visibility of a workspace, which decides who can read it, nothing in the program acts on what these aggregates store.
There is no HTML page for any of them; `ironstar` mounts a JSON API under `/workspace`, and the start page does not link to it.
A saved query is never run, a dashboard is never drawn, a theme or locale is never applied, and a default catalog is never read.

Eleven of the twenty-three commands have no route, so no request can give them.

| Aggregate | Stream | Commands with a route | Commands without a route | Read model |
|---|---|---|---|---|
| `workspace` | the workspace id | `Create`, `Rename`, `SetVisibility` | none | `workspace_list_view` |
| `dashboard` | `dashboard_{id}` | `CreateDashboard`, `AddChart` | `RenameDashboard`, `RemoveChart`, `AddTab`, `RemoveTab`, `MoveChartToTab` | `dashboard_layout_view` |
| `saved_query` | `saved_query_{id}` | `SaveQuery` | `DeleteQuery`, `RenameQuery`, `UpdateQuerySql`, `UpdateDatasetRef` | `saved_query_list_view` |
| `workspace_preferences` | `workspace_{id}/preferences` | `SetDefaultCatalog`, `ClearDefaultCatalog` | `UpdateLayoutDefaults` | none, and no route reads the state |
| `user_preferences` | `user_{id}/preferences` | `SetTheme`, `SetLocale` | `UpdateUiState` | `user_preferences_view` |

`InitializeWorkspacePreferences` and `InitializePreferences` have no route of their own: the handlers that set a catalog, a theme or a locale give them first, and they do nothing the second time.
Four routes read: `GET /workspace/api`, `/workspace/api/{id}/dashboard/{dashboard_id}`, `/workspace/api/{id}/queries` and `/workspace/api/user/preferences`.

The crate depends on [`ironstar-analytics`](../ironstar-analytics/README.md) for `SqlQuery`, `DatasetRef` and `ChartType`, and on [`ironstar-shared-kernel`](../ironstar-shared-kernel/README.md) for `UserId`.

## The rules

The five deciders follow one scheme, so it is stated once.

- A create command on a stream that has events is refused (`AlreadyExists`) for `workspace`, `dashboard` and `saved_query`; the two initialize commands return no events. Every other command on a stream without events is refused (`NotFound`, or `NotInitialized` for the two preference aggregates).
- A command that asks for what the state already is returns no events: the same name, the same visibility, a chart id that is placed already, a chart id that is not there to remove, the same theme. `MoveChartToTab` is the exception and writes an event every time.
- Texts are validated by the constructor of their value type, which trims them.

The rules beyond that scheme:

| Aggregate | Rule |
|---|---|
| `workspace` | A name has 1 to 255 characters after trimming. Visibility is `Private` or `Public`. The owner is fixed by `Created` and no command changes it. There is no delete, and the stream never closes. |
| `dashboard` | A title has 1 to 200 characters, a tab title 1 to 100. A chart is identified by its `ChartId`; adding the same id again changes nothing, even with another position. `RemoveTab` of an unknown tab is refused with `TabNotFound`, while `RemoveChart` of an unknown chart returns no events. `MoveChartToTab` requires that chart and tab both exist. Nothing checks that two placements do not overlap. |
| `saved_query` | A name has 1 to 200 characters. The SQL and the dataset reference obey `SqlQuery` and `DatasetRef` of `ironstar-analytics`. `QueryDeleted` is the one final event of the crate: it closes the stream, so a deleted query cannot be saved again under its id. |
| `workspace_preferences` | A catalog URI has 1 to 512 characters. `LayoutDefaults` is an unvalidated string. |
| `user_preferences` | The theme is `Light`, `Dark` or `System`. A locale has at most 35 characters. `UiState` is an unvalidated string. |

Three things a reader would expect here are decided elsewhere.

**Who may give a command.**
No decider asks who the caller is, and the `owner_id` of a workspace is data that no rule reads.
Authorization is stream ownership, as the crates page describes it: the event store shows a principal only the streams that principal began.
Sharing exists for reading only, and one function in `ironstar` decides it: `query_visible_workspaces` adds to a person's own workspaces those that others have made `Public`.
The handlers ask it first, and two further queries then read past the owner on purpose, `query_dashboard_layout` for a dashboard in such a workspace and `query_saved_query_list` for its saved queries.
A command on a public workspace from anyone but its owner changes nothing: `Rename` and `SetVisibility` are refused as for a workspace that does not exist, and a `Create` with the same id is answered with `GiveError::NotYours` by the event store.

**Whether the workspace of a dashboard or a saved query exists.**
A decider sees one stream.
`CreateDashboard` and `SaveQuery` carry a `workspace_id` that the decider stores unchecked; the HTTP handler looks the workspace up among the caller's own before it gives the command (`WorkspaceAppState::own` in `ironstar`).
A caller of the deciders that skips that lookup can attach a dashboard to a workspace that does not exist.

**Time and identifiers.**
Both arrive in the command; the handler generates them.

Departures from the `Decider` as the crates page describes it: every `evolve` here ignores an event that does not fit the state, either through a guard on the first event or through a final `_ => state.clone()` as in `workspace/decider.rs`.
A new event variant in `WorkspaceEvent` compiles without a decision on what it does.

## The read models

The four views in `views/workspace.rs` are fmodel-rust `View`s, folded on every request by `ironstar`; none is stored.
`workspace_list_view` lists workspaces with name, owner and visibility; `dashboard_layout_view` holds the placements and tabs of one dashboard; `saved_query_list_view` lists saved queries and filters by workspace; `user_preferences_view` holds theme, locale and UI state.

## Evidence

The specification is `Workspace.lean` under [`../../spec/`](../../spec/README.md), with theorems in `WorkspaceLaws.lean`.
`tests/workspace_cases.rs` replays two files that the specification printed.
`workspace-cases.jsonl` has 1,269 cases over the five aggregates: sequences of commands with the answer to each, and sequences of events in any order, each ending with the state.
`name-cases.jsonl` has 30 texts with what the trimming constructors make of them.

This is Open in the sense of the [crates page](../README.md#how-the-rust-is-held-to-the-specification): the comparison passes, and no fault was ever planted in the Rust to see it fail.
The four views are not part of the comparison; they have unit tests in `views/workspace.rs`.
The commands without a route are compared like the others, so they are specified and tested as rules, and unused.

## Making a change

A rule changes in the specification first; the crates page has the steps under [Making a change](../README.md#making-a-change).

| What changes | Where in this crate |
|---|---|
| When a command is accepted, what an event does | `decide` and `evolve` in `<aggregate>/decider.rs` |
| A length limit, a trimming rule, the set of themes | `<aggregate>/values.rs` |
| A new command or event | `commands.rs` and `events.rs` of the aggregate, its decider, the view in `views/workspace.rs` if the read model should show it, and the parser in `tests/workspace_cases.rs` |
| Giving one of the eleven commands a route | not here: `presentation/workspace.rs` in `ironstar`, and the list `tests/all/commands.txt` there |
| Who may see or change a workspace | not here: the event store's scoping and `application/workspace/queries.rs` in `ironstar` |

Nothing guards these:

- a view that does not follow a change of its decider. A view has its own `evolve`, and only the decider's is compared with the specification.
- one such difference exists: on `TabRemoved` the dashboard's decider also removes the charts of that tab, and `dashboard_layout_view` keeps them. No request reaches it today, because `RemoveTab` has no route.
- the catch-all arms in `evolve`.
- the two unvalidated strings, `LayoutDefaults` and `UiState`. Whatever is sent is stored in an event, which cannot be changed later.
- the stored form of the events. Unit tests in each `events.rs` pin the `type` tags and a few fields of each first event; a renamed field elsewhere compiles, and the five kinds of this crate are not among those that `ironstar`'s test of a recorded database loads.
- references between aggregates: a dashboard or saved query whose workspace was never created, and a placement whose chart definition exists nowhere.
