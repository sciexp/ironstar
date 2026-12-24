---
title: ironstar-workspace
---

# ironstar-workspace

Rust implementation of the Workspace bounded context with 5 sub-aggregates composed via fmodel-rust `Decider` instances.
This is a supporting domain crate managing workspace lifecycle, dashboard layouts, saved queries, and user/workspace preferences.

See the [specification](../../spec/lean/Ironstar/Workspace.lean) in Lean and the [crate DAG](../README.md) for dependency relationships.

## Module structure

Each aggregate follows the standard module layout: commands, decider, errors, events, state, and values.
The `views/` module provides read-side projections across all five aggregates.

```mermaid
flowchart TB
    lib["lib.rs"]

    lib --> workspace["workspace/"]
    lib --> dashboard["dashboard/"]
    lib --> saved_query["saved_query/"]
    lib --> user_preferences["user_preferences/"]
    lib --> workspace_preferences["workspace_preferences/"]
    lib --> views["views/"]

    workspace --> w_cmd["commands.rs"]
    workspace --> w_dec["decider.rs"]
    workspace --> w_err["errors.rs"]
    workspace --> w_evt["events.rs"]
    workspace --> w_st["state.rs"]
    workspace --> w_val["values.rs"]

    dashboard --> d_cmd["commands.rs"]
    dashboard --> d_dec["decider.rs"]
    dashboard --> d_err["errors.rs"]
    dashboard --> d_evt["events.rs"]
    dashboard --> d_st["state.rs"]
    dashboard --> d_val["values.rs"]

    saved_query --> sq_cmd["commands.rs"]
    saved_query --> sq_dec["decider.rs"]
    saved_query --> sq_err["errors.rs"]
    saved_query --> sq_evt["events.rs"]
    saved_query --> sq_st["state.rs"]
    saved_query --> sq_val["values.rs"]

    user_preferences --> up_cmd["commands.rs"]
    user_preferences --> up_dec["decider.rs"]
    user_preferences --> up_err["errors.rs"]
    user_preferences --> up_evt["events.rs"]
    user_preferences --> up_st["state.rs"]
    user_preferences --> up_val["values.rs"]

    workspace_preferences --> wp_cmd["commands.rs"]
    workspace_preferences --> wp_dec["decider.rs"]
    workspace_preferences --> wp_err["errors.rs"]
    workspace_preferences --> wp_evt["events.rs"]
    workspace_preferences --> wp_st["state.rs"]
    workspace_preferences --> wp_val["values.rs"]

    views --> v_workspace["workspace.rs"]
```

## Specification

`spec/lean/Ironstar/Workspace.lean` says what each command and event does, for each of the five kinds of streams. `tests/workspace_cases.rs` compares the five deciders and the short texts with it on the cases beside it, which the Lean prints. The identifiers and the times that the Rust types carry stand in the Lean in the stream and in the log.

## Cross-links

- [Specification](../../spec/lean/Ironstar/Workspace.lean)
- [Crate DAG](../README.md)
- [ironstar-core](../ironstar-core/README.md) (Decider, View traits)
- [ironstar-shared-kernel](../ironstar-shared-kernel/README.md) (UserId)
- [ironstar-analytics](../ironstar-analytics/README.md) (ChartDefinitionRef supplier)
