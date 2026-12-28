import Ironstar.Feed
import Ironstar.Workflow
import Ironstar.Path

/-!
# Laws

What holds of the functions in `Log`, `Feed`, `Run` and `Workflow`, for every log and every request. What of
it the Rust already does, and where the two are compared, stands in `Realization.lean`.
-/
namespace Ironstar

variable {State Event : Type}

/-- `omega`, on versions and positions as the numbers they are. -/
local macro "num" : tactic => `(tactic| ((try simp only [Version, Position] at *); omega))

/-- Positions are above 0 and grow along the log. -/
def Log.Ordered (log : Log Event) : Prop :=
  (∀ r ∈ log.events, 0 < r.position) ∧ log.events.Pairwise (·.position < ·.position)

/-- The versions within each stream are 1, 2, 3 and so on. -/
def Log.Counted (log : Log Event) : Prop :=
  ∀ stream, (log.ofStream stream).map (·.version) = List.range' 1 (log.versionOf stream)

theorem View.resume_replay (v : View State Event) (first later : List Event) :
    v.replay (first ++ later) = v.resume (v.replay first) later :=
  List.foldl_append

namespace Log

theorem record_length (log : Log Event) (a : Append Event) (t : Time) :
    (log.record a t).length = a.events.length := by simp [record]

theorem record_mem {log : Log Event} {a : Append Event} {t : Time} {r : Recorded Event}
    (h : r ∈ log.record a t) :
    r.stream = a.stream ∧ r.command = a.command ∧ log.lastPosition < r.position := by
  simp only [record, List.mem_mapIdx] at h
  obtain ⟨i, _, rfl⟩ := h
  exact ⟨rfl, rfl, by simp only; num⟩

theorem record_ofStream (log : Log Event) (a : Append Event) (t : Time) :
    (log.record a t).filter (·.stream = a.stream) = log.record a t :=
  List.filter_eq_self.2 fun _ h => decide_eq_true (record_mem h).1

/-- **All or nothing.** After an append the log is as it was, or it has exactly the
events of the request at its end. What was there is never changed. -/
theorem all_or_nothing [IsFinal Event] (log : Log Event) (a : Append Event) (t : Time) :
    (log.append a t).1 = log ∨
    (log.append a t).1 = { log with events := log.events ++ log.record a t } := by
  unfold append; repeat' split
  all_goals first | exact .inl rfl | exact .inr rfl

/-- If the answer is `saved`, the decision was made on the stream as it then was. -/
theorem saved_on_expected [IsFinal Event] {log : Log Event} {a : Append Event} {t : Time} {r : Receipt}
    (h : (log.append a t).2 = .saved r) :
    (log.append a t).1 = { log with events := log.events ++ log.record a t } ∧
    log.versionOf a.stream = a.expected ∧ a.life = log.life ∧
    log.isClosed a.stream = false ∧ (log.read a.stream).receiptOf a.command = none ∧
    r = ⟨⟨log.life, log.lastPosition + a.events.length⟩, a.expected + a.events.length⟩ := by
  unfold append at h ⊢
  split at h
  · simp at h
  next n =>
  split at h
  · simp at h
  next l =>
  split at h
  · simp at h
  next c =>
  split at h
  · simp at h
  next v =>
  rw [not_or, Decidable.not_not] at l
  refine ⟨by rw [ite_eq_right (not_or.2 ⟨not_not_intro l.1, l.2⟩), ite_eq_right c, ite_eq_right v], by num, l.1, by simpa using c, n, by simpa using h.symm⟩

/-- **Any other answer changes nothing.** -/
theorem not_saved_unchanged [IsFinal Event] (log : Log Event) (a : Append Event) (t : Time)
    (h : ∀ r, (log.append a t).2 ≠ .saved r) : (log.append a t).1 = log := by
  unfold append at h ⊢; repeat' split
  all_goals first | rfl | simp_all

theorem receiptOf_saved [IsFinal Event] {log : Log Event} {a : Append Event} {t : Time} {r : Receipt}
    (h : (log.append a t).2 = .saved r) :
    ((log.append a t).1.read a.stream).receiptOf a.command = some r := by
  have s := saved_on_expected h
  have full : (log.record a t).filter (·.command = a.command) = log.record a t :=
    List.filter_eq_self.2 fun _ h => decide_eq_true (record_mem h).2.1
  have pos : 0 < a.events.length := List.length_pos_iff.2 a.notEmpty
  have lastOne : (log.record a t).getLast? = (log.record a t)[a.events.length - 1]? := by
    rw [List.getLast?_eq_getElem?, record_length]
  rw [s.1, s.2.2.2.2.2]; simp only [read, StreamRead.receiptOf, ofStream, List.filter_append]
  rw [record_ofStream, full, List.getLast?_append, lastOne]
  simp only [record, List.getElem?_mapIdx]
  rw [List.getElem?_eq_getElem (by num : a.events.length - 1 < a.events.length)]
  simp only [Option.map_some, Option.some_or]
  have e₁ : log.lastPosition + (a.events.length - 1) + 1 = log.lastPosition + a.events.length := by num
  have e₂ : a.expected + (a.events.length - 1) + 1 = a.expected + a.events.length := by num
  rw [e₁, e₂]

/-- A command that is known stays known with the same receipt, whatever is added. -/
theorem receiptOf_stays [IsFinal Event] {log : Log Event} {stream : StreamId} {id : CommandId} {r : Receipt}
    (b : Append Event) (t : Time) (h : (log.read stream).receiptOf id = some r) :
    ((log.append b t).1.read stream).receiptOf id = some r := by
  cases all_or_nothing log b t with
  | inl e => rw [e]; exact h
  | inr e =>
    by_cases same : b.stream = stream ∧ b.command = id
    · obtain ⟨rfl, rfl⟩ := same
      have : (log.append b t).1 = log := by unfold append; rw [h]
      rw [this]; exact h
    · have none' : ((log.record b t).filter (·.stream = stream)).filter (·.command = id) = [] := by
        refine List.filter_eq_nil_iff.2 fun x hx => ?_
        have m := List.mem_filter.1 hx
        have k := record_mem m.1
        simp only [decide_eq_true_eq] at m ⊢
        exact fun c => same ⟨k.1 ▸ m.2, k.2.1 ▸ c⟩
      rw [e]; simp only [read, StreamRead.receiptOf, ofStream, List.filter_append]
      rw [none', List.append_nil]; exact h

/-- Everything others do between two attempts. -/
def appendAll [IsFinal Event] (log : Log Event) (others : List (Append Event × Time)) : Log Event :=
  others.foldl (fun l o => (l.append o.1 o.2).1) log

/-- **A repetition takes no effect,** however much others have added in between, and
its answer is the first receipt. -/
theorem repeat_is_known [IsFinal Event] (log : Log Event) (a : Append Event) (t t' : Time) (r : Receipt)
    (others : List (Append Event × Time)) (h : (log.append a t).2 = .saved r) :
    ((log.append a t).1.appendAll others).append a t' =
      ((log.append a t).1.appendAll others, .known r) := by
  have k : ∀ l : Log Event, (l.read a.stream).receiptOf a.command = some r →
      ((l.appendAll others).read a.stream).receiptOf a.command = some r := by
    induction others with
    | nil => exact fun _ h => h
    | cons o os ih => exact fun l h => ih _ (receiptOf_stays o.1 o.2 h)
  have := k _ (receiptOf_saved h)
  generalize (log.append a t).1.appendAll others = l at this ⊢
  unfold append; rw [this]

/-- **A command that is sent again after a crash is not decided again.** The request
is lost with the program that held it; the id is enough. -/
theorem sent_again_is_known [IsFinal Event] {Command Refusal : Type} (d : Decider Command State Event Refusal)
    (command : Command) (log : Log Event) (a : Append Event) (t : Time)
    (r : Receipt) (others : List (Append Event × Time)) (h : (log.append a t).2 = .saved r) :
    decideOn d a.stream (((log.append a t).1.appendAll others).read a.stream) a.command command
      = .known r := by
  have k : ∀ l : Log Event, (l.read a.stream).receiptOf a.command = some r →
      ((l.appendAll others).read a.stream).receiptOf a.command = some r := by
    induction others with
    | nil => exact fun _ h => h
    | cons o os ih => exact fun l h => ih _ (receiptOf_stays o.1 o.2 h)
  unfold decideOn; rw [k _ (receiptOf_saved h)]

/-- **A request names what it was decided on.** -/
theorem decided_on_what_was_read [IsFinal Event] {Command Refusal : Type} (d : Decider Command State Event Refusal)
    (command : Command) (log : Log Event) (stream : StreamId) (id : CommandId)
    (a : Append Event) (h : decideOn d stream (log.read stream) id command = .append a) :
    a.stream = stream ∧ a.command = id ∧ a.life = log.life ∧ a.expected = log.versionOf stream := by
  unfold decideOn at h; repeat' split at h
  all_goals first | (injection h with h; subst h; exact ⟨rfl, rfl, rfl, rfl⟩) | simp at h

/-! ### A command that is sent again -/

theorem record_request {log : Log Event} {a : Append Event} {t : Time} {r : Recorded Event}
    (h : r ∈ log.record a t) : r.request = a.request := by
  simp only [record, List.mem_mapIdx] at h
  obtain ⟨i, _, rfl⟩ := h
  rfl

/-- The events of a request are kept as they were asked for. -/
theorem record_events (log : Log Event) (a : Append Event) (t : Time) :
    (log.record a t).map (·.event) = a.events := by
  apply List.ext_getElem?; intro i
  simp only [record, List.getElem?_map, List.getElem?_mapIdx]
  cases a.events[i]? <;> rfl

/-- What `before` reads for the id of a person's command. -/
theorem before_given (log : Log Event) (kind : String) (person : UserId) (value request : String) :
    log.before kind ⟨.given person value, request⟩ =
      match log.events.filter (·.command = .given person value) with
      | [] => .never
      | first :: rest =>
        if first.request = request ∧ first.stream.kind = kind then .same first.stream (first :: rest)
        else .another := rfl

/-- **What was saved is found under its id,** in its stream and with exactly its events. -/
theorem before_saved [IsFinal Event] {log : Log Event} {a : Append Event} {t : Time} {r : Receipt}
    {person : UserId} {value : String} (id : a.command = .given person value)
    (new : log.before a.stream.kind ⟨a.command, a.request⟩ = .never)
    (h : (log.append a t).2 = .saved r) :
    (log.append a t).1.before a.stream.kind ⟨a.command, a.request⟩ = .same a.stream (log.record a t) := by
  have s := (saved_on_expected h).1
  have full : (log.record a t).filter (·.command = a.command) = log.record a t :=
    List.filter_eq_self.2 fun _ h => decide_eq_true (record_mem h).2.1
  rw [s]
  rw [id] at new full ⊢
  rw [before_given] at new ⊢
  have none' : log.events.filter (·.command = .given person value) = [] := by
    split at new
    · assumption
    · split at new <;> simp at new
  simp only [List.filter_append, none', full, List.nil_append]
  cases e : log.record a t with
  | nil =>
    have l := record_length log a t
    rw [e] at l
    exact absurd (List.length_eq_zero_iff.1 l.symm) a.notEmpty
  | cons first rest =>
    have m : first ∈ log.record a t := by rw [e]; exact List.mem_cons_self
    simp [record_request m, (record_mem m).1]


/-- **What is found stays found,** whatever is added: for the same request and in the same
stream, and with nothing more unless somebody adds under the same id. -/
theorem before_stays [IsFinal Event] {log : Log Event} {kind : String} {sent : Sent} {stream : StreamId}
    {events : List (Recorded Event)} (b : Append Event) (t : Time) (h : log.before kind sent = .same stream events) :
    ∃ more, (log.append b t).1.before kind sent = .same stream (events ++ more) ∧
      (b.command ≠ sent.id → more = []) := by
  cases all_or_nothing log b t with
  | inl e => rw [e]; exact ⟨[], by simpa using h, fun _ => rfl⟩
  | inr e =>
    rw [e]
    obtain ⟨id, request⟩ := sent
    cases id with
    | step name => simp [before] at h
    | given person value =>
      rw [before_given] at h ⊢
      refine ⟨(log.record b t).filter (·.command = .given person value), ?_, ?_⟩
      · simp only [List.filter_append]
        split at h
        · simp at h
        · next first rest found =>
          rw [found]
          split at h
          · next same => injection h with s es; subst s; subst es; simp [same]
          · simp at h
      · intro other
        exact List.filter_eq_nil_iff.2 fun x m => by
          simp only [decide_eq_true_eq]; exact fun c => other ((record_mem m).2.1 ▸ c)

/-- **An id that nobody has used is free,** and only such a one: a person's command is
decided exactly when no event in the log bears its id. -/
theorem before_never {log : Log Event} {kind : String} {person : UserId} {value request : String} :
    log.before kind ⟨.given person value, request⟩ = .never ↔
      ∀ r ∈ log.events, r.command ≠ .given person value := by
  rw [before_given]
  split
  · next none' => simpa [List.filter_eq_nil_iff] using none'
  · next first rest found =>
    have m : first ∈ log.events.filter (·.command = .given person value) := by rw [found]; exact List.mem_cons_self
    simp only [List.mem_filter, decide_eq_true_eq] at m
    constructor
    · intro h; split at h <;> simp at h
    · exact fun h => absurd m.2 (h _ m.1)

/-- `before_stays`, for everything that others add in between. -/
theorem before_stays_all [IsFinal Event] {kind : String} {sent : Sent} {stream : StreamId}
    (others : List (Append Event × Time)) {log : Log Event} {events : List (Recorded Event)}
    (h : log.before kind sent = .same stream events) :
    ∃ more, (log.appendAll others).before kind sent = .same stream (events ++ more) ∧
      ((∀ o ∈ others, o.1.command ≠ sent.id) → more = []) := by
  induction others generalizing log events with
  | nil => exact ⟨[], by rw [List.append_nil]; exact h, fun _ => rfl⟩
  | cons o os ih =>
    obtain ⟨more, found, one⟩ := before_stays o.1 o.2 h
    obtain ⟨more', found', all⟩ := ih found
    refine ⟨more ++ more', by rw [← List.append_assoc]; exact found', fun other => ?_⟩
    rw [one (other o List.mem_cons_self), all fun x m => other x (List.mem_cons_of_mem _ m)]; rfl

/-- An id that was saved with another request stays so, whatever is added. -/
theorem another_stays [IsFinal Event] {log : Log Event} {kind : String} {sent : Sent}
    (b : Append Event) (t : Time) (h : log.before kind sent = .another) :
    (log.append b t).1.before kind sent = .another := by
  cases all_or_nothing log b t with
  | inl e => rw [e]; exact h
  | inr e =>
    rw [e]
    obtain ⟨id, request⟩ := sent
    cases id with
    | step name => simp [before] at h
    | given person value =>
      rw [before_given] at h ⊢
      simp only [List.filter_append]
      split at h
      · simp at h
      · next first rest found =>
        rw [found]
        split at h
        · simp at h
        · next other => simp [other]

/-- **An id stands for one request.** Found for one checksum, it is another one for every
other checksum. -/
theorem before_another {log : Log Event} {kind : String} {id : CommandId} {request : String} {stream : StreamId}
    {events : List (Recorded Event)} (other : String) (differs : other ≠ request)
    (h : log.before kind ⟨id, request⟩ = .same stream events) :
    log.before kind ⟨id, other⟩ = .another := by
  cases id with
  | step name => simp [before] at h
  | given person value =>
    rw [before_given] at h ⊢
    split at h
    · simp at h
    · next first rest found =>
      split at h
      · next same => simp [same.1, Ne.symm differs]
      · simp at h

/-- **An id stands for one kind of stream.** Found for one kind, it is another one's for
every other kind, also with the same checksum. -/
theorem before_other_kind {log : Log Event} {kind : String} {sent : Sent} {stream : StreamId}
    {events : List (Recorded Event)} (other : String) (differs : other ≠ kind)
    (h : log.before kind sent = .same stream events) : log.before other sent = .another := by
  obtain ⟨id, request⟩ := sent
  cases id with
  | step name => simp [before] at h
  | given person value =>
    rw [before_given] at h ⊢
    split at h
    · simp at h
    · next first rest found =>
      split at h
      · next same => simp [same.2, Ne.symm differs]
      · simp at h

theorem versionOf_grows [IsFinal Event] (log : Log Event) (b : Append Event) (t : Time) (stream : StreamId) :
    log.versionOf stream ≤ (log.append b t).1.versionOf stream := by
  cases all_or_nothing log b t with
  | inl e => rw [e]; exact Nat.le_refl _
  | inr e => rw [e]; simp [versionOf, ofStream]

/-- **A decision that came too late stays too late.** Whatever others add, the same
request is never saved afterwards. -/
theorem conflict_lasts [IsFinal Event] (log : Log Event) (a : Append Event) (t' : Time) (r : Receipt)
    (others : List (Append Event × Time)) (h : a.expected < log.versionOf a.stream) :
    ((log.appendAll others).append a t').2 ≠ .saved r := by
  have g : ∀ l : Log Event, a.expected < l.versionOf a.stream →
      a.expected < (l.appendAll others).versionOf a.stream := by
    induction others with
    | nil => exact fun _ h => h
    | cons o os ih => exact fun l h => ih _ (Nat.lt_of_lt_of_le h (versionOf_grows l o.1 o.2 _))
  intro s
  have := (saved_on_expected s).2.1
  have := g log h
  num

/-- **Two decisions on one version: only one is saved.** -/
theorem second_decision_not_saved [IsFinal Event] (log : Log Event) (a b : Append Event) (t t' : Time) (r r' : Receipt)
    (others : List (Append Event × Time))
    (same : b.stream = a.stream) (version : b.expected = a.expected)
    (h : (log.append a t).2 = .saved r) :
    (((log.append a t).1.appendAll others).append b t').2 ≠ .saved r' := by
  apply conflict_lasts
  have s := saved_on_expected h
  have pos : 0 < a.events.length := List.length_pos_iff.2 a.notEmpty
  have v := s.2.1
  rw [s.1, same, version]
  simp only [versionOf, ofStream, List.filter_append, List.length_append] at v ⊢
  rw [record_ofStream, record_length]
  num

theorem le_lastPosition {log : Log Event} (o : log.Ordered) {r : Recorded Event}
    (h : r ∈ log.events) : r.position ≤ log.lastPosition := by
  obtain ⟨before, z, e⟩ := List.eq_nil_or_concat log.events |>.resolve_left (List.ne_nil_of_mem h)
  replace o := o.2; unfold lastPosition
  rw [e] at h o ⊢
  simp only [List.concat_eq_append, List.getLast?_append, List.getLast?_singleton, Option.some_or,
    Option.map_some, Option.getD_some]
  simp only [List.concat_eq_append, List.mem_append, List.mem_singleton] at h
  rw [List.concat_eq_append, List.pairwise_append] at o
  cases h with
  | inl h => exact Nat.le_of_lt (o.2.2 r h z (by simp))
  | inr h => exact h ▸ Nat.le_refl _

/-- **Order is kept,** so nothing new ever appears behind a reader. -/
theorem append_ordered [IsFinal Event] (log : Log Event) (a : Append Event) (t : Time) (o : log.Ordered) :
    (log.append a t).1.Ordered := by
  cases all_or_nothing log a t with
  | inl h => rw [h]; exact o
  | inr h =>
    rw [h]
    refine ⟨fun r hr => ?_, List.pairwise_append.2 ⟨o.2, ?_, ?_⟩⟩
    · cases List.mem_append.1 hr with
      | inl hr => exact o.1 r hr
      | inr hr => exact Nat.zero_lt_of_lt (record_mem hr).2.2
    · rw [List.pairwise_iff_getElem]; intro i j hi hj hij
      simp only [record, List.getElem_mapIdx]
      exact Nat.succ_lt_succ (Nat.add_lt_add_left hij _)
    · intro x hx y hy; exact Nat.lt_of_le_of_lt (le_lastPosition o hx) (record_mem hy).2.2

/-- **Counting is kept.** -/
theorem append_counted [IsFinal Event] (log : Log Event) (a : Append Event) (t : Time) (c : log.Counted) :
    (log.append a t).1.Counted := by
  by_cases s : ∃ r, (log.append a t).2 = .saved r
  · obtain ⟨r, s⟩ := s
    have s := saved_on_expected s
    intro stream
    rw [s.1]; simp only [versionOf, ofStream, List.filter_append, List.map_append, List.length_append]
    have c := c stream; simp only [versionOf, ofStream] at c
    rw [c]
    by_cases e : a.stream = stream
    · subst e
      have v := s.2.1; simp only [versionOf, ofStream] at v
      rw [record_ofStream, record_length, v, ← List.range'_append_1]
      congr 1
      apply List.ext_getElem
      · simp [record]
      · intro i _ _; simp [record]; num
    · have none' : (log.record a t).filter (·.stream = stream) = [] :=
        List.filter_eq_nil_iff.2 fun x hx => by
          simp only [decide_eq_true_eq]; exact fun h => e ((record_mem hx).1 ▸ h)
      simp [none']
  · rw [not_saved_unchanged log a t fun r h => s ⟨r, h⟩]; exact c

/-- **Catching up is enough.** What a reader has up to his place, with what `after`
gives him, is the whole log: nothing missing, nothing twice, in order. -/
theorem after_completes (log : Log Event) (place : Place) (later : List (Recorded Event))
    (o : log.Ordered) (h : log.after place = .events later) :
    log.events.filter (·.position ≤ place.position) ++ later = log.events := by
  unfold after at h; split at h
  · next =>
    injection h with h; subst h
    replace o := o.2
    generalize log.events = es at o
    induction es with
    | nil => rfl
    | cons e es ih =>
      rw [List.pairwise_cons] at o
      by_cases c : e.position ≤ place.position
      · simp only [List.filter_cons, c, decide_true, ite_true, List.cons_append,
          decide_eq_true_eq, Nat.not_lt.2 c, ite_false]
        exact congrArg _ (ih o.2)
      · have none' : es.filter (·.position ≤ place.position) = [] :=
          List.filter_eq_nil_iff.2 fun x hx => by have := o.1 x hx; simp; num
        have all' : es.filter (place.position < ·.position) = es :=
          List.filter_eq_self.2 fun x hx => by have := o.1 x hx; simp; num
        have c' : place.position < e.position := by num
        simp [c, c', none', all']
  · simp at h

/-- **A new reader gets everything.** -/
theorem after_beginning (log : Log Event) (o : log.Ordered) :
    log.after ⟨log.life, 0⟩ = .events log.events := by
  have : log.events.filter (0 < ·.position) = log.events :=
    List.filter_eq_self.2 fun r h => decide_eq_true (o.1 r h)
  simp [after, this]

/-- **An empty log is in order,** and so is every log that was filled by `append`. -/
theorem empty_ordered (life : Life) : (⟨life, []⟩ : Log Event).Ordered := ⟨by simp, .nil⟩

theorem empty_counted (life : Life) : (⟨life, []⟩ : Log Event).Counted := by
  intro stream; simp [ofStream, versionOf]

/-- **A stream that has ended stays so,** whatever others add. -/
theorem closed_stays_closed [IsFinal Event] (log : Log Event) (stream : StreamId)
    (others : List (Append Event × Time)) (h : log.isClosed stream = true) :
    (log.appendAll others).isClosed stream = true := by
  induction others generalizing log with
  | nil => exact h
  | cons o os ih =>
    refine ih _ ?_
    show (log.append o.1 o.2).1.isClosed stream = true
    cases all_or_nothing log o.1 o.2 with
    | inl e => rw [e]; exact h
    | inr e =>
      rw [e]; simp only [isClosed, ofStream, List.filter_append, List.any_append] at h ⊢
      rw [h]; rfl

/-- **After an end nothing more is saved** on the stream. -/
theorem nothing_after_an_end [IsFinal Event] (log : Log Event) (a : Append Event) (t : Time) (r : Receipt)
    (others : List (Append Event × Time)) (h : log.isClosed a.stream = true) :
    ((log.appendAll others).append a t).2 ≠ .saved r := fun s => by
  have c := (saved_on_expected s).2.2.2.1
  rw [closed_stays_closed log _ others h] at c
  exact absurd c (by simp)

/-- **A reader of another life gets no events,** so two histories never mix. -/
theorem other_life_starts_again (log : Log Event) (place : Place) (h : place.life ≠ log.life) :
    log.after place = .startAgain log.life := by simp [after, h]

/-- A request to add names the stream, the id and the checksum that it was decided for. -/
theorem decideOn_append {Command Refusal : Type} (d : Decider Command State Event Refusal) (stream : StreamId)
    (read : Log.StreamRead Event) (id : CommandId) (command : Command) (request : String) (a : Append Event)
    (h : decideOn d stream read id command request = .append a) :
    a.stream = stream ∧ a.command = id ∧ a.request = request := by
  unfold decideOn at h; repeat' split at h
  all_goals first | (injection h with h; subst h; exact ⟨rfl, rfl, rfl⟩) | simp at h

end Log

/-! ## Laws of the feed -/

/-- What the page shows is what the log gives up to its place. A page of another life
is neither right nor wrong: `look` builds it again. -/
def Page.Right (v : View State (Recorded Event)) (log : Log Event) (page : Page State) : Prop :=
  page.place.life = log.life →
    page.place.position ≤ log.lastPosition ∧
    page.state = v.replay (log.events.filter (·.position ≤ page.place.position))

theorem Page.blank_right (v : View State (Recorded Event)) (log : Log Event) (life : Life)
    (o : log.Ordered) : (Page.blank v life).Right v log := by
  intro _
  have : log.events.filter (·.position ≤ 0) = [] :=
    List.filter_eq_nil_iff.2 fun r h => by
      simp only [decide_eq_true_eq]; exact Nat.not_le.2 (o.1 r h)
  refine ⟨Nat.zero_le _, ?_⟩
  show v.initial = v.replay (log.events.filter (·.position ≤ 0))
  rw [this]; rfl

theorem Page.add_all (v : View State (Recorded Event)) (log : Log Event) (page : Page State)
    (later : List (Recorded Event)) (o : log.Ordered) (h : page.Right v log)
    (e : log.after page.place = .events later) :
    (page.add v later).place = log.last ∧ (page.add v later).state = v.replay log.events := by
  have c : page.place.life = log.life ∧ page.place.position ≤ log.lastPosition := by
    unfold Log.after at e; split at e
    · next c => exact c
    · simp at e
  have whole := Log.after_completes log page.place later o e
  refine ⟨?_, ?_⟩
  · have p : (later.getLast?.map (·.position)).getD page.place.position = log.lastPosition := by
      cases l : later.getLast? with
      | some z =>
        unfold Log.lastPosition
        rw [← whole, List.getLast?_append, l]; rfl
      | none =>
        have : later = [] := List.getLast?_eq_none_iff.1 l
        subst this
        rw [List.append_nil] at whole
        refine Nat.le_antisymm c.2 ?_
        unfold Log.lastPosition
        cases z : log.events.getLast? with
        | none => simp
        | some z' =>
          have m := List.mem_of_getLast? z
          rw [← whole] at m
          exact of_decide_eq_true (List.mem_filter.1 m).2
    show Place.mk page.place.life _ = Place.mk log.life log.lastPosition
    rw [c.1, p]
  · show v.resume page.state later = _
    rw [(h c.1).2, ← View.resume_replay, whole]

/-- **One look is enough.** Whatever was lost before, the page then shows the whole
log. -/
theorem Page.look_shows_all (v : View State (Recorded Event)) (log : Log Event)
    (page : Page State) (o : log.Ordered) (h : page.Right v log) :
    (page.look v log).place = log.last ∧ (page.look v log).state = v.replay log.events := by
  unfold look; split
  · next later e => exact page.add_all v log later o h e
  · next life e =>
    have : life = log.life := by
      unfold Log.after at e; split at e
      · simp at e
      · injection e with e; exact e.symm
    subst this
    have b := Log.after_beginning log o
    rw [b]
    exact (Page.blank v log.life).add_all v log _ o (Page.blank_right v log _ o) b

/-- **What is added makes no page wrong.** It is only behind. -/
theorem Page.right_after_append [IsFinal Event] (v : View State (Recorded Event)) (log : Log Event)
    (page : Page State) (a : Append Event) (t : Time) (o : log.Ordered) (h : page.Right v log) :
    page.Right v (log.append a t).1 := by
  cases Log.all_or_nothing log a t with
  | inl e => rw [e]; exact h
  | inr e =>
    have o' := Log.append_ordered log a t o
    rw [e] at o' ⊢
    intro life
    have ⟨behind, shows⟩ := h life
    have none' : (log.record a t).filter (·.position ≤ page.place.position) = [] :=
      List.filter_eq_nil_iff.2 fun r hr => by
        have := (Log.record_mem hr).2.2
        simp only [decide_eq_true_eq]
        exact Nat.not_le.2 (Nat.lt_of_le_of_lt behind this)
    refine ⟨?_, by simp only [List.filter_append, none', List.append_nil]; exact shows⟩
    refine Nat.le_trans behind ?_
    unfold Log.lastPosition
    cases l : log.events.getLast? with
    | none => simp
    | some z =>
      have m : z ∈ log.events ++ log.record a t := List.mem_append_left _ (List.mem_of_getLast? l)
      exact Log.le_lastPosition o' m

theorem Page.right_after_look (v : View State (Recorded Event)) (log : Log Event)
    (page : Page State) (o : log.Ordered) (h : page.Right v log) : (page.look v log).Right v log := by
  intro _
  have s := page.look_shows_all v log o h
  rw [s.1, s.2]
  refine ⟨Nat.le_refl _, ?_⟩
  show _ = v.replay (log.events.filter (·.position ≤ log.lastPosition))
  rw [List.filter_eq_self.2 fun r hr => decide_eq_true (Log.le_lastPosition o hr)]

/-- **A page that arrives late does no harm.** -/
theorem Page.newest_right (v : View State (Recorded Event)) (log : Log Event)
    (shown arrived : Page State) (h : shown.Right v log) (h' : arrived.Right v log) :
    (shown.newest arrived).Right v log := by
  unfold newest; split <;> assumption

/-- **It never goes back** within one life, neither by what arrives nor by looking. -/
theorem Page.newest_forward (shown arrived : Page State)
    (life : arrived.place.life = shown.place.life) :
    shown.place.position ≤ (shown.newest arrived).place.position := by
  unfold newest; split
  · exact Nat.le_refl _
  · next c => exact Nat.le_of_lt (Nat.not_le.1 fun h => c ⟨life, h⟩)

/-- **After the log was put back** the page that comes from it is shown. -/
theorem Page.newest_other_life (shown arrived : Page State)
    (life : arrived.place.life ≠ shown.place.life) : shown.newest arrived = arrived := by
  simp [newest, life]

theorem Page.look_forward (v : View State (Recorded Event)) (log : Log Event) (page : Page State)
    (o : log.Ordered) (life : page.place.life = log.life) (h : page.Right v log) :
    page.place.position ≤ (page.look v log).place.position := by
  rw [(page.look_shows_all v log o h).1]; exact (h life).1

/-- **A page is woken exactly if it follows what has changed.** -/
theorem woken_iff {Reader : Type} (followers : List (Reader × List Interest)) (changed : StreamId)
    (reader : Reader) :
    reader ∈ woken followers changed ↔
      ∃ follows, (reader, follows) ∈ followers ∧ ∃ i ∈ follows, i.covers changed = true := by
  simp [woken]

/-- **What passes never changes the page.** -/
theorem Page.beside_state {Value : Type} (page : Page State) (goesOn : State → Bool)
    (value : Option Value) : (page.beside goesOn value).1 = page.state := rfl

section
variable {Input Table Failure Work : Type}

/-! ## Laws of a run -/

/-- **An end stands,** whatever is written after it. -/
theorem Run.end_stands (outcome : Outcome Table Failure)
    (later : List (RunEvent Input Table Failure)) :
    later.foldl Run.evolve (.ended outcome) = .ended outcome := by
  induction later with
  | nil => rfl
  | cons e es ih => exact ih

/-- **A run decides on one event at a time.** So nothing can follow its end within
one request; that nothing follows it later is `Log.nothing_after_an_end`. -/
theorem Run.one_event_at_most [UsesData Input] (usable : List DataRef) [DecidableEq Table] [DecidableEq Failure]
    (command : RunCommand Input Table Failure) (run : Run Input Table Failure)
    (events : List (RunEvent Input Table Failure)) (h : Run.decide usable command run = .ok events) :
    events.length ≤ 1 := by
  unfold Run.decide at h
  repeat' split at h
  all_goals first | (injection h with h; subst h; simp) | simp at h

/-! ## Laws of the workflow -/

/-- The workflows of a file are exactly those that its events ask for: none is missing,
none is there twice, and none without a request. -/
def File.Complete [Asks Event Work] (file : File Event Work) : Prop :=
  file.started = askedFor file.log.events

/-- **Both or neither.** Whatever is saved, by whomever, the file stays complete. -/
theorem File.append_complete [IsFinal Event] [Asks Event Work] (file : File Event Work)
    (a : Append Event) (now : Time) (h : file.Complete) : (file.append a now).1.Complete := by
  unfold append; split
  next log receipt e =>
    have s := (Log.saved_on_expected (r := receipt) (by rw [e])).1
    rw [e] at s; simp only at s; subst s
    simp only [Complete, askedFor, List.filterMap_append] at h ⊢
    rw [h]
  next log answer n e =>
    have u := Log.not_saved_unchanged file.log a now fun x h => n x (by rw [e] at h; exact h)
    rw [e] at u; simp only at u; subst u
    exact h

/-- **A repetition starts nothing,** and its answer is the first receipt. -/
theorem File.repeat_starts_nothing [IsFinal Event] [Asks Event Work] (file : File Event Work)
    (a : Append Event) (now : Time) (receipt : Receipt)
    (h : (file.log.read a.stream).receiptOf a.command = some receipt) :
    file.append a now = (file, .known receipt) := by
  have : file.log.append a now = (file.log, .known receipt) := by unfold Log.append; rw [h]
  unfold append; rw [this]

/-- **The attempts come to an end.** When none is left, the run gets its outcome. -/
theorem last_attempt_finishes (again : Failure → Bool) (timeout : Failure) (asked : Bool)
    (result : Attempted Table Failure) :
    afterAttempt again timeout asked 0 result ≠ .attempt := by
  cases result <;> simp [afterAttempt, afterAttempt.ifNotMade] <;> split <;> simp

end

/-! ## The path -/

section Path
variable {Input Made Table Result Failure : Type} [UsesData Input] [DecidableEq Result] [DecidableEq Failure]

omit [UsesData Input] [DecidableEq Result] [DecidableEq Failure] in
/-- After an attempt there is another one only if some are left, and an end as canceled
only if somebody asked for it. -/
theorem afterAttempt_or (again : Failure → Bool) (timeout : Failure) (asked : Bool) (left : Nat)
    (x : Attempted Result Failure) :
    (afterAttempt again timeout asked left x = .attempt ∧ left ≠ 0) ∨
      ∃ o, afterAttempt again timeout asked left x = .finish o ∧ (o = .canceled → asked = true) := by
  have t : ∀ (f : Failure) (w : Bool),
      (afterAttempt.ifNotMade (Table := Result) asked left f w = .attempt ∧ left ≠ 0) ∨
        ∃ o, afterAttempt.ifNotMade (Table := Result) asked left f w = .finish o ∧ (o = .canceled → asked = true) := by
    intro f w
    unfold afterAttempt.ifNotMade
    split
    · next h => exact .inr ⟨_, rfl, fun _ => h⟩
    · split
      · next h => simp at h; exact .inl ⟨rfl, h.2⟩
      · exact .inr ⟨_, rfl, by simp⟩
  cases x with
  | made r => exact .inr ⟨_, rfl, by simp⟩
  | failed f => exact t f _
  | timedOut => exact t _ _

omit [UsesData Input] [DecidableEq Result] [DecidableEq Failure] in
theorem Run.stays_present (events : List (RunEvent Input Result Failure)) (run : Run Input Result Failure)
    (h : run ≠ .absent) : events.foldl Run.evolve run ≠ .absent := by
  induction events generalizing run with
  | nil => exact h
  | cons e es ih =>
    refine ih _ ?_
    cases run <;> cases e <;> simp_all [Run.evolve]

/-- A cancel leaves the number of steps as it is. -/
theorem Plan.cancel_keeps (plan : Plan Input Made Table Result Failure)
    (state : Run Input Result Failure × Carried Result Failure) :
    plan.stepsLeft (plan.happen state .cancelAsked) = plan.stepsLeft state := by
  obtain ⟨run, tried, last⟩ := state
  cases run with
  | absent => rfl
  | ended o => rfl
  | waiting i a => cases a <;> rfl
  | running i a => cases a <;> cases last <;> rfl

/-- Every step of the workflow brings the end nearer. -/
theorem Plan.step_nearer (plan : Plan Input Made Table Result Failure)
    (state : Run Input Result Failure × Carried Result Failure) (answer : Attempted Made Failure) :
    plan.stepsLeft (plan.happen state (.carried answer)) ≤ plan.stepsLeft state - 1 := by
  obtain ⟨run, tried, last⟩ := state
  cases run with
  | absent => simp [happen, next, stepsLeft]
  | ended o => simp [happen, next, stepsLeft]
  | waiting i a => cases last <;> simp [happen, next, stepsLeft, Run.given, Run.decide, Run.evolve] <;> omega
  | running i a =>
    have ends : ∀ o : Outcome Result Failure, (o = .canceled → a = true) →
        (Run.running i a : Run Input Result Failure).given (.finish o) = .ended o := by
      intro o h
      cases o <;> cases a <;> simp_all [Run.given, Run.decide, Run.evolve]
    cases last with
    | none =>
      cases a
      · simp only [happen, next, beforeAttempt, stepsLeft, Carried.after, Bool.false_eq_true, ite_false]
        omega
      · simp only [happen, next, beforeAttempt, ite_true, ends .canceled (fun _ => rfl), stepsLeft]
        omega
    | some x =>
      rcases afterAttempt_or plan.again plan.timeout a (plan.retries + 1 - tried) x with ⟨e, l⟩ | ⟨o, e, h⟩
      · simp only [happen, next, e, stepsLeft, Carried.after]; omega
      · simp only [happen, next, e, ends o h, stepsLeft]; omega

/-- **Every run ends.** Whatever the worker answers at each attempt, and whenever and
however often a cancel is asked for: after as many steps of its workflow as were left,
the run has an end. From a request that is the number of retries and three more. -/
theorem Plan.every_run_ends (plan : Plan Input Made Table Result Failure) (events : List (Happens Made Failure))
    (state : Run Input Result Failure × Carried Result Failure)
    (exists_ : state.1 ≠ .absent) (enough : plan.stepsLeft state ≤ (events.filter (·.isStep)).length) :
    ∃ outcome, (events.foldl plan.happen state).1 = .ended outcome := by
  induction events generalizing state with
  | nil =>
    obtain ⟨run, tried, last⟩ := state
    cases run with
    | absent => exact absurd rfl exists_
    | ended o => exact ⟨o, rfl⟩
    | waiting i a => simp [stepsLeft] at enough
    | running i a => cases last <;> simp [stepsLeft] at enough
  | cons e es ih =>
    have stays : (plan.happen state e).1 ≠ .absent := by
      obtain ⟨run, tried, last⟩ := state
      have given : ∀ c : RunCommand Input Result Failure, run.given c ≠ .absent := by
        intro c; unfold Run.given; split
        · exact Run.stays_present _ _ exists_
        · exact exists_
      cases e with
      | cancelAsked => exact given _
      | carried answer => simp only [happen]; split <;> first | exact given _ | exact exists_
    refine ih _ stays ?_
    cases e with
    | cancelAsked => rw [plan.cancel_keeps]; simpa [Happens.isStep] using enough
    | carried answer =>
      have := plan.step_nearer state answer
      have more : ((Happens.carried answer :: es).filter (·.isStep)).length = (es.filter (·.isStep)).length + 1 := rfl
      omega

omit [UsesData Input] [DecidableEq Result] [DecidableEq Failure] in
/-- **A run that is given up ends too,** after two steps at most: as canceled where somebody has asked for
that, and otherwise with the failure. An end that it has already stands. -/
theorem Run.broken_off_ends [UsesData Input] [DecidableEq Result] [DecidableEq Failure] (failure : Failure)
    (run : Run Input Result Failure) (exists_ : run ≠ .absent) :
    (run.breakOff failure).breakOff failure = match run with
      | .waiting _ asked | .running _ asked => .ended (if asked then .canceled else .failed failure)
      | r => r := by
  cases run with
  | absent => exact absurd rfl exists_
  | ended o => rfl
  | waiting i a => cases a <;> rfl
  | running i a => cases a <;> rfl

/-! ### A request for a run that is sent again -/

omit [UsesData Input] [DecidableEq Result] [DecidableEq Failure] in
theorem File.append_log [IsFinal Event] [Asks Event Input] (file : File Event Input) (a : Append Event) (t : Time) :
    (file.append a t).1.log = (file.log.append a t).1 := by
  unfold append; split <;> next e => simp [e]

/-- Everything others do to the file between two commands. -/
def File.appendAll [IsFinal Event] [Asks Event Input] (file : File Event Input)
    (others : List (Append Event × Time)) : File Event Input :=
  others.foldl (fun f o => (f.append o.1 o.2).1) file

omit [UsesData Input] [DecidableEq Result] [DecidableEq Failure] in
/-- An event that is in the file stays there. -/
theorem File.event_stays [IsFinal Event] [Asks Event Input] {r : Recorded Event}
    (others : List (Append Event × Time)) {file : File Event Input} (h : r ∈ file.log.events) :
    r ∈ (file.appendAll others).log.events := by
  induction others generalizing file with
  | nil => exact h
  | cons o os ih =>
    refine ih (file := (file.append o.1 o.2).1) ?_
    rw [File.append_log]
    cases Log.all_or_nothing file.log o.1 o.2 with
    | inl e => rw [e]; exact h
    | inr e => rw [e]; exact List.mem_append_left _ h

/-- Under an id that an event bears already, a command changes nothing: no event and no
workflow is added, whatever the command, the run and the checksum. -/
theorem File.give_used (file : File (RunEvent Input Result Failure) Input) (run : RunId) (person : UserId)
    (value : String) (command : RunCommand Input Result Failure) (now : Time) (usable : List DataRef)
    (request : String) {r : Recorded (RunEvent Input Result Failure)} (m : r ∈ file.log.events)
    (used : r.command = .given person value) :
    file.give run (.given person value) command now usable request = file := by
  unfold give
  split
  · split
    · rfl
    · rfl
    · next never => exact absurd used (Log.before_never.1 never r m)
  · rfl

/-- **A request that is sent again starts no second run.** Once a person's command has
changed the file, nothing that comes under its id changes it again, whichever run it
names, whatever it asks for, and whatever others have added in between. -/
theorem File.sent_again_starts_nothing (file : File (RunEvent Input Result Failure) Input) (run other : RunId)
    (person : UserId) (value : String) (command again : RunCommand Input Result Failure) (now later : Time)
    (usable usable' : List DataRef) (request request' : String)
    (others : List (Append (RunEvent Input Result Failure) × Time))
    (h : file.give run (.given person value) command now usable request ≠ file) :
    ((file.give run (.given person value) command now usable request).appendAll others).give other
        (.given person value) again later usable' request' =
      (file.give run (.given person value) command now usable request).appendAll others := by
  have wrote : ∃ r ∈ (file.give run (.given person value) command now usable request).log.events,
      r.command = .given person value := by
    unfold give at h ⊢
    split at h
    · next his =>
      split at h
      · exact absurd rfl h
      · exact absurd rfl h
      · next never =>
        split at h
        · next a d =>
          simp only [his, ite_true]
          have id := (Log.decideOn_append _ _ _ _ _ _ _ d).2.1
          rw [File.append_log]
          cases Log.all_or_nothing file.log a now with
          | inr e =>
            rw [e]
            have l := Log.record_length file.log a now
            have pos := List.length_pos_iff.2 a.notEmpty
            have m := List.getElem_mem (l := file.log.record a now) (n := 0) (by omega)
            exact ⟨_, List.mem_append_right _ m, (Log.record_mem m).2.1.trans id⟩
          | inl e =>
            exfalso; apply h
            unfold append; split
            · next log' receipt s =>
              have t := (Log.saved_on_expected (r := receipt) (by rw [s])).1
              have l := Log.record_length file.log a now
              have pos := List.length_pos_iff.2 a.notEmpty
              have c := congrArg (·.events.length) (e.symm.trans t)
              simp only [List.length_append] at c
              omega
            · next log' answer _ s => rw [s] at e; simp only at e; subst e; rfl
        · exact absurd rfl h
    · exact absurd rfl h
  obtain ⟨r, m, used⟩ := wrote
  exact File.give_used _ _ _ _ _ _ _ _ (File.event_stays others m) used

end Path

end Ironstar
