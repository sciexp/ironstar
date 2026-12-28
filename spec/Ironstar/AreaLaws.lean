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
    obtain ⟨position, ⟨kind, id⟩, version, command, request, time, event⟩ := r
    by_cases k : kind = area.kind
    · by_cases i : id = stream
      · subst k; subst i; simp [Area.all, change_lookup]
      · have i' : ¬ stream = id := fun e => i e.symm
        simp [Area.all, change_lookup, k, i, i']
    · simp [Area.all, k]

/-- **Nobody gives another's command.** -/
theorem Area.only_its_giver [IsFinal Event] (area : Area Command State Event Refusal) (log : Log Event)
    (stream : String) (id : CommandId) (command : Command) (now : Time) (request : String)
    (h : id.actor ≠ area.giver command) :
    area.give log stream id command now request = (log, .notYours) := by
  simp [give, h]

/-- **Whatever comes of a command, the log only grows, and only by what is said.** -/
theorem Area.log_grows [IsFinal Event] (area : Area Command State Event Refusal) (log : Log Event)
    (stream : String) (id : CommandId) (command : Command) (now : Time) (request : String) :
    ∃ new, (area.give log stream id command now request).1.events = log.events ++ new ∧
      ((∀ events, (area.give log stream id command now request).2 ≠ .wrote events) → new = []) := by
  unfold give
  split
  · exact ⟨[], by simp⟩
  · split
    · exact ⟨[], by simp⟩
    · exact ⟨[], by simp⟩
    · split
      · exact ⟨[], by simp⟩
      · exact ⟨[], by simp⟩
      · exact ⟨[], by simp⟩
      · next append _ =>
        split
        · next log' receipt e =>
          have s := (Log.saved_on_expected (r := receipt) (by rw [e])).1
          rw [e] at s; simp only at s; subst s
          exact ⟨log.record append now, rfl, fun h => absurd rfl (h _)⟩
        · next log' answer n e =>
          have u := Log.not_saved_unchanged log append now fun x h => n x (by rw [e] at h; exact h)
          rw [e] at u; simp only at u; subst u
          exact ⟨[], by simp⟩

/-! ## A command that is sent again -/

/-- A request to add names the stream, the id and the checksum that it was decided for. -/
theorem decideOn_append (d : Decider Command State Event Refusal) (stream : StreamId)
    (read : Log.StreamRead Event) (id : CommandId) (command : Command) (request : String) (a : Append Event)
    (h : decideOn d stream read id command request = .append a) :
    a.stream = stream ∧ a.command = id ∧ a.request = request := by
  unfold decideOn at h; repeat' split at h
  all_goals first | (injection h with h; subst h; exact ⟨rfl, rfl, rfl⟩) | simp at h

/-- **What a command wrote is found under its id,** in the stream that it named. -/
theorem Area.wrote_is_found [IsFinal Event] (area : Area Command State Event Refusal) (log : Log Event)
    (stream : String) (person : UserId) (value : String) (command : Command) (now : Time) (request : String)
    (events : List Event)
    (h : (area.give log stream (.given person value) command now request).2 = .wrote events) :
    ∃ recorded, (area.give log stream (.given person value) command now request).1.before area.kind
        ⟨.given person value, request⟩ = .same ⟨area.kind, stream⟩ recorded ∧
      recorded.map (·.event) = events := by
  generalize hg : area.give log stream (.given person value) command now request = result at h ⊢
  obtain ⟨log', answer⟩ := result
  simp only at h; subst h
  unfold give at hg
  split at hg
  · simp at hg
  · split at hg
    · simp at hg
    · simp at hg
    · next never =>
      split at hg
      · simp at hg
      · simp at hg
      · simp at hg
      · next a d =>
        split at hg
        · next log'' receipt e =>
          injection hg with l w; subst l; injection w with w; subst w
          have p := decideOn_append _ _ _ _ _ _ _ d
          have sv : (log.append a now).2 = .saved receipt := by rw [e]
          have b := Log.before_saved (person := person) (value := value) p.2.1
            (by rw [p.1, p.2.1, p.2.2]; exact never) sv
          rw [e] at b; simp only at b
          rw [p.1, p.2.1, p.2.2] at b
          exact ⟨log.record a now, b, Log.record_events ..⟩
        · simp at hg

/-- **A command that is sent again is not decided again,** whichever stream it names the
second time, whatever it then asks for, and whatever others have added in between. A command
that begins something gets a new stream each time it comes, so this is what keeps a
repetition from beginning a second one. -/
theorem Area.sent_again_is_known [IsFinal Event] (area : Area Command State Event Refusal) (log : Log Event)
    (stream other : String) (person : UserId) (value : String) (command again : Command) (now later : Time)
    (request : String) (events : List Event) (others : List (Append Event × Time))
    (his : area.giver again = .person)
    (h : (area.give log stream (.given person value) command now request).2 = .wrote events) :
    area.give ((area.give log stream (.given person value) command now request).1.appendAll others) other
        (.given person value) again later request =
      ((area.give log stream (.given person value) command now request).1.appendAll others, .known) := by
  obtain ⟨recorded, found, _⟩ := area.wrote_is_found log stream person value command now request events h
  generalize (area.give log stream (.given person value) command now request).1 = saved at found ⊢
  have stays : ∀ (l : Log Event) (es : List (Recorded Event)),
      l.before area.kind ⟨.given person value, request⟩ = .same ⟨area.kind, stream⟩ es →
      ∃ es', (l.appendAll others).before area.kind ⟨.given person value, request⟩ = .same ⟨area.kind, stream⟩ es' := by
    induction others with
    | nil => exact fun l es h => ⟨es, h⟩
    | cons o os ih =>
      intro l es h
      obtain ⟨more, m, _⟩ := Log.before_stays o.1 o.2 h
      exact ih _ _ m
  obtain ⟨es', k⟩ := stays saved recorded found
  simp [give, CommandId.actor, his, k]

/-- **Sent again with another request, it is refused,** and nothing is added. -/
theorem Area.another_is_refused [IsFinal Event] (area : Area Command State Event Refusal) (log : Log Event)
    (stream other : String) (person : UserId) (value : String) (command again : Command) (now later : Time)
    (request changed : String) (events : List Event) (others : List (Append Event × Time))
    (his : area.giver again = .person) (differs : changed ≠ request)
    (h : (area.give log stream (.given person value) command now request).2 = .wrote events) :
    area.give ((area.give log stream (.given person value) command now request).1.appendAll others) other
        (.given person value) again later changed =
      ((area.give log stream (.given person value) command now request).1.appendAll others, .another) := by
  obtain ⟨recorded, found, _⟩ := area.wrote_is_found log stream person value command now request events h
  generalize (area.give log stream (.given person value) command now request).1 = saved at found ⊢
  have stays : ∀ (l : Log Event) (es : List (Recorded Event)),
      l.before area.kind ⟨.given person value, request⟩ = .same ⟨area.kind, stream⟩ es →
      ∃ es', (l.appendAll others).before area.kind ⟨.given person value, request⟩ = .same ⟨area.kind, stream⟩ es' := by
    induction others with
    | nil => exact fun l es h => ⟨es, h⟩
    | cons o os ih =>
      intro l es h
      obtain ⟨more, m, _⟩ := Log.before_stays o.1 o.2 h
      exact ih _ _ m
  obtain ⟨es', k⟩ := stays saved recorded found
  simp [give, CommandId.actor, his, Log.before_another changed differs k]

/-- **A command that saved nothing has left nothing,** not even its id. Refused, with
nothing to do, or not saved, the log is as it was: the command is decided again when it
comes again, and its id can then stand for another request. -/
theorem Area.unsaved_leaves_nothing [IsFinal Event] (area : Area Command State Event Refusal) (log : Log Event)
    (stream : String) (id : CommandId) (command : Command) (now : Time) (request : String)
    (h : ∀ events, (area.give log stream id command now request).2 ≠ .wrote events) :
    (area.give log stream id command now request).1 = log := by
  unfold give at h ⊢
  split
  · rfl
  · next his =>
    split
    · rfl
    · rfl
    · next never =>
      split
      · rfl
      · rfl
      · rfl
      · next a d =>
        split
        · next log' receipt e =>
          have wrote := h a.events
          simp [his, never, d, e] at wrote
        · next log' answer n e =>
          have u := Log.not_saved_unchanged log a now fun x h => n x (by rw [e] at h; exact h)
          rw [e] at u; exact u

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
