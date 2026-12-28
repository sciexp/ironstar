import Ironstar.Workflow
import Ironstar.Feed

/-!
# The path

Joins the pieces: a request is saved, its workflow asks the log at every step what to
do next, a worker makes rows, the rows are checked and kept as a table, something is
concluded from the table, the end is saved, and a page shows it. What is concluded, and how, is not said here.
-/
namespace Ironstar

variable {Input Made Table Result Failure : Type}

/-- What an application says about its runs. `Made` is what a worker brings, `Table` the
same once it is checked. `Result` is what the run ends with. -/
structure Plan (Input Made Table Result Failure : Type) where
  /-- How many attempts may follow the first. -/
  retries : Nat
  again : Failure → Bool
  timeout : Failure
  /-- Checks what the worker brought. What is refused here is never kept. -/
  check : Input → Made → Except Failure Table
  /-- Always possible: what could prevent it is found by `check`. -/
  conclude : Input → Table → Result

/-- What the workflow itself remembers. It is kept with the workflow and survives a
kill. -/
structure Carried (Result Failure : Type) where
  tried : Nat
  last : Option (Attempted Result Failure)
  deriving DecidableEq, Repr

def Carried.fresh : Carried Result Failure := ⟨0, none⟩

/-- One step of a workflow. -/
inductive Step (Input Result Failure : Type) where
  | start
  | work (input : Input) (attempt : Nat)
  | finish (outcome : Outcome Result Failure)
  | done
  deriving DecidableEq, Repr

/-- What to do next, from the run as the log has it now and from what the workflow
remembers. The run is read again before every step, so a cancel is seen, and a step
that was done before a kill is not done twice. -/
def Plan.next (plan : Plan Input Made Table Result Failure) (carried : Carried Result Failure) :
    Run Input Result Failure → Step Input Result Failure
  | .absent | .ended _ => .done
  | .waiting _ _ => .start
  | .running input asked =>
    let then_ := match carried.last with
      | none => beforeAttempt asked
      | some attempted =>
        afterAttempt plan.again plan.timeout asked (plan.retries + 1 - carried.tried) attempted
    match then_ with
    | .attempt => .work input (carried.tried + 1)
    | .finish outcome => .finish outcome

/-- What is left to do for a run whose workflow goes on no more. Whatever carries the workflows gives
one up whose step brought the program down again and again. A run that only waited is begun first,
since only a run that has begun can end. -/
def Run.brokenOff (failure : Failure) : Run Input Result Failure → Step Input Result Failure
  | .absent | .ended _ => .done
  | .waiting .. => .start
  | .running _ asked => .finish (if asked then .canceled else .failed failure)

/-- The plan for analyses. A result cannot come without the name of its data, and it is
the name that the analysis was asked for with. -/
def Plan.forAnalysis {Question : Type} (retries : Nat) (again : Failure → Bool) (timeout : Failure)
    (check : Analysis Question → Made → Except Failure Table) (conclude : Analysis Question → Table → Result) :
    Plan (Analysis Question) Made Table (Drawn Result) Failure where
  retries; again; timeout; check
  conclude analysis table := ⟨analysis.data, conclude analysis table⟩

/-- What an attempt comes to. Rows that do not pass the check are a failed attempt. -/
def Plan.concluded (plan : Plan Input Made Table Result Failure) (input : Input) :
    Attempted Made Failure → Attempted Result Failure
  | .made rows => match plan.check input rows with
    | .ok table => .made (plan.conclude input table)
    | .error failure => .failed failure
  | .failed failure => .failed failure
  | .timedOut => .timedOut

def Carried.after (carried : Carried Result Failure) (attempted : Attempted Result Failure) :
    Carried Result Failure :=
  ⟨carried.tried + 1, some attempted⟩

/-- Gives a command to a run: reads its stream, decides, and saves. From somebody who may
not give it, it changes nothing, and neither does a command that was saved before under
its id, whichever run it names now. Only a request needs `usable`. `request` is the
checksum of the request that brought it. -/
def File.give [UsesData Input] [DecidableEq Result] [DecidableEq Failure]
    (file : File (RunEvent Input Result Failure) Input) (run : RunId) (id : CommandId)
    (command : RunCommand Input Result Failure) (now : Time) (usable : List DataRef := [])
    (request : String := "") : File (RunEvent Input Result Failure) Input :=
  if id.actor = command.giver then
    match file.log.before run.stream.kind ⟨id, request⟩ with
    | .same .. | .another => file
    | .never =>
      match decideOn (Run.decider usable) run.stream (file.log.read run.stream) id command request with
      | .append request => (file.append request now).1
      | _ => file
  else file

/-- One attempt, with the tables. If one is kept for this run already, the worker is not
asked. Otherwise its rows are checked, then kept, and the conclusion is drawn from what
is kept. -/
def Plan.attempt [DecidableEq Input] (plan : Plan Input Made Table Result Failure) (run : RunId)
    (input : Input) (answer : Attempted Made Failure) (kept : Kept Input Table) :
    Kept Input Table × Attempted Result Failure :=
  match kept.find run input with
  | some table => (kept, .made (plan.conclude input table))
  | none => match answer with
    | .timedOut => (kept, .timedOut)
    | .failed failure => (kept, .failed failure)
    | .made rows => match plan.check input rows with
      | .error failure => (kept, .failed failure)
      | .ok table =>
        let (kept, first) := kept.keep run input table
        (kept, .made (plan.conclude input first))

/-- Everything that lasts: the file, the tables, and what the workflow remembers. -/
structure Going (Input Table Result Failure : Type) where
  file : File (RunEvent Input Result Failure) Input
  kept : Kept Input Table
  carried : Carried Result Failure
  deriving DecidableEq

/-- Carries a run one step further. `answer` is what the worker brings if it is asked. -/
def Plan.carry [UsesData Input] [DecidableEq Input] [DecidableEq Result] [DecidableEq Failure] (plan : Plan Input Made Table Result Failure)
    (run : RunId) (answer : Attempted Made Failure) (now : Time)
    (state : Going Input Table Result Failure) : Going Input Table Result Failure :=
  match plan.next state.carried (state.file.log.run run) with
  | .start => { state with file := state.file.give run startId .start now }
  | .work input _ =>
    let (kept, attempted) := plan.attempt run input answer state.kept
    { state with kept, carried := state.carried.after attempted }
  | .finish outcome => { state with file := state.file.give run finishId (.finish outcome) now }
  | .done => state

/-- What a page about one run shows: the run itself. Events of other streams change
nothing. -/
def RunId.view (run : RunId) : View (Run Input Result Failure) (Recorded (RunEvent Input Result Failure)) where
  evolve state r := if r.stream = run.stream then state.evolve r.event else state
  initial := .absent

/-- A passing value is shown while the run goes on. -/
def Run.goesOn : Run Input Result Failure → Bool
  | .waiting _ _ | .running _ _ => true
  | .absent | .ended _ => false

/-! ## The same without the log, to show that every run ends -/

/-- What can happen to a run once it is requested. -/
inductive Happens (Made Failure : Type) where
  | carried (answer : Attempted Made Failure)
  | cancelAsked

def Run.given [UsesData Input] [DecidableEq Result] [DecidableEq Failure] (run : Run Input Result Failure)
    (command : RunCommand Input Result Failure) : Run Input Result Failure :=
  match Run.decide [] command run with
  | .ok events => events.foldl Run.evolve run
  | .error _ => run

def Plan.happen [UsesData Input] [DecidableEq Result] [DecidableEq Failure] (plan : Plan Input Made Table Result Failure)
    (state : Run Input Result Failure × Carried Result Failure) :
    Happens Made Failure → Run Input Result Failure × Carried Result Failure
  | .cancelAsked => (state.1.given .askCancel, state.2)
  | .carried answer => match plan.next state.2 state.1 with
    | .start => (state.1.given .start, state.2)
    | .work input _ => (state.1, state.2.after (plan.concluded input answer))
    | .finish outcome => (state.1.given (.finish outcome), state.2)
    | .done => state

/-- The run after that. -/
def Run.breakOff [UsesData Input] [DecidableEq Result] [DecidableEq Failure] (failure : Failure)
    (run : Run Input Result Failure) : Run Input Result Failure :=
  match run.brokenOff failure with
  | .start => run.given .start
  | .finish outcome => run.given (.finish outcome)
  | .work .. | .done => run

/-- How many steps are left at most. -/
def Plan.stepsLeft (plan : Plan Input Made Table Result Failure) :
    Run Input Result Failure × Carried Result Failure → Nat
  | (.absent, _) | (.ended _, _) => 0
  | (.waiting _ _, _) => plan.retries + 3
  | (.running _ _, ⟨_, none⟩) => plan.retries + 2
  | (.running _ _, ⟨tried, some _⟩) => plan.retries + 1 - tried + 1

def Happens.isStep : Happens Made Failure → Bool
  | .carried _ => true
  | .cancelAsked => false

end Ironstar
