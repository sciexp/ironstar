import Ironstar.Area

/-!
# Queries

Which catalogue is in use, and the one query that a session has at a time.
-/
namespace Ironstar

/-! ## The catalogue in use -/

structure DatasetInfo where
  name : String
  tables : Nat
  schemaVersion : String
  deriving DecidableEq, Repr

inductive CatalogCommand where
  | select (uri : String)
  /-- What the catalogue holds, as the program has found it. -/
  | refresh (datasets : List DatasetInfo)
  deriving DecidableEq, Repr

inductive CatalogEvent where
  | selected (uri : String)
  | refreshed (datasets : List DatasetInfo)
  deriving DecidableEq, Repr

inductive CatalogRefusal where
  | noneSelected
  deriving DecidableEq, Repr

inductive Catalog where
  | none
  | active (uri : String) (datasets : List DatasetInfo)
  deriving DecidableEq, Repr

instance : IsFinal CatalogEvent := ⟨fun _ => false⟩

/-- What another catalogue held is forgotten. -/
def Catalog.evolve : Catalog → CatalogEvent → Catalog
  | _, .selected uri => .active uri []
  | .active uri _, .refreshed datasets => .active uri datasets
  | catalog, _ => catalog

def Catalog.decide : CatalogCommand → Catalog → Except CatalogRefusal (List CatalogEvent)
  | .select uri, .none => .ok [.selected uri]
  | .select new, .active uri _ => .ok (if new = uri then [] else [.selected new])
  | .refresh _, .none => .error .noneSelected
  | .refresh datasets, .active .. => .ok [.refreshed datasets]

def CatalogCommand.giver : CatalogCommand → Actor
  | .select _ => .person
  | .refresh _ => .program

def catalogs : Area CatalogCommand Catalog CatalogEvent CatalogRefusal where
  kind := "catalog"
  decider := ⟨Catalog.decide, Catalog.evolve, .none⟩
  giver := CatalogCommand.giver

/-! ## The queries of a session -/

/-- What is asked, and of which data. -/
structure Question where
  id : String
  sql : String
  dataset : Option String
  deriving DecidableEq, Repr

inductive QueryCommand where
  | start (question : Question)
  | begin (id : String)
  | complete (id : String) (rows millis : Nat)
  /-- Also before it was taken up: when the program starts, nothing runs, so a query that
  the log still calls open was cut off. -/
  | fail (id error : String)
  | cancel (id : String) (reason : Option String)
  deriving DecidableEq, Repr

inductive QueryEvent where
  | started (question : Question)
  | began (id : String)
  | completed (id : String) (rows millis : Nat)
  | failed (id error : String)
  | cancelled (id : String) (reason : Option String)
  deriving DecidableEq, Repr

/-- Where the query stands. -/
inductive QueryStatus where
  /-- Nothing was asked yet. -/
  | idle
  /-- Asked, and not yet taken up. -/
  | pending (question : Question)
  | executing (question : Question)
  | completed (id : String) (rows millis : Nat)
  | failed (id error : String)
  | cancelled (id : String) (reason : Option String)
  deriving DecidableEq, Repr

inductive QueryRefusal where
  | alreadyInProgress
  | noneInProgress
  | otherQuery
  /-- It has ended, so it cannot be cancelled. -/
  | ended
  | notNow
  deriving DecidableEq, Repr

/-- The query, and how many came to an answer or an error. -/
structure QuerySession where
  status : QueryStatus
  answered : Nat
  deriving DecidableEq, Repr

/-- A session goes on for ever. -/
instance : IsFinal QueryEvent := ⟨fun _ => false⟩

/-- An event that does not fit, or speaks of another query, changes nothing. -/
def QuerySession.evolve (session : QuerySession) (event : QueryEvent) : QuerySession :=
  match session.status, event with
  | .idle, .started question | .completed .., .started question | .failed .., .started question
  | .cancelled .., .started question => { session with status := .pending question }
  | .pending question, .began id => if question.id = id then { session with status := .executing question } else session
  | .executing question, .completed id rows millis =>
    if question.id = id then ⟨.completed id rows millis, session.answered + 1⟩ else session
  | .pending question, .failed id error | .executing question, .failed id error =>
    if question.id = id then ⟨.failed id error, session.answered + 1⟩ else session
  | .pending question, .cancelled id reason | .executing question, .cancelled id reason =>
    if question.id = id then { session with status := .cancelled id reason } else session
  | _, _ => session

def QuerySession.decide (command : QueryCommand) (session : QuerySession) : Except QueryRefusal (List QueryEvent) :=
  let about (question : Question) (id : String) (event : QueryEvent) : Except QueryRefusal (List QueryEvent) :=
    if question.id = id then .ok [event] else .error .otherQuery
  match command, session.status with
  | .start _, .pending _ | .start _, .executing _ => .error .alreadyInProgress
  | .start question, _ => .ok [.started question]
  | _, .idle => .error .noneInProgress
  | .begin id, .pending question => about question id (.began id)
  | .complete id rows millis, .executing question => about question id (.completed id rows millis)
  | .fail id error, .pending question | .fail id error, .executing question => about question id (.failed id error)
  | .cancel id reason, .pending question | .cancel id reason, .executing question => about question id (.cancelled id reason)
  | .cancel .., _ => .error .ended
  | _, _ => .error .notNow

/-- A person asks and stops. That a query runs, and what came of it, is
said by the program. -/
def QueryCommand.giver : QueryCommand → Actor
  | .start _ | .cancel .. => .person
  | .begin _ | .complete .. | .fail .. => .program

def querySessions : Area QueryCommand QuerySession QueryEvent QueryRefusal where
  kind := "querySession"
  decider := ⟨QuerySession.decide, QuerySession.evolve, ⟨.idle, 0⟩⟩
  giver := QueryCommand.giver

/-- What the program does when it starts: it ends the query that was cut off. -/
def QuerySession.onStart (session : QuerySession) : Option QueryCommand :=
  match session.status with
  | .pending question | .executing question => some (.fail question.id "the program stopped")
  | _ => none

/-- What was asked, and how it ended. -/
structure Ended where
  question : Question
  ending : QueryStatus
  deriving DecidableEq, Repr

/-- The queries that have ended, the oldest first. -/
def queryHistory : View (QuerySession × List Ended) QueryEvent where
  evolve now event :=
    let next := now.1.evolve event
    match now.1.status, next.status with
    | .pending question, .cancelled .. | .pending question, .failed .. | .executing question, .completed .. | .executing question, .failed ..
    | .executing question, .cancelled .. => (next, now.2 ++ [⟨question, next.status⟩])
    | _, _ => (next, now.2)
  initial := (⟨.idle, 0⟩, [])

end Ironstar
