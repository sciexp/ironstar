import Ironstar.Session
import Ironstar.Todo

/-!
# Workspaces

Five kinds of streams, each deciding for itself: a workspace, its settings, its
dashboards, its saved queries, and the settings of a user.
-/
namespace Ironstar

/-- A text without blanks around it, not empty, and at most `longest` characters long. -/
def shortText (longest : Nat) (typed : String) : Option String :=
  let text := trimBlanks typed
  if text.isEmpty ∨ longest < text.length then none else some text

def workspaceNameLongest : Nat := 255
def dashboardNameLongest : Nat := 200
def tabNameLongest : Nat := 100
def queryNameLongest : Nat := 200
def localeLongest : Nat := 35

/-! ## A workspace -/

inductive Visibility where
  | «public»
  | «private»
  deriving DecidableEq, Repr

inductive WorkspaceCommand where
  | create (typed : String) (owner : UserId) (visibility : Visibility)
  | rename (typed : String)
  | setVisibility (visibility : Visibility)
  deriving DecidableEq, Repr

inductive WorkspaceEvent where
  | created (name : String) (owner : UserId) (visibility : Visibility)
  | renamed (old new : String)
  | visibilityChanged (old new : Visibility)
  deriving DecidableEq, Repr

inductive WorkspaceRefusal where
  | alreadyExists
  | notFound
  | invalidName
  deriving DecidableEq, Repr

inductive Workspace where
  | absent
  | active (name : String) (owner : UserId) (visibility : Visibility)
  deriving DecidableEq, Repr

/-- Nothing ends a workspace. -/
instance : IsFinal WorkspaceEvent := ⟨fun _ => false⟩

def Workspace.evolve : Workspace → WorkspaceEvent → Workspace
  | .absent, .created name owner visibility => .active name owner visibility
  | .active _ owner visibility, .renamed _ new => .active new owner visibility
  | .active name owner _, .visibilityChanged _ new => .active name owner new
  | workspace, _ => workspace

def Workspace.decide : WorkspaceCommand → Workspace → Except WorkspaceRefusal (List WorkspaceEvent)
  | .create typed owner visibility, .absent =>
    match shortText workspaceNameLongest typed with
    | some name => .ok [.created name owner visibility]
    | none => .error .invalidName
  | .create .., .active .. => .error .alreadyExists
  | .rename typed, .active name _ _ =>
    match shortText workspaceNameLongest typed with
    | some new => .ok (if new = name then [] else [.renamed name new])
    | none => .error .invalidName
  | .setVisibility new, .active _ _ visibility => .ok (if new = visibility then [] else [.visibilityChanged visibility new])
  | _, .absent => .error .notFound

def workspaces : Area WorkspaceCommand Workspace WorkspaceEvent WorkspaceRefusal where
  kind := "workspace"
  decider := ⟨Workspace.decide, Workspace.evolve, .absent⟩
  giver _ := .person

/-! ## The settings of a workspace -/

inductive WorkspacePreferencesCommand where
  | initialize
  | setDefaultCatalog (uri : String)
  | clearDefaultCatalog
  | updateLayoutDefaults (layout : String)
  deriving DecidableEq, Repr

inductive WorkspacePreferencesEvent where
  | initialized
  | defaultCatalogSet (uri : String)
  | defaultCatalogCleared
  | layoutDefaultsUpdated (layout : String)
  deriving DecidableEq, Repr

inductive PreferencesRefusal where
  | alreadyInitialized
  | notInitialized
  deriving DecidableEq, Repr

inductive WorkspacePreferences where
  | none
  | set (defaultCatalog : Option String) (layout : String)
  deriving DecidableEq, Repr

instance : IsFinal WorkspacePreferencesEvent := ⟨fun _ => false⟩

def WorkspacePreferences.evolve : WorkspacePreferences → WorkspacePreferencesEvent → WorkspacePreferences
  | .none, .initialized => .set Option.none "{}"
  | .set _ layout, .defaultCatalogSet uri => .set (some uri) layout
  | .set _ layout, .defaultCatalogCleared => .set Option.none layout
  | .set catalog _, .layoutDefaultsUpdated layout => .set catalog layout
  | preferences, _ => preferences

def WorkspacePreferences.decide :
    WorkspacePreferencesCommand → WorkspacePreferences → Except PreferencesRefusal (List WorkspacePreferencesEvent)
  | .initialize, .none => .ok [.initialized]
  | .initialize, .set .. => .error .alreadyInitialized
  | .setDefaultCatalog uri, .set catalog _ => .ok (if catalog = some uri then [] else [.defaultCatalogSet uri])
  | .clearDefaultCatalog, .set catalog _ => .ok (if catalog = Option.none then [] else [.defaultCatalogCleared])
  | .updateLayoutDefaults new, .set _ layout => .ok (if new = layout then [] else [.layoutDefaultsUpdated new])
  | _, .none => .error .notInitialized

/-- The program sets them up before the first of them is changed. -/
def WorkspacePreferencesCommand.giver : WorkspacePreferencesCommand → Actor
  | .initialize => .program
  | _ => .person

def workspacePreferences :
    Area WorkspacePreferencesCommand WorkspacePreferences WorkspacePreferencesEvent PreferencesRefusal where
  kind := "workspacePreferences"
  decider := ⟨WorkspacePreferences.decide, WorkspacePreferences.evolve, .none⟩
  giver := WorkspacePreferencesCommand.giver

/-! ## A dashboard -/

/-- A chart on a dashboard: where it lies, how large it is, and on which tab. What it
shows is said by `definition`. -/
structure Placement where
  chart : String
  definition : String
  position : Nat × Nat
  size : Nat × Nat
  tab : Option String
  deriving DecidableEq, Repr

structure Tab where
  id : String
  name : String
  deriving DecidableEq, Repr

inductive DashboardCommand where
  | create (workspace name : String)
  | rename (name : String)
  | addChart (placement : Placement)
  | removeChart (chart : String)
  | addTab (tab : Tab)
  | removeTab (tab : String)
  | moveChartToTab (chart tab : String)
  deriving DecidableEq, Repr

inductive DashboardEvent where
  | created (workspace name : String)
  | renamed (name : String)
  | chartAdded (placement : Placement)
  | chartRemoved (chart : String)
  | tabAdded (tab : Tab)
  /-- The charts on it go with it. -/
  | tabRemoved (tab : String)
  | chartMovedToTab (chart tab : String)
  deriving DecidableEq, Repr

inductive DashboardRefusal where
  | alreadyExists
  | notFound
  | chartNotFound
  | tabNotFound
  deriving DecidableEq, Repr

structure Board where
  workspace : String
  name : String
  charts : List Placement
  tabs : List Tab
  deriving DecidableEq, Repr

inductive Dashboard where
  | absent
  | shown (board : Board)
  deriving DecidableEq, Repr

/-- Nothing ends a dashboard. -/
instance : IsFinal DashboardEvent := ⟨fun _ => false⟩

def Board.has (board : Board) (chart : String) : Bool := board.charts.any (·.chart = chart)
def Board.hasTab (board : Board) (tab : String) : Bool := board.tabs.any (·.id = tab)

def Board.change (board : Board) : DashboardEvent → Board
  | .created .. => board
  | .renamed name => { board with name }
  | .chartAdded placement => { board with charts := board.charts ++ [placement] }
  | .chartRemoved chart => { board with charts := board.charts.filter (·.chart ≠ chart) }
  | .tabAdded tab => { board with tabs := board.tabs ++ [tab] }
  | .tabRemoved tab =>
    { board with
      charts := board.charts.filter (·.tab ≠ some tab)
      tabs := board.tabs.filter (·.id ≠ tab) }
  | .chartMovedToTab chart tab =>
    { board with charts := board.charts.map fun p => if p.chart = chart then { p with tab := some tab } else p }

def Dashboard.evolve : Dashboard → DashboardEvent → Dashboard
  | .absent, .created workspace name => .shown ⟨workspace, name, [], []⟩
  | .absent, _ => .absent
  | .shown board, event => .shown (board.change event)

def Dashboard.decide : DashboardCommand → Dashboard → Except DashboardRefusal (List DashboardEvent)
  | .create workspace name, .absent => .ok [.created workspace name]
  | _, .absent => .error .notFound
  | .create .., .shown _ => .error .alreadyExists
  | .rename name, .shown board => .ok (if name = board.name then [] else [.renamed name])
  | .addChart placement, .shown board => .ok (if board.has placement.chart then [] else [.chartAdded placement])
  | .removeChart chart, .shown board => .ok (if board.has chart then [.chartRemoved chart] else [])
  | .addTab tab, .shown board => .ok (if board.hasTab tab.id then [] else [.tabAdded tab])
  | .removeTab tab, .shown board => if board.hasTab tab then .ok [.tabRemoved tab] else .error .tabNotFound
  | .moveChartToTab chart tab, .shown board =>
    if !board.has chart then .error .chartNotFound
    else if !board.hasTab tab then .error .tabNotFound
    else .ok [.chartMovedToTab chart tab]

def dashboards : Area DashboardCommand Dashboard DashboardEvent DashboardRefusal where
  kind := "dashboard"
  decider := ⟨Dashboard.decide, Dashboard.evolve, .absent⟩
  giver _ := .person

/-! ## A saved query -/

inductive SavedQueryCommand where
  | save (workspace name sql dataset : String)
  | delete
  | rename (name : String)
  | updateSql (sql : String)
  | updateDataset (dataset : String)
  deriving DecidableEq, Repr

inductive SavedQueryEvent where
  | saved (workspace name sql dataset : String)
  | deleted
  | renamed (name : String)
  | sqlUpdated (sql : String)
  | datasetUpdated (dataset : String)
  deriving DecidableEq, Repr

inductive SavedQueryRefusal where
  | alreadyExists
  | notFound
  deriving DecidableEq, Repr

inductive SavedQuery where
  /-- Not saved yet, or deleted. -/
  | absent
  | kept (workspace name sql dataset : String)
  deriving DecidableEq, Repr

instance : IsFinal SavedQueryEvent where
  isFinal
    | .deleted => true
    | _ => false

def SavedQuery.evolve : SavedQuery → SavedQueryEvent → SavedQuery
  | .absent, .saved workspace name sql dataset => .kept workspace name sql dataset
  | .kept .., .deleted => .absent
  | .kept workspace _ sql dataset, .renamed name => .kept workspace name sql dataset
  | .kept workspace name _ dataset, .sqlUpdated sql => .kept workspace name sql dataset
  | .kept workspace name sql _, .datasetUpdated dataset => .kept workspace name sql dataset
  | query, _ => query

def SavedQuery.decide : SavedQueryCommand → SavedQuery → Except SavedQueryRefusal (List SavedQueryEvent)
  | .save workspace name sql dataset, .absent => .ok [.saved workspace name sql dataset]
  | .save .., .kept .. => .error .alreadyExists
  | .delete, .kept .. => .ok [.deleted]
  | .rename new, .kept _ name _ _ => .ok (if new = name then [] else [.renamed new])
  | .updateSql new, .kept _ _ sql _ => .ok (if new = sql then [] else [.sqlUpdated new])
  | .updateDataset new, .kept _ _ _ dataset => .ok (if new = dataset then [] else [.datasetUpdated new])
  | _, .absent => .error .notFound

def savedQueries : Area SavedQueryCommand SavedQuery SavedQueryEvent SavedQueryRefusal where
  kind := "savedQuery"
  decider := ⟨SavedQuery.decide, SavedQuery.evolve, .absent⟩
  giver _ := .person

/-! ## The settings of a user -/

inductive Theme where
  | light
  | dark
  | system
  deriving DecidableEq, Repr

inductive UserPreferencesCommand where
  | initialize
  | setTheme (theme : Theme)
  | setLocale (locale : String)
  | updateUiState (state : String)
  deriving DecidableEq, Repr

inductive UserPreferencesEvent where
  | initialized
  | themeSet (theme : Theme)
  | localeSet (locale : String)
  | uiStateUpdated (state : String)
  deriving DecidableEq, Repr

inductive UserPreferences where
  | none
  | set (theme : Theme) (locale uiState : String)
  deriving DecidableEq, Repr

instance : IsFinal UserPreferencesEvent := ⟨fun _ => false⟩

def UserPreferences.evolve : UserPreferences → UserPreferencesEvent → UserPreferences
  | .none, .initialized => .set .system "en-US" "{}"
  | .set _ locale uiState, .themeSet theme => .set theme locale uiState
  | .set theme _ uiState, .localeSet locale => .set theme locale uiState
  | .set theme locale _, .uiStateUpdated uiState => .set theme locale uiState
  | preferences, _ => preferences

def UserPreferences.decide :
    UserPreferencesCommand → UserPreferences → Except PreferencesRefusal (List UserPreferencesEvent)
  | .initialize, .none => .ok [.initialized]
  | .initialize, .set .. => .error .alreadyInitialized
  | .setTheme new, .set theme _ _ => .ok (if new = theme then [] else [.themeSet new])
  | .setLocale new, .set _ locale _ => .ok (if new = locale then [] else [.localeSet new])
  | .updateUiState new, .set _ _ uiState => .ok (if new = uiState then [] else [.uiStateUpdated new])
  | _, .none => .error .notInitialized

/-- The program sets them up before the first of them is changed. -/
def UserPreferencesCommand.giver : UserPreferencesCommand → Actor
  | .initialize => .program
  | _ => .person

def userPreferences : Area UserPreferencesCommand UserPreferences UserPreferencesEvent PreferencesRefusal where
  kind := "userPreferences"
  decider := ⟨UserPreferences.decide, UserPreferences.evolve, .none⟩
  giver := UserPreferencesCommand.giver

end Ironstar
