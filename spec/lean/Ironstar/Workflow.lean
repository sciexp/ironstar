import Ironstar.Run

/-!
# From a request to its end

A run is requested in the log, and a workflow carries it to its end there. The log
and the workflows are kept in one file, so the request and the start of its workflow
are saved in one transaction: both exist or neither. Which events ask for a workflow
is a matter of the event alone, so nobody can save a request and forget its start.
Nobody has to look for requests that were not started, and an older copy of the file
brings both back together.

This module says what is saved, what the workflow does and what it answers. That it
holds in every order of events is tried in `OneFile.tla`, within small bounds, and
not proved here. `FirstPath.tla` and `PutBack.tla` show what went wrong with two
stores.

**Only the workflow writes `started` and an end.** A page can ask for a cancel, and
the workflow answers.
-/
namespace Ironstar

variable {Input Table Failure : Type}

/-! ## The request, and with it the start -/

/-- Which events ask for a workflow, and what it is given. -/
class Asks (Event : Type) (Work : outParam Type) where
  asks : Event → Option Work

/-- A run asks for one workflow, with its first event. -/
instance : Asks (RunEvent Input Table Failure) Input where
  asks
    | .requested input => some input
    | _ => none

/-- A workflow is named by the event that asked for it. No two events of a log have
the same stream and version, so no two workflows have the same name. -/
structure WorkflowId where
  stream : StreamId
  version : Version
  deriving DecidableEq, Repr

/-- What the file keeps: the log, and every workflow that was started. -/
structure File (Event Work : Type) where
  log : Log Event
  started : List (WorkflowId × Work)
  deriving DecidableEq, Repr

variable {Event Work : Type}

/-- The workflows that some events ask for. -/
def askedFor [Asks Event Work] (events : List (Recorded Event)) : List (WorkflowId × Work) :=
  events.filterMap fun r => (Asks.asks r.event).map (⟨r.stream, r.version⟩, ·)

/-- What `append` of a `LogStore` does to the whole file: it answers as `Log.append`
does, and what was saved now has its workflows started in the same transaction. -/
def File.append [IsFinal Event] [Asks Event Work] (file : File Event Work) (a : Append Event)
    (now : Time) : File Event Work × Appended :=
  match file.log.append a now with
  | (log, .saved receipt) => (⟨log, file.started ++ askedFor (file.log.record a now)⟩, .saved receipt)
  | (log, answer) => ({ file with log }, answer)

/-! ## The workflow

Its first step gives the command `start`, and needs no check of its own: a run that
goes on answers with nothing to do, and a run that has an end cannot come this far,
because a workflow is started only by a new request. -/

/-- What one attempt came to. -/
inductive Attempted (Table Failure : Type) where
  | made (table : Table)
  | failed (failure : Failure)
  | timedOut
  deriving DecidableEq, Repr

/-- What the workflow does next. -/
inductive Next (Table Failure : Type) where
  | attempt
  | finish (outcome : Outcome Table Failure)
  deriving DecidableEq, Repr

/-- Before every attempt, the first included. So a cancel that was asked for before
the run began ends it without any work. -/
def beforeAttempt (cancelAsked : Bool) : Next Table Failure :=
  if cancelAsked then .finish .cancelled else .attempt

/-- After an attempt. `left` is how many attempts remain. `again` says for which
failures another attempt is worth it; `timeout` is the failure that stands for "too
slow". A table that was made counts even if a cancel was asked for meanwhile. The
workflow keeps the count of its attempts, so it survives a kill; the log does not
hold it. -/
def afterAttempt (again : Failure → Bool) (timeout : Failure) (cancelAsked : Bool) (left : Nat) :
    Attempted Table Failure → Next Table Failure
  | .made table => .finish (.finished table)
  | .failed failure => ifNotMade failure (again failure)
  | .timedOut => ifNotMade timeout (again timeout)
where
  ifNotMade (failure : Failure) (worthIt : Bool) : Next Table Failure :=
    if cancelAsked then .finish .cancelled
    else if worthIt && left != 0 then .attempt
    else .finish (.failed failure)

/-- What the workflow does with the log's answer to `started` or to an end.
`NoAnswer` is not here: the same request is sent again, without limit. -/
inductive Then where
  | goOn
  | readAndDecideAgain
  /-- The run has an end that this workflow did not write. That one stands. -/
  | stop
  deriving DecidableEq, Repr

def Appended.then : Appended → Then
  | .saved _ | .known _ => .goOn
  | .conflict _ | .otherLog _ => .readAndDecideAgain
  | .closed => .stop

/-- The ids of the workflow's two commands. A repetition after a kill carries the same
one, and an id counts within its stream, which is the run. -/
def startId : CommandId := .step "start"
def finishId : CommandId := .step "finish"

/-! ## The data and the worker -/

/-- What the store of data sets owes: the rows that were written as the table of this
version, and no others. The table holds its own description, and it is compared with the
one in the log whenever the table is opened. -/
structure DataStore (Effect : Type → Type) (Rows : Type) where
  rows : DataRef → Effect Rows

/-- What a worker is given. `data` are the rows that `DataStore` gives for the data set of
the input. The worker opens no store. -/
structure Job (Input Rows : Type) where
  run : RunId
  input : Input
  data : Rows
  attempt : Nat

/-! ## What the programs offer -/

/-- What the program that carries the workflows owes: one that was started is carried
on after every kill, until its last step. A step may be run more than once. It keeps
them in the file of the log, so an older copy brings back both of the same moment;
the program is stopped while a copy is put back.

It takes a result only for the job it handed out, and not by the name alone: after an
older copy was put back, the same name can stand for another request, and a worker
elsewhere may still bring the result of the former one.

It does not owe to remember a workflow that is done. -/
structure WorkflowRunner (Effect : Type → Type) (Work : Type) where
  carryOn : (WorkflowId → Work → Effect Unit) → Effect Unit

/-- **It gets rows and gives rows back.** It writes to no store, so it owes nothing but
an answer: what it brings is checked and kept by the program that asked. -/
structure Worker (Effect : Type → Type) (Input Rows Made Failure : Type) where
  work : Job Input Rows → Effect (Attempted Made Failure)

/-! ## The tables that runs made -/

/-- One kept table: the run and the input it was made for, and the table. -/
abbrev Kept (Input Table : Type) := List ((RunId × Input) × Table)

variable [DecidableEq Input]

def Kept.find (kept : Kept Input Table) (run : RunId) (input : Input) : Option Table :=
  kept.lookup (run, input)

/-- Keeps a table, and answers with the one that is kept: the first for this run and
this input. So an attempt repeated after a kill changes nothing. -/
def Kept.keep (kept : Kept Input Table) (run : RunId) (input : Input) (table : Table) :
    Kept Input Table × Table :=
  match kept.find run input with
  | some first => (kept, first)
  | none => (((run, input), table) :: kept, table)

/-- What the store of tables owes: it answers as `Kept.keep` and `Kept.find` do, also
when two ask at once. It lies outside the file, so it is not put back with it: a run
that is asked for again after a restore can find its table there already. The input is
part of the name, because the run may then be another one. -/
structure TableStore (Effect : Type → Type) (Input Table : Type) where
  find : RunId → Input → Effect (Option Table)
  keep : RunId → Input → Table → Effect Table

end Ironstar
