import Ironstar.Data
import Ironstar.Path

/-!
# Bringing in a dataset

A request to bring in one dataset is a run: the same states, the same events, and the same
workflow. What is new are two conditions that look beyond the request's own stream, and that a
new version and the end of its request are saved together.

The files are read and the table is written outside the log. `Books.bring` begins where the table
is there.
-/
namespace Ironstar

/-- What is asked for. `readBy` is the checksum of the program that asks and reads the files. -/
structure Ingest where
  data : DataSetId
  description : Description
  readBy : String
  deriving DecidableEq, Repr

/-- It makes data, and uses none. -/
instance : UsesData Ingest := ⟨fun _ => []⟩

/-- Why a dataset was not brought in. -/
inductive NotIngested where
  /-- The files have a fault, which `reason` names. -/
  | refused (reason : String)
  /-- Another program has asked, and may read the files in another way. -/
  | otherProgram
  /-- The table or the log could not be written. -/
  | notKept
  /-- The program ended in the middle again and again. -/
  | brokenOff
  deriving DecidableEq, Repr

/-- Whether another attempt is worth it. -/
def NotIngested.again : NotIngested → Bool
  | .notKept => true
  | .refused _ | .otherProgram | .brokenOff => false

abbrev Ingestion := Run Ingest DataRef NotIngested
abbrev IngestionEvent := RunEvent Ingest DataRef NotIngested
abbrev IngestionCommand := RunCommand Ingest DataRef NotIngested

/-- A version as the log has it. `by_` is the request in whose transaction it was saved, if there was
one. The laws need it, and the Rust does not keep it. -/
structure Brought where
  name : DataRef
  entry : MayBeUsed
  by_ : Option RunId
  deriving DecidableEq, Repr

/-- The part of the log that this is about: what happened to requests, and the versions. -/
structure Books where
  happened : List (RunId × IngestionEvent)
  versions : List Brought
  deriving DecidableEq, Repr

namespace Books

def empty : Books := ⟨[], []⟩

/-- A request as the log has it. -/
def request (books : Books) (id : RunId) : Ingestion :=
  ((books.happened.filter (·.1 = id)).map (·.2)).foldl Run.evolve .absent

/-- Every request that has no end yet, with the dataset it is for. -/
def goingOn (books : Books) : List (RunId × DataSetId) :=
  books.happened.filterMap fun (id, event) =>
    match event, books.request id with
    | .requested _, .waiting input _ | .requested _, .running input _ => some (id, input.data)
    | _, _ => none

/-- What may be used, as `Log.usable` says it. -/
def usable (books : Books) : List (DataRef × Description) :=
  books.versions.filterMap fun v =>
    if v.entry.description.lacks = [] then some (v.name, v.entry.description) else none

end Books

inductive IngestionRefusal where
  /-- Another request for this dataset has no end yet. -/
  | another (request : RunId)
  /-- This version may not be used, or it is not what was asked for. -/
  | otherVersion
  | run (why : RunRefusal)
  deriving DecidableEq, Repr

/-- The rules of a run, and two conditions: one request at a time for each dataset, and no end with a
version that is not what was asked for. `books` are read in the transaction that saves. -/
def Ingestion.decide (books : Books) (command : IngestionCommand) (state : Ingestion) :
    Except IngestionRefusal (List IngestionEvent) :=
  match command, state with
  | .request input, .absent =>
    match books.goingOn.find? (·.2 = input.data) with
    | some other => .error (.another other.1)
    | none => .ok [.requested input]
  | .finish (.finished version), .running input _ =>
    if version.data = input.data ∧ (version, input.description) ∈ books.usable then
      .ok [.ended (.finished version)]
    else .error .otherVersion
  | command, state => (Run.decide [] command state).mapError .run

/-! ## What is saved in one transaction -/

namespace Books

variable {Row Key : Type} {shape : Shape Row Key}

/-- Lets a version be used. Nothing changes when it is the newest already. -/
def allowed (books : Books) (command : Allow shape) (by_ : Option RunId) : Except AllowRefusal Books := do
  let many := (books.versions.filter (·.name.data = command.data)).length
  let events ← (Allow.decider shape).decide command many
  return { books with versions := books.versions ++ events.map fun e => ⟨⟨command.data, many + 1⟩, e, by_⟩ }

/-- The same without a request, as a program of a person does it. -/
def allow (books : Books) (command : Allow shape) : Books :=
  match books.allowed command none with
  | .ok after => after
  | .error _ => books

/-- Gives a command to a request. -/
def give (books : Books) (id : RunId) (command : IngestionCommand) : Books :=
  match Ingestion.decide books command (books.request id) with
  | .ok events => { books with happened := books.happened ++ events.map (id, ·) }
  | .error _ => books

/-- Lets the version be used, and ends the request with it. Both are saved or neither: nothing is
when the request does not run, because it has ended for example, and nothing when another version
has come in between. -/
def bring (books : Books) (id : RunId) (command : Allow shape) : Books :=
  match books.allowed command (some id) with
  | .error _ => books
  | .ok after =>
    match Ingestion.decide after (.finish (.finished command.table.name)) (books.request id) with
    | .ok (event :: _) => { after with happened := books.happened ++ [(id, event)] }
    | _ => books

/-- The newest version of a dataset, if a request of this program has finished with it. Then the
program does not ask for the dataset at its start, as long as the table is there. -/
def settled (books : Books) (data : DataSetId) (program : String) : Option DataRef := do
  let newest ← (books.usable.filter (·.1.data = data)).getLast?
  let its := books.happened.any fun (id, event) => match event with
    | .requested input => input.data = data && input.readBy = program &&
        books.request id = .ended (.finished newest.1)
    | _ => false
  if its then some newest.1 else none

end Books
end Ironstar
