import Ironstar.Path
import Ironstar.Pelts
import Ironstar.Papers

/-!
# Data sets, tried

On three years written like the first file. The two real files are tried by the program
`cases`, because their numbers are not kept here.
-/
namespace Ironstar.TriedData
open Ironstar.Pelts

def text := "# a remark\nYear, Lynx, Hare\n1901, 6.1, 47.2\n1902, 9.8, 70.2\n1903, 35.2, 77.4\n"
def three : Shape PeltYear Nat := shape 1901 1903 (readNamed [])
def file := years21File
/-- Stands for SHA-256: this text has the checksum of the file, others another one. The
program `cases` computes the real one. -/
def sum (text : String) : String := if text.startsWith "# a remark" then file.checksum else "0"

/-- What comes of it, without the proofs. -/
def came {shape : Shape PeltYear Nat} : Except (Refused Nat) (DataSet shape) → Except (Refused Nat) (List PeltYear)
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
  (.ok [⟨1901, .value ⟨47200⟩, .value ⟨6100⟩⟩, ⟨1902, .value ⟨70200⟩, .value ⟨9800⟩⟩, ⟨1903, .value ⟨77400⟩, .value ⟨35200⟩⟩])

/-! ## A fact is lacking -/

#guard lacking "" [file] [.owner]
#guard lacking "  " [file] [.owner]
#guard lacking owner [] [.anyFile]
#guard lacking owner [{ file with origin := "" }] [.origin 0]
#guard lacking owner [{ file with checksum := "66d3" }] [.checksum 0]
#guard lacking owner [{ file with licence := none }] [.licence 0]
#guard lacking owner [{ file with licence := some (.stated "") }] [.licence 0]
#guard lacking owner [{ file with downloaded := none }] [.downloaded 0]
#guard [(2026, 2, 29), (2026, 4, 31), (2026, 13, 1), (2026, 0, 1), (2026, 1, 0), (0, 1, 1), (1900, 2, 29)].all fun (y, m, d) =>
  !(Day.mk y m d).exists_
#guard [(2024, 2, 29), (2000, 2, 29), (2026, 12, 31), (2026, 4, 30)].all fun (y, m, d) => (Day.mk y m d).exists_
/-- All that is lacking is said at once, for every file. -/
def bare : SourceFile := ⟨"", "", none, none⟩
#guard lacking "" [file, bare] [.owner, .origin 1, .checksum 1, .licence 1, .downloaded 1]
def withLayout (layout : Layout) : Description := ⟨owner, [file], layout⟩
#guard (withLayout { layout with key := [] }).lacks = [.key]
#guard (withLayout { layout with key := ["month"] }).lacks = [.key]
#guard (withLayout { layout with columns := [⟨"year", .wholeNumber, none, ""⟩] }).lacks = [.unit "year", .meaning "year"]
#guard (withLayout { layout with columns := [⟨"year", .text, some .none, "a name"⟩] }).lacks = []
#guard (withLayout { layout with columns := [] }).lacks = [.anyColumn, .key]

/-! ## The file is not right -/

#guard is (came (three.accept sum owner [file] ["another file"])) (.error .otherFiles)
#guard is (came (three.accept sum owner [file] [])) (.error .otherFiles)
#guard refused (text.replace "70.2" "-70.2") (.unreadable (.cell 4 "-70.2"))
#guard refused (text.replace "70.2" "many") (.unreadable (.cell 4 "many"))
#guard refused (text.replace "Hare" "Hares") (.unreadable (.noColumn "Hare"))
#guard refused (text.replace "1902" "1901") (.twice [1901])
#guard refused (text.replace "1902, 9.8, 70.2\n" "") (.leftOut [1902])
#guard refused (text ++ "1950, 1.0, 1.0\n") (.notExpected [1950])
-- An empty place, and nobody has said why. Said, it is a value with a reason.
#guard refused (text.replace "70.2" "") (.unreadable (.cell 4 ""))
#guard (readCell [("", .notRecorded), ("?", .illegible)] "", readCell [("", .notRecorded), ("?", .illegible)] "?")
  = (some (.missing .notRecorded), some (.missing .illegible))
-- The other file's way of writing.
#guard is (readSpaced [] "1902 4.73 14.86 \n") (.ok [⟨1902, .value ⟨4730⟩, .value ⟨14860⟩⟩])

/-! ## From the log to an analysis -/

abbrev Q := Analysis String
def entry : MayBeUsed := ⟨⟨owner, [file], layout⟩, 1⟩
/-- A log in which `n` versions of the 21 years were let be used. -/
def logOf (n : Nat) (entry := entry) : Log MayBeUsed :=
  ⟨⟨"first"⟩, (List.range n).map fun i => { stream := years21Id.stream, version := i + 1, position := i + 1, command := .given ⟨"ada"⟩ s!"{i}", time := ⟨0⟩, event := entry }⟩
def ask (log : Log MayBeUsed) (data : DataRef) : Except RunRefusal (List (RunEvent Q String String)) :=
  Run.decide log.usable (.request ⟨data, "fit"⟩) .absent

#guard is (ask (logOf 1) ⟨years21Id, 1⟩) (.ok [RunEvent.requested ⟨⟨years21Id, 1⟩, "fit"⟩])
-- An older version stays usable.
#guard is (ask (logOf 2) ⟨years21Id, 1⟩) (.ok [RunEvent.requested ⟨⟨years21Id, 1⟩, "fit"⟩])
#guard is (ask (logOf 1) ⟨years21Id, 2⟩) (.error (.dataNotUsable [⟨years21Id, 2⟩]))
#guard is (ask (logOf 1) ⟨years91Id, 1⟩) (.error (.dataNotUsable [⟨years91Id, 1⟩]))
-- Written straight into the log, without its owner: not usable.
def ownerless : MayBeUsed := { entry with description := { entry.description with owner := "" } }
#guard (logOf 1 ownerless).usable = []
#guard is (ask (logOf 0) ⟨years21Id, 1⟩) (.error (.dataNotUsable [⟨years21Id, 1⟩]))

/-- Allowed once more, the same is no new version; with another table it is one. -/
def set? := three.accept sum owner [file] [text]
def allowed (table : Nat) (newest : Option MayBeUsed) : Option Nat :=
  match set? with
  | .ok set => match (Allow.decider three).decide ⟨set, table⟩ newest with
    | .ok events => some events.length
  | .error _ => none
#guard (allowed 1 none, allowed 1 (some entry), allowed 2 (some entry)) = (some 1, some 0, some 1)

/-- The result carries the name of its data. -/
def peltPlan : Plan Q Nat Nat (Drawn String) String :=
  .forAnalysis 2 (fun _ => true) "too slow" (fun _ rows => .ok rows) (fun _ table => s!"{table}")
#guard (peltPlan.attempt ⟨"r1"⟩ ⟨⟨years21Id, 1⟩, "fit"⟩ (.made 7) []).2 = .made ⟨⟨years21Id, 1⟩, "7"⟩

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
