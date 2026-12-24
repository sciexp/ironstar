import Ironstar.Verdict

/-!
# Laws of the verdict

Each goes through all 972 combinations of replies by cases.
-/
namespace Ironstar

variable {Help : Type}

/-- **Exactly one answer, and the order decides.** For every combination of replies one
row is the answer: the one that fits while none before it does. -/
theorem Replies.row_iff (r : Replies) (row : Row) :
    r.row = row ↔ row.fits r = true ∧ ∀ before ∈ Row.all.takeWhile (· ≠ row), before.fits r = false := by
  obtain ⟨a, b, c, d, e, f⟩ := r
  cases a <;> cases b <;> cases c <;> cases d <;> cases e <;> cases f <;> cases row <;> decide

/-- **"Keep" needs everything.** No reply may be missing, and none may be bad. -/
theorem Replies.keep_iff (r : Replies) :
    r.row = .noneOfThese ↔ r = ⟨.yes, .yes, .yes, .yes, .yes, .clearlyBetter⟩ := by
  obtain ⟨a, b, c, d, e, f⟩ := r
  cases a <;> cases b <;> cases c <;> cases d <;> cases e <;> cases f <;> decide

/-- **What is known is not hidden by what is missing.** A sound fit with a misfit, or
clearly worse than a control, says "revise", whatever the other replies are. -/
theorem Replies.known_is_not_hidden (help : Row → Help) (r : Replies) (sound : r.sound = .yes)
    (known : r.describes = .no ∨ r.lead = .clearlyWorse) :
    ∃ why, r.row.verdict help = .revise why := by
  obtain ⟨a, b, c, d, e, f⟩ := r
  simp only at sound known
  subst sound
  cases a <;> cases c <;> cases d <;> cases e <;> cases f <;> simp at known <;> exact ⟨_, rfl⟩

/-- **An unsound fit says nothing of the model.** Only model and prior by themselves,
which need no fit, can come before it. -/
theorem Replies.unsound_says_nothing (r : Replies) (sense : r.sense ≠ .no) (unsound : r.sound ≠ .yes) :
    r.row = .notSound := by
  obtain ⟨a, b, c, d, e, f⟩ := r
  cases a <;> cases b <;> cases c <;> cases d <;> cases e <;> cases f <;> simp_all <;> decide

end Ironstar
