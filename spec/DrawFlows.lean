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
  | .failed f => ["failed:", f] | .canceled => ["canceled"]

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
    | .ended (.finished _) => ["finished"] | .ended (.failed _) => ["failed"] | .ended .canceled => ["canceled"])

def pageShows (p : P) : List String :=
  (p.refused.map refusal).getD <| match p.page with
    | .absent => ["no run"] | .waiting _ c => ["waiting"] ++ (if c then ["asked to stop"] else [])
    | .running _ c => ["running"] ++ (if c then ["asked to stop"] else []) | .ended o => outcome o

def esc (s : String) : String := ((s.replace "&" "&amp;").replace "<" "&lt;").replace ">" "&gt;"

structure Lane where
  name : String
  /-- The words of each column. -/
  words : List (List String)
  /-- What the log keeps has a strong outline. -/
  kept : Bool := false
  /-- Each line is an entry of its own, so the narrow form does not join them. -/
  listed : Bool := false

/-- The same picture twice: steps beside each other, and for a phone below each other. -/
structure Picture where
  wide : String
  narrow : String

/-- Broken between words, so that no line is longer than `most` if its words allow it. -/
def wrapped (most : Nat) (s : String) : List String :=
  (s.splitOn " ").foldl (init := []) fun (lines : List String) (word : String) => match lines.getLast? with
    | some line => if line.length + 1 + word.length ≤ most then lines.dropLast ++ [line ++ " " ++ word] else lines ++ [word]
    | none => [word]

/-- A picture in a page is a document of its own and sees nothing of the page's style, so the
colors stand here, for a light and for a dark page. -/
def style : String :=
  let colors (ground text muted rule : String) :=
    s!".ground,.box\{fill:{ground}}text\{fill:{text}}.who\{fill:{muted}}.rule\{stroke:{rule}}.box,.way\{stroke:{muted}}.kept\{stroke:{text};stroke-width:1.8}"
  "<style>" ++ colors "#fdfdfc" "#1c2027" "#565c66" "#d9dadc" ++
    "@media (prefers-color-scheme:dark){" ++ colors "#12161c" "#d9dde3" "#9aa3af" "#303844" ++ "}</style>\n"

def svg (width height : Nat) (inside : String) : String :=
  s!"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" font-family=\"Helvetica, Arial, sans-serif\" font-size=\"13\">\n" ++
    style ++ s!"<rect class=\"ground\" width=\"{width}\" height=\"{height}\"/>\n" ++ inside ++ "</svg>\n"

def rule (width y : Nat) : String := s!"<line class=\"rule\" x1=\"0\" y1=\"{y}\" x2=\"{width}\" y2=\"{y}\"/>\n"

def box (l : Lane) (x y w h : Nat) (lines : List String) : String :=
  let first := y + h / 2 + 5 - 9 * (lines.length - 1)
  s!"<rect class=\"box{if l.kept then " kept" else ""}\" x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"5\"/>\n" ++
    String.join (lines.zipIdx.map fun (t, k) => s!"<text x=\"{x + w / 2}\" y=\"{first + 18 * k}\" text-anchor=\"middle\">{esc t}</text>\n")

/-- The lines of the tallest box decide the height of a lane. -/
def drawWide (name : String) (lanes : List Lane) (columns : Nat) : String := Id.run do
  let (w, left, top) := (164, 140, 56)
  let lanes : List Lane := lanes.map fun l => { l with words := l.words.map fun (ls : List String) => ls.flatMap (wrapped 21) }
  let width := left + w * columns + 12
  let mut out := s!"<text x=\"16\" y=\"30\" font-size=\"17\" font-weight=\"bold\">{esc name}</text>\n"
  let mut last : List (Option Nat) := List.replicate columns none
  let mut y0 := top
  for l in lanes do
    let h := 14 + 18 * max 3 ((l.words.map (·.length)).foldl max 0)
    out := out ++ rule width y0 ++ s!"<text class=\"who\" x=\"16\" y=\"{y0 + 8 + h / 2 + 4}\">{esc l.name}</text>\n"
    for (ls, c) in l.words.zipIdx do
      if ls.isEmpty then continue
      let (x, y) := (left + c * w + 2, y0 + 8)
      let middle := x + (w - 12) / 2
      if let some (some from_) := last[c]? then
        out := out ++ s!"<line class=\"way\" x1=\"{middle}\" y1=\"{from_}\" x2=\"{middle}\" y2=\"{y}\"/>\n"
      last := last.set c (some (y + h))
      out := out ++ box l x y (w - 12) h ls
    y0 := y0 + h + 16
  return svg width (y0 + 10) out

def drawNarrow (name : String) (lanes : List Lane) (columns : Nat) : String := Id.run do
  let (width, left) := (370, 124)
  let title := wrapped 38 name
  let mut out := String.join (title.zipIdx.map fun (t, k) => s!"<text x=\"8\" y=\"{26 + 20 * k}\" font-size=\"15\" font-weight=\"bold\">{esc t}</text>\n")
  let mut y := 20 + 20 * title.length
  for c in List.range columns do
    out := out ++ rule width y
    y := y + 10
    for l in lanes do
      let ls := l.words[c]?.getD []
      if ls.isEmpty then continue
      let lines := if l.listed then ls.flatMap (wrapped 34) else wrapped 34 (" ".intercalate ls)
      let h := 10 + 18 * lines.length
      out := out ++ s!"<text class=\"who\" x=\"8\" y=\"{y + h / 2 + 4}\">{esc l.name}</text>\n" ++ box l left y (width - left - 8) h lines
      y := y + h + 6
    y := y + 4
  return svg width y out

def draw (name : String) (lanes : List Lane) : Picture :=
  let columns := (lanes.map (·.words.length)).foldl max 0
  ⟨drawWide name lanes columns, drawNarrow name lanes columns⟩

def drawRun (f : F) : Picture :=
  let played := play f
  draw f.name [{ name := "a person", words := played.map person },
    { name := "the workflow", words := played.zipIdx.map fun (p, i) => workflow (played.take i) p },
    { name := "the worker", words := played.map worker },
    { name := "written in the log", words := played.map log, kept := true, listed := true },
    { name := "the page shows", words := played.map pageShows, listed := true }]

/-- The words for one area. -/
structure Words (Command State Event Refusal : Type) where
  command : Command → List String
  event : Event → String
  refusal : Refusal → String
  page : List (String × State) → List String

def drawArea {Command State Event Refusal : Type} [IsFinal Event] (area : Area Command State Event Refusal)
    (say : Words Command State Event Refusal) (course : Course Command) : Picture :=
  let done := area.play course
  let by_ (who : Actor) := done.map fun d => if d.deed.id.actor = who then say.command d.deed.command ++ [s!"({d.deed.stream})"] else []
  let program := by_ .program
  draw course.name ([{ name := "a person", words := by_ .person }] ++
    (if program.all (·.isEmpty) then [] else [{ name := "the program", words := program }]) ++
    [{ name := "written in the log", kept := true, listed := true, words := done.map fun d => match d.answer with | .wrote es => es.map say.event | _ => [] },
     { name := "the answer", words := done.map fun d => match d.answer with
      | .wrote _ => ["done"] | .nothingToDo => ["nothing to do"] | .known => ["was done", "before"] | .another => ["refused:", "sent before", "with something else"]
      | .refused r => ["refused:", say.refusal r] | .notYours => ["refused:", "not his to ask"] | .notSaved => ["not saved"] },
     { name := "the page shows", listed := true, words := done.map fun d => say.page d.page }])

def todoWords : Words TodoCommand Todo TodoEvent TodoRefusal where
  command
    | .create t => ["creates", s!"\"{trimBlanks t}\""] | .updateText t => ["changes the text", s!"\"{t}\""]
    | .complete => ["it is done"] | .uncomplete => ["it is not done"] | .delete => ["deletes it"]
    | .clear => ["clears it, if done"]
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
    | .create u _ _ => [s!"the server says:", s!"it is {u.val}"]
    | .refresh now t => [s!"it is {now.millis}: more", s!"time, until {t.millis}"] | .invalidate => ["signs out"]
    | .endedThere => ["the server says:", "signed out"]
    | .expire now => [s!"it is {now.millis}:", "is it over?"]
  event
    | .created u _ t => s!"created: {u.val}, to {t.millis}" | .refreshed t => s!"refreshed: to {t.millis}"
    | .invalidated => "invalidated" | .expired => "expired"
  refusal
    | .alreadyActive => "it is active" | .noActiveSession => "there is none" | .expired => "it is over"
    | .invalidated => "signed out" | .stillValid => "not over yet"
  page all := all.map fun (id, s) => s!"{id}: " ++ match s with
    | .active u _ t => s!"{u.val}, to {t.millis}" | .none => "nobody" | .expired => "over" | .invalidated => "signed out"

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
  | .notInitialized => "not set up"

def userPreferencesWords : Words UserPreferencesCommand UserPreferences UserPreferencesEvent PreferencesRefusal where
  command
    | .initialize => ["sets them up"] | .setTheme t => ["colors:", themeWord t] | .setLocale l => ["language:", l] | .updateUiState _ => ["changes the view"]
  event
    | .initialized => "initialized" | .themeSet t => s!"theme: {themeWord t}" | .localeSet l => s!"locale: {l}" | .uiStateUpdated _ => "view updated"
  refusal := preferencesWord
  page all := match all with
    | [(_, .set t l _)] => [themeWord t, l] | _ => ["not set up"]

def workspacePreferencesWords : Words WorkspacePreferencesCommand WorkspacePreferences WorkspacePreferencesEvent PreferencesRefusal where
  command
    | .initialize => ["sets them up"] | .setDefaultCatalog c => ["usual catalog:", c] | .clearDefaultCatalog => ["no usual", "catalog"]
    | .updateLayoutDefaults _ => ["changes the", "usual layout"]
  event
    | .initialized => "initialized" | .defaultCatalogSet _ => "default catalog set" | .defaultCatalogCleared => "catalog cleared"
    | .layoutDefaultsUpdated _ => "layout updated"
  refusal := preferencesWord
  page all := match all with
    | [(_, .set c l)] => [c.getD "no catalog", l] | _ => ["not set up"]

def catalogWords : Words CatalogCommand Catalog CatalogEvent CatalogRefusal where
  command
    | .select u => ["chooses", u] | .refresh d => ["it holds:", ", ".intercalate (d.map (·.name))]
  event
    | .selected u => s!"selected: {u}" | .refreshed _ => "refreshed"
  refusal
    | .noneSelected => "none is chosen"
  page all := match all with
    | [(_, .active u d)] => u :: d.map (·.name) | _ => ["no catalog"]

def queryWords : Words QueryCommand QuerySession QueryEvent QueryRefusal where
  command
    | .start x => ["asks", (x.sql.take 21).toString] | .begin i => [s!"takes up {i}"] | .complete i r _ => [s!"{i} is answered:", s!"{r} rows"]
    | .fail i e => [s!"{i} failed:", e] | .cancel i _ => [s!"cancels {i}"]
  event
    | .started x => s!"started: {x.id}" | .began i => s!"began: {i}" | .completed i _ _ => s!"completed: {i}" | .failed i _ => s!"failed: {i}"
    | .canceled i _ => s!"canceled: {i}"
  refusal
    | .alreadyInProgress => "one is under way" | .noneInProgress => "there is none" | .otherQuery => "it is another"
    | .ended => "it has ended" | .notNow => "not now"
  page all := match all with
    | [(_, s)] => match s.status with
      | .idle => ["no query"] | .pending x => [s!"{x.id} waits"] | .executing x => [s!"{x.id} runs"] | .completed i r _ => [s!"{i}: {r} rows"]
      | .failed i e => [s!"{i} failed:", e] | .canceled i _ => [s!"{i} canceled"]
    | _ => ["no query"]

def main (args : List String) : IO Unit := do
  let folder := args.headD "."
  let write (area : String) (pictures : List Picture) : IO Unit := do
    for (p, i) in pictures.zipIdx do
      IO.FS.writeFile s!"{folder}/{area}-{i + 1}.svg" p.wide
      IO.FS.writeFile s!"{folder}/{area}-{i + 1}.narrow.svg" p.narrow
  write "run" (all.map drawRun)
  write "todo" (TriedTodo.courses.map (drawArea todos todoWords))
  write "workspace" [drawArea workspaces workspaceWords TriedWorkspace.newName, drawArea dashboards dashboardWords TriedWorkspace.tabs,
    drawArea savedQueries savedQueryWords TriedWorkspace.query, drawArea userPreferences userPreferencesWords TriedWorkspace.settings,
    drawArea workspacePreferences workspacePreferencesWords TriedWorkspace.catalog]
  write "analytics" [drawArea catalogs catalogWords TriedAnalytics.catalog, drawArea querySessions queryWords TriedAnalytics.answered,
    drawArea querySessions queryWords TriedAnalytics.late, drawArea querySessions queryWords TriedAnalytics.cutOff]
  write "session" (TriedSession.courses.map (drawArea sessions sessionWords))
