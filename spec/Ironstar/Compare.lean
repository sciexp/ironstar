import Ironstar.Verdict

/-!
# Comparing two models

Stands beside the verdict and gives it nothing. When a difference is clear is not said
here: no test for it holds yet.
-/
namespace Ironstar

/-- How models are compared. Refining it makes a new version. -/
structure Procedure where
  name : String
  version : Nat
  deriving DecidableEq, Repr

def Procedure.refined (p : Procedure) : Procedure := { p with version := p.version + 1 }

/-- The first model against the second. -/
inductive Compared where
  | ahead
  | behind
  /-- No clear difference, by a procedure that would have noticed one of this size. -/
  | indistinguishable (wouldNotice : Nat)
  deriving DecidableEq, Repr

/-- `none`: not looked at closely enough to say anything. -/
def compared (lead : Lead) (wouldNotice : Option Nat) : Option Compared :=
  match lead with
  | .clearlyBetter => some .ahead
  | .clearlyWorse => some .behind
  | .unclear => wouldNotice.map .indistinguishable
  | .missing => none

/-- What a comparison is remembered with. It keeps the procedure it was made by. -/
structure Comparison (Model Use Data : Type) where
  first : Model
  second : Model
  use : Use
  data : Data
  procedure : Procedure
  result : Compared
  deriving DecidableEq, Repr

/-- What follows when two models cannot be told apart. -/
inductive WayOn where
  /-- For the use of this comparison, and no other. -/
  | bothGoodEnough
  /-- `reason`: why they must differ, known from elsewhere. -/
  | refine (reason : String)
  deriving DecidableEq, Repr

end Ironstar
