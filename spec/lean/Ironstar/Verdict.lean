/-!
# The verdict

Judges one model, with the whole distribution of its parameters as one program found
it, for one use. The findings are reduced to one reply for each question, and the first
row of the table that fits these replies decides.

"Keep" means good enough for this use, never "true".

Comparing several models is another function. It stands beside this one and gives it
nothing.
-/
namespace Ironstar

/-! ## What was found -/

inductive Result where
  | passed | failed | missing | notApplicable
  deriving DecidableEq, Repr

/-- What must be shown before a fit counts, for each program that can make one. The
fields are fixed, so none can be left out unnoticed. -/
inductive Fit where
  /-- Samples with the exact probability of the data. -/
  | numpyro (chainsAgree enoughDraws noStepWrong calibrated : Result)
  /-- Learned from simulations. `agrees` is agreement on these very data, with the exact
  probability or with NumPyro. -/
  | bayesflow (calibrated agrees : Result)
  deriving DecidableEq, Repr

/-- One check of whether the model misses something. Rates here are of 1000 simulated
series as long as this one, each fitted again; `none` is a rate not computed. -/
structure MisfitCheck (Rival : Type) where
  result : Result
  /-- How often it would notice this other model. -/
  notices : Rival → Option Nat

/-- Against one control, at predicting the quantity of the use. -/
inductive Lead where
  | clearlyBetter | clearlyWorse | unclear | missing
  deriving DecidableEq, Repr

/-- A quantity to be predicted: how uncertain it is because of the parameters, and the
error of one observation of it, both in the same small unit. -/
structure Precision where
  spread : Nat
  error : Nat
  deriving DecidableEq, Repr

structure Findings (Rival : Type) where
  /-- Do model and prior make sense before any data? -/
  prior : List Result
  fit : Fit
  misfit : List (MisfitCheck Rival)
  /-- How often at least one of these checks fails though the model is true. -/
  falseAlarms : Option Nat
  /-- Can these data determine the quantities of the use? `none`: nobody has looked. -/
  determines : List (Option Precision)
  /-- The named other models. -/
  rivals : List Rival
  /-- One for each control. -/
  controls : List Lead

/-! ## One reply for each question -/

inductive Reply where
  | yes | no | unknown
  deriving DecidableEq, Repr

/-- One "no" decides. Otherwise something unknown leaves the question open, and so does
an empty list. -/
def together (replies : List Reply) : Reply :=
  if .no ∈ replies then .no
  else if .unknown ∈ replies ∨ replies = [] then .unknown
  else .yes

/-- What does not apply says nothing. -/
def Result.reply : Result → Option Reply
  | .passed => some .yes
  | .failed => some .no
  | .missing => some .unknown
  | .notApplicable => none

def question (results : List Result) : Reply := together (results.filterMap Result.reply)

/-- All of the list must be there and passed. Here "not applicable" is not enough. -/
def Fit.sound (fit : Fit) : Reply :=
  let needed := match fit with
    | .numpyro chains draws steps calibrated => [chains, draws, steps, calibrated]
    | .bayesflow calibrated agrees => [calibrated, agrees]
  if needed.all (· = .passed) then .yes else if .failed ∈ needed then .no else .unknown

/-- Do the checks of the misfit, all together, spare a true model often enough to be
heard? At most 5 in 100. -/
def careful (falseAlarms : Option Nat) : Bool := falseAlarms.any (· ≤ 50)

def Precision.determined : Option Precision → Reply
  | none => .unknown
  | some p => if p.spread < p.error then .yes else .no

/-- Would this other model have been noticed? Yes, if one check that passed here notices
it in at least half of simulated series. -/
def noticed {Rival : Type} (checks : List (MisfitCheck Rival)) (rival : Rival) : Reply :=
  let rates := (checks.filter (·.result = .passed)).map (·.notices rival)
  if rates.any (·.any (500 ≤ ·)) then .yes else if none ∈ rates then .unknown else .no

/-- Clearly worse than one control is worse; better means clearly better than each. -/
def against (controls : List Lead) : Lead :=
  if .clearlyWorse ∈ controls then .clearlyWorse
  else if .missing ∈ controls ∨ controls = [] then .missing
  else if .unclear ∈ controls then .unclear
  else .clearlyBetter

structure Replies where
  sense : Reply
  sound : Reply
  /-- Does the model describe the data, as far as the checks see? -/
  describes : Reply
  determined : Reply
  rivalsNoticed : Reply
  lead : Lead
  deriving DecidableEq, Repr

def Findings.replies {Rival : Type} (f : Findings Rival) : Replies where
  sense := question f.prior
  sound := f.fit.sound
  describes := if careful f.falseAlarms then question (f.misfit.map (·.result)) else .unknown
  determined := together (f.determines.map Precision.determined)
  rivalsNoticed := together (f.rivals.map (noticed f.misfit))
  lead := against f.controls

/-! ## The table -/

/-- The nine rows, in their order. -/
inductive Row where
  | noSense | notSound | misfit | worseThanControl | resultMissing
  | notDetermined | rivalUnnoticed | notClearlyBetter | noneOfThese
  deriving DecidableEq, Repr

def Row.all : List Row :=
  [.noSense, .notSound, .misfit, .worseThanControl, .resultMissing,
   .notDetermined, .rivalUnnoticed, .notClearlyBetter, .noneOfThese]

/-- What each row says, by itself and without regard to the others. -/
def Row.fits (r : Replies) : Row → Bool
  | .noSense => r.sense = .no
  | .notSound => r.sound ≠ .yes
  | .misfit => r.describes = .no
  | .worseThanControl => r.lead = .clearlyWorse
  | .resultMissing => r.sense = .unknown ∨ r.describes = .unknown ∨ r.determined = .unknown ∨
      r.rivalsNoticed = .unknown ∨ r.lead = .missing
  | .notDetermined => r.determined = .no
  | .rivalUnnoticed => r.rivalsNoticed = .no
  | .notClearlyBetter => r.lead ≠ .clearlyBetter
  | .noneOfThese => true

/-- The first row that fits. The last one always does. -/
def Replies.row (r : Replies) : Row := (Row.all.find? (·.fits r)).getD .noneOfThese

/-- The four answers, with the row that led there. `Help` is the measurement that would
help, or the smaller claim that can be made: without it, "the data do not decide" cannot
be said. -/
inductive Verdict (Help : Type) where
  | keep
  | revise (why : Row)
  | lookAtTheComputation (why : Row)
  | theDataDoNotDecide (why : Row) (help : Help)
  deriving DecidableEq, Repr

def Row.verdict {Help : Type} (help : Row → Help) : Row → Verdict Help
  | .noSense => .revise .noSense
  | .notSound => .lookAtTheComputation .notSound
  | .misfit => .revise .misfit
  | .worseThanControl => .revise .worseThanControl
  | .resultMissing => .lookAtTheComputation .resultMissing
  | .notDetermined => .theDataDoNotDecide .notDetermined (help .notDetermined)
  | .rivalUnnoticed => .theDataDoNotDecide .rivalUnnoticed (help .rivalUnnoticed)
  | .notClearlyBetter => .theDataDoNotDecide .notClearlyBetter (help .notClearlyBetter)
  | .noneOfThese => .keep

/-- Whether the function decides, or proposes and a person confirms. -/
inductive Standing where
  | decided | proposed
  deriving DecidableEq, Repr

def Row.standing : Row → Standing
  | .misfit | .worseThanControl | .noneOfThese => .proposed
  | .noSense | .notSound | .resultMissing | .notDetermined | .rivalUnnoticed | .notClearlyBetter => .decided

def judge {Rival Help : Type} (help : Row → Help) (f : Findings Rival) : Verdict Help :=
  f.replies.row.verdict help

end Ironstar
