---
title: ironstar-workspace
---

# ironstar-workspace

Rust implementation of the Workspace bounded context with 5 sub-aggregates composed via fmodel-rust `Decider` instances.
This is a supporting domain crate managing workspace lifecycle, dashboard layouts, saved queries, and user/workspace preferences.

See the [specification](../../spec/Ironstar/Workspace.lean) in Lean and the [crate DAG](../README.md) for dependency relationships.

## Module structure

`workspace/`, `dashboard/`, `saved_query/`, `user_preferences/` and `workspace_preferences/` each hold the commands, events, state, decider, errors and values of one aggregate. `views/` makes from their events what the pages show of workspaces, dashboards, saved queries and the settings of a user.

A workspace, from its beginning until others can see it:

<picture>
  <source media="(max-width: 600px)" srcset="../../spec/flows/workspace-1.narrow.svg">
  <img src="../../spec/flows/workspace-1.svg" alt="A person creates the private workspace &quot;Blue&quot; and renames it to &quot;Blue and green&quot;. An empty name is refused. She makes it public, and making it public again leaves it as it is.">
</picture>

## Specification

`spec/Ironstar/Workspace.lean` says what each command and event does, for each of the five kinds of streams. `tests/workspace_cases.rs` compares the five deciders and the short texts with it on the cases beside it, which the Lean prints. The identifiers and the times that the Rust types carry stand in the Lean in the stream and in the log.

## Cross-links

- [Specification](../../spec/Ironstar/Workspace.lean)
- [Crate DAG](../README.md)
- [ironstar-core](../ironstar-core/README.md) (Decider, View traits)
- [ironstar-shared-kernel](../ironstar-shared-kernel/README.md) (UserId)
- [ironstar-analytics](../ironstar-analytics/README.md) (ChartDefinitionRef supplier)
