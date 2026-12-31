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
theorem nothing_after_end [DecidableEq ρ] (declared : List (ρ × Tick)) (hash : String) (person : UserId) (moments : List (KeyMoment ρ)) :
    writtenBy declared hash (.ended person) moments = [] := by
  induction moments with
  | nil => rfl
  | cons m ms ih =>
    cases m with
    | ofKey e => cases e <;> exact ih
    | command => simp [writtenBy, Key.takes, Key.principal, ih]

/-- **A key acts as the person who made it,** whatever happens to it later, and as nobody else. -/
theorem Key.same_person (person other : UserId) (name hash : String) (scope : Scope ρ) (alone : Bool) (ends : Option Time)
    (events : List (KeyEvent ρ)) (now : Time) (standing : UserId → MayEnter) (way : Way ρ)
    (h : (events.foldl Key.evolve (.made person name scope alone ends)).principal hash now standing = some ⟨other, way⟩) :
    other = person ∧ way = .key hash scope alone := by
  induction events with
  | nil =>
    simp only [List.foldl_nil, principal] at h
    split at h
    · cases h; exact ⟨rfl, rfl⟩
    · cases h
  | cons e es ih =>
    rw [List.foldl_cons] at h
    cases e with
    | made => exact ih h
    | ended => simp only [evolve] at h; rw [ended_stays] at h; cases h

/-- **What comes after the end is not written,** in the whole course of a key: only what stood before it. -/
theorem written_until_the_end [DecidableEq ρ] (declared : List (ρ × Tick)) (hash : String) (person : UserId) (name : String)
    (scope : Scope ρ) (alone : Bool) (ends : Option Time) (before after : List (KeyMoment ρ)) :
    writtenBy declared hash (.made person name scope alone ends) (before ++ .ofKey .ended :: after) =
      writtenBy declared hash (.made person name scope alone ends) before := by
  induction before with
  | nil => exact nothing_after_end declared hash person after
  | cons m ms ih =>
    cases m with
    | ofKey e =>
      cases e with
      | made => exact ih
      | ended =>
        exact (nothing_after_end declared hash person (ms ++ .ofKey .ended :: after)).trans
          (nothing_after_end declared hash person ms).symm
    | command id needs now standing => simp only [List.cons_append, writtenBy, ih]

/-- **When its time is over nothing is written by a key.** -/
theorem Key.over [DecidableEq ρ] (declared : List (ρ × Tick)) (person : UserId) (name hash : String) (scope : Scope ρ) (alone : Bool) (ends now : Time)
    (late : ends.millis ≤ now.millis) (id : CommandId) (needs : Needs ρ) (standing : UserId → MayEnter) :
    (Key.made person name scope alone (some ends)).takes declared hash id needs now standing = false := by
  simp [Key.takes, Key.principal, Nat.not_lt.mpr late]

/-- **Whoever may not use the program himself, or has lost that since, opens nothing by a key of his.** -/
theorem Key.person_may (key : Key ρ) (hash : String) (now : Time) (standing : UserId → MayEnter) (principal : Principal ρ)
    (h : key.principal hash now standing = some principal) : (standing principal.person).now = true ∧ (standing principal.person).lost = false := by
  cases key with
  | made person name scope alone ends =>
    simp only [Key.principal] at h
    split at h
    · next c => cases h; exact ⟨c.2.1, by simpa using c.2.2⟩
    · cases h
  | _ => cases h

/-- **No key makes keys or ends one,** nor does anything else that asks for a proof or for the page, also one
that may do everything. -/
theorem Principal.key_never [DecidableEq ρ] (person : UserId) (hash : String) (scope : Scope ρ) (alone : Bool) (id : CommandId)
    (needs : Needs ρ) (h : needs = .proof ∨ needs = .page ∨ ∃ owner, needs = .endKey owner) : (Principal.mk person (.key hash scope alone)).may id needs = false := by
  rcases h with h | h | ⟨_, h⟩ <;> subst h <;> rfl

/-- **A person ends his own keys only.** -/
theorem Principal.ends_his_own [DecidableEq ρ] (person owner : UserId) (proved : Option CommandId) (id : CommandId)
    (h : (Principal.mk (ρ := ρ) person (.page proved)).may id (.endKey owner) = true) : person = owner := by
  simpa [Principal.may] using h

/-- **A key does what is on its list and nothing else** of the program's rights. -/
theorem Principal.on_the_list [DecidableEq ρ] (person : UserId) (hash : String) (rights : List ρ) (alone : Bool) (id : CommandId) (right : ρ) :
    (Principal.mk person (.key hash (.only rights) alone)).may id (.right right) = true ↔ right ∈ rights := by
  simp [Principal.may, Scope.has]

/-- **"Everything" never has a right that takes its own tick,** whatever else is declared, also the same right
once more with another tick. -/
theorem Scope.all_never_own [DecidableEq ρ] (declared : List (ρ × Tick)) (right : ρ) (own : (right, Tick.ownOnly) ∈ declared) :
    (Scope.all.whatItHas declared).has right = false := by
  simp [Scope.whatItHas, Scope.has, own]

/-- **"Everything" has every other right that the program declares,** ticked in the form or not. -/
theorem Scope.all_every_other [DecidableEq ρ] (declared : List (ρ × Tick)) (right : ρ) (tick : Tick)
    (known : (right, tick) ∈ declared) (other : (right, Tick.ownOnly) ∉ declared) :
    (Scope.all.whatItHas declared).has right = true := by
  simp only [Scope.whatItHas, Scope.has, List.contains_iff_mem, List.mem_filter, List.mem_map, decide_eq_true_eq]
  exact ⟨⟨_, known, rfl⟩, other⟩

/-- **"Everything" has nothing that the program does not declare.** -/
theorem Scope.all_only_declared [DecidableEq ρ] (declared : List (ρ × Tick)) (right : ρ)
    (h : (Scope.all.whatItHas declared).has right = true) : ∃ tick, (right, tick) ∈ declared := by
  simp only [Scope.whatItHas, Scope.has, List.contains_iff_mem, List.mem_filter, List.mem_map] at h
  obtain ⟨⟨⟨_, tick⟩, known, rfl⟩, _⟩ := h
  exact ⟨tick, known⟩

/-- **A key with a list of rights has that list,** whatever the program declares. -/
theorem Scope.only_stays [DecidableEq ρ] (declared : List (ρ × Tick)) (rights : List ρ) :
    (Scope.only rights).whatItHas declared = .only rights := rfl

/-- **By a key with "everything" nothing is written that needs a right with its own tick.** -/
theorem Key.all_never_own [DecidableEq ρ] (declared : List (ρ × Tick)) (key : Key ρ) (person : UserId) (name hash : String) (alone : Bool)
    (ends : Option Time) (made : key = .made person name .all alone ends) (id : CommandId) (right : ρ)
    (own : (right, Tick.ownOnly) ∈ declared) (now : Time) (standing : UserId → MayEnter) :
    key.takes declared hash id (.right right) now standing = false := by
  subst made
  simp only [Key.takes, Key.principal]
  split
  · exact Scope.all_never_own declared right own
  · rfl

/-- **A key can always be ended,** once it was made. -/
theorem Key.can_be_ended (person : UserId) (name : String) (scope : Scope ρ) (alone : Bool) (ends : Option Time) :
    Key.decide .end_ (.made person name scope alone ends) = .ok [.ended] := rfl

/-- **After all were ended no key opens anything.** -/
theorem endAll_closes (all : List (Key ρ)) (key : Key ρ) (h : key ∈ endAll all) (hash : String) (now : Time)
    (standing : UserId → MayEnter) : key.principal hash now standing = Option.none := by
  simp only [endAll, List.mem_map] at h
  obtain ⟨k, _, rfl⟩ := h
  cases k <;> rfl

end Ironstar
