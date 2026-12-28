import Ironstar.Log

/-!
# An area

What the to-do list, sign-in, workspaces and queries have in common: a kind of stream,
decisions on one stream at a time, who may give each command, and a list page that
knows the state of every stream of that kind.
-/
namespace Ironstar

structure Area (Command State Event Refusal : Type) where
  /-- The kind of its streams. -/
  kind : String
  decider : Decider Command State Event Refusal
  giver : Command → Actor

variable {Command State Event Refusal : Type}

/-- What came of a command. -/
inductive Answer (Event Refusal : Type) where
  | wrote (events : List Event)
  | nothingToDo
  /-- The same command was saved before. -/
  | known
  /-- Its id was saved before, with another request. -/
  | another
  | refused (reason : Refusal)
  | notYours
  /-- Another decision came first, or the stream has ended. -/
  | notSaved
  deriving DecidableEq, Repr

/-- Gives a command to one stream: reads it, decides, and saves. A command that was saved
before under its id is not decided, whichever stream it names now. `request` is the
checksum of the request that brought it. -/
def Area.give [IsFinal Event] (area : Area Command State Event Refusal) (log : Log Event)
    (stream : String) (id : CommandId) (command : Command) (now : Time) (request : String := "") :
    Log Event × Answer Event Refusal :=
  if id.actor ≠ area.giver command then (log, .notYours) else
    match log.before area.kind ⟨id, request⟩ with
    | .same .. => (log, .known)
    | .another => (log, .another)
    | .never =>
      match decideOn area.decider ⟨area.kind, stream⟩ (log.read ⟨area.kind, stream⟩) id command request with
      | .known _ => (log, .known)
      | .refused reason => (log, .refused reason)
      | .nothingToDo => (log, .nothingToDo)
      | .append request => match log.append request now with
        | (log, .saved _) => (log, .wrote request.events)
        | (log, _) => (log, .notSaved)

/-- Applies one change to the entry of a stream, or begins an entry. -/
def change (all : List (String × State)) (stream : String) (initial : State) (f : State → State) :
    List (String × State) :=
  match all with
  | [] => [(stream, f initial)]
  | (id, state) :: rest => if id = stream then (id, f state) :: rest else (id, state) :: change rest stream initial f

/-- The state of every stream of the area, in the order of their first events. Every
list page is made from it. -/
def Area.all (area : Area Command State Event Refusal) :
    View (List (String × State)) (Recorded Event) where
  evolve all r :=
    if r.stream.kind = area.kind then change all r.stream.id area.decider.initial (area.decider.evolve · r.event)
    else all
  initial := []

/-! ## Flows of an area -/

/-- One command in a flow. -/
structure Deed (Command : Type) where
  stream : String
  /-- Two deeds with the same id are the same command, sent again. -/
  id : CommandId
  command : Command
  /-- The checksum of the request that brings it. -/
  request : String := ""
  deriving DecidableEq, Repr

/-- A named flow of an area. -/
structure Course (Command : Type) where
  name : String
  deeds : List (Deed Command)

/-- A deed, what came of it, and what a page knows then. -/
structure Done (Command State Event Refusal : Type) where
  deed : Deed Command
  answer : Answer Event Refusal
  /-- What a page that has followed from the beginning knows. -/
  page : List (String × State)
  deriving DecidableEq, Repr

/-- Plays the deeds one after another. The page looks once after each. -/
def Area.play [IsFinal Event] (area : Area Command State Event Refusal) (course : Course Command) :
    List (Done Command State Event Refusal) :=
  let start : Log Event := ⟨⟨"first"⟩, []⟩
  (course.deeds.zipIdx.foldl (fun (log, done) (deed, n) =>
    let (log, answer) := area.give log deed.stream deed.id deed.command ⟨n⟩ deed.request
    (log, done ++ [⟨deed, answer, area.all.replay log.events⟩])) (start, [])).2

end Ironstar
