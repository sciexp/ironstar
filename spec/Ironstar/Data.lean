import Ironstar.Known
import Ironstar.Log

/-!
# Data sets

What must be known about data before anyone uses them, how files become a data set, and
how a data set gets the version by which everything else names it.

A `DataSet` can only be made complete: its proofs are fields. So a program that holds
one holds all eight facts, and nothing has to be checked again later.
-/
namespace Ironstar

/-! ## What is known about the data -/

structure Day where
  year : Nat
  month : Nat
  day : Nat
  deriving DecidableEq, Repr

/-- That no terms are stated is an answer. Nothing written is none. -/
inductive License where
  | stated (terms : String)
  | noneStated
  deriving DecidableEq, Repr

/-- One downloaded file. Each has its own checksum, license and day, because a data set
can be put together from several. An empty text means that nobody has filled it in. -/
structure SourceFile where
  /-- Where exactly it comes from, so that it can be fetched again. -/
  origin : String
  /-- SHA-256, as 64 hexadecimal digits. -/
  checksum : String
  license : Option License
  downloaded : Option Day
  deriving DecidableEq, Repr

/-- Counts and estimates have the same unit and are different things. A code is looked up
in the release that stands here. -/
inductive Kind where
  | wholeNumber | decimal | text
  | count | estimate
  | code (release : Release)
  deriving DecidableEq, Repr

/-- That a column has no unit is an answer, too. -/
inductive InUnit where
  | unit (name : String)
  | none
  deriving DecidableEq, Repr

structure Column where
  name : String
  kind : Kind
  unit : Option InUnit
  meaning : String
  deriving DecidableEq, Repr

/-- The columns of a table, and those that together make a row unique. A table with other
columns has another version of the layout. -/
structure Layout where
  version : Nat
  columns : List Column
  key : List String
  deriving DecidableEq, Repr

/-- What is stored in the table itself and in the log. -/
structure Description where
  /-- Who is asked when something is wrong with the data. -/
  owner : String
  files : List SourceFile
  layout : Layout
  deriving DecidableEq, Repr

/-- A fact that is not known. `file` counts from 0. -/
inductive Lacking where
  | owner
  | anyFile
  | origin (file : Nat)
  | checksum (file : Nat)
  | license (file : Nat)
  | downloaded (file : Nat)
  | anyColumn
  | key
  | unit (column : String)
  | meaning (column : String)
  /-- of the ontology that the codes of this column come from -/
  | release (column : String)
  deriving DecidableEq, Repr

def filledIn (text : String) : Bool := text.toList.any (!·.isWhitespace)

def isChecksum (text : String) : Bool :=
  text.length = 64 && text.toList.all fun c => c.isDigit || ('a' ≤ c && c ≤ 'f')

def Day.exists_ (d : Day) : Bool :=
  let leap := d.year % 4 = 0 && (d.year % 100 ≠ 0 || d.year % 400 = 0)
  let days := match d.month with
    | 1 | 3 | 5 | 7 | 8 | 10 | 12 => 31
    | 4 | 6 | 9 | 11 => 30
    | 2 => if leap then 29 else 28
    | _ => 0
  1 ≤ d.year && 1 ≤ d.day && d.day ≤ days

private def unless_ (known : Bool) (what : Lacking) : List Lacking := if known then [] else [what]

def SourceFile.lacks (f : SourceFile) (i : Nat) : List Lacking :=
  unless_ (filledIn f.origin) (.origin i) ++
  unless_ (isChecksum f.checksum) (.checksum i) ++
  unless_ (f.license.any fun | .stated terms => filledIn terms | .noneStated => true) (.license i) ++
  unless_ (f.downloaded.any (·.exists_)) (.downloaded i)

def Column.lacks (c : Column) : List Lacking :=
  unless_ (c.unit.any fun | .unit name => filledIn name | .none => true) (.unit c.name) ++
  unless_ (filledIn c.meaning) (.meaning c.name) ++
  match c.kind with
  | .code r => unless_ (filledIn r.ontology && filledIn r.name && isChecksum r.checksum) (.release c.name)
  | _ => []

/-- Everything that is not known, at once. Two of the eight facts are not here: ironstar
gives the version, and the reason for a missing value stands in the value's own place. -/
def Description.lacks (d : Description) : List Lacking :=
  unless_ (filledIn d.owner) .owner ++
  unless_ (!d.files.isEmpty) .anyFile ++
  (d.files.zipIdx.flatMap fun (f, i) => f.lacks i) ++
  unless_ (!d.layout.columns.isEmpty) .anyColumn ++
  unless_ (!d.layout.key.isEmpty && d.layout.key.all (d.layout.columns.map (·.name)).contains) .key ++
  d.layout.columns.flatMap (·.lacks)

/-! ## From files to a data set -/

/-- Why a file cannot be read as this kind of table. -/
inductive Unreadable where
  | noColumn (name : String)
  | cell (line : Nat) (text : String)
  deriving DecidableEq, Repr

/-- What an application says about one kind of table. -/
structure Shape (Row Key : Type) where
  layout : Layout
  key : Row → Key
  /-- Exactly the rows that must be there, where that is known beforehand. -/
  expected : Option (List Key)
  /-- From the texts of the files, in their order. -/
  read : List String → Except Unreadable (List Row)

inductive Refused (Key : Type) where
  | lacking (facts : List Lacking)
  /-- Not the files that were described. -/
  | otherFiles
  | unreadable (why : Unreadable)
  | twice (keys : List Key)
  | leftOut (keys : List Key)
  | notExpected (keys : List Key)
  deriving DecidableEq, Repr

variable {Row Key : Type}

structure DataSet (shape : Shape Row Key) where
  description : Description
  rows : List Row
  itsLayout : description.layout = shape.layout
  allKnown : description.lacks = []
  noneTwice : (rows.map shape.key).Nodup
  noneLeftOut : ∀ key ∈ shape.expected.getD [], key ∈ rows.map shape.key
  noneBeyond : ∀ key ∈ rows.map shape.key, key ∈ shape.expected.getD (rows.map shape.key)

/-- The only way to make a data set from files. `texts` are the files as they arrived.
Their checksums are computed here and cannot be stated. -/
def Shape.accept [DecidableEq Key] (sha256 : String → String) (shape : Shape Row Key) (owner : String)
    (files : List SourceFile) (texts : List String) : Except (Refused Key) (DataSet shape) :=
  let description : Description := ⟨owner, files, shape.layout⟩
  if known : description.lacks = [] then
    if texts.map sha256 = files.map (·.checksum) then
      match shape.read texts with
      | .error why => .error (.unreadable why)
      | .ok rows =>
        let keys := rows.map shape.key
        if once : keys.Nodup then
          if all : ∀ key ∈ shape.expected.getD [], key ∈ keys then
            if only : ∀ key ∈ keys, key ∈ shape.expected.getD keys then
              .ok ⟨description, rows, rfl, known, once, all, only⟩
            else .error (.notExpected (keys.filter (· ∉ shape.expected.getD keys)))
          else .error (.leftOut ((shape.expected.getD []).filter (· ∉ keys)))
        else .error (.twice (keys.filter fun key => 1 < keys.count key).eraseDups)
    else .error .otherFiles
  else .error (.lacking description.lacks)

/-! ## The version by which it is named -/

structure DataSetId where
  value : String
  deriving DecidableEq, Repr

/-- One version of one data set. Analyses and results name their data by it, and so
can anything else that wants to say something about the data. -/
structure DataRef where
  data : DataSetId
  version : Version
  deriving DecidableEq, Repr

/-- How the table of this version is called: `days-2`. No number has a hyphen, so two versions
never share a name. -/
def DataRef.tableName (d : DataRef) : String := s!"{d.data.value}-{d.version}"

/-- Where the rows of a version are. Its table is called after the version, and `number` is the
version that the store of tables gave when it was written. -/
structure TableRef where
  name : DataRef
  number : Nat
  deriving DecidableEq, Repr

/-- This version may be used. Its table was written before this was saved, and is never written
again. `readBy` is the checksum of the program that read the files. Two versions of the same files
differ by it when that program was corrected. -/
structure MayBeUsed where
  description : Description
  table : TableRef
  readBy : String
  deriving DecidableEq, Repr

/-- Nothing ends the stream of a data set: a new version can always follow. -/
instance : IsFinal MayBeUsed := ⟨fun _ => false⟩

def DataSetId.stream (id : DataSetId) : StreamId := ⟨"data", id.value⟩

/-- A data set may be used from now on. A person asks for that, or the program for the data sets that it
brings along; for these the workflow of a request gives the command (`Books.bring`). The command
holds the data set itself, so there is none for data that were refused. -/
structure Allow (shape : Shape Row Key) where
  data : DataSetId
  set : DataSet shape
  table : TableRef
  readBy : String

inductive AllowRefusal where
  /-- A new version has a table of its own, called after its place in the log. -/
  | otherTable
  deriving DecidableEq, Repr

/-- The state is how many versions there are. The table of the newest once more is no new version.
Whether the newest table holds the same rows is looked up before the command is given. -/
def Allow.decider (shape : Shape Row Key) : Decider (Allow shape) Nat MayBeUsed AllowRefusal where
  decide command many :=
    if many ≠ 0 ∧ command.table.name = ⟨command.data, many⟩ then .ok []
    else if command.table.name = ⟨command.data, many + 1⟩ then
      .ok [⟨command.set.description, command.table, command.readBy⟩]
    else .error .otherTable
  evolve many _ := many + 1
  initial := 0

/-- The versions that may be used, from the log. The version of a data set is its place
in its own stream: 1, 2, 3. An older one stays usable when a new one comes. One that is
not completely described never counts, whoever wrote it. -/
def Log.usable (log : Log MayBeUsed) : List DataRef :=
  log.events.filterMap fun r =>
    if r.stream.kind = "data" ∧ r.event.description.lacks = [] then some ⟨⟨r.stream.id⟩, r.version⟩ else none

end Ironstar
