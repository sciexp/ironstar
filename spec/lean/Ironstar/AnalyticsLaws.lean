import Ironstar.Analytics

/-!
# Laws of queries
-/
namespace Ironstar

/-- **One query at a time:** while one waits or runs, no other is begun. -/
theorem QuerySession.one_at_a_time (session : QuerySession) (question new : Question)
    (h : session.status = .pending question ∨ session.status = .executing question) :
    QuerySession.decide (.start new) session = .error .alreadyInProgress := by
  obtain ⟨status, n⟩ := session
  rcases h with h | h <;> simp only at h <;> subst h <;> rfl

/-- **A query that has ended never stands in the way of the next.** -/
theorem QuerySession.next_can_start (session : QuerySession) (question : Question)
    (h : ∀ q, session.status ≠ .pending q ∧ session.status ≠ .executing q) :
    QuerySession.decide (.start question) session = .ok [.started question] ∧
    (session.evolve (.started question)).status = .pending question := by
  obtain ⟨status, n⟩ := session
  cases status with
  | pending q => exact absurd rfl (h q).1
  | executing q => exact absurd rfl (h q).2
  | _ => exact ⟨rfl, rfl⟩

/-- **After a start nothing is left open:** whatever stood in the log, the next query can
begin. -/
theorem QuerySession.start_frees (session : QuerySession) (next : Question) :
    ∃ events, (match session.onStart with
        | some command => QuerySession.decide command session
        | none => .ok []) = .ok events ∧
      QuerySession.decide (.start next) (events.foldl QuerySession.evolve session) = .ok [.started next] := by
  obtain ⟨status, n⟩ := session
  cases status with
  | pending q => exact ⟨[.failed q.id "the program stopped"], by simp [onStart, decide], by simp [decide, evolve]⟩
  | executing q => exact ⟨[.failed q.id "the program stopped"], by simp [onStart, decide], by simp [decide, evolve]⟩
  | _ => exact ⟨[], rfl, rfl⟩

/-- **A catalogue can always be exchanged,** and nothing of the old one is left. -/
theorem Catalog.exchanged (uri new : String) (datasets : List DatasetInfo) (h : new ≠ uri) :
    Catalog.decide (.select new) (.active uri datasets) = .ok [.selected new] ∧
    (Catalog.active uri datasets).evolve (.selected new) = .active new [] := by
  simp [Catalog.decide, Catalog.evolve, h]

/-- **An answer to another query changes nothing.** So one that comes too late, for a
query that was cancelled, is not shown as the answer to the next. -/
theorem QuerySession.other_answer_nothing (question : Question) (n rows millis : Nat) (id : String) (h : question.id ≠ id) :
    QuerySession.evolve ⟨.executing question, n⟩ (.completed id rows millis) = ⟨.executing question, n⟩ ∧
    QuerySession.decide (.complete id rows millis) ⟨.executing question, n⟩ = .error .otherQuery := by
  simp [evolve, decide, h]

def QueryStatus.id? : QueryStatus → Option String
  | .completed id _ _ | .failed id _ | .cancelled id _ => some id
  | _ => none

theorem QuerySession.own_ending (status : QueryStatus) (n : Nat) (question : Question) (event : QueryEvent) (id : String)
    (h : status = .pending question ∨ status = .executing question)
    (e : (QuerySession.evolve ⟨status, n⟩ event).status.id? = some id) : question.id = id := by
  rcases h with h | h <;> subst h <;> cases event <;> simp only [evolve] at e <;>
    first
      | (split at e <;> simp_all [QueryStatus.id?])
      | simp [QueryStatus.id?] at e

/-- **In the history every ending stands beside its own question,** whatever events there
were, and in whatever order. -/
theorem queryHistory_own_ending (events : List QueryEvent) :
    ∀ e ∈ (queryHistory.replay events).2, e.ending.id? = some e.question.id := by
  suffices ∀ now : QuerySession × List Ended, (∀ e ∈ now.2, e.ending.id? = some e.question.id) →
      ∀ e ∈ (events.foldl queryHistory.evolve now).2, e.ending.id? = some e.question.id from
    this _ (by simp [queryHistory])
  induction events with
  | nil => exact fun _ h => h
  | cons e es ih =>
    intro now h
    refine ih _ ?_
    obtain ⟨⟨status, n⟩, history⟩ := now
    intro x hx
    simp only [queryHistory] at hx
    split at hx <;> try exact h x hx
    all_goals
      rename_i was is
      simp only [List.mem_append, List.mem_singleton] at hx
      rcases hx with hx | hx
      · exact h x hx
      · subst hx
        have ending := congrArg QueryStatus.id? is
        have own := QuerySession.own_ending _ n _ e _ (by first | exact .inl rfl | exact .inr rfl) ending
        simp only [ending]; rw [own]; rfl

end Ironstar
