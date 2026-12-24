import Ironstar.Data

/-!
# The hare and lynx pelts

The first two data sets. The numbers stay where they are published, because neither
file states terms for them; here stand the address and the checksum of each.
-/
namespace Ironstar.Pelts

/-- Thousands of pelts, held as single pelts so that nothing is rounded. Never
negative. In Rust a decimal number that is checked once. -/
structure ThousandPelts where
  pelts : Nat
  deriving DecidableEq, Repr

inductive Why where
  | notRecorded | illegible
  deriving DecidableEq, Repr

structure PeltYear where
  year : Nat
  hare : Cell Why ThousandPelts
  lynx : Cell Why ThousandPelts
  deriving DecidableEq, Repr

def layout : Layout where
  columns :=
    [ ⟨"year", .wholeNumber, some (.unit "calendar year"), "the year the pelts are counted for"⟩,
      ⟨"hare", .decimal, some (.unit "thousand pelts"), "pelts of snowshoe hares, Hudson's Bay Company"⟩,
      ⟨"lynx", .decimal, some (.unit "thousand pelts"), "pelts of lynxes, Hudson's Bay Company"⟩ ]
  key := ["year"]

private def digits (text : String) : Bool := !text.isEmpty && text.toList.all (·.isDigit)

/-- `70.2` is 70200 pelts. No sign, at most three places. -/
def ThousandPelts.read (text : String) : Option ThousandPelts :=
  match text.splitOn "." with
  | [whole] => if digits whole then some ⟨whole.toNat! * 1000⟩ else none
  | [whole, part] =>
    if digits whole && digits part && part.length ≤ 3 then
      some ⟨whole.toNat! * 1000 + part.toNat! * 10 ^ (3 - part.length)⟩
    else none
  | _ => none

/-- `marks` says what a text without a number means, such as "?" for illegible. An
empty place without a mark for it is refused: nobody has said why it is empty. -/
def readCell (marks : List (String × Why)) (text : String) : Option (Cell Why ThousandPelts) :=
  match marks.lookup text with
  | some why => some (.missing why)
  | none => (ThousandPelts.read text).map .value

private def row (marks : List (String × Why)) (line : Nat) (year hare lynx : String) :
    Except Unreadable PeltYear := do
  let some y := if digits year then year.toNat? else none | throw (.cell line year)
  let some h := readCell marks hare | throw (.cell line hare)
  let some l := readCell marks lynx | throw (.cell line lynx)
  return ⟨y, h, l⟩

/-- The lines that hold something, with their numbers in the file. -/
private def linesOf (text : String) : List (Nat × String) :=
  ((text.splitOn "\n").zipIdx 1).filterMap fun (line, n) =>
    if filledIn line && !line.startsWith "#" then some (n, line) else none

private def trimmed (text : String) : String := text.trimAscii.toString

/-- Commas, and a line with the names of the columns, in any order. -/
def readNamed (marks : List (String × Why)) (text : String) : Except Unreadable (List PeltYear) :=
  match linesOf text with
  | [] => .error (.noColumn "Year")
  | (_, head) :: body => do
    let names := (head.splitOn ",").map trimmed
    let place (name : String) : Except Unreadable Nat :=
      match names.idxOf? name with
      | some i => .ok i
      | none => .error (.noColumn name)
    let (y, h, l) := (← place "Year", ← place "Hare", ← place "Lynx")
    body.mapM fun (n, line) =>
      let cells := (line.splitOn ",").map trimmed
      if cells.length = names.length then row marks n (cells.getD y "") (cells.getD h "") (cells.getD l "")
      else .error (.cell n line)

/-- Spaces, no names: year, hare, lynx. -/
def readSpaced (marks : List (String × Why)) (text : String) : Except Unreadable (List PeltYear) :=
  (linesOf text).mapM fun (n, line) =>
    match (line.splitOn " ").map trimmed |>.filter (· ≠ "") with
    | [y, h, l] => row marks n y h l
    | _ => .error (.cell n line)

/-- One row for every year from `first` to `last`, from one file. -/
def shape (first last : Nat) (read : String → Except Unreadable (List PeltYear)) : Shape PeltYear Nat where
  layout
  key := (·.year)
  expected := some ((List.range (last + 1)).filter (first ≤ ·))
  read
    | [text] => read text
    | _ => .error (.noColumn "Year")

/-- No value is missing in either file, so no mark is explained. -/
def years21 : Shape PeltYear Nat := shape 1900 1920 (readNamed [])
def years91 : Shape PeltYear Nat := shape 1845 1935 (readSpaced [])

def owner : String := "cameronraysmith"

def years21File : SourceFile where
  origin := "https://github.com/stan-dev/example-models, commit e5b7d9e2e9ecc375805c7e49e4a4d4c1882b5e3b, knitr/lotka-volterra/hudson-bay-lynx-hare.csv"
  checksum := "66d3b24d30221a5654ab48cc461ea1d3f725f8f5719016f702cfb56610b4ee63"
  licence := some .noneStated
  downloaded := some ⟨2026, 12, 24⟩

def years91File : SourceFile where
  origin := "https://github.com/pyro-ppl/datasets, commit 40fb5134e7febf7c9ba82efd9df5b9b4503e9397, LynxHare.txt"
  checksum := "47d957b8eb72d772d87a514e9afc8be03586eb314c49a8ae0a4adcbe58b2164f"
  licence := some .noneStated
  downloaded := some ⟨2026, 12, 24⟩

def years21Id : DataSetId := ⟨"pelts-1900-1920"⟩
def years91Id : DataSetId := ⟨"pelts-1845-1935"⟩

end Ironstar.Pelts
