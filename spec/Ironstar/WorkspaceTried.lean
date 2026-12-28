import Ironstar.Workspace

/-!
# Workspaces, tried, and their flows
-/
namespace Ironstar.TriedWorkspace

/-- The `n`th command, from the hand that may give it. -/
def nth {Command State Event Refusal : Type} (area : Area Command State Event Refusal) (stream : String) (n : Nat)
    (command : Command) : Deed Command :=
  { stream, command, id := match area.giver command with | .person => .given ⟨"ada"⟩ s!"{n}" | .program => .step s!"{n}" }

def ada : UserId := ⟨"ada"⟩
def newName : Course WorkspaceCommand := ⟨"A workspace is made, renamed, and shown to all",
  [nth workspaces "w" 1 (.create " Blue " ada .private), nth workspaces "w" 2 (.rename "Blue and green"),
   nth workspaces "w" 3 (.rename "  "), nth workspaces "w" 4 (.setVisibility .public), nth workspaces "w" 5 (.setVisibility .public)]⟩

def line (tab : Option String) : Placement := ⟨"counts", "numbers by year", (0, 0), (6, 4), tab⟩
def tabs : Course DashboardCommand := ⟨"A dashboard with a chart and a tab",
  [nth dashboards "d" 1 (.create "w" "Numbers"), nth dashboards "d" 2 (.addChart (line none)), nth dashboards "d" 3 (.addTab ⟨"t1", "Counts"⟩),
   nth dashboards "d" 4 (.moveChartToTab "counts" "t2"), nth dashboards "d" 5 (.moveChartToTab "counts" "t1"), nth dashboards "d" 6 (.removeTab "t1")]⟩

def query : Course SavedQueryCommand := ⟨"A query is saved, changed, and deleted",
  [nth savedQueries "q" 1 (.save "w" "All years" "select * from numbers" "hf://numbers"), nth savedQueries "q" 2 (.updateSql "select year from numbers"),
   nth savedQueries "q" 3 (.rename "All years"), nth savedQueries "q" 4 .delete, nth savedQueries "q" 5 (.rename "Years")]⟩

def settings : Course UserPreferencesCommand := ⟨"The settings of a user",
  [nth userPreferences "ada" 1 (.setTheme .dark), nth userPreferences "ada" 2 .initialize, nth userPreferences "ada" 3 (.setTheme .dark),
   nth userPreferences "ada" 4 .initialize, nth userPreferences "ada" 5 (.setTheme .light)]⟩

def catalog : Course WorkspacePreferencesCommand := ⟨"The usual catalog of a workspace",
  [nth workspacePreferences "w" 1 .initialize, nth workspacePreferences "w" 2 (.setDefaultCatalog "ducklake:numbers"),
   nth workspacePreferences "w" 3 (.updateLayoutDefaults "{\"columns\":2}"), nth workspacePreferences "w" 4 .clearDefaultCatalog,
   nth workspacePreferences "w" 5 .clearDefaultCatalog]⟩

section
variable {Command State Event Refusal : Type} [IsFinal Event]
def answers (area : Area Command State Event Refusal) (c : Course Command) := (area.play c).map (·.answer)
def last (area : Area Command State Event Refusal) (c : Course Command) := ((area.play c).getLast?.map (·.page)).getD []
end

#guard answers workspaces newName = [.wrote [.created "Blue" ada .private], .wrote [.renamed "Blue" "Blue and green"], .refused .invalidName,
  .wrote [.visibilityChanged .private .public], .nothingToDo]
#guard last workspaces newName = [("w", .active "Blue and green" ada .public)]
#guard answers dashboards tabs = [.wrote [.created "w" "Numbers"], .wrote [.chartAdded (line none)], .wrote [.tabAdded ⟨"t1", "Counts"⟩],
  .refused .tabNotFound, .wrote [.chartMovedToTab "counts" "t1"], .wrote [.tabRemoved "t1"]]
#guard last dashboards tabs = [("d", .shown ⟨"w", "Numbers", [], []⟩)]
#guard answers savedQueries query = [.wrote [.saved "w" "All years" "select * from numbers" "hf://numbers"], .wrote [.sqlUpdated "select year from numbers"],
  .nothingToDo, .wrote [.deleted], .refused .notFound]
#guard answers userPreferences settings = [.refused .notInitialized, .wrote [.initialized], .wrote [.themeSet .dark],
  .nothingToDo, .wrote [.themeSet .light]]
#guard last userPreferences settings = [("ada", .set .light "en-US" "{}")]
#guard answers workspacePreferences catalog = [.wrote [.initialized], .wrote [.defaultCatalogSet "ducklake:numbers"],
  .wrote [.layoutDefaultsUpdated "{\"columns\":2}"], .wrote [.defaultCatalogCleared], .nothingToDo]
#guard last workspacePreferences catalog = [("w", .set none "{\"columns\":2}")]

-- A chart is put on once, and moving it changes nothing else.
def board : Board := ⟨"w", "Numbers", [line none, { line none with chart := "phase" }], [⟨"t1", "Counts"⟩, ⟨"t2", "Phase"⟩]⟩
#guard (board.change (.chartMovedToTab "phase" "t2")).charts = [line none, { line (some "t2") with chart := "phase" }]
#guard (board.change (.chartRemoved "counts")).charts = [{ line none with chart := "phase" }]
#guard (board.change (.chartMovedToTab "phase" "t2") |>.change (.tabRemoved "t1")).charts.length = 2
#guard match Dashboard.decide (.addChart (line (some "t1"))) (.shown board) with
  | .ok es => es = []
  | .error _ => false

-- As it is today: a chart can be put on a tab that does not exist, where nobody sees it.
#guard match Dashboard.decide (.addChart { line (some "no such tab") with chart := "new" }) (.shown board) with
  | .ok es => es.length = 1
  | .error _ => false
-- As it is today: saving a query again under the id of a deleted one is decided, and only the log refuses it.
#guard (answers savedQueries ⟨"", [nth savedQueries "q" 1 (.save "w" "a" "b" "c"), nth savedQueries "q" 2 .delete,
  nth savedQueries "q" 3 (.save "w" "a" "b" "c")]⟩).getLast? = some .notSaved

def many (n : Nat) (c : Char) := String.ofList (List.replicate n c)
#guard shortText 3 " äöü " = some "äöü"
#guard shortText 3 "abcd" = none
#guard shortText 3 " \u00a0" = none
#guard [workspaceNameLongest, dashboardNameLongest, tabNameLongest, queryNameLongest, localeLongest] = [255, 200, 100, 200, 35]

end Ironstar.TriedWorkspace
