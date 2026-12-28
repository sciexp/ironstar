# ironstar-analytics

This crate holds the rules behind the SQL query endpoint of [`ironstar`](../ironstar/README.md): a person runs one query at a time, and the log records each query with its SQL text and how it ended.
It is a domain crate in the sense of the [crates page](../README.md): pure functions, no I/O, no clock.
It does not run a query; [`ironstar-analytics-infra`](../ironstar-analytics-infra/README.md) does, and `ironstar` connects the two.

A large part of the crate is not in use.
Read this table before anything else.

| Part | State | Reached through |
|---|---|---|
| `query_session`: the aggregate of one person's queries | in use | `POST /analytics/api/queries`, `DELETE /analytics/api/queries/{id}`, and once at every start of the server |
| `views::query_session`: the history of queries | in use | `GET /analytics/api/queries`, `GET /analytics/api/queries/{id}` |
| `SqlQuery`, `QueryId` | in use | the above |
| `DatasetRef` | validated and stored; nothing resolves it | optional field of a query; required field of a saved query in [`ironstar-workspace`](../ironstar-workspace/README.md) |
| `ChartType` | stored; nothing draws from it | a hint in a chart placement of `ironstar-workspace` |
| `ChartConfig` | never set | `StartQuery::chart_config` is `None` in the only handler that gives the command |
| `catalog`, `views::catalog`: a chosen catalog URI and its metadata | stored and returned; no query reads it | `POST /analytics/api/catalog/select`, `…/refresh`, `GET /analytics/api/catalog` |
| `workflow`: `SchemaLoader`, `QueryExecutor`, `execute_workflow`, `transform_for_chart` and their types | used by nothing | no implementation of either trait exists in the repository |
| `AnalyticsError` (not `AnalyticsValidationError`) | used only by `workflow` | |

None of it has an HTML page.
Every route above answers JSON, and the start page of the program does not link to `/analytics`.
A further route, the server-sent event feed `GET /analytics/api/feed`, sends the stored events of the kinds `Catalog` and `QuerySession` as they were written and uses no view.
The chart page of `ironstar` (`/charts/{data}`) uses types of its own and nothing from this crate.

The catalog and `workflow` are left from an earlier version that queried DuckLake catalogs; nothing depends on `workflow`, and on the catalog only its own three routes in `ironstar`.
`workflow` is not a workflow in the sense of [`ironstar-workflow`](../ironstar-workflow/README.md).

## The query session

Each principal has one stream of the aggregate type `QuerySession`.
The commands name it `default-session`, and `EventRepository::own` of `ironstar-event-store`, called by `ironstar`, scopes that name to the principal.
The stream never closes.

| Command | Accepted in | Event | New status |
|---|---|---|---|
| `StartQuery` | `Idle`, `Completed`, `Failed`, `Canceled` | `QueryStarted` | `Pending` |
| `BeginExecution` | `Pending`, same query id | `ExecutionBegan` | `Executing` |
| `CompleteQuery` | `Executing`, same query id | `QueryCompleted` | `Completed` |
| `FailQuery` | `Pending` or `Executing`, same query id | `QueryFailed` | `Failed` |
| `CancelQuery` | `Pending` or `Executing`, same query id | `QueryCanceled` | `Canceled` |

Everything else is refused: `QueryAlreadyInProgress` for a second `StartQuery`, `NoQueryInProgress` in `Idle`, `QueryIdMismatch` for another id, and `InvalidTransition` or `TerminalState` otherwise.
That refusal of the second `StartQuery` is the whole rule "one query at a time", and it holds because a command is decided inside one write transaction.

A person sends only `StartQuery` and `CancelQuery`.
`ironstar` gives the other three from the task that runs the query.
A `StartQuery` has to be given through `application::query_session::start_query` in `ironstar`, which starts that task; given with the plain command handler it is recorded and never run, and blocks every later query of that person until it is canceled or the server starts again.
The handler of `CancelQuery` also aborts the task, which stops at its next await point.
A query is not resumed: `QuerySessionState::on_start` yields the `FailQuery`, with the error "the program stopped", that the server gives at its next start for a query the log still shows as running.

What a completed query records is the number of rows and the duration: `QueryCompleted` has `row_count` and `duration_ms` and no rows.
The endpoint counts; it does not return a result table, and the limit of 10,000 rows in `ironstar-analytics-infra` does not apply to counting.

Value rules: `SqlQuery::new` trims and refuses an empty text or one longer than 10,000 characters (`SQL_QUERY_MAX_LENGTH`); it does not parse SQL.
`DatasetRef::new` requires one of the prefixes `hf://`, `s3://`, `gs://`, `az://`, `file://`, `./`, `../` or `/` and at most 1,000 characters.
The prefixes are a rule about text only: a query reads the tables that the event log names, by their names in the SQL, and never opens what a `DatasetRef` points to, so no value of it means anything yet.

Departures from the `Decider` as the crates page describes it:

- Both `evolve` functions, the decider's and the view's, first ask `QuerySessionStatus::fits` whether the event is a legal successor of the status, and return the state unchanged if not, as for a `QueryCompleted` with another query id. A new event variant that is not added to `fits` therefore compiles and changes nothing.
- The status after `ExecutionBegan` is copied from the `Pending` status, all but `began_at`, and not from the event, so `fits` and the two `evolve` functions have to be changed together.
- `query_count` rises on `QueryCompleted` and `QueryFailed` and not on `QueryCanceled`; the view counts the three separately.

## The catalog

`CatalogCommand::SelectCatalog` stores a `CatalogRef` (a non-empty text of at most 1,024 characters) and does nothing when the same one is selected already; selecting another replaces it and drops the metadata.
`RefreshCatalogMetadata` stores a list of dataset descriptions that the caller sends, and is refused with `NoCatalogSelected` before a selection.
Each principal has one such stream, `default-catalog`.
Nothing checks that the URI points to anything, and nothing reads the stored value except the route that returns it.

## Evidence

The specification of this crate is `Analytics.lean` under [`../../spec/`](../../spec/README.md), with theorems in `AnalyticsLaws.lean`.
`tests/analytics_cases.rs` replays `tests/analytics-cases.jsonl`, 1,312 cases that the specification printed: sequences of commands with the answer to each, and sequences of events in any order, each ending with the state.
For the query session it also compares the history that `query_session_view` builds.
It does not compare `catalog_view`.

This is Open in the sense of the [crates page](../README.md#how-the-rust-is-held-to-the-specification): the comparison passes, and no fault was ever planted in the Rust to see it fail.
The modules `decider.rs`, `values.rs` and the views have unit tests of their own, of the same standing.

## Making a change

A rule changes in the specification first; the crates page has the steps under [Making a change](../README.md#making-a-change).

| What changes | Where in this crate |
|---|---|
| When a query command is accepted | `decide` in `query_session/decider.rs` |
| What an event does to the status | `QuerySessionStatus::fits` in `query_session/state.rs`, then `evolve` in `query_session/decider.rs` and in `views/query_session.rs` |
| What happens to a query that was running when the server stopped | `QuerySessionState::on_start` |
| Length of SQL, form of a dataset reference | `values.rs` |
| Time, memory and row limits of a running query, and what SQL may do | not here: [`ironstar-analytics-infra`](../ironstar-analytics-infra/README.md) |
| The routes, and which commands the server gives by itself | not here: `presentation/analytics.rs` and `application/query_session/` in `ironstar` |

Nothing guards these:

- a variant missing from `fits`;
- agreement between the decider's `evolve` and the view's, beyond the cases in the file;
- the stored form of the events. A renamed field compiles. `ironstar`'s test of a recorded database loads no event of the kinds `QuerySession` and `Catalog`; one test there, `a_canceled_query_of_the_first_public_version_is_read`, reads a stored `QueryStarted` and an old `QueryCancelled`, so those two are guarded and the other three query events and the catalog events are not;
- the parts marked unused in the first table. They compile, some have tests, and no caller would notice a change.
