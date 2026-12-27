---
title: ironstar-analytics
---

# ironstar-analytics

Rust implementation of the Analytics bounded context: the catalogue in use, the queries of a session, and the values of a chart.
See the [specification](../../spec/Ironstar/Analytics.lean) in Lean.
See the [crate dependency DAG](../README.md) for how this crate fits into the workspace.

## Module structure

`catalog/` and `query_session/` each hold the commands, events, state, decider and errors of one aggregate, and `views/` what a page shows of them. `workflow.rs` brings a query from its request to its result and its rows into a chart, by way of traits that others implement.

**The catalogue in use has no effect today.** It is left from a version that asked DuckLake catalogues. `/analytics/api/catalog/select` stores a choice and `/analytics/api/catalog` gives it back, but no query uses it. Queries read the tables in `IRONSTAR_DATA_DIR`.

Of the queries of a session one is under way at a time:

<picture>
  <source media="(max-width: 600px)" srcset="../../spec/flows/analytics-2.narrow.svg">
  <img src="../../spec/flows/analytics-2.svg" alt="A person asks a first query, and the program takes it up. A second one, asked meanwhile, is refused because one is under way. When the first is answered with 21 rows, the second can be asked, and is taken up.">
</picture>

## Specification

`spec/Ironstar/Analytics.lean` says what each command and event does, for the catalogue in use and for the queries of a session. `tests/analytics_cases.rs` compares both deciders and the history of ended queries with it on the cases in `tests/analytics-cases.jsonl`, which the Lean prints. Not in the Lean: the charts, the times, and how a query is run.

## Cross-links

- [ironstar-analytics-infra](../ironstar-analytics-infra/README.md) for the tables, the queries on them, and infrastructure implementations of `SchemaLoader` and `QueryExecutor`.
- [Specification](../../spec/Ironstar/Analytics.lean) in Lean; its laws are in `AnalyticsLaws.lean`.
