/-!
# What a file says, and what is known of it

Rules for one place in a table. A file says "unsure" where nothing is known, gives a code
that no longer exists, or writes an estimate where one expects a count. Whoever reads the
file finds that out here, once, and what comes out can no longer be mistaken.

Four things are left to those who know the data: the list of words for "not known", the
release of the ontology, the numbers that are counts, and what changed between two layouts.
-/
namespace Ironstar

/-- One value of a table, or the reason why there is none. -/
inductive Cell (Why Value : Type) where
  | value (value : Value)
  | missing (why : Why)
  deriving DecidableEq, Repr

/-- One release of an ontology, by the checksum of its file. The same code can be there in
one release and withdrawn in the next. -/
structure Release where
  ontology : String
  name : String
  checksum : String
  deriving DecidableEq, Repr

/-- Which rule a place in a file breaks. -/
inductive Broken where
  /-- The place is empty, and the list does not say what that means. -/
  | noReason
  /-- The codes would be looked up in another release than the column names. -/
  | otherRelease (release : Release)
  | noSuchCode (code : String)
  /-- It was in the ontology once. Its release says that it is no longer to be used. -/
  | withdrawnCode (code : String)
  /-- A fraction, a negative number, or a 0 that is listed. -/
  | noCount (number : Rat)
  | noEstimate (number : Rat)
  | noSuchPlace (place : Nat)
  /-- Named a second time, or not in order. -/
  | outOfOrder (place : Nat)
  | otherSum (stated added : Rat)
  deriving DecidableEq, Repr

/-! ## Words -/

/-- Small and capital letters, and blanks around it, make no other word of it. -/
def plain (text : String) : String := text.trimAscii.toString.toLower

/-- What is written in a column where nothing is known, and why nothing is. Each column needs
its own list: "none" says one thing of a disease and another of a treatment. Whoever reads the
column brings it. Whether anybody has thought of one is not checked: with an empty list every
word stays as it is, and only an empty place is refused. -/
abbrev NotKnown (Why : Type) := List (String × Why)

/-- A word that is not on the list stays as the file has it. An empty place is no word. -/
def NotKnown.read {Why : Type} (list : NotKnown Why) (text : String) : Except Broken (Cell Why String) :=
  match list.find? fun (word, _) => plain word = plain text with
  | some (_, why) => .ok (.missing why)
  | none => if (plain text).isEmpty then .error .noReason else .ok (.value text)

/-! ## Codes -/

structure Ontology where
  release : Release
  codes : List String
  withdrawn : List String

/-- A code that was looked up. That it is there does not say that it is the right one. -/
structure Found (ontology : Ontology) where
  code : String
  isThere : code ∈ ontology.codes
  isUsed : code ∉ ontology.withdrawn
  deriving DecidableEq, Repr

def Ontology.find (ontology : Ontology) (code : String) : Except Broken (Found ontology) :=
  if isUsed : code ∉ ontology.withdrawn then
    if isThere : code ∈ ontology.codes then .ok ⟨code, isThere, isUsed⟩ else .error (.noSuchCode code)
  else .error (.withdrawnCode code)

/-- What stands in the file, what that says, and the codes beside it, of which there can be
several. They may disagree: "unsure" can stand beside a code. Everything is kept. -/
structure Label (Why : Type) (ontology : Ontology) where
  written : String
  words : Cell Why String
  codes : List (Found ontology)
  deriving DecidableEq, Repr

/-- `named` is the release that the description of the column names (`Kind.code`). -/
def Label.read {Why : Type} (list : NotKnown Why) (named : Release) (ontology : Ontology) (written : String)
    (codes : List String) : Except Broken (Label Why ontology) := do
  if ontology.release ≠ named then .error (.otherRelease ontology.release)
  return ⟨written, ← list.read written, ← codes.mapM ontology.find⟩

/-! ## Counts and estimates -/

/-- Molecules that were counted. A 0 is not listed, so none is here. -/
structure Count where
  molecules : Nat
  some_ : 0 < molecules
  deriving DecidableEq, Repr

def Count.read (number : Rat) : Except Broken Count :=
  if h : number.den = 1 ∧ 0 < number.num.toNat then .ok ⟨number.num.toNat, h.2⟩ else .error (.noCount number)

/-- A share of molecules that fit several genes. It can be a fraction, and 0 can be the
estimate. It is another type than `Count`, so nobody adds it to counts by mistake. -/
structure Estimate where
  molecules : Rat
  notNegative : 0 ≤ molecules
  deriving DecidableEq, Repr

def Estimate.read (number : Rat) : Except Broken Estimate :=
  if h : 0 ≤ number then .ok ⟨number, h⟩ else .error (.noEstimate number)

/-- The first of two neighbours that are not in order. -/
def firstOutOfOrder : List Nat → Option Nat
  | a :: b :: rest => if a < b then firstOutOfOrder (b :: rest) else some b
  | _ => none

/-- The numbers of one row, a cell for example, of which only some places are listed, such
as its genes. `width` is how many places there are. -/
structure Listed (Number : Type) (width : Nat) where
  numbers : List (Nat × Number)
  each : ∀ n ∈ numbers, n.1 < width
  inOrder : firstOutOfOrder (numbers.map (·.1)) = none

/-- `stated` is the sum that the file gives, `off` how far it may be from ours. -/
def Listed.read {Number : Type} (number : Rat → Except Broken Number) (width : Nat) (off : Rat) (stated : Option Rat)
    (numbers : List (Nat × Rat)) : Except Broken (Listed Number width) := do
  let read ← numbers.mapM fun (place, n) => return (place, ← number n)
  if each : ∀ n ∈ read, n.1 < width then
    match inOrder : firstOutOfOrder (read.map (·.1)) with
    | some place => .error (.outOfOrder place)
    | none =>
      let added := (numbers.map (·.2)).foldl (· + ·) 0
      match stated with
      | some sum => if (sum - added).abs ≤ off then .ok ⟨read, each, inOrder⟩ else .error (.otherSum sum added)
      | none => .ok ⟨read, each, inOrder⟩
  else .error (.noSuchPlace (((read.map (·.1)).find? (width ≤ ·)).getD width))

/-- Counts add up exactly. -/
def Listed.counts (width : Nat) (stated : Option Rat) (numbers : List (Nat × Rat)) :
    Except Broken (Listed Count width) := read Count.read width 0 stated numbers

/-- A file rounds each estimate and their sum, so `off` is more than 0. -/
def Listed.estimates (width : Nat) (off : Rat) (stated : Option Rat) (numbers : List (Nat × Rat)) :
    Except Broken (Listed Estimate width) := read Estimate.read width off stated numbers

/-- What is not listed was counted 0 times. That is a result and not a missing value. -/
def Listed.count {width : Nat} (row : Listed Count width) (place : Fin width) : Nat :=
  ((row.numbers.lookup place.val).map (·.molecules)).getD 0

end Ironstar
