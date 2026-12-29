import Ironstar.Ingestion
import Ironstar.DataTried

/-!
# Bringing in a dataset, tried

With the small table of `DataTried.lean`, for which one or another person answers. That stands for two
programs that read the files in different ways.
-/
namespace Ironstar.TriedIngestion
open TriedData

/-- One thing that is saved, or tried to be. A version is named by its number. -/
inductive Does where
  | request (id data owner program : String)
  | start (id : String)
  | cancel (id : String)
  | fail (id : String)
  | finish (id : String) (version : Nat)
  | bring (id owner : String) (version : Nat)
  /-- Without a request. -/
  | allow (owner : String) (version : Nat)
  deriving DecidableEq, Repr

def described (owner : String) : Description := ⟨owner, [file], layout⟩

def command : Does → Option (RunId × IngestionCommand)
  | .request id data owner program => some (⟨id⟩, .request ⟨⟨data⟩, described owner, program⟩)
  | .start id => some (⟨id⟩, .start)
  | .cancel id => some (⟨id⟩, .askCancel)
  | .fail id => some (⟨id⟩, .finish (.failed .notKept))
  | .finish id version => some (⟨id⟩, .finish (.finished ⟨daysId, version⟩))
  | .bring .. | .allow .. => none

/-- The command that lets a version be used, on the set that `sum` accepts. -/
def allowed (owner : String) (version : Nat) : Option (Allow three) :=
  match three.accept sum owner [file] [text] with
  | .ok set => some ⟨daysId, set, ⟨⟨daysId, version⟩, 1⟩, "a program"⟩
  | .error _ => none

def does (books : Books) (what : Does) : Books :=
  match what, command what with
  | _, some (id, command) => books.give id command
  | .bring id owner version, _ => ((allowed owner version).map (books.bring ⟨id⟩)).getD books
  | .allow owner version, _ => ((allowed owner version).map (books.allow ·)).getD books
  | _, _ => books

def after (all : List Does) : Books := all.foldl does .empty
def ends (all : List Does) (id : String) : Ingestion := (after all).request ⟨id⟩
def versions (all : List Does) : List (Nat × String) :=
  (after all).versions.map fun v => (v.name.version, v.entry.description.owner)
def settled (all : List Does) (program : String) : Option Nat :=
  ((after all).settled daysId program).map (·.version)

def asked : List Does := [.request "r1" "days" "ada" "P1", .start "r1"]
def finished (version : Nat) : Ingestion := .ended (.finished ⟨daysId, version⟩)

-- The version and the end come together, and what is done again after that changes nothing.
#guard versions (asked ++ [.bring "r1" "ada" 1]) = [(1, "ada")] ∧ ends (asked ++ [.bring "r1" "ada" 1]) "r1" = finished 1
#guard after (asked ++ [.bring "r1" "ada" 1, .bring "r1" "ada" 1, .bring "r1" "ada" 2, .fail "r1"]) = after (asked ++ [.bring "r1" "ada" 1])
-- A request that has ended, or has not begun, adds no version.
#guard versions (asked ++ [.fail "r1", .bring "r1" "ada" 1]) = []
#guard versions [.request "r1" "days" "ada" "P1", .bring "r1" "ada" 1] = []
#guard versions [.bring "r1" "ada" 1] = []
-- What was read is not what was asked for: neither is saved.
#guard after (asked ++ [.bring "r1" "bob" 1]) = after asked
#guard after (asked ++ [.allow "bob" 1, .finish "r1" 1]) = after (asked ++ [.allow "bob" 1])
#guard after (asked ++ [.finish "r1" 1]) = after asked
-- Another version has come since the table was looked at.
#guard after (asked ++ [.allow "ada" 1, .allow "bob" 2, .bring "r1" "ada" 1]) = after (asked ++ [.allow "ada" 1, .allow "bob" 2])
-- The newest version is what was asked for already.
#guard versions (asked ++ [.allow "ada" 1, .bring "r1" "ada" 1]) = [(1, "ada")] ∧
  ends (asked ++ [.allow "ada" 1, .bring "r1" "ada" 1]) "r1" = finished 1
-- One at a time for each dataset, and the next when it has ended.
#guard is (Ingestion.decide (after asked) (.request ⟨daysId, described "bob", "P2"⟩) .absent) (.error (.another ⟨"r1"⟩))
#guard ends (asked ++ [.request "r2" "days" "bob" "P2"]) "r2" = .absent
#guard ends (asked ++ [.request "r2" "other days" "bob" "P2"]) "r2" ≠ .absent
#guard ends (asked ++ [.fail "r1", .request "r2" "days" "bob" "P2"]) "r2" ≠ .absent
-- A version of another dataset does not count, though it is described in the same way.
#guard ends [.request "r1" "other days" "ada" "P1", .start "r1", .allow "ada" 1, .finish "r1" 1] "r1"
  = .running ⟨otherId, described "ada", "P1"⟩ false

/-! What a program asks for at its start: another one was here, and the first one comes back. -/

def both : List Does := asked ++ [.bring "r1" "ada" 1, .request "r2" "days" "bob" "P2", .start "r2", .bring "r2" "bob" 2]
#guard settled [] "P1" = none
#guard settled (asked ++ [.bring "r1" "ada" 1]) "P1" = some 1 ∧ settled (asked ++ [.bring "r1" "ada" 1]) "P2" = none
#guard settled both "P1" = none ∧ settled both "P2" = some 2
#guard settled (asked ++ [.fail "r1"]) "P1" = none
#guard settled [.allow "ada" 1] "P1" = none

#guard NotIngested.again .notKept
#guard [NotIngested.refused "twice", .otherProgram, .brokenOff].all (!·.again)

end Ironstar.TriedIngestion
