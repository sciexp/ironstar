import Ironstar
open Ironstar Flows

/-! `flows <folder>` draws each flow as it was played: one column for each act, one lane
for each who acts, for the log, and for what the page shows. -/

def refusal : RunRefusal → List String
  | .dataNotUsable ds => ["refused: may not", "be used: " ++ ", ".intercalate (ds.map fun d => s!"version {d.version}")]
  | .noSuchRun => ["refused:", "no such run"] | .existsAlready => ["refused:", "exists already"]
  | .notStarted => ["refused:", "not started"] | .hasEnded => ["refused:", "it has ended"]
  | .notAskedToCancel => ["refused:", "nobody asked"]

def outcome : Outcome (Drawn String) String → List String
  | .finished r => ["finished:", r.result, s!"data: version {r.data.version}"]
  | .failed f => ["failed:", f] | .cancelled => ["cancelled"]

def attempt : Attempted String String → List String
  | .made "" => ["gives bad rows"] | .made t => ["gives rows:", t] | .failed f => ["fails:", f] | .timedOut => ["too slow"]

def person (p : P) : List String := match p.act with
  | .allows d _ => ["allows the data:", d.value] | .asks a => [s!"asks: {a.question}", "with the data", a.data.data.value]
  | .cancels => ["asks to stop"] | _ => []

/-- `before` is what was played earlier: an attempt that was cut off goes on. -/
def workflow (before : List P) (p : P) : List String :=
  (match p.step with
    | some .start => ["starts the run"] | some (.work _ n) =>
      if before.any fun b => b.step = p.step && (match b.act with | .killed _ => true | _ => false)
      then [s!"attempt {n} goes on"] else [s!"attempt {n}"]
    | some (.finish _) => ["ends the run"] | some .done => ["nothing to do"] | none => []) ++
  (match p.act with | .killed _ => ["and is killed"] | _ => [])

def worker (p : P) : List String := match p.step, p.act with
  | some (.work ..), .goesOn a | some (.work ..), .killed a =>
    if p.worked then attempt a else ["not asked:", "a table is kept"]
  | _, _ => []

def log (p : P) : List String :=
  (p.allowed.map fun _ => "data may be used") ++ (p.wrote.flatMap fun
    | .requested _ => ["requested"] | .started => ["started"] | .cancelAsked => ["cancel asked"]
    | .ended (.finished _) => ["finished"] | .ended (.failed _) => ["failed"] | .ended .cancelled => ["cancelled"])

def pageShows (p : P) : List String :=
  (p.refused.map refusal).getD <| match p.page with
    | .absent => ["no run"] | .waiting _ c => ["waiting"] ++ (if c then ["asked to stop"] else [])
    | .running _ c => ["running"] ++ (if c then ["asked to stop"] else []) | .ended o => outcome o

def esc (s : String) : String := ((s.replace "&" "&amp;").replace "<" "&lt;").replace ">" "&gt;"

structure Lane where
  name : String
  /-- The words of each column. -/
  words : List (List String)
  fill : String
  stroke : String

def green := ("#17281f", "#3fbf77")
def blue := ("#1c2430", "#6ea3f7")
def grey := ("#1c2430", "#8b949e")
def yellow := ("#2b2412", "#e0b040")

def lane (name : String) (colour : String × String) (words : List (List String)) : Lane := ⟨name, words, colour.1, colour.2⟩

/-- The lines of the tallest box decide the height of a lane. -/
def draw (name : String) (lanes : List Lane) : String := Id.run do
  let columns := (lanes.map (·.words.length)).foldl max 0
  let (w, left, top) := (156, 140, 56)
  let height (l : Lane) := 30 + 18 * max 3 ((l.words.map (·.length)).foldl max 0)
  let width := left + w * columns + 12
  let total := top + (lanes.map height).sum + 10
  let mut out := s!"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {total}\" font-family=\"Helvetica, Arial, sans-serif\" font-size=\"13\">\n<rect width=\"{width}\" height=\"{total}\" fill=\"#0d1117\"/>\n<text x=\"16\" y=\"30\" font-size=\"17\" font-weight=\"bold\" fill=\"#e6edf3\">{esc name}</text>\n"
  let mut last : List (Option Nat) := List.replicate columns none
  let mut y0 := top
  for l in lanes do
    let h := height l
    out := out ++ s!"<line x1=\"0\" y1=\"{y0}\" x2=\"{width}\" y2=\"{y0}\" stroke=\"#30363d\"/>\n<text x=\"16\" y=\"{y0 + h / 2 + 4}\" fill=\"#8b949e\">{l.name}</text>\n"
    for (ls, c) in l.words.zipIdx do
      if ls.isEmpty then continue
      let (x, y) := (left + c * w, y0 + 8)
      let middle := x + w / 2 - 4
      if let some (some from_) := last[c]? then
        out := out ++ s!"<line x1=\"{middle}\" y1=\"{from_}\" x2=\"{middle}\" y2=\"{y}\" stroke=\"#8b949e\"/>\n"
      last := last.set c (some (y + h - 16))
      out := out ++ s!"<rect x=\"{x + 2}\" y=\"{y}\" width=\"{w - 12}\" height=\"{h - 16}\" rx=\"5\" fill=\"{l.fill}\" stroke=\"{l.stroke}\"/>\n"
      let first := y + (h - 16) / 2 + 5 - 9 * (ls.length - 1)
      for (t, k) in ls.zipIdx do
        out := out ++ s!"<text x=\"{middle}\" y=\"{first + 18 * k}\" text-anchor=\"middle\" fill=\"#e6edf3\">{esc t}</text>\n"
    y0 := y0 + h
  return out ++ "</svg>\n"

def drawRun (f : F) : String :=
  let played := play f
  draw f.name [lane "a person" green (played.map person),
    lane "the workflow" blue (played.zipIdx.map fun (p, i) => workflow (played.take i) p),
    lane "the worker" grey (played.map worker), lane "written in the log" yellow (played.map log),
    lane "the page shows" green (played.map pageShows)]

/-- The words for one area. -/
structure Words (Command State Event Refusal : Type) where
  command : Command → List String
  event : Event → String
  refusal : Refusal → String
  page : List (String × State) → List String

def drawArea {Command State Event Refusal : Type} [IsFinal Event] (area : Area Command State Event Refusal)
    (say : Words Command State Event Refusal) (course : Course Command) : String :=
  let done := area.play course
  let by_ (who : Actor) := done.map fun d => if d.deed.id.actor = who then say.command d.deed.command ++ [s!"({d.deed.stream})"] else []
  let program := by_ .program
  draw course.name ([lane "a person" green (by_ .person)] ++
    (if program.all (·.isEmpty) then [] else [lane "the program" blue program]) ++
    [lane "written in the log" yellow (done.map fun d => match d.answer with | .wrote es => es.map say.event | _ => []),
     lane "the answer" grey (done.map fun d => match d.answer with
      | .wrote _ => ["done"] | .nothingToDo => ["nothing to do"] | .known => ["was done", "before"]
      | .refused r => ["refused:", say.refusal r] | .notYours => ["refused:", "not his to ask"] | .notSaved => ["not saved"]),
     lane "the page shows" green (done.map fun d => say.page d.page)])

def todoWords : Words TodoCommand Todo TodoEvent TodoRefusal where
  command
    | .create t => ["creates", s!"\"{trimBlanks t}\""] | .updateText t => ["changes the text", s!"\"{t}\""]
    | .complete => ["it is done"] | .uncomplete => ["it is not done"] | .delete => ["deletes it"]
  event
    | .created t => s!"created: {t.value}" | .textUpdated _ => "text updated" | .completed => "completed"
    | .uncompleted => "uncompleted" | .deleted => "deleted"
  refusal
    | .emptyText => "no text" | .textTooLong n => s!"too long: {n}" | .alreadyExists => "it exists" | .notFound => "not there"
    | .cannotComplete | .cannotUncomplete | .cannotDelete => "it is not there"
  page all := match todoItems all with
    | [] => ["an empty list"]
    | items => items.map fun i => (if i.completed then "☑ " else "☐ ") ++ i.text

def sessionWords : Words SessionCommand Session SessionEvent SessionRefusal where
  command
    | .create u p _ _ => [s!"the provider says:", s!"{u.val}, by " ++ (match p with | .gitHub => "GitHub" | .google => "Google")]
    | .refresh t => ["gives more time,", s!"until {t.millis}"] | .invalidate => ["signs out"]
    | .expire now => [s!"it is {now.millis}:", "is it over?"]
  event
    | .created u _ t _ => s!"created: {u.val}, to {t.millis}" | .refreshed t => s!"refreshed: to {t.millis}"
    | .invalidated => "invalidated" | .expired => "expired"
  refusal
    | .alreadyActive => "it is active" | .noActiveSession => "there is none" | .expired => "it is over"
    | .invalidated => "signed out" | .stillValid => "not over yet"
  page all := all.map fun (id, s) => s!"{id}: " ++ match s with
    | .active u t => s!"{u.val}, to {t.millis}" | .none => "nobody" | .expired => "over" | .invalidated => "signed out"

def visibilityWord : Visibility → String
  | .public => "public" | .private => "private"

def workspaceWords : Words WorkspaceCommand Workspace WorkspaceEvent WorkspaceRefusal where
  command
    | .create n o v => [s!"creates \"{trimBlanks n}\"", s!"for {o.val}, {visibilityWord v}"] | .rename n => ["renames it", s!"\"{trimBlanks n}\""]
    | .setVisibility v => ["makes it", visibilityWord v]
  event
    | .created n _ _ => s!"created: {n}" | .renamed _ n => s!"renamed: {n}" | .visibilityChanged _ v => s!"visibility: {visibilityWord v}"
  refusal
    | .alreadyExists => "it exists" | .notFound => "not there" | .invalidName => "not a name"
  page all := all.flatMap fun
    | (_, .active n o v) => [n, s!"{o.val}, {visibilityWord v}"] | _ => []

def dashboardWords : Words DashboardCommand Dashboard DashboardEvent DashboardRefusal where
  command
    | .create _ n => ["creates", s!"\"{n}\""] | .rename n => ["renames it", s!"\"{n}\""] | .addChart p => ["adds the chart", s!"\"{p.chart}\""]
    | .removeChart c => ["takes away", s!"\"{c}\""] | .addTab t => ["adds the tab", s!"{t.id}, \"{t.name}\""] | .removeTab t => ["takes away", s!"the tab {t}"]
    | .moveChartToTab c t => [s!"moves \"{c}\"", s!"to the tab {t}"]
  event
    | .created _ n => s!"created: {n}" | .renamed n => s!"renamed: {n}" | .chartAdded p => s!"chart added: {p.chart}"
    | .chartRemoved c => s!"chart removed: {c}" | .tabAdded t => s!"tab added: {t.id}" | .tabRemoved t => s!"tab removed: {t}"
    | .chartMovedToTab _ t => s!"chart moved to {t}"
  refusal
    | .alreadyExists => "it exists" | .notFound => "not there" | .chartNotFound => "no such chart" | .tabNotFound => "no such tab"
  page all := all.flatMap fun
    | (_, .shown b) =>
      let on (tab : Option String) := (b.charts.filter (·.tab = tab)).map fun p => s!"chart {p.chart}"
      [b.name] ++ on none ++ b.tabs.flatMap fun t => s!"tab {t.name}:" :: on (some t.id)
    | _ => ["nothing"]

def savedQueryWords : Words SavedQueryCommand SavedQuery SavedQueryEvent SavedQueryRefusal where
  command
    | .save _ n _ _ => ["saves", s!"\"{n}\""] | .delete => ["deletes it"] | .rename n => ["renames it", s!"\"{n}\""] | .updateSql _ => ["changes the query"]
    | .updateDataset _ => ["changes the data"]
  event
    | .saved _ n _ _ => s!"saved: {n}" | .deleted => "deleted" | .renamed n => s!"renamed: {n}" | .sqlUpdated _ => "query updated"
    | .datasetUpdated _ => "data updated"
  refusal
    | .alreadyExists => "it exists" | .notFound => "not there"
  page all := match all with
    | [(_, .kept _ n s _)] => [n, (s.take 21).toString] | _ => ["no saved query"]

def themeWord : Theme → String
  | .light => "light" | .dark => "dark" | .system => "as the system"

def preferencesWord : PreferencesRefusal → String
  | .alreadyInitialized => "they are set up" | .notInitialized => "not set up"

def userPreferencesWords : Words UserPreferencesCommand UserPreferences UserPreferencesEvent PreferencesRefusal where
  command
    | .initialize => ["sets them up"] | .setTheme t => ["colours:", themeWord t] | .setLocale l => ["language:", l] | .updateUiState _ => ["changes the view"]
  event
    | .initialized => "initialized" | .themeSet t => s!"theme: {themeWord t}" | .localeSet l => s!"locale: {l}" | .uiStateUpdated _ => "view updated"
  refusal := preferencesWord
  page all := match all with
    | [(_, .set t l _)] => [themeWord t, l] | _ => ["not set up"]

def workspacePreferencesWords : Words WorkspacePreferencesCommand WorkspacePreferences WorkspacePreferencesEvent PreferencesRefusal where
  command
    | .initialize => ["sets them up"] | .setDefaultCatalog c => ["usual catalogue:", c] | .clearDefaultCatalog => ["no usual", "catalogue"]
    | .updateLayoutDefaults _ => ["changes the", "usual layout"]
  event
    | .initialized => "initialized" | .defaultCatalogSet _ => "default catalog set" | .defaultCatalogCleared => "catalog cleared"
    | .layoutDefaultsUpdated _ => "layout updated"
  refusal := preferencesWord
  page all := match all with
    | [(_, .set c l)] => [c.getD "no catalogue", l] | _ => ["not set up"]

def catalogWords : Words CatalogCommand Catalog CatalogEvent CatalogRefusal where
  command
    | .select u => ["chooses", u] | .refresh d => ["it holds:", ", ".intercalate (d.map (·.name))]
  event
    | .selected u => s!"selected: {u}" | .refreshed _ => "refreshed"
  refusal
    | .alreadyActive => "another is in use" | .noneSelected => "none is chosen"
  page all := match all with
    | [(_, .active u d)] => u :: d.map (·.name) | _ => ["no catalogue"]

def queryWords : Words QueryCommand QuerySession QueryEvent QueryRefusal where
  command
    | .start x => ["asks", (x.sql.take 21).toString] | .begin i => [s!"takes up {i}"] | .complete i r _ => [s!"{i} is answered:", s!"{r} rows"]
    | .fail i e => [s!"{i} failed:", e] | .cancel i _ => [s!"cancels {i}"] | .reset => ["clears away"]
  event
    | .started x => s!"started: {x.id}" | .began i => s!"began: {i}" | .completed i _ _ => s!"completed: {i}" | .failed i _ => s!"failed: {i}"
    | .cancelled i _ => s!"cancelled: {i}" | .reset => "reset"
  refusal
    | .alreadyInProgress => "one is under way" | .noneInProgress => "there is none" | .otherQuery => "it is another"
    | .ended => "clear away first" | .notNow => "not now"
  page all := match all with
    | [(_, s)] => match s.status with
      | .idle => ["no query"] | .pending x => [s!"{x.id} waits"] | .executing x => [s!"{x.id} runs"] | .completed i r _ => [s!"{i}: {r} rows"]
      | .failed i e => [s!"{i} failed:", e] | .cancelled i _ => [s!"{i} cancelled"]
    | _ => ["no query"]

def main (args : List String) : IO Unit := do
  let folder := args.headD "."
  let write (area : String) (pictures : List String) : IO Unit := do
    for (p, i) in pictures.zipIdx do IO.FS.writeFile s!"{folder}/{area}-{i + 1}.svg" p
  write "run" (all.map drawRun)
  write "todo" (TriedTodo.courses.map (drawArea todos todoWords))
  write "workspace" [drawArea workspaces workspaceWords TriedWorkspace.newName, drawArea dashboards dashboardWords TriedWorkspace.tabs,
    drawArea savedQueries savedQueryWords TriedWorkspace.query, drawArea userPreferences userPreferencesWords TriedWorkspace.settings,
    drawArea workspacePreferences workspacePreferencesWords TriedWorkspace.catalog]
  write "analytics" [drawArea catalogs catalogWords TriedAnalytics.catalog, drawArea querySessions queryWords TriedAnalytics.answered,
    drawArea querySessions queryWords TriedAnalytics.late]
  write "session" (TriedSession.courses.map (drawArea sessions sessionWords))
