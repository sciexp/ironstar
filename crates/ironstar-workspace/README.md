# ironstar-workspace

A workspace keeps dashboards and saved queries together, and its owner can show it to others.
This crate decides what can be changed in a workspace, and in the settings of a person, such as the theme.
The program [ironstar](../ironstar/README.md) uses it for the addresses below `/workspace/api`. There is no page for workspaces yet, and a saved query cannot be run.

The [specification](../../spec/Ironstar/Workspace.lean) has the rules in Lean. The [overview of the crates](../README.md) shows where this one belongs.

## Where to find what

`workspace/`, `dashboard/`, `saved_query/`, `user_preferences/` and `workspace_preferences/` each have files for commands, events, state, decider, errors and values. The decider says which events follow from a command. `views/` builds from the events what the program answers about workspaces, dashboards, saved queries and the settings of a user.

A workspace, from its beginning until others can see it:

<picture>
  <source media="(max-width: 600px)" srcset="../../spec/flows/workspace-1.narrow.svg">
  <img src="../../spec/flows/workspace-1.svg" alt="A person creates the private workspace &quot;Blue&quot; and renames it to &quot;Blue and green&quot;. An empty name is refused. She makes it public, and making it public again leaves it as it is.">
</picture>

## Specification

`spec/Ironstar/Workspace.lean` says what each command and event does, for each of the five kinds of streams. `tests/workspace_cases.rs` compares the five deciders and the short texts with it on the cases beside it, which the Lean prints. The Rust types carry identifiers and times. In the Lean these belong to the stream and the log.

The types for the SQL of a saved query, and for the kind of a chart, come from [ironstar-analytics](../ironstar-analytics/README.md).
