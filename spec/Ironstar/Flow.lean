import Ironstar.Path

/-!
# Flows

A flow is a named list of what people and the worker do, one after another. It is not
described but played: the functions of this specification say what is written and what
the page shows. So a flow cannot tell of an event or a page that does not exist.
-/
namespace Ironstar

variable {Question Made Table Result Failure : Type}

/-- What can happen in a flow about one run. -/
inductive Act (Question Made Failure : Type) where
  /-- A person lets this version of a data set be used. -/
  | allows (data : DataSetId) (what : MayBeUsed)
  | asks (analysis : Analysis Question)
  | cancels
  /-- The workflow goes one step further. `answer` is what the worker brings if it is
  asked. -/
  | goesOn (answer : Attempted Made Failure)
  /-- The same, and the program is killed before it has noted what it did. -/
  | killed (answer : Attempted Made Failure)
  deriving DecidableEq, Repr

structure Flow (Question Made Failure : Type) where
  name : String
  acts : List (Act Question Made Failure)

def Act.actor : Act Question Made Failure → Actor
  | .allows .. | .asks _ | .cancels => .person
  | .goesOn _ | .killed _ => .program

/-- Everything at one moment: the log's events of data sets, and the run with all that
lasts. -/
structure Moment (Question Table Result Failure : Type) where
  data : Log MayBeUsed
  going : Going (Analysis Question) Table (Drawn Result) Failure

/-- What one act came to. -/
structure Played (Question Made Result Failure : Type) where
  act : Act Question Made Failure
  /-- What the workflow found to do, if it was its turn. -/
  step : Option (Step (Analysis Question) (Drawn Result) Failure)
  /-- Whether the worker was asked. It is not when a table is kept for the run already. -/
  worked : Bool
  allowed : List MayBeUsed
  wrote : List (RunEvent (Analysis Question) (Drawn Result) Failure)
  refused : Option RunRefusal
  page : Run (Analysis Question) (Drawn Result) Failure
  deriving DecidableEq, Repr

section
variable [DecidableEq Question] [DecidableEq Table] [DecidableEq Result] [DecidableEq Failure]

/-- One act, played at `n`, which also makes the ids of the person's commands. -/
def Moment.play (plan : Plan (Analysis Question) Made Table (Drawn Result) Failure) (run : RunId)
    (now : Moment Question Table Result Failure) (n : Nat) (act : Act Question Made Failure) :
    Moment Question Table Result Failure × Played Question Made Result Failure :=
  let id : CommandId := .given ⟨"ada"⟩ s!"{n}"
  let log := now.going.file.log
  let state := log.run run
  let next : Moment Question Table Result Failure := match act with
    | .allows data what =>
      let read := now.data.read data.stream
      { now with data := (now.data.append ⟨data.stream, now.data.life, read.events.length, id, "", [what], by simp⟩ ⟨n⟩).1 }
    | .asks analysis =>
      { now with going := { now.going with file := now.going.file.give run id (.request analysis) ⟨n⟩ now.data.usable } }
    | .cancels => { now with going := { now.going with file := now.going.file.give run id .askCancel ⟨n⟩ } }
    | .goesOn answer => { now with going := plan.carry run answer ⟨n⟩ now.going }
    | .killed answer => { now with going := { plan.carry run answer ⟨n⟩ now.going with carried := now.going.carried } }
  let step := match act with
    | .goesOn _ | .killed _ => some (plan.next now.going.carried state)
    | _ => none
  let refused := match act with
    | .asks analysis => match Run.decide now.data.usable (.request analysis) state with
      | .error why => some why
      | .ok _ => none
    | .cancels => match Run.decide [] .askCancel state with
      | .error why => some why
      | .ok _ => none
    | _ => none
  (next,
    { act, refused, step
      worked := match step with
        | some (.work input _) => (now.going.kept.find run input).isNone
        | _ => false
      allowed := (next.data.events.drop now.data.events.length).map (·.event)
      wrote := (next.going.file.log.events.drop log.events.length).map (·.event)
      page := ((Page.blank run.view log.life).look run.view next.going.file.log).state })

def Flow.play (flow : Flow Question Made Failure)
    (plan : Plan (Analysis Question) Made Table (Drawn Result) Failure) (run : RunId) :
    List (Played Question Made Result Failure) :=
  let start : Moment Question Table Result Failure := ⟨⟨⟨"first"⟩, []⟩, ⟨⟨⟨"first"⟩, []⟩, []⟩, [], .fresh⟩
  (flow.acts.zipIdx.foldl (fun (now, played) (act, n) =>
    let (next, one) := now.play plan run n act
    (next, played ++ [one])) (start, [])).2

end
end Ironstar
