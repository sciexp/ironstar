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

/-- A person, by a number that ironstar gives him. It says nothing about him, and stays when
he signs in by another account. -/
structure UserId where
  val : String
  deriving DecidableEq, Repr

/-- Made once by whoever gives the command, and sent again unchanged with every
repetition of it. The two kinds keep a workflow's own commands apart from whatever a
page sends. Who the person is comes from his session, never from the request. -/
inductive CommandId where
  | given (person : UserId) (value : String)
  | step (name : String)
  deriving DecidableEq, Repr

/-- Who acts. The program itself acts for no person, and a person does
nothing in its place. -/
inductive Actor where
  | person | program
  deriving DecidableEq, Repr

/-- The kind of a command's id says who gave it. -/
def CommandId.actor : CommandId → Actor
  | .given .. => .person
  | .step _ => .program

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
