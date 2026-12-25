import Ironstar.Door

/-!
# Laws of signing in
-/
namespace Ironstar

variable {Event : Type}

/-- **An account that is somebody's never becomes another's,** except after he gave it up. -/
theorem link_kept (owner other : UserId) (events : List LinkEvent)
    (h : decideLink (.link other) (some owner) = .ok events) : other = owner ∧ events = [] := by
  simp only [decideLink] at h
  split at h
  · next e => injection h with h; exact ⟨e, h.symm⟩
  · cases h

/-- **Only its owner gives an account up.** -/
theorem unlink_own (owner : Option UserId) (person : UserId) (events : List LinkEvent)
    (h : decideLink (.unlink person) owner = .ok events) : owner = some person := by
  simp only [decideLink] at h
  split at h
  · next e => exact e
  · cases h

/-- **Nobody takes from himself the right to give rights,** so whoever gives or takes one can
still do so afterwards. -/
theorem not_yourself (giver : Giver) (held : List Right) :
    rights.decider.decide (.take giver.person .giveRights giver) held = .error .yourself := by
  simp [rights]

/-- **Nobody changes rights without the right to it.** -/
theorem Giver.has (person : UserId) (rights : List Right) (giver : Giver) (h : Giver.of person rights = some giver) :
    giver.person = person ∧ .giveRights ∈ rights := by
  simp only [Giver.of] at h
  split at h
  · next may => injection h with h; subst h; exact ⟨rfl, by simpa [mayGiveRights] using may⟩
  · cases h

/-- **Whoever signs in by an account of somebody is that person,** whatever else is asked. -/
theorem whoCame_owner (owner : UserId) (linkTo : Option UserId) (fresh came : UserId)
    (h : whoCame (some owner) linkTo fresh = .ok came) : came = owner := by
  cases linkTo with
  | none => simp only [whoCame] at h; injection h with h; exact h.symm
  | some person =>
    simp only [whoCame] at h
    split at h
    · next e => injection h with h; rw [← h, e]
    · cases h

/-- **Only what the trusted server said to us, for this one time, is taken.** -/
theorem Token.check_ok (trusted : Trusted) (asked : Asked) (token : Token) (now : Time) (account : Account)
    (h : token.check trusted asked now = .ok account) :
    account = ⟨trusted.issuer, token.subject⟩ ∧ token.audience = [trusted.client] ∧ token.nonce = some asked.nonce ∧
      now.millis < token.expires.millis := by
  simp only [check] at h
  split at h
  · cases h
  · next i =>
    split at h
    · cases h
    · next a =>
      split at h
      · cases h
      · next n =>
        split at h
        · cases h
        · next e =>
          split at h
          · cases h
          · injection h with h
            have i := Decidable.not_not.mp i
            exact ⟨by rw [← h, i], Decidable.not_not.mp a, Decidable.not_not.mp n, Nat.lt_of_not_le e⟩

/-- **An answer is taken once.** Whatever came of it, its `state` is not kept any more. -/
theorem takeBack_once (kept : List Asked) (browser state : String) (now : Time) :
    ∀ asked ∈ (takeBack kept browser state now).1, asked.state ≠ state := by
  intro asked m
  simp only [takeBack] at m
  split at m
  · next none_ => simpa using List.find?_eq_none.mp none_ asked m
  · next first _ =>
    have : asked ∈ kept.filter (·.state ≠ state) := by
      repeat' split at m
      all_goals exact m
    simpa using (List.mem_filter.mp this).2

/-- **Nobody gets in without the right to use it,** and nobody whose session is over. -/
theorem entry_in (session : Session) (now : Time) (rightsOf : UserId → List Right) (person : UserId) (r : List Right)
    (h : entry session now rightsOf = .in_ person r) : session.userAt now = some person ∧ .use ∈ rightsOf person := by
  simp only [entry] at h
  split at h
  · cases h
  · next p s =>
    split at h
    · next u => injection h with h1 h2; subst h1; exact ⟨s, u⟩
    · cases h

/-- **A list page holds nothing that another person has begun.** -/
theorem Log.of_his (log : Log Event) (person : UserId) :
    ∀ r ∈ log.of person, log.begunBy r.stream = some person := by
  intro r m
  simpa [Log.of, Log.isHis] using (List.mem_filter.mp m).2

end Ironstar
