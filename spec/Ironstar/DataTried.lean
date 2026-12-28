import Ironstar.Path
import Ironstar.Papers

/-!
# Data sets, tried

On a small table of our own: one row for each day, with what was counted on it. The Rust tries the
same table, and `cases` without an argument prints what must come of it.
-/
namespace Ironstar.TriedData

structure DayCount where
  day : Nat
  count : Nat
  deriving DecidableEq, Repr, BEq

def layout : Layout where
  version := 1
  columns :=
    [ ⟨"day", .wholeNumber, some (.unit "day of the month"), "the day that was counted on"⟩,
      ⟨"count", .wholeNumber, some (.unit "things"), "how many there were"⟩ ]
  key := ["day"]

def number (text : String) : Option Nat :=
  if !text.isEmpty && text.toList.all (·.isDigit) then text.toNat? else none

def trimmed (text : String) : String := text.trimAscii.toString

/-- The lines that hold something, with their numbers in the file. -/
def linesOf (text : String) : List (Nat × String) :=
  ((text.splitOn "\n").zipIdx 1).filterMap fun (line, n) =>
    if filledIn line && !line.startsWith "#" then some (n, line) else none

/-- Commas, and a line with the names of the columns, in any order. -/
def readDays (text : String) : Except Unreadable (List DayCount) :=
  match linesOf text with
  | [] => .error (.noColumn "day")
  | (_, head) :: body => do
    let names := (head.splitOn ",").map trimmed
    let place (name : String) : Except Unreadable Nat :=
      match names.idxOf? name with
      | some i => .ok i
      | none => .error (.noColumn name)
    let (d, c) := (← place "day", ← place "count")
    body.mapM fun (n, line) => do
      let cells := (line.splitOn ",").map trimmed
      if cells.length ≠ names.length then throw (.cell n line)
      let read (i : Nat) : Except Unreadable Nat :=
        let text := cells.getD i ""
        match number text with
        | some value => .ok value
        | none => .error (.cell n text)
      return ⟨← read d, ← read c⟩

/-- One row for every day from `first` to `last`, from one file. -/
def days (first last : Nat) : Shape DayCount Nat where
  layout
  key := (·.day)
  expected := some ((List.range (last + 1)).filter (first ≤ ·))
  read
    | [text] => readDays text
    | _ => .error (.noColumn "day")

def text := "# a remark\nday, count\n1, 100\n2, 200\n3, 300\n"
def three : Shape DayCount Nat := days 1 3
def file : SourceFile where
  origin := "written for this test"
  checksum := String.ofList (List.replicate 64 'a')
  license := some (.stated "CC0")
  downloaded := some ⟨2026, 12, 24⟩
def daysId : DataSetId := ⟨"days"⟩
def otherId : DataSetId := ⟨"other days"⟩

/-- Stands for SHA-256: this text has the checksum of the file, others another one. The
program `cases` computes the real one. -/
def sum (text : String) : String := if text.startsWith "# a remark" then file.checksum else "0"

/-- What comes of it, without the proofs. -/
def came {shape : Shape DayCount Nat} : Except (Refused Nat) (DataSet shape) → Except (Refused Nat) (List DayCount)
  | .ok set => .ok set.rows
  | .error why => .error why
def owner : String := "somebody"
def is {A B : Type} [BEq A] [BEq B] : Except A B → Except A B → Bool
  | .ok a, .ok b => a == b
  | .error a, .error b => a == b
  | _, _ => false
def refused (text : String) (why : Refused Nat) : Bool :=
  is (came (three.accept sum owner [file] [text])) (.error why)
/-- The description alone. -/
def lacking (owner : String) (files : List SourceFile) (why : List Lacking) : Bool :=
  is (came (three.accept sum owner files [text])) (.error (.lacking why))

#guard is (came (three.accept sum owner [file] [text]))
  (.ok [⟨1, 100⟩, ⟨2, 200⟩, ⟨3, 300⟩])

/-! ## A fact is lacking -/

#guard lacking "" [file] [.owner]
#guard lacking "  " [file] [.owner]
#guard lacking owner [] [.anyFile]
#guard lacking owner [{ file with origin := "" }] [.origin 0]
#guard lacking owner [{ file with checksum := "aaaa" }] [.checksum 0]
#guard lacking owner [{ file with license := none }] [.license 0]
#guard lacking owner [{ file with license := some (.stated "") }] [.license 0]
#guard lacking owner [{ file with downloaded := none }] [.downloaded 0]
#guard [(2026, 2, 29), (2026, 4, 31), (2026, 13, 1), (2026, 0, 1), (2026, 1, 0), (0, 1, 1), (1900, 2, 29)].all fun (y, m, d) =>
  !(Day.mk y m d).exists_
#guard [(2024, 2, 29), (2000, 2, 29), (2026, 12, 31), (2026, 4, 30)].all fun (y, m, d) => (Day.mk y m d).exists_
/-- All that is lacking is said at once, for every file. -/
def bare : SourceFile := ⟨"", "", none, none⟩
#guard lacking "" [file, bare] [.owner, .origin 1, .checksum 1, .license 1, .downloaded 1]
def withLayout (layout : Layout) : Description := ⟨owner, [file], layout⟩
#guard (withLayout { layout with key := [] }).lacks = [.key]
#guard (withLayout { layout with key := ["month"] }).lacks = [.key]
#guard (withLayout { layout with columns := [⟨"day", .wholeNumber, none, ""⟩] }).lacks = [.unit "day", .meaning "day"]
#guard (withLayout { layout with columns := [⟨"day", .text, some .none, "a name"⟩] }).lacks = []
#guard (withLayout { layout with columns := [] }).lacks = [.anyColumn, .key]

/-! ## The file is not right -/

#guard is (came (three.accept sum owner [file] ["another file"])) (.error .otherFiles)
#guard is (came (three.accept sum owner [file] [])) (.error .otherFiles)
#guard refused (text.replace "200" "-200") (.unreadable (.cell 4 "-200"))
#guard refused (text.replace "200" "many") (.unreadable (.cell 4 "many"))
#guard refused (text.replace "count" "counts") (.unreadable (.noColumn "count"))
#guard refused (text.replace "2, 200" "1, 200") (.twice [1])
#guard refused (text.replace "2, 200\n" "") (.leftOut [2])
#guard refused (text ++ "50, 1\n") (.notExpected [50])
-- An empty place, and nobody has said why.
#guard refused (text.replace "200" "") (.unreadable (.cell 4 ""))
-- The columns in another order.
#guard is (readDays "count,day\n200,2\n") (.ok [⟨2, 200⟩])

/-! ## From the log to an analysis -/

abbrev Q := Analysis String
def entry : MayBeUsed := ⟨⟨owner, [file], layout⟩, ⟨⟨daysId, 1⟩, 1⟩, "a program"⟩
/-- A log in which `n` versions of the table were let be used. -/
def logOf (n : Nat) (entry := entry) : Log MayBeUsed :=
  ⟨⟨"first"⟩, (List.range n).map fun i => { stream := daysId.stream, version := i + 1, position := i + 1, command := .given ⟨"ada"⟩ s!"{i}", request := "", time := ⟨0⟩, event := entry }⟩
def ask (log : Log MayBeUsed) (data : DataRef) : Except RunRefusal (List (RunEvent Q String String)) :=
  Run.decide log.usable (.request ⟨data, "compute"⟩) .absent

#guard is (ask (logOf 1) ⟨daysId, 1⟩) (.ok [RunEvent.requested ⟨⟨daysId, 1⟩, "compute"⟩])
-- An older version stays usable.
#guard is (ask (logOf 2) ⟨daysId, 1⟩) (.ok [RunEvent.requested ⟨⟨daysId, 1⟩, "compute"⟩])
#guard is (ask (logOf 1) ⟨daysId, 2⟩) (.error (.dataNotUsable [⟨daysId, 2⟩]))
#guard is (ask (logOf 1) ⟨otherId, 1⟩) (.error (.dataNotUsable [⟨otherId, 1⟩]))
-- Written straight into the log, without its owner: not usable.
def ownerless : MayBeUsed := { entry with description := { entry.description with owner := "" } }
#guard (logOf 1 ownerless).usable = []
#guard is (ask (logOf 0) ⟨daysId, 1⟩) (.error (.dataNotUsable [⟨daysId, 1⟩]))

/-- The table of the newest version once more is no new version, the next table is one, and any
other is refused: one that an older version has, and one with a number left out. -/
def set? := three.accept sum owner [file] [text]
def allowed (table many : Nat) : Except AllowRefusal Nat :=
  match set? with
  | .ok set => ((Allow.decider three).decide ⟨daysId, set, ⟨⟨daysId, table⟩, 1⟩, "a program"⟩ many).map (·.length)
  | .error _ => .ok 99
#guard is (allowed 1 0) (.ok 1)
#guard is (allowed 1 1) (.ok 0)
#guard is (allowed 2 1) (.ok 1)
#guard is (allowed 1 2) (.error .otherTable)
#guard is (allowed 3 1) (.error .otherTable)
#guard is (allowed 0 0) (.error .otherTable)
#guard (⟨⟨"days-1"⟩, 2⟩ : DataRef).tableName = "days-1-2"

/-- The result carries the name of its data. -/
def plan : Plan Q Nat Nat (Drawn String) String :=
  .forAnalysis 2 (fun _ => true) "too slow" (fun _ rows => .ok rows) (fun _ table => s!"{table}")
#guard (plan.attempt ⟨"r1"⟩ ⟨⟨daysId, 1⟩, "compute"⟩ (.made 7) []).2 = .made ⟨⟨daysId, 1⟩, "7"⟩

/-! ## Papers -/

def project : Project := ⟨"PRJNA698642"⟩
def entry_ (asked : String) (came : LookedUp) : PaperEntry := ⟨project, asked, ⟨2026, 12, 24⟩, came⟩
def link (doi : String) (how : How) : PaperLink := ⟨⟨doi⟩, how, none⟩
def two := entry_ "Europe PMC" (.found (link "a" .mentioned) [link "b" .mentioned])

#guard papersOf [] project = .neverLooked
#guard papersOf [entry_ "GEO" .noneFound] project = .none
#guard papersOf [entry_ "GEO" (.searchFailed "no connection")] project = .searchFailed
-- One place knows of none, and another could not be asked: that is not "none".
#guard papersOf [entry_ "GEO" .noneFound, entry_ "Europe PMC" (.searchFailed "no connection")] project = .searchFailed
-- Asked again, and answered this time.
#guard papersOf [entry_ "GEO" (.searchFailed "no connection"), entry_ "GEO" .noneFound] project = .none
#guard papersOf [two, entry_ "GEO" (.found (link "b" .named) [])] project
  = .links [link "a" .mentioned, link "b" .mentioned, link "b" .named]
-- Neither an empty nor a failed search later hides what was confirmed or found.
def sure := entry_ "Europe PMC" (.found ⟨⟨"a"⟩, .mentioned, some "a person"⟩ [])
#guard papersOf [sure, entry_ "Europe PMC" .noneFound] project = .links [⟨⟨"a"⟩, .mentioned, some "a person"⟩]
#guard papersOf [two, entry_ "Europe PMC" .noneFound] project = .none
#guard papersOf [two, entry_ "Europe PMC" (.searchFailed "no connection")] project = .links [link "a" .mentioned, link "b" .mentioned]
#guard papersOf [two] ⟨"PRJNA1"⟩ = .neverLooked

end Ironstar.TriedData
