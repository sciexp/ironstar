import Ironstar.Laws
import Ironstar.Todo

/-!
# Laws of every area, and of the to-do list
-/
namespace Ironstar

variable {Command State Event Refusal : Type}

theorem change_lookup (all : List (String × State)) (stream other : String) (initial : State) (f : State → State) :
    (change all stream initial f).lookup other =
      if other = stream then some (f ((all.lookup stream).getD initial)) else all.lookup other := by
  induction all with
  | nil =>
    by_cases h : other = stream
    · simp [change, List.lookup, h]
    · simp [change, List.lookup, h, beq_eq_false_iff_ne.mpr h]
  | cons entry rest ih =>
    obtain ⟨id, state⟩ := entry
    unfold change
    by_cases h : id = stream
    · subst h
      by_cases k : other = id
      · simp [List.lookup, k]
      · simp [List.lookup, k, beq_eq_false_iff_ne.mpr k]
    · by_cases k : other = id
      · subst k; simp [List.lookup, h]
      · have h' : ¬ stream = id := fun e => h e.symm
        simp only [h, ite_false, List.lookup, beq_eq_false_iff_ne.mpr k, beq_eq_false_iff_ne.mpr h', ih]

/-- **A list page knows of each stream exactly what its own events say,** whatever else
stands in the log, and in whatever order. -/
theorem Area.all_knows (area : Area Command State Event Refusal) (events : List (Recorded Event)) (stream : String) :
    ((area.all.replay events).lookup stream).getD area.decider.initial =
      area.decider.replay ((events.filter (·.stream = ⟨area.kind, stream⟩)).map (·.event)) := by
  suffices ∀ all : List (String × State),
      ((events.foldl area.all.evolve all).lookup stream).getD area.decider.initial =
        ((events.filter (·.stream = ⟨area.kind, stream⟩)).map (·.event)).foldl area.decider.evolve
          ((all.lookup stream).getD area.decider.initial) from this []
  induction events with
  | nil => intro all; rfl
  | cons r rs ih =>
    intro all
    rw [List.foldl_cons, ih]
    obtain ⟨position, ⟨kind, id⟩, version, command, time, event⟩ := r
    by_cases k : kind = area.kind
    · by_cases i : id = stream
      · subst k; subst i; simp [Area.all, change_lookup]
      · have i' : ¬ stream = id := fun e => i e.symm
        simp [Area.all, change_lookup, k, i, i']
    · simp [Area.all, k]

/-- **Nobody gives another's command.** -/
theorem Area.only_its_giver [IsFinal Event] (area : Area Command State Event Refusal) (log : Log Event)
    (stream : String) (id : CommandId) (command : Command) (now : Time) (h : id.actor ≠ area.giver command) :
    area.give log stream id command now = (log, .notYours) := by
  simp [give, h]

/-- **Whatever comes of a command, the log only grows, and only by what is said.** -/
theorem Area.log_grows [IsFinal Event] (area : Area Command State Event Refusal) (log : Log Event)
    (stream : String) (id : CommandId) (command : Command) (now : Time) :
    ∃ new, (area.give log stream id command now).1.events = log.events ++ new ∧
      ((∀ events, (area.give log stream id command now).2 ≠ .wrote events) → new = []) := by
  unfold give
  split
  · exact ⟨[], by simp⟩
  · split
    · exact ⟨[], by simp⟩
    · exact ⟨[], by simp⟩
    · exact ⟨[], by simp⟩
    · next request _ =>
      split
      · next log' receipt e =>
        have s := (Log.saved_on_expected (r := receipt) (by rw [e])).1
        rw [e] at s; simp only at s; subst s
        exact ⟨log.record request now, rfl, fun h => absurd rfl (h _)⟩
      · next log' answer n e =>
        have u := Log.not_saved_unchanged log request now fun x h => n x (by rw [e] at h; exact h)
        rw [e] at u; simp only at u; subst u
        exact ⟨[], by simp⟩

/-! ## The to-do list -/

/-- **A text that was taken has no blanks around it, is not empty and not too long.** -/
theorem TodoText.of_right (typed : String) (text : TodoText) (h : TodoText.of typed = .ok text) :
    text.value = trimBlanks typed ∧ text.value.isEmpty = false ∧ text.value.length ≤ longest := by
  unfold TodoText.of at h
  simp only at h
  split at h
  · simp at h
  · split at h
    · simp at h
    · injection h with h; subst h
      next e l => exact ⟨rfl, by simpa using e, Nat.le_of_not_lt l⟩

/-- **Deleted is the end:** no event brings an entry back. -/
theorem Todo.deleted_stays (events : List TodoEvent) : events.foldl Todo.evolve .deleted = .deleted := by
  induction events with
  | nil => rfl
  | cons e es ih => rw [List.foldl_cons]; cases e <;> exact ih

/-- **What a command wrote is so afterwards, and asking for it again does nothing.** -/
theorem Todo.again_nothing (command : TodoCommand) (todo : Todo) (events : List TodoEvent)
    (h : Todo.decide command todo = .ok events)
    (c : command = .complete ∨ command = .uncomplete ∨ command = .delete) :
    Todo.decide command (events.foldl Todo.evolve todo) = .ok [] := by
  rcases c with c | c | c <;> subst c <;> cases todo <;> simp [Todo.decide] at h <;> subst h <;> rfl

end Ironstar
