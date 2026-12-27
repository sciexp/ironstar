# ironstar-analytics

Whoever sends an SQL query has to learn what became of it.
This crate decides when a query may start, and what is recorded of its end: a number of rows, an error, or a cancellation.
The program [ironstar](../ironstar/README.md) uses it for the addresses below `/analytics/api`. [ironstar-workspace](../ironstar-workspace/README.md) takes from it the types for saved queries and charts.

The [specification](../../spec/Ironstar/Analytics.lean) has the rules in Lean. The [overview of the crates](../README.md) shows where this one belongs. The queries themselves are run by [ironstar-analytics-infra](../ironstar-analytics-infra/README.md).

## Where to find what

`query_session/` has the rules for the queries of a person, and `catalog/` those for the catalog in use. Each has files for its commands, events, state, decider and errors. The decider says which events follow from a command. `views/` builds from the events what the program answers about both.

**The catalog in use has no effect today.** It is left from a version that asked DuckLake catalogs. `/analytics/api/catalog/select` stores a choice and `/analytics/api/catalog` gives it back, but no query uses it. Queries read the tables in `IRONSTAR_DATA_DIR`.

**`workflow.rs` is not used today either.** It would check a query, run it and turn its rows into the values of a chart. No crate implements its traits `SchemaLoader` and `QueryExecutor`. The charts of the program are made in `ironstar` itself.

Of the queries of a person one is under way at a time:

<picture>
  <source media="(max-width: 600px)" srcset="../../spec/flows/analytics-2.narrow.svg">
  <img src="../../spec/flows/analytics-2.svg" alt="A person asks a first query, and the program takes it up. A second one, asked meanwhile, is refused because one is under way. When the first is answered with 21 rows, the second can be asked, and is taken up.">
</picture>

## Specification

`spec/Ironstar/Analytics.lean` says what each command and event does, for the catalog in use and for the queries. Its laws are in `AnalyticsLaws.lean`. `tests/analytics_cases.rs` compares both deciders and the history of ended queries with it. The cases in `tests/analytics-cases.jsonl` are printed by the Lean. Not in the Lean: the charts, the times, and how a query is run.
