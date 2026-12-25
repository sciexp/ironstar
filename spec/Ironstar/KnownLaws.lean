import Ironstar.Layouts

/-!
# Laws of what is known of a file
-/
namespace Ironstar

variable {Why Number Value : Type}

/-- **A word that is taken stands in the file so,** and is none of those that mean "not known". -/
theorem NotKnown.word_stays (list : NotKnown Why) (text word : String) (h : list.read text = .ok (.value word)) :
    word = text ∧ (plain text).isEmpty = false ∧ ∀ e ∈ list, plain e.1 ≠ plain text := by
  simp only [read] at h
  split at h
  · simp at h
  · next none_ =>
    split at h
    · simp at h
    · next full => simp at h; exact ⟨h.symm, by simpa using full, by simpa using none_⟩

/-- **The code that was looked up is the one in the file.** -/
theorem Ontology.find_same (o : Ontology) (code : String) (f : Found o) (h : o.find code = .ok f) : f.code = code := by
  simp only [find] at h
  split at h
  · split at h
    · injection h with h; subst h; rfl
    · simp at h
  · simp at h

/-- **A count is the number in the file,** never a rounded one. -/
theorem Count.exact (n : Rat) (c : Count) (h : Count.read n = .ok c) : (c.molecules : Rat) = n := by
  simp only [read] at h
  split at h
  · next w =>
    injection h with h; subst h
    have p : (0 : Int) ≤ n.num := by omega
    have q : ((n.num.toNat : Nat) : Int) = n.num := Int.toNat_of_nonneg p
    calc ((n.num.toNat : Nat) : Rat) = ((n.num : Int) : Rat) := by rw [← Rat.intCast_natCast, q]
      _ = n := by
        apply Rat.ext
        · simp
        · simp [w.1]
  · simp at h

theorem firstOutOfOrder_none : ∀ (places : List Nat), firstOutOfOrder places = none → places.Pairwise (· < ·)
  | [], _ => .nil
  | [a], _ => by simp
  | a :: b :: rest, h => by
    simp only [firstOutOfOrder] at h
    split at h
    · next less =>
      have ih := firstOutOfOrder_none (b :: rest) h
      refine .cons (fun c m => ?_) ih
      rcases List.mem_cons.mp m with e | e
      · omega
      · have := (List.pairwise_cons.mp ih).1 c e; omega
    · simp at h

/-- **No place is named twice in a row.** -/
theorem Listed.once {width : Nat} (row : Listed Number width) : (row.numbers.map (·.1)).Nodup :=
  (firstOutOfOrder_none _ row.inOrder).imp (fun h => Nat.ne_of_lt h)

/-- **Converting loses no row and adds none.** -/
theorem Table.renew_rows (rules : List Conversion) (now : Layout) (t : Table Value) :
    (t.renew rules now).rows.length = t.rows.length := by
  simp only [renew]; split <;> simp

/-- **Nothing is guessed:** without a rule that leads there, the table stays as it is. -/
theorem Table.renew_without (rules : List Conversion) (now : Layout) (t : Table Value)
    (h : ∀ r ∈ rules, r.leads t.layout now = false) : t.renew rules now = t := by
  have : rules.find? (·.leads t.layout now) = none := List.find?_eq_none.mpr (by simpa using h)
  simp [renew, this]

/-- **Every value after the change stood in the row before,** or is missing with a reason. -/
theorem Change.row_from (c : Change) (row : List (String × Cell String Value)) :
    ∀ e ∈ c.row row, e.2 ∈ row.map (·.2) ∨ ∃ why, e.2 = .missing why := by
  intro e m
  cases c with
  | renamed old new =>
    simp only [Change.row, List.mem_map] at m
    obtain ⟨x, hx, rfl⟩ := m; exact .inl (List.mem_map_of_mem (f := (·.2)) hx)
  | leftOut column => exact .inl (List.mem_map_of_mem (List.mem_filter.mp m).1)
  | added column why =>
    simp only [Change.row, List.mem_append, List.mem_singleton] at m
    rcases m with m | m
    · exact .inl (List.mem_map_of_mem m)
    · exact .inr ⟨why, by rw [m]⟩

end Ironstar
