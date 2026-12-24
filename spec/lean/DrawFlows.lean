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

def draw (f : F) : String := Id.run do
  let lanes : List (String × (List P → P → List String) × String × String) :=
    [("a person", fun _ => person, "#17281f", "#3fbf77"), ("the workflow", workflow, "#1c2430", "#6ea3f7"),
     ("the worker", fun _ => worker, "#1c2430", "#8b949e"), ("written in the log", fun _ => log, "#2b2412", "#e0b040"),
     ("the page shows", fun _ => pageShows, "#17281f", "#3fbf77")]
  let played := play f
  let (w, h, left, top) := (156, 84, 140, 56)
  let width := left + w * played.length + 12
  let height := top + h * lanes.length + 10
  let mut out := s!"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" font-family=\"Helvetica, Arial, sans-serif\" font-size=\"13\">\n<rect width=\"{width}\" height=\"{height}\" fill=\"#0d1117\"/>\n<text x=\"16\" y=\"30\" font-size=\"17\" font-weight=\"bold\" fill=\"#e6edf3\">{esc f.name}</text>\n"
  for ((name, _), i) in lanes.zipIdx do
    let y := top + i * h
    out := out ++ s!"<line x1=\"0\" y1=\"{y}\" x2=\"{width}\" y2=\"{y}\" stroke=\"#30363d\"/>\n<text x=\"16\" y=\"{y + h / 2 + 4}\" fill=\"#8b949e\">{name}</text>\n"
  for (p, c) in played.zipIdx do
    let x := left + c * w
    let mut last : Option Nat := none
    for ((_, words, fill, stroke), i) in lanes.zipIdx do
      let ls := words (played.take c) p
      if ls.isEmpty then continue
      let y := top + i * h + 8
      if let some from_ := last then
        out := out ++ s!"<line x1=\"{x + w / 2 - 4}\" y1=\"{from_}\" x2=\"{x + w / 2 - 4}\" y2=\"{y}\" stroke=\"#8b949e\"/>\n"
      last := some (y + h - 16)
      out := out ++ s!"<rect x=\"{x + 2}\" y=\"{y}\" width=\"{w - 12}\" height=\"{h - 16}\" rx=\"5\" fill=\"{fill}\" stroke=\"{stroke}\"/>\n"
      let y0 := y + (h - 16) / 2 + 5 - 9 * (ls.length - 1)
      for (l, k) in ls.zipIdx do
        out := out ++ s!"<text x=\"{x + w / 2 - 4}\" y=\"{y0 + 18 * k}\" text-anchor=\"middle\" fill=\"#e6edf3\">{esc l}</text>\n"
  return out ++ "</svg>\n"

def main (args : List String) : IO Unit := do
  let folder := args.headD "."
  for (f, i) in all.zipIdx do IO.FS.writeFile s!"{folder}/flow-{i + 1}.svg" (draw f)
