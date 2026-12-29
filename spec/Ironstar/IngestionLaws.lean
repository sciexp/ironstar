import Ironstar.Ingestion
import Ironstar.DataLaws

/-!
# Laws of bringing in a dataset

Each holds for every log that can come about, `Books.Real`: whatever others save in between, in
whatever order, and however often a step is done.
-/
namespace Ironstar
namespace Books

variable {Row Key : Type} {shape : Shape Row Key}

/-- What the log can become, whoever writes: commands to requests, and versions that somebody lets
be used without a request. -/
inductive Real : Books → Prop
  | empty : Real empty
  | allow {Row Key : Type} {shape : Shape Row Key} {books : Books} (real : Real books) (command : Allow shape) :
      Real (books.allow command)
  | give {books : Books} (real : Real books) (id : RunId) (command : IngestionCommand) :
      Real (books.give id command)
  | bring {Row Key : Type} {shape : Shape Row Key} {books : Books} (real : Real books) (id : RunId)
      (command : Allow shape) : Real (books.bring id command)

/-! ## What every decision keeps to -/

/-- What can happen to a request in this state. -/
inductive Fits (goingOn : List (RunId × DataSetId)) (usable : List (DataRef × Description)) :
    IngestionEvent → Ingestion → Prop
  | requested (input : Ingest) (alone : ∀ other, (other, input.data) ∉ goingOn) :
      Fits goingOn usable (.requested input) .absent
  | started (input : Ingest) (stop : Bool) : Fits goingOn usable .started (.waiting input stop)
  | stopWaiting (input : Ingest) (stop : Bool) : Fits goingOn usable .cancelAsked (.waiting input stop)
  | stopRunning (input : Ingest) (stop : Bool) : Fits goingOn usable .cancelAsked (.running input stop)
  | finished (input : Ingest) (stop : Bool) (version : DataRef) (its : version.data = input.data)
      (may : (version, input.description) ∈ usable) :
      Fits goingOn usable (.ended (.finished version)) (.running input stop)
  | failed (input : Ingest) (stop : Bool) (why : NotIngested) :
      Fits goingOn usable (.ended (.failed why)) (.running input stop)
  | canceled (input : Ingest) (stop : Bool) : Fits goingOn usable (.ended .canceled) (.running input stop)

theorem decided_fits {books : Books} {command : IngestionCommand} {state : Ingestion}
    {events : List IngestionEvent} (h : Ingestion.decide books command state = .ok events) :
    events = [] ∨ ∃ event, events = [event] ∧ Fits books.goingOn books.usable event state := by
  unfold Ingestion.decide at h
  split at h
  · split at h
    · simp at h
    · next input none_ =>
      injection h with h; subst h
      refine .inr ⟨_, rfl, .requested _ fun other m => ?_⟩
      have := List.find?_eq_none.1 none_ _ m
      simp at this
  · split at h
    · next c => injection h with h; subst h; exact .inr ⟨_, rfl, .finished _ _ _ c.1 c.2⟩
    · simp at h
  · next command state notRequest notFinish =>
    unfold Run.decide at h
    split at h <;> simp only [Except.mapError] at h
    · exact absurd rfl (notRequest _ rfl)
    all_goals first
      | (injection h with h; subst h; first | exact .inl rfl | exact .inr ⟨_, rfl, by constructor⟩)
      | simp at h
      | skip
    · next outcome input stop _ =>
      cases outcome with
      | finished v => exact absurd rfl (notFinish _ _ _ rfl)
      | failed why => subst h; exact .inr ⟨_, rfl, .failed _ _ _⟩
      | canceled => subst h; exact .inr ⟨_, rfl, .canceled _ _⟩
    · split at h
      · simp at h
      · next e =>
        split at e
        · injection e with e; injection h with h; subst h; exact .inl e.symm
        · simp at e

/-! ## What holds of the log at every moment -/

structure Sound (books : Books) : Prop where
  finished : ∀ id input version, (id, RunEvent.requested input) ∈ books.happened →
    books.request id = .ended (.finished version) →
    version.data = input.data ∧ (version, input.description) ∈ books.usable
  added : ∀ v ∈ books.versions, ∀ id, v.by_ = some id → books.request id = .ended (.finished v.name)
  once : ∀ id, (books.versions.filter (·.by_ = some id)).length ≤ 1
  asked : ∀ id input, (id, RunEvent.requested input) ∈ books.happened →
    match books.request id with
    | .absent => False
    | .waiting its _ | .running its _ => its = input
    | .ended _ => True
  alone : ∀ id id' data, (id, data) ∈ books.goingOn → (id', data) ∈ books.goingOn → id = id'

theorem request_add (books : Books) (id other : RunId) (event : IngestionEvent) (versions : List Brought) :
    (Books.mk (books.happened ++ [(id, event)]) versions).request other =
      if id = other then (books.request other).evolve event else books.request other := by
  by_cases h : id = other
  · subst h; simp [request, List.filter_append]
  · simp [request, List.filter_append, h]

theorem request_versions (books : Books) (versions : List Brought) (id : RunId) :
    (Books.mk books.happened versions).request id = books.request id := rfl

theorem goingOn_versions (books : Books) (versions : List Brought) :
    (Books.mk books.happened versions).goingOn = books.goingOn := rfl

theorem usable_add (books : Books) (happened : List (RunId × IngestionEvent)) (new : List Brought)
    {x : DataRef × Description} (h : x ∈ books.usable) : x ∈ (Books.mk happened (books.versions ++ new)).usable := by
  simp only [usable, List.filterMap_append, List.mem_append] at h ⊢
  exact .inl h

theorem mem_goingOn {books : Books} {id : RunId} {data : DataSetId} :
    (id, data) ∈ books.goingOn ↔ (∃ asked, (id, RunEvent.requested asked) ∈ books.happened) ∧
      ∃ input stop, (books.request id = .waiting input stop ∨ books.request id = .running input stop) ∧
        input.data = data := by
  simp only [goingOn, List.mem_filterMap]
  constructor
  · rintro ⟨⟨i, e⟩, m, h⟩
    dsimp only at h
    split at h
    · next input asked s => injection h with h; injection h with a b; subst a; exact ⟨⟨_, m⟩, _, _, .inl s, b⟩
    · next input asked s => injection h with h; injection h with a b; subst a; exact ⟨⟨_, m⟩, _, _, .inr s, b⟩
    · simp at h
  · rintro ⟨⟨asked, m⟩, input, stop, s | s, d⟩
    · exact ⟨_, m, by simp [s, d]⟩
    · exact ⟨_, m, by simp [s, d]⟩

theorem Sound.empty : Sound Books.empty := by
  constructor <;> simp [Books.empty, goingOn]

/-- One thing happens to a request, and at most one version is saved with it: the one with which it
finishes. -/
theorem Sound.step {books : Books} (sound : Sound books) {id : RunId} {event : IngestionEvent}
    {new : List Brought} (one : new.length ≤ 1)
    (its : ∀ v ∈ new, v.by_ = some id ∧ event = .ended (.finished v.name))
    (fits : Fits books.goingOn (Books.mk books.happened (books.versions ++ new)).usable event (books.request id)) :
    Sound ⟨books.happened ++ [(id, event)], books.versions ++ new⟩ := by
  generalize is : books.request id = state at fits
  have none_ : new ≠ [] → ∀ v ∈ books.versions, v.by_ ≠ some id := by
    intro some_ v m b
    obtain ⟨w, mw⟩ := List.exists_mem_of_ne_nil _ some_
    have e := (its w mw).2
    have s := sound.added v m id b
    rw [is] at s; subst s; rw [e] at fits
    cases fits
  constructor
  · intro other input version m s
    rw [request_add] at s
    by_cases h : id = other
    · subst h
      simp only [ite_true] at s
      have old := sound.asked id
      cases fits with
      | finished asked stop v d may =>
        have m' : (id, RunEvent.requested input) ∈ books.happened := by simpa using m
        have := old input m'
        rw [is] at this s
        simp only [Run.evolve] at s
        injection s with s; injection s with s; subst s; subst this
        exact ⟨d, may⟩
      | _ => rw [is] at s; simp [Run.evolve] at s
    · simp only [h, ite_false] at s
      have m' : (other, RunEvent.requested input) ∈ books.happened := by
        simpa [Ne.symm h] using m
      have := sound.finished other input version m' s
      exact ⟨this.1, usable_add _ _ _ this.2⟩
  · intro v m other b
    rw [request_add]
    rcases List.mem_append.1 m with m | m
    · have s := sound.added v m other b
      by_cases h : id = other
      · subst h; rw [is] at s; subst s; cases fits
      · simp only [h, ite_false]; exact s
    · obtain ⟨b', e⟩ := its v m
      rw [b] at b'; injection b' with b'; subst b'
      subst e
      simp only [ite_true]
      cases fits with
      | finished asked stop v' d may => rw [is]; rfl
  · intro other
    have old := sound.once other
    rw [List.filter_append, List.length_append]
    by_cases h : new = []
    · subst h; simpa using old
    · by_cases o : id = other
      · subst o
        have : books.versions.filter (·.by_ = some id) = [] := by
          rw [List.filter_eq_nil_iff]; intro v m; simpa using none_ h v m
        rw [this]
        have := List.length_filter_le (fun v : Brought => decide (v.by_ = some id)) new
        simp only [List.length_nil]; omega
      · have : new.filter (·.by_ = some other) = [] := by
          rw [List.filter_eq_nil_iff]; intro v m
          have := (its v m).1; simp [this, o]
        rw [this]; simpa using old
  · intro other input m
    rw [request_add]
    by_cases h : id = other
    · subst h
      simp only [ite_true]
      have old := sound.asked id
      have m' : (id, RunEvent.requested input) ∈ books.happened ∨ event = .requested input := by
        simpa [eq_comm] using m
      cases fits <;> rw [is] at old ⊢ <;> simp only [Run.evolve]
      · rcases m' with m' | m'
        · exact (old input m').elim
        · injection m'
      all_goals
        rcases m' with m' | m'
        · first | trivial | exact old input m'
        · exact absurd m' (by simp)
    · simp only [h, ite_false]
      exact sound.asked other input (by simpa [Ne.symm h] using m)
  · have was : ∀ other data, (other, data) ∈ (Books.mk (books.happened ++ [(id, event)]) (books.versions ++ new)).goingOn →
        (other, data) ∈ books.goingOn ∨ (other = id ∧ ∃ input, event = .requested input ∧ input.data = data) := by
      intro other data m
      obtain ⟨⟨asked, m⟩, input, stop, s, d⟩ := mem_goingOn.1 m
      by_cases h : id = other
      · subst h
        rw [request_add] at s
        simp only [ite_true] at s
        have m' : (id, RunEvent.requested asked) ∈ books.happened ∨ event = .requested asked := by
          simpa [eq_comm] using m
        cases fits <;> rw [is] at s <;> simp only [Run.evolve] at s
        · refine .inr ⟨rfl, _, rfl, ?_⟩
          rcases s with s | s
          · injection s with s; subst s; exact d
          · exact absurd s (by simp)
        all_goals first
          | (simp at s; done)
          | (refine .inl (mem_goingOn.2 ⟨m'.elim (⟨_, ·⟩) (fun e => absurd e (by simp)), ?_⟩)
             rcases s with s | s
             all_goals first
               | (simp at s; done)
               | (injection s with s; subst s; first | exact ⟨_, _, .inl is, d⟩ | exact ⟨_, _, .inr is, d⟩))
      · rw [request_add] at s
        simp only [h, ite_false] at s
        exact .inl (mem_goingOn.2 ⟨⟨asked, by simpa [Ne.symm h] using m⟩, _, _, s, d⟩)
    intro a b data ma mb
    replace ma := was a data ma; replace mb := was b data mb
    rcases ma with ma | ⟨ea, input, ev, d⟩ <;> rcases mb with mb | ⟨eb, input', ev', d'⟩
    · exact sound.alone a b data ma mb
    · subst ev'; cases fits with
      | requested _ free => exact absurd (d' ▸ ma) (free a)
    · subst ev; cases fits with
      | requested _ free => exact absurd (d ▸ mb) (free b)
    · exact ea.trans eb.symm

theorem allowed_versions {books after : Books} {command : Allow shape} {by_ : Option RunId}
    (h : books.allowed command by_ = .ok after) :
    after = books ∨
      ∃ entry, after = ⟨books.happened, books.versions ++ [⟨command.table.name, entry, by_⟩]⟩ := by
  simp only [allowed, Allow.decider, bind, Except.bind, pure, Except.pure] at h
  split at h
  · simp at h
  · next decided =>
    injection h with h; subst h
    split at decided
    · injection decided with e; subst e; simp
    · split at decided
      · next name => injection decided with e; subst e; exact .inr ⟨_, by simp only [name, List.map]; rfl⟩
      · simp at decided

theorem Sound.allow {books : Books} (sound : Sound books) (command : Allow shape) :
    Sound (books.allow command) := by
  unfold Books.allow
  split
  case h_2 => exact sound
  next after ok =>
  rcases allowed_versions ok with e | ⟨entry, e⟩ <;> subst e
  · exact sound
  · constructor
    · intro id input version m s
      have := sound.finished id input version m s
      exact ⟨this.1, usable_add _ _ _ this.2⟩
    · intro v m id b
      rcases List.mem_append.1 m with m | m
      · exact sound.added v m id b
      · simp at m; subst m; simp at b
    · intro id; simpa [List.filter_append] using sound.once id
    · exact sound.asked
    · exact sound.alone

theorem Sound.give {books : Books} (sound : Sound books) (id : RunId) (command : IngestionCommand) :
    Sound (books.give id command) := by
  simp only [Books.give]
  split
  · next events h =>
    rcases decided_fits h with e | ⟨event, e, fits⟩
    · subst e; simpa using sound
    · subst e
      have := sound.step (id := id) (event := event) (new := []) (by simp) (by simp) (by simpa using fits)
      simpa using this
  · exact sound

theorem Sound.bring {books : Books} (sound : Sound books) (id : RunId) (command : Allow shape) :
    Sound (books.bring id command) := by
  unfold Books.bring
  split
  · exact sound
  next after ok =>
  split
  · next event rest h =>
    rcases decided_fits h with e | ⟨event', e, fits⟩
    · simp at e
    · injection e with e _; subst e
      have finishes : event = .ended (.finished command.table.name) := by
        cases state : books.request id with
        | running input stop =>
          simp only [state, Ingestion.decide] at h
          split at h
          · injection h with h; injection h with h; exact h.symm
          · simp at h
        | absent => simp [state, Ingestion.decide, Run.decide, Except.mapError] at h
        | waiting input stop => simp [state, Ingestion.decide, Run.decide, Except.mapError] at h
        | ended outcome =>
          simp only [state, Ingestion.decide, Run.decide] at h
          split at h <;> simp [Except.mapError] at h
      rcases allowed_versions ok with e | ⟨entry, e⟩ <;> subst e
      · have := sound.step (id := id) (event := event) (new := []) (by simp) (by simp) (by simpa using fits)
        simpa using this
      · exact sound.step (by simp) (by simp [finishes]) fits
  · exact sound

theorem Real.sound {books : Books} (real : Real books) : Sound books := by
  induction real with
  | empty => exact .empty
  | allow _ command ih => exact ih.allow command
  | give _ id command ih => exact ih.give id command
  | bring _ id command ih => exact ih.bring id command

/-! ## The laws -/

/-- **A request that finished names what it asked for:** a version that may be used, of its dataset,
with its description. -/
theorem finished_is_right {books : Books} (real : Real books) {id : RunId} {input : Ingest} {version : DataRef}
    (asked : (id, RunEvent.requested input) ∈ books.happened)
    (ended : books.request id = .ended (.finished version)) :
    version.data = input.data ∧ (version, input.description) ∈ books.usable :=
  real.sound.finished id input version asked ended

/-- **A request adds at most one version,** whatever is saved in between. -/
theorem adds_at_most_one {books : Books} (real : Real books) (id : RunId) :
    (books.versions.filter (·.by_ = some id)).length ≤ 1 :=
  real.sound.once id

/-- **A request that added a version has finished with that one.** -/
theorem added_is_the_end {books : Books} (real : Real books) {version : Brought} {id : RunId}
    (there : version ∈ books.versions) (by_ : version.by_ = some id) :
    books.request id = .ended (.finished version.name) :=
  real.sound.added version there id by_

/-- **A request that failed has added no version.** -/
theorem failed_added_none {books : Books} (real : Real books) {id : RunId} {why : NotIngested}
    (failed : books.request id = .ended (.failed why)) : ∀ version ∈ books.versions, version.by_ ≠ some id := by
  intro version there by_
  have := added_is_the_end real there by_
  rw [failed] at this
  simp at this

/-- **One at a time.** Two requests for one dataset never both wait for their end. -/
theorem one_at_a_time {books : Books} (real : Real books) {id id' : RunId} {data : DataSetId}
    (one : (id, data) ∈ books.goingOn) (other : (id', data) ∈ books.goingOn) : id = id' :=
  real.sound.alone id id' data one other

end Books
end Ironstar
