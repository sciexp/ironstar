# Event model

An event model [[1]](#references) describes an application as a timeline.
At each point a user sees a screen and gives a command from it, the application records an event, and the next screen shows a read model computed from the events so far.
Work that no user starts has a lane of its own: a processor looks at a read model and gives commands as a user would.
Each rule is stated as a scenario: given these earlier events, when this command arrives, then these events are recorded or the command is refused.

The model is written before any code, and three things are taken from it.
The fields of a form are the fields of its command, so the model guides the design of each page.
The commands, events and rules are the specification that the code implements.
The timeline, drawn, documents the application.

## The model as code

In ironstar the event model is not a drawing but a Lean 4 program under [`spec/`](../../spec/README.md), so a compiler checks its types and runs its scenarios.

| In the event model | In the Lean model |
|---|---|
| Command, event, reason for a refusal | one inductive type each, for example `RunCommand`, `RunEvent`, `RunRefusal` |
| Who may give a command | a function to an `Actor`, for example `RunCommand.giver` |
| The rule | a decider's `decide`; see [Domain types](domain-types.md) |
| Read model | a `View`: a fold over the events |
| A stretch of the timeline | a `Flow` or a `Course`: a named list of what users and the program do |
| Scenario | a `#guard`, an example that Lean evaluates each time the model is built |

A flow is not described but played: the definitions of the model compute what each step writes and what the page then shows.
This is the first flow of an analysis run, from [`spec/Ironstar/Flows.lean`](../../spec/Ironstar/Flows.lean):

```lean
def answered : F := ⟨"An analysis is asked for and answered",
  [.allows daysId table, .asks analysis, .goesOn .timedOut, .goesOn (.made "table A"), .goesOn .timedOut]⟩
#guard wrote answered = [.requested analysis, .started, .ended (.finished ⟨first, "from table A"⟩)]
#guard page answered = some (.ended (.finished ⟨first, "from table A"⟩))
```

A user accepts a dataset version and requests an analysis of it; the workflow then takes three steps.
The first `#guard` states which events the flow must record, the second what the page must show at its end.
If a rule changes so that either no longer holds, the model does not build.

## The generated diagram

[`spec/DrawFlows.lean`](../../spec/DrawFlows.lean) plays each flow and writes it as a timeline diagram, one column for each step:

![An analysis is asked for and answered: lanes for a person, the workflow, the worker, what is written in the log, and what the page shows](../../spec/flows/run-1.svg)

The lanes are those of an event model: the user, the two automated actors, the events with a heavier outline, and the read model that the page shows.
Because the diagram is generated, it cannot show an event or a page that the model does not produce.
`spec/check.sh source` fails when a committed diagram differs from what the model draws.
The diagrams of all flows are in [`spec/flows/`](../../spec/flows/).

## From the model to a page

A command's fields come from the form, and the server adds what a user cannot supply: the id of a new stream and the time.
The handler builds the command, the decider answers it, and a page shows the stored events through its read model; the pages `/todos` and `/runs` do so while they stay open.
[Adding a button for a command](../guides/adding-a-command.md) goes through these steps in the code.

The HTML of a page is written by hand from what the model says it shows.
The model has a type for a live page and what it may show, but no check compares the HTML with it.

## Source code

- [`spec/Ironstar/Run.lean`](../../spec/Ironstar/Run.lean): commands, events, refusals and rules of an analysis run.
- [`spec/Ironstar/Flow.lean`](../../spec/Ironstar/Flow.lean): what a flow is and how it is played.
- [`spec/Ironstar/Flows.lean`](../../spec/Ironstar/Flows.lean): the flows of a run, each with its scenarios.
- [`spec/README.md`](../../spec/README.md), "Diagrams": how to read a diagram, lane by lane.

## References

1. Dymitruk A. Event Modeling: What is it? 2019. <https://eventmodeling.org/posts/what-is-event-modeling/>
