import Ironstar.Laws

/-!
# Laws of data sets and of what is drawn from them
-/
namespace Ironstar

variable {Row Key : Type} {shape : Shape Row Key}

/-- **What may be used is completely described.** Whatever a person lets be used, no
fact is lacking in what the log then says of it. -/
theorem Allow.event_complete (command : Allow shape) (newest : Option MayBeUsed) (events : List MayBeUsed)
    (h : (Allow.decider shape).decide command newest = .ok events) :
    ∀ e ∈ events, e.description.lacks = [] := by
  simp only [Allow.decider] at h
  injection h with h; subst h
  intro e he
  split at he
  · simp at he
  · simp at he; subst he; exact command.set.allKnown

/-- **Nothing is usable that is not completely described,** in whatever log, and whoever
wrote it. -/
theorem Log.usable_complete (log : Log MayBeUsed) (d : DataRef) (h : d ∈ log.usable) :
    ∃ r ∈ log.events, r.stream = d.data.stream ∧ r.version = d.version ∧ r.event.description.lacks = [] := by
  simp only [usable, List.mem_filterMap] at h
  obtain ⟨⟨position, ⟨kind, id⟩, version, command, time, event⟩, m, e⟩ := h
  by_cases c : kind = "data" ∧ event.description.lacks = []
  · simp only [c, and_self, ite_true, Option.some.injEq] at e
    subst e
    exact ⟨_, m, by simp [DataSetId.stream, c.1], rfl, c.2⟩
  · simp [c] at e

/-- **What may be used stays usable,** whatever is saved later. So a request that was
checked against the log stays right until it is saved itself. -/
theorem Log.usable_stays (log : Log MayBeUsed) (a : Append MayBeUsed) (t : Time) (d : DataRef)
    (h : d ∈ log.usable) : d ∈ (log.append a t).1.usable := by
  rcases Log.all_or_nothing log a t with e | e
  · rw [e]; exact h
  · rw [e]; simp only [usable, List.filterMap_append, List.mem_append] at h ⊢; exact .inl h

section
variable {Question Made Table Result Failure : Type} [DecidableEq Result] [DecidableEq Failure]

/-- **No analysis without data that may be used.** If the request is accepted, its data
set is in the log as usable. -/
theorem Analysis.needs_data (usable : List DataRef) (analysis : Analysis Question)
    (run : Run (Analysis Question) Result Failure) (events : List (RunEvent (Analysis Question) Result Failure))
    (h : Run.decide usable (.request analysis) run = .ok events) : analysis.data ∈ usable := by
  cases run <;> simp only [Run.decide] at h
  · by_cases m : analysis.data ∈ usable
    · exact m
    · simp [UsesData.uses, m] at h
  all_goals simp at h

variable (retries : Nat) (again : Failure → Bool) (timeout : Failure)
  (check : Analysis Question → Made → Except Failure Table) (conclude : Analysis Question → Table → Result)

omit [DecidableEq Result] [DecidableEq Failure] in
/-- **A result names the data it was asked about,** whatever the worker brought and
whatever was kept before. -/
theorem Plan.result_names_data [DecidableEq Question] (run : RunId) (analysis : Analysis Question)
    (answer : Attempted Made Failure) (kept : Kept (Analysis Question) Table) (drawn : Drawn Result)
    (h : ((Plan.forAnalysis retries again timeout check conclude).attempt run analysis answer kept).2 = .made drawn) :
    drawn.data = analysis.data := by
  simp only [Plan.attempt, Plan.forAnalysis] at h
  repeat' split at h
  all_goals first | (injection h with h; subst h; rfl) | simp at h
end

variable {Input Table : Type} [DecidableEq Input]

/-- **The first table stays.** Kept once, a later one for the same run and input is not
taken, and the answer is the first. -/
theorem Kept.first_stays (kept : Kept Input Table) (run : RunId) (input : Input) (first later : Table)
    (h : kept.find run input = some first) : kept.keep run input later = (kept, first) := by
  simp [keep, h]

theorem Kept.found_after_keep (kept : Kept Input Table) (run : RunId) (input : Input) (table : Table) :
    (kept.keep run input table).1.find run input = some (kept.keep run input table).2 := by
  unfold keep; split
  · next h => exact h
  · simp [find]

end Ironstar
