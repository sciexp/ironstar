# Event model

An event model [[1]](#references) describes an application as a timeline.
At each step a user sees a screen and issues a command from it, the application records an event, and the next screen shows a read model computed from the events so far.
Automated work has its own lane: a processor reads a read model and issues commands as a user would.
Each rule is stated as a given-when-then scenario: given these earlier events, when this command arrives, then these events are recorded or the command is rejected.

The model is written before any code and has three uses.
The fields of a form are the fields of its command, so the model guides the design of each page.
The commands, events and rules are the specification that the code implements.
The timeline diagram documents the application.

## The model as code

In ironstar the event model is not a drawing but part of the Lean 4 specification under [`spec/`](../../spec/README.md), so the compiler checks its types and evaluates its scenarios.

| In the event model | In the Lean specification |
|---|---|
| Command, event, reason for a rejection | one inductive type each, for example `RunCommand`, `RunEvent`, `RunRefusal` |
| Who may issue a command | a function to an `Actor`, for example `RunCommand.giver` |
| The rule | a decider's `decide`; see [Domain types](domain-types.md) |
| Read model | a `View`: a fold over the events |
| A section of the timeline | for an analysis run, a `Flow`: a named list of the steps of users and of the workflow. For other aggregates, such as the to-do list, a `Course`: a named list of commands |
| Scenario | a `#guard`, an assertion that Lean evaluates each time the specification is built |

A flow is not described in prose but executed: the definitions of the specification compute which events each step appends and what the page then shows.
This is the first flow of an analysis run, from [`spec/Ironstar/Flows.lean`](../../spec/Ironstar/Flows.lean):

```lean
def answered : F := ⟨"An analysis is asked for and answered",
  [.allows daysId table, .asks analysis, .goesOn .timedOut, .goesOn (.made "table A"), .goesOn .timedOut]⟩
#guard wrote answered = [.requested analysis, .started, .ended (.finished ⟨first, "from table A"⟩)]
#guard page answered = some (.ended (.finished ⟨first, "from table A"⟩))
```

A user publishes a dataset version and requests an analysis of it; the workflow then executes three steps.
The first `#guard` states which events the flow must record, the second what the page must show at its end.
If a rule changes so that either assertion no longer holds, the specification does not build.

## The generated diagram

[`spec/DrawFlows.lean`](../../spec/DrawFlows.lean) executes each flow and renders it as a timeline diagram, one column for each step:

![An analysis is asked for and answered: lanes for the user, the workflow, the worker, the events appended to the log, and what the page shows](../../spec/flows/run-1.svg)

The lanes are those of an event model: the user, the two automated actors (the workflow and the analysis program, which the diagram calls the worker), the events with a heavier outline, and the read model that the page shows.
Because the diagram is generated, it cannot show an event or a page that the specification does not produce.
`spec/check.sh source` fails when a committed diagram differs from the one generated from the specification.
The diagrams of all flows are in [`spec/flows/`](../../spec/flows/).

## From the model to a page

A command's fields come from the form, and the server adds what a user cannot supply: the ID of a new stream and the time.
The handler builds the command, the decider returns events or a rejection, and a page shows the stored events through its read model; the pages `/todos` and `/runs` do so while they stay open.
[Tutorial: to-do list](../guides/to-do-list.md) follows these steps in the code.

The HTML of a page is written by hand to match what the specification says the page shows.
The specification has a type for a live page and what it may show, but no check compares the HTML with it.

## Source code

- [`spec/Ironstar/Run.lean`](../../spec/Ironstar/Run.lean): commands, events, rejections and rules of an analysis run.
- [`spec/Ironstar/Flow.lean`](../../spec/Ironstar/Flow.lean): the definition of a flow and how it is executed.
- [`spec/Ironstar/Flows.lean`](../../spec/Ironstar/Flows.lean): the flows of a run, each with its scenarios.
- [`spec/README.md`](../../spec/README.md), "Diagrams": how to read a diagram, lane by lane.

## References

1. Dymitruk A. Event Modeling: What is it? 2019. <https://eventmodeling.org/posts/what-is-event-modeling/>
