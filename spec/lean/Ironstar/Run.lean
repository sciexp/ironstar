import Ironstar.Data

/-!
# A run

One computation that somebody asked for, from the request to its end. Every run is
a stream of the log. Attempts are not written there: the workflow makes them, and
the log says what came of them.
-/
namespace Ironstar

/-- Which data a computation uses. One on simulated series uses none. -/
class UsesData (Input : Type) where
  uses : Input → List DataRef

/-- An analysis: a question put to one version of one data set. There is no analysis
without one. -/
structure Analysis (Question : Type) where
  data : DataRef
  question : Question
  deriving DecidableEq, Repr

instance {Question : Type} : UsesData (Analysis Question) := ⟨fun a => [a.data]⟩

/-- A result, with the data it was drawn from. -/
structure Drawn (Result : Type) where
  data : DataRef
  result : Result
  deriving DecidableEq, Repr

structure RunId where
  value : String
  deriving DecidableEq, Repr

/-- How a run can end. `Table` names the rows it made, `Failure` says what kind of
thing went wrong; neither is fixed here. -/
inductive Outcome (Table Failure : Type) where
  | finished (table : Table)
  | failed (failure : Failure)
  | cancelled
  deriving DecidableEq, Repr

inductive RunEvent (Input Table Failure : Type) where
  | requested (input : Input)
  | started
  /-- Somebody wants it stopped. The run goes on until the workflow answers. -/
  | cancelAsked
  | ended (outcome : Outcome Table Failure)
  deriving DecidableEq, Repr

inductive Run (Input Table Failure : Type) where
  | absent
  | waiting (input : Input) (cancelAsked : Bool)
  | running (input : Input) (cancelAsked : Bool)
  | ended (outcome : Outcome Table Failure)
  deriving DecidableEq, Repr

/-- `request` and `askCancel` come from a page. `start` and `finish` come only from
the workflow. -/
inductive RunCommand (Input Table Failure : Type) where
  | request (input : Input)
  | start
  | askCancel
  | finish (outcome : Outcome Table Failure)

/-- Who may give which command. -/
def RunCommand.giver {Input Table Failure : Type} : RunCommand Input Table Failure → Actor
  | .request _ | .askCancel => .person
  | .start | .finish _ => .workflow

inductive RunRefusal where
  /-- These versions are not in the log as usable. -/
  | dataNotUsable (data : List DataRef)
  | noSuchRun
  | existsAlready
  | notStarted
  | hasEnded
  /-- It cannot end as cancelled when nobody has asked for that. -/
  | notAskedToCancel
  deriving DecidableEq, Repr

variable {Input Table Failure : Type}

/-- An event that does not fit changes nothing. The first end stands. -/
def Run.evolve : Run Input Table Failure → RunEvent Input Table Failure → Run Input Table Failure
  | .absent, .requested input => .waiting input false
  | .waiting input asked, .started => .running input asked
  | .waiting input _, .cancelAsked => .waiting input true
  | .running input _, .cancelAsked => .running input true
  | .running _ _, .ended outcome => .ended outcome
  | run, _ => run

/-- `usable` is what `Log.usable` gives when the run is asked for. Only a request looks
at it. -/
def Run.decide [UsesData Input] (usable : List DataRef) [DecidableEq Table] [DecidableEq Failure] :
    RunCommand Input Table Failure → Run Input Table Failure →
      Except RunRefusal (List (RunEvent Input Table Failure))
  | .request input, .absent =>
    match (UsesData.uses input).filter (· ∉ usable) with
    | [] => .ok [.requested input]
    | unknown => .error (.dataNotUsable unknown)
  | .request _, _ => .error .existsAlready
  | _, .absent => .error .noSuchRun
  | .start, .waiting _ _ => .ok [.started]
  | .start, .running _ _ => .ok []
  | .askCancel, .waiting _ false | .askCancel, .running _ false => .ok [.cancelAsked]
  | .askCancel, .waiting _ true | .askCancel, .running _ true => .ok []
  | .finish .cancelled, .running _ false => .error .notAskedToCancel
  | .finish outcome, .running _ _ => .ok [.ended outcome]
  | .finish _, .waiting _ _ => .error .notStarted
  /- The same end again is a success, another end is refused. -/
  | .finish outcome, .ended first => if outcome = first then .ok [] else .error .hasEnded
  | .start, .ended _ | .askCancel, .ended _ => .error .hasEnded

def Run.decider [UsesData Input] (usable : List DataRef) [DecidableEq Table] [DecidableEq Failure] :
    Decider (RunCommand Input Table Failure) (Run Input Table Failure)
      (RunEvent Input Table Failure) RunRefusal :=
  ⟨Run.decide usable, Run.evolve, .absent⟩

/-- A run ends its stream with its own end, and with nothing else. -/
instance : IsFinal (RunEvent Input Table Failure) where
  isFinal
    | .ended _ => true
    | _ => false

def RunId.stream (id : RunId) : StreamId := ⟨"run", id.value⟩

/-- The state of a run, as the log has it. -/
def Log.run (log : Log (RunEvent Input Table Failure)) (id : RunId) : Run Input Table Failure :=
  ((log.ofStream id.stream).map (·.event)).foldl Run.evolve .absent

end Ironstar
