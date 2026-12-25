import Ironstar.Layouts

/-!
# The rules for what a file says, tried

The columns are such as collections of single-cell data have in two releases. The ontology,
its codes and the numbers are invented.
-/
namespace Ironstar.KnownTried

def is {A B : Type} [BEq A] [BEq B] : Except A B → Except A B → Bool
  | .ok a, .ok b => a == b
  | .error a, .error b => a == b
  | _, _ => false

/-! ## Words and codes -/

inductive Why where
  | notKnown | notStated | doesNotApply
  deriving DecidableEq

def tissue : NotKnown Why :=
  [("unsure", .notKnown), ("not specified", .notStated), ("", .notStated), ("Not applicable", .doesNotApply)]

#guard is (tissue.read "unsure") (.ok (.missing .notKnown))
#guard is (tissue.read " Unsure ") (.ok (.missing .notKnown))
#guard is (tissue.read "not applicable") (.ok (.missing .doesNotApply))
#guard is (tissue.read "") (.ok (.missing .notStated))
#guard is (tissue.read "\t") (.ok (.missing .notStated))
-- Nobody has said what these mean, so they stay as they are.
#guard is (tissue.read "none") (.ok (.value "none"))
#guard is (tissue.read "Nasal mucosa ") (.ok (.value "Nasal mucosa "))
#guard is (tissue.read "unsure (biopsy)") (.ok (.value "unsure (biopsy)"))
#guard is (NotKnown.read (Why := Why) [] " ") (.error .noReason)

def anatomy : Ontology where
  release := ⟨"Anatomy", "2026-11-05", "66d366d366d366d366d366d366d366d366d366d366d366d366d366d366d366d3"⟩
  codes := ["A:0003244", "A:0002048", "A:0000001"]
  withdrawn := ["A:0000001"]

def label (words : String) (codes : List String) (named : Release := anatomy.release) :
    Except Broken (Cell Why String × List String) :=
  (Label.read tissue named anatomy words codes).map fun l => (l.words, l.codes.map (·.code))

-- The word and the code disagree. Both are kept, and nothing stops.
#guard is (label "unsure" ["A:0003244"]) (.ok (.missing .notKnown, ["A:0003244"]))
#guard is (label "lung" ["A:0002048", "A:0003244"]) (.ok (.value "lung", ["A:0002048", "A:0003244"]))
#guard is (label "lung" []) (.ok (.value "lung", []))
#guard is (label "lung" ["A:0002048", "A:0001973"]) (.error (.noSuchCode "A:0001973"))
#guard is (label "lung" ["a:0002048"]) (.error (.noSuchCode "a:0002048"))
#guard is (label "lung" ["A:0000001"]) (.error (.withdrawnCode "A:0000001"))
-- The description of the column names another release, or another file of the same name.
#guard is (label "lung" [] { anatomy.release with name := "2027-01-01" }) (.error (.otherRelease anatomy.release))
#guard is (label "lung" [] { anatomy.release with checksum := "77" }) (.error (.otherRelease anatomy.release))
-- What the file says is still there when it says that nothing is known.
#guard ((Label.read tissue anatomy.release anatomy " Unsure " []).toOption.map (·.written)) = some " Unsure "
#guard is (label "lung" [""]) (.error (.noSuchCode ""))

/-! ## Counts and estimates -/

def counted (stated : Option Rat) (numbers : List (Nat × Rat)) : Except Broken (List (Nat × Nat)) :=
  (Listed.counts 4 stated numbers).map fun row => row.numbers.map fun (g, c) => (g, c.molecules)
def estimated (stated : Option Rat) (numbers : List (Nat × Rat)) : Except Broken (List (Nat × Rat)) :=
  (Listed.estimates 4 (1/10) stated numbers).map fun row => row.numbers.map fun (g, e) => (g, e.molecules)

#guard is (counted (some 8) [(0, 5), (3, 3)]) (.ok [(0, 5), (3, 3)])
#guard is (counted none [(0, 5), (3, 3)]) (.ok [(0, 5), (3, 3)])
#guard is (counted (some 0) []) (.ok [])
#guard is (counted (some 9) [(0, 5), (3, 3)]) (.error (.otherSum 9 8))
#guard is (counted (some (81/10)) [(0, 5), (3, 3)]) (.error (.otherSum (81/10) 8))
#guard is (counted (some 7) [(0, 5), (3, 3)]) (.error (.otherSum 7 8))
#guard is (counted none [(0, 1/2)]) (.error (.noCount (1/2)))
#guard is (counted none [(0, 5), (1, 0)]) (.error (.noCount 0))
#guard is (counted none [(0, -1)]) (.error (.noCount (-1)))
#guard is (counted none [(4, 1)]) (.error (.noSuchPlace 4))
#guard is (counted none [(1, 1), (1, 2)]) (.error (.outOfOrder 1))
#guard is (counted none [(0, 1), (2, 1), (1, 2)]) (.error (.outOfOrder 1))

#guard is (estimated (some (27/10)) [(0, 5/2), (1, 0), (3, 1/4)]) (.ok [(0, 5/2), (1, 0), (3, 1/4)])
#guard is (estimated (some 3) [(0, 5/2), (3, 1/4)]) (.error (.otherSum 3 (11/4)))
#guard is (estimated none [(0, -1/4)]) (.error (.noEstimate (-1/4)))

-- What is not listed was counted 0 times.
#guard match Listed.counts 4 none [(0, 5), (3, 3)] with
  | .ok row => [row.count 0, row.count 1, row.count 3] = [5, 0, 3]
  | .error _ => false

/-! ## Two layouts -/

def sums (name : String) (kind : Kind) : Column := ⟨name, kind, some (.unit "molecules"), "molecules in this cell"⟩
def barcode : Column := ⟨"barcode", .text, some .none, "the sequence that marks the cell"⟩
def cellType (r : Release) : Column := ⟨"cell_type", .code r, some .none, "type of the cell"⟩
def cells2025 : Layout := ⟨1, [barcode, sums "umi_count" .count], ["barcode"]⟩
def cells2026 : Layout :=
  ⟨2, [cellType anatomy.release, barcode, sums "umi_count_Unique" .count, sums "umi_count_EM" .estimate], ["barcode"]⟩
def rule : Conversion := ⟨1, 2,
  [ .renamed "umi_count" "umi_count_Unique",
    .added (sums "umi_count_EM" .estimate) "the older release has no estimates",
    .added (cellType anatomy.release) "the older release gives none" ]⟩

def old : Table Nat := ⟨cells2025, [[("barcode", .value 1), ("umi_count", .value 12)], [("barcode", .value 2), ("umi_count", .value 7)]]⟩
def missing (name why : String) : String × Cell String Nat := (name, .missing why)

#guard (old.renew [rule] cells2026) = ⟨cells2026,
  [12, 7].zipIdx.map fun (n, i) => [("barcode", .value (i + 1)), ("umi_count_Unique", .value n),
    missing "umi_count_EM" "the older release has no estimates", missing "cell_type" "the older release gives none"]⟩
-- No rule, a rule for other columns, one that forgets a column, and one that says nothing of why.
#guard old.renew [] cells2026 = old
#guard ({ old with layout := { cells2025 with columns := [barcode, sums "umis" .count] } }.renew [rule] cells2026).layout.version = 1
#guard old.renew [{ rule with changes := rule.changes.take 2 }] cells2026 = old
#guard old.renew [{ rule with changes := rule.changes.take 2 ++ [.added (cellType anatomy.release) " "] }] cells2026 = old
#guard old.renew [{ rule with new := 3 }] cells2026 = old
#guard old.renew [{ rule with changes := .leftOut "umi_count" :: rule.changes.drop 1 }] cells2026 = old
#guard (old.renew [rule] cells2026).renew [rule] cells2026 = old.renew [rule] cells2026
-- An estimate does not become a count by getting its name.
#guard !rule.leads cells2025 { cells2026 with columns := cells2026.columns.map fun c => { c with kind := if c.kind = .count then .estimate else c.kind } }
-- The key goes with its column, and cannot be left out.
#guard Conversion.leads ⟨2, 3, [.renamed "barcode" "cell"]⟩ cells2026
  ⟨3, cells2026.columns.map fun c => if c = barcode then { c with name := "cell" } else c, ["cell"]⟩
#guard !Conversion.leads ⟨1, 2, [.leftOut "barcode"]⟩ cells2025 ⟨2, [sums "umi_count" .count], ["barcode"]⟩
#guard Conversion.leads ⟨1, 2, [.leftOut "umi_count"]⟩ cells2025 ⟨2, [barcode], ["barcode"]⟩
#guard !Conversion.leads ⟨2, 1, []⟩ { cells2025 with version := 2 } cells2025

/-! ## What is said about a column of codes -/

#guard (cellType anatomy.release).lacks = []
#guard (cellType { anatomy.release with name := "" }).lacks = [.release "cell_type"]
#guard (cellType { anatomy.release with checksum := "b25b" }).lacks = [.release "cell_type"]
#guard (cellType { anatomy.release with ontology := " " }).lacks = [.release "cell_type"]

end Ironstar.KnownTried
