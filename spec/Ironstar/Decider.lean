/-!
# Decisions and views

Both are pure: they see only what they are given, and they change nothing.
-/
namespace Ironstar

/-- `decide` answers a command with new events, or refuses it with a reason. It may
also answer with no events: there was nothing to do. `evolve` cannot refuse,
because an event has already happened. -/
structure Decider (Command State Event Refusal : Type) where
  decide : Command → State → Except Refusal (List Event)
  evolve : State → Event → State
  initial : State

/-- Which events end their stream. It is a matter of the event alone, so nobody who
saves one can say otherwise. -/
class IsFinal (Event : Type) where
  isFinal : Event → Bool

/-- What a page or a list shows, built from events. -/
structure View (State Event : Type) where
  evolve : State → Event → State
  initial : State

variable {Command State Event Refusal : Type}

def Decider.replay (d : Decider Command State Event Refusal) (events : List Event) : State :=
  events.foldl d.evolve d.initial

def View.replay (v : View State Event) (events : List Event) : State :=
  events.foldl v.evolve v.initial

/-- Continues from a state that was built earlier. -/
def View.resume (v : View State Event) (state : State) (events : List Event) : State :=
  events.foldl v.evolve state

end Ironstar
