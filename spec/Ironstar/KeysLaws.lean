import Ironstar.Keys

/-!
# Laws of keys
-/
namespace Ironstar
variable {ρ : Type}

/-- **An ended key stays ended:** no event makes it open anything again. -/
theorem Key.ended_stays (person : UserId) (events : List (KeyEvent ρ)) :
    events.foldl Key.evolve (.ended person) = .ended person := by
  induction events with
  | nil => rfl
  | cons e es ih => rw [List.foldl_cons]; cases e <;> exact ih

/-- **After its end nothing is written by a key,** also not what was under way. -/
theorem nothing_after_end [DecidableEq ρ] (hash : String) (person : UserId) (moments : List (KeyMoment ρ)) :
    writtenBy hash (.ended person) moments = [] := by
  induction moments with
  | nil => rfl
  | cons m ms ih =>
    cases m with
    | ofKey e => cases e <;> exact ih
    | command => simp [writtenBy, Key.takes, Key.guest, ih]

/-- **A key acts as the person who made it,** whatever happens to it later, and as nobody else. -/
theorem Key.same_person (person other : UserId) (name hash : String) (scope : Scope ρ) (ends : Option Time)
    (events : List (KeyEvent ρ)) (now : Time) (rightsOf : UserId → List Right) (way : Way ρ)
    (h : (events.foldl Key.evolve (.made person name scope ends)).guest hash now rightsOf = some ⟨other, way⟩) :
    other = person ∧ way = .key hash scope := by
  induction events with
  | nil =>
    simp only [List.foldl_nil, guest] at h
    split at h
    · cases h; exact ⟨rfl, rfl⟩
    · cases h
  | cons e es ih =>
    rw [List.foldl_cons] at h
    cases e with
    | made => exact ih h
    | ended => simp only [evolve] at h; rw [ended_stays] at h; cases h

/-- **Whoever may not use the program himself opens nothing by a key of his.** -/
theorem Key.person_may (key : Key ρ) (hash : String) (now : Time) (rightsOf : UserId → List Right) (guest : Guest ρ)
    (h : key.guest hash now rightsOf = some guest) : .use ∈ rightsOf guest.person := by
  cases key with
  | made person name scope ends =>
    simp only [Key.guest] at h
    split at h
    · next c => cases h; exact c.2
    · cases h
  | _ => cases h

/-- **No key makes keys,** nor does anything else that asks for a proof or for the page, also one
that may do everything. -/
theorem Guest.key_never [DecidableEq ρ] (person : UserId) (hash : String) (scope : Scope ρ) (id : CommandId)
    (needs : Needs ρ) (h : needs = .proof ∨ needs = .page) : (Guest.mk person (.key hash scope)).may id needs = false := by
  rcases h with h | h <;> subst h <;> rfl

/-- **A key ends no other key.** -/
theorem Guest.ends_itself_only [DecidableEq ρ] (person owner : UserId) (own hash : String) (scope : Scope ρ) (id : CommandId)
    (h : (Guest.mk person (.key own scope)).may id (.endKey hash owner) = true) : own = hash := by
  simpa [Guest.may] using h

/-- **A person ends his own keys only.** -/
theorem Guest.ends_his_own [DecidableEq ρ] (person owner : UserId) (hash : String) (proved : Option CommandId) (id : CommandId)
    (h : (Guest.mk (ρ := ρ) person (.page proved)).may id (.endKey hash owner) = true) : person = owner := by
  simpa [Guest.may] using h

/-- **A key does what is on its list and nothing else** of the program's rights. -/
theorem Guest.on_the_list [DecidableEq ρ] (person : UserId) (hash : String) (rights : List ρ) (id : CommandId) (right : ρ) :
    (Guest.mk person (.key hash (.only rights))).may id (.right right) = true ↔ right ∈ rights := by
  simp [Guest.may, Scope.has]

/-- **A key can always be ended,** once it was made. -/
theorem Key.can_be_ended (person : UserId) (name : String) (scope : Scope ρ) (ends : Option Time) :
    Key.decide .end_ (.made person name scope ends) = .ok [.ended] := rfl

/-- **After all were ended no key opens anything.** -/
theorem endAll_closes (all : List (Key ρ)) (key : Key ρ) (h : key ∈ endAll all) (hash : String) (now : Time)
    (rightsOf : UserId → List Right) : key.guest hash now rightsOf = Option.none := by
  simp only [endAll, List.mem_map] at h
  obtain ⟨k, _, rfl⟩ := h
  cases k <;> rfl

end Ironstar
