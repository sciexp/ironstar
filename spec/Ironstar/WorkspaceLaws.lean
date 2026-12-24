import Ironstar.Workspace

/-!
# Laws of workspaces
-/
namespace Ironstar

/-- **A workspace never changes hands:** no event of its own changes the owner. -/
theorem Workspace.same_owner (events : List WorkspaceEvent) (name : String) (owner : UserId) (visibility : Visibility) :
    ∃ name' visibility', events.foldl Workspace.evolve (.active name owner visibility) = .active name' owner visibility' := by
  induction events generalizing name visibility with
  | nil => exact ⟨_, _, rfl⟩
  | cons e es ih => rw [List.foldl_cons]; cases e <;> exact ih _ _

/-- **A renamed workspace has a right name,** and the event tells the old one truly. -/
theorem Workspace.renamed_right (typed : String) (workspace : Workspace) (old new : String)
    (h : Workspace.decide (.rename typed) workspace = .ok [.renamed old new]) :
    shortText workspaceNameLongest typed = some new ∧ ∃ owner visibility, workspace = .active old owner visibility := by
  cases workspace with
  | absent => simp [decide] at h
  | active name owner visibility =>
    simp only [decide] at h
    cases s : shortText workspaceNameLongest typed with
    | none => rw [s] at h; cases h
    | some n =>
      rw [s] at h
      simp only at h
      split at h
      · injection h with h; cases h
      · injection h with h; injection h with h; injection h with a b
        subst a; subst b; exact ⟨rfl, _, _, rfl⟩

/-- **A setting can be saved again and again:** setting up first, as the page does each
time, never stands in the way, and changes nothing that was set. -/
theorem UserPreferences.saved_again (theme : Theme) (now : UserPreferences) :
    ∃ setUp saved, UserPreferences.decide .initialize now = .ok setUp ∧
      UserPreferences.decide (.setTheme theme) (setUp.foldl UserPreferences.evolve now) = .ok saved ∧
      ∃ locale uiState, (setUp ++ saved).foldl UserPreferences.evolve now = .set theme locale uiState := by
  cases now with
  | none => cases theme <;> exact ⟨_, _, rfl, rfl, _, _, rfl⟩
  | set old locale uiState => cases theme <;> cases old <;> exact ⟨_, _, rfl, rfl, _, _, rfl⟩

theorem WorkspacePreferences.saved_again (uri : String) (now : WorkspacePreferences) :
    ∃ setUp saved, WorkspacePreferences.decide .initialize now = .ok setUp ∧
      WorkspacePreferences.decide (.setDefaultCatalog uri) (setUp.foldl WorkspacePreferences.evolve now) = .ok saved ∧
      ∃ layout, (setUp ++ saved).foldl WorkspacePreferences.evolve now = .set (some uri) layout := by
  cases now with
  | none => exact ⟨_, _, rfl, rfl, _, rfl⟩
  | set old layout =>
    by_cases h : old = some uri
    · exact ⟨[], [], rfl, by simp [decide, h], layout, by simp [h]⟩
    · exact ⟨[], [.defaultCatalogSet uri], rfl, by simp [decide, h], layout, rfl⟩

/-- Each chart lies on the dashboard once, and each tab stands there once. -/
def Board.Once (board : Board) : Prop := (board.charts.map (·.chart)).Nodup ∧ (board.tabs.map (·.id)).Nodup

def Dashboard.Once : Dashboard → Prop
  | .absent => True
  | .shown board => board.Once

/-- **No command puts a chart or a tab on a dashboard twice.** -/
theorem Dashboard.stays_once (command : DashboardCommand) (dashboard : Dashboard) (events : List DashboardEvent)
    (o : dashboard.Once) (h : Dashboard.decide command dashboard = .ok events) :
    (events.foldl Dashboard.evolve dashboard).Once := by
  cases dashboard with
  | absent => cases command <;> simp only [decide] at h <;> cases h; simp [evolve, Once, Board.Once]
  | shown board =>
    obtain ⟨c, t⟩ := o
    have filtered : ∀ (p : Placement → Bool), ((board.charts.filter p).map (·.chart)).Nodup := fun p =>
      List.Nodup.sublist ((List.filter_sublist (p := p)).map _) c
    have filteredTabs : ∀ (p : Tab → Bool), ((board.tabs.filter p).map (·.id)).Nodup := fun p =>
      List.Nodup.sublist ((List.filter_sublist (p := p)).map _) t
    cases command <;> simp only [decide] at h
    case create => cases h
    case rename => split at h <;> cases h <;> exact ⟨c, t⟩
    case addChart p =>
      split at h
      · cases h; exact ⟨c, t⟩
      · next n =>
        cases h
        refine ⟨?_, t⟩
        simp only [Board.has, List.any_eq_true, decide_eq_true_eq, not_exists, not_and] at n
        simp only [Board.change, List.map_append, List.map_cons, List.map_nil, List.nodup_append]
        refine ⟨c, by simp, ?_⟩
        intro a ha b hb e
        simp only [List.mem_singleton] at hb
        obtain ⟨q, hq, rfl⟩ := List.mem_map.mp ha
        exact n q hq (e.trans hb)
    case removeChart => split at h <;> cases h <;> first | exact ⟨filtered _, t⟩ | exact ⟨c, t⟩
    case addTab tab =>
      split at h
      · cases h; exact ⟨c, t⟩
      · next n =>
        cases h
        refine ⟨c, ?_⟩
        simp only [Board.hasTab, List.any_eq_true, decide_eq_true_eq, not_exists, not_and] at n
        simp only [Board.change, List.map_append, List.map_cons, List.map_nil, List.nodup_append]
        refine ⟨t, by simp, ?_⟩
        intro a ha b hb e
        simp only [List.mem_singleton] at hb
        obtain ⟨q, hq, rfl⟩ := List.mem_map.mp ha
        exact n q hq (e.trans hb)
    case removeTab => split at h <;> cases h; exact ⟨filtered _, filteredTabs _⟩
    case moveChartToTab chart tab =>
      split at h
      · cases h
      · split at h
        · cases h
        · cases h
          refine ⟨?_, t⟩
          have : (board.charts.map fun p => if p.chart = chart then { p with tab := some tab } else p).map (·.chart) =
              board.charts.map (·.chart) := by
            rw [List.map_map]; apply List.map_congr_left; intro p _; simp only [Function.comp]; split <;> rfl
          simp only [Board.change]; rw [this]; exact c

/-- **A tab that is taken away leaves no chart behind on it.** -/
theorem Board.tab_gone (board : Board) (tab : String) :
    (board.change (.tabRemoved tab)).hasTab tab = false ∧
    ∀ p ∈ (board.change (.tabRemoved tab)).charts, p.tab ≠ some tab := by
  constructor
  · simp [change, hasTab]
  · intro p h; simp only [change, List.mem_filter, decide_eq_true_eq] at h; simpa using h.2

end Ironstar
