/-!
# Names

What the other modules refer to. Ids and times are given from outside: nothing in
this specification invents one, so the same inputs always give the same result.
-/
namespace Ironstar

/-- One stream of events: what kind of thing it is about, and which one. -/
structure StreamId where
  kind : String
  id : String
  deriving DecidableEq, Repr

/-- Made once by whoever gives the command, and sent again unchanged with every
repetition of it. The two kinds keep a workflow's own commands apart from whatever a
page sends. -/
inductive CommandId where
  | given (value : String)
  | step (name : String)
  deriving DecidableEq, Repr

/-- Who acts. A program that carries workflows acts for no person, and a person does
nothing in its place. -/
inductive Actor where
  | person | workflow
  deriving DecidableEq, Repr

/-- The kind of a command's id says who gave it. -/
def CommandId.actor : CommandId → Actor
  | .given _ => .person
  | .step _ => .workflow

/-- How many events a stream holds. A decision names the version it was made on. -/
abbrev Version := Nat

/-- The place of an event in the whole log. The first is above 0, and later
events have higher positions. Positions may have gaps, so only their order counts. -/
abbrev Position := Nat

/-- The name of one life of the log. A log that is put back to an older copy, or
replaced, gets a new one, because its positions no longer mean the same events. -/
structure Life where
  value : String
  deriving DecidableEq, Repr

/-- How far a reader has read. A position means nothing without the life it
belongs to. -/
structure Place where
  life : Life
  position : Position
  deriving DecidableEq, Repr

/-- Milliseconds since 1970, in UTC. Shown to people, and never used for order. -/
structure Time where
  millis : Nat
  deriving DecidableEq, Repr

end Ironstar
