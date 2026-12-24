import Ironstar.Verdict
import Ironstar.Path
import Ironstar.Compare

/-!
# Cases of the verdict

The first part says what must come out. The second holds the cases in which the text was
first unclear, as they were decided.
-/
namespace Ironstar.TriedVerdict

inductive Rival where
  | processNoise | capacity | heavyTails
  deriving DecidableEq

/-- Notices process noise and a capacity, and heavy tails so often. -/
def check (result : Result) (tails : Option Nat) : MisfitCheck Rival :=
  ⟨result, fun | .heavyTails => tails | _ => some 900⟩

def soundFit : Fit := .numpyro .passed .passed .passed .passed
def good : Findings Rival :=
  { prior := [.passed], fit := soundFit, misfit := [check .passed (some 770)], falseAlarms := some 50
    determines := [some ⟨90, 210⟩, some ⟨100, 240⟩]
    rivals := [.processNoise, .capacity, .heavyTails], controls := [.clearlyBetter, .clearlyBetter] }

example : good.replies.row = .noneOfThese := by decide
example : { good with prior := [.passed, .failed] }.replies.row = .noSense := by decide
example : { good with fit := .numpyro .passed .passed .passed .missing }.replies.row = .notSound := by decide
example : { good with fit := .bayesflow .passed .failed }.replies.row = .notSound := by decide
/-- A misfit, while other results are missing. -/
example : { good with misfit := [check .failed (some 770)], determines := [none], controls := [] }.replies.row
    = .misfit := by decide
example : { good with controls := [.clearlyBetter, .clearlyWorse], determines := [none] }.replies.row
    = .worseThanControl := by decide
example : { good with controls := [.clearlyBetter, .missing] }.replies.row = .resultMissing := by decide
/-- Nothing that applies, or nothing at all: the question is open. -/
example : { good with prior := [.notApplicable] }.replies.row = .resultMissing := by decide
example : { good with determines := [] }.replies.row = .resultMissing := by decide
example : { good with determines := [some ⟨90, 210⟩, some ⟨240, 240⟩] }.replies.row = .notDetermined := by decide
/-- Fifteen in a hundred, as on 17 years; and just half. -/
example : { good with misfit := [check .passed (some 150)] }.replies.row = .rivalUnnoticed := by decide
example : { good with misfit := [check .passed (some 499)] }.replies.row = .rivalUnnoticed := by decide
example : { good with misfit := [check .passed (some 500)] }.replies.row = .noneOfThese := by decide
example : { good with controls := [.clearlyBetter, .unclear] }.replies.row = .notClearlyBetter := by decide

/-- The two planted faults: a broken program, and a wrong model. -/
example : judge id { good with fit := .numpyro .passed .passed .passed .failed, misfit := [check .failed none] }
    = .lookAtTheComputation .notSound := by decide
example : judge id { good with misfit := [check .failed none] } = .revise .misfit := by decide

/-- The verdict in its place on the path: a request, one attempt, and the end. The
verdict names the data it judges. -/
def seventeenYears : DataRef := ⟨⟨"pelts-1900-1920"⟩, 1⟩
def plan : Plan (Analysis String) (Findings Rival) (Findings Rival) (Drawn (Verdict Row)) String :=
  .forAnalysis 0 (fun _ => false) "too slow" (fun _ rows => .ok rows) (fun _ table => judge id table)
def asked : Run (Analysis String) (Drawn (Verdict Row)) String × Carried (Drawn (Verdict Row)) String :=
  (.waiting ⟨seventeenYears, "predict"⟩ false, .fresh)
example : ([.carried .timedOut, .carried (.made good), .carried .timedOut].foldl plan.happen asked).1
    = .ended (.finished ⟨seventeenYears, .keep⟩) := by decide

/-! ## Where the text was unclear -/

/-- 1. The page calls NumPyro's fit of the 73 years sound, and says that two fits of one
model must agree. They do not. The fault is BayesFlow's, and NumPyro's fit stands. -/
example : { good with misfit := [check .failed none] }.replies.sound = .yes
    ∧ (Fit.bayesflow .passed .failed).sound = .no := by decide

/-- 2. The 17 years as they were when the page was accepted: no comparison with the
autoregression, and nobody had asked whether the data determine the prediction. The page
said "the data do not decide", the table "look at the computation". -/
def seventeen : Findings Rival :=
  { good with misfit := [check .passed (some 150)], determines := [none], controls := [.unclear, .missing] }
example : judge id seventeen = .lookAtTheComputation .resultMissing := by decide
/-- With both done, the page's answer comes out, whichever way the controls end. -/
example : judge id { seventeen with determines := good.determines, controls := [.unclear, .unclear] }
    = .theDataDoNotDecide .rivalUnnoticed .rivalUnnoticed := by decide
example : judge id { seventeen with determines := good.determines, controls := [.clearlyBetter, .clearlyBetter] }
    = .theDataDoNotDecide .rivalUnnoticed .rivalUnnoticed := by decide

/-- 3. Checks that alarm too easily are not heard, whatever they say, and neither are
checks of which nobody knows how easily they alarm. -/
example : { good with falseAlarms := some 350, misfit := [check .failed (some 770)] }.replies.row = .resultMissing := by decide
example : { good with falseAlarms := some 51 }.replies.row = .resultMissing := by decide
example : { good with falseAlarms := none }.replies.row = .resultMissing := by decide

/-- 4. Only a "revise" that needs a fit, and "keep", wait for a person. -/
example : Row.all.filter (·.standing = .proposed) = [.misfit, .worseThanControl, .noneOfThese] := by decide

/-- 5. Without any other model named, or without a control, the question is open: the
text says so of checks only. -/
example : { good with rivals := [] }.replies.row = .resultMissing := by decide
example : { good with controls := [] }.replies.row = .resultMissing := by decide

/-- 6. For a single series there is no test yet for "clearly" that holds, so against the
controls it is always unclear. Then nothing is kept, however good the rest. -/
example : { good with controls := [.unclear, .unclear] }.replies.row = .notClearlyBetter := by decide

/-! ## Two models -/

example : compared .unclear (some 200) = some (.indistinguishable 200) := by decide
/-- Without the size it would have noticed, "no difference seen" says nothing. -/
example : compared .unclear none = none := by decide
example : compared .clearlyWorse none = some .behind := by decide

end Ironstar.TriedVerdict
