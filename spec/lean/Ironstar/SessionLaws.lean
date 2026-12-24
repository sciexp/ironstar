import Ironstar.Session

/-!
# Laws of sign-in
-/
namespace Ironstar

/-- **An ended session stays ended:** no event makes anybody signed in by it again. -/
theorem Session.ended_stays (session : Session) (h : session = .expired ∨ session = .invalidated)
    (events : List SessionEvent) (now : Time) :
    events.foldl Session.evolve session = session ∧ (events.foldl Session.evolve session).userAt now = Option.none := by
  have s : events.foldl Session.evolve session = session := by
    induction events with
    | nil => rfl
    | cons e es ih =>
      rw [List.foldl_cons]
      have : session.evolve e = session := by rcases h with h | h <;> subst h <;> cases e <;> rfl
      rw [this]; exact ih
  refine ⟨s, ?_⟩
  rw [s]; rcases h with h | h <;> subst h <;> rfl

/-- **A session is never handed to another person:** whoever is signed in by it at any
later time is the one it was begun for. -/
theorem Session.same_person (user other : UserId) (expires now : Time) (events : List SessionEvent)
    (h : (events.foldl Session.evolve (.active user expires)).userAt now = some other) : other = user := by
  induction events generalizing expires with
  | nil => simp only [List.foldl_nil, userAt] at h; split at h <;> simp_all
  | cons e es ih =>
    rw [List.foldl_cons] at h
    cases e with
    | created => exact ih _ h
    | refreshed t => exact ih _ h
    | invalidated => have := (ended_stays .invalidated (.inr rfl) es now).2; simp only [evolve] at h; rw [this] at h; cases h
    | expired => have := (ended_stays .expired (.inl rfl) es now).2; simp only [evolve] at h; rw [this] at h; cases h

/-- **"The time is over" is written only when it is:** nobody is signed out early by it. -/
theorem Session.expired_only_then (session : Session) (now : Time)
    (h : Session.decide (.expire now) session = .ok [.expired]) : session.userAt now = Option.none := by
  cases session with
  | active user expires =>
    simp only [decide] at h
    split at h
    · next l =>
      have n : ¬ now.millis < expires.millis := Nat.not_lt.mpr l
      simp [userAt, n]
    · cases h
  | _ => rfl

end Ironstar
