import Lean
import Ironstar.Feed
import Ironstar.Workflow
/-! Prints a run's types and functions as a Graphviz picture, read from the
compiled specification. Run: `lake env lean pictures/Run.lean | dot -Tsvg`. -/
open Lean Meta

def shownTypes : List Name := [``Ironstar.RunCommand, ``Ironstar.RunEvent, ``Ironstar.Run, ``Ironstar.Outcome,
  ``Ironstar.File, ``Ironstar.Append, ``Ironstar.Attempted, ``Ironstar.Next, ``Ironstar.Page, ``Ironstar.Interest, ``Ironstar.Job]
def shownFunctions : List Name := [``Ironstar.Run.decide, ``Ironstar.Run.evolve, ``Ironstar.File.append,
  ``Ironstar.beforeAttempt, ``Ironstar.afterAttempt, ``Ironstar.Page.look, ``Ironstar.woken]

def label (n : Name) : String := n.getString!

run_meta do
  let mut out := "digraph {\n  rankdir=TB; bgcolor=\"#0d1117\"; nodesep=0.28; ranksep=0.55; node [fontname=\"Helvetica Neue\" fontsize=13 fontcolor=\"#f0f3f6\" style=filled]; edge [color=\"#aab4bf\" arrowsize=0.7];\n"
  let env ← getEnv
  for t in shownTypes do
    let cs := match (← getConstInfo t) with | .inductInfo i => i.ctors | _ => []
    let parts := if cs.length > 1 then " | ".intercalate (cs.map label) else
      ", ".intercalate ((getStructureFields env t).toList.filter (· != `notEmpty) |>.map label)
    let words := parts.splitOn " "
    let (lines, last) := words.foldl (fun (ls, cur) w => if cur.length + w.length > 26 then (ls ++ [cur], w) else (ls, if cur == "" then w else cur ++ " " ++ w)) (([] : List String), "")
    let body := "<BR/>".intercalate (lines ++ [last])
    out := out ++ s!"  \"{t}\" [shape=box fillcolor=\"#1c2430\" color=\"#6ea3f7\" label=<<B>{label t}</B><BR/><FONT POINT-SIZE=\"11\" COLOR=\"#c9d1d9\">{body}</FONT>>];\n"
    let inside ← cs.flatMapM fun c => return (← getConstInfo c).type.getUsedConstants.toList
    for u in shownTypes do
        if u != t && inside.contains u then
          out := out ++ s!"  \"{t}\" -> \"{u}\" [style=dashed color=\"#8b949e\" arrowhead=open];\n"
  for f in shownFunctions do
    let info ← getConstInfo f
    out := out ++ s!"  \"{f}\" [shape=ellipse fillcolor=\"#17281f\" color=\"#3fbf77\" label=<<B>{label f}</B>>];\n"
    let (ins, outs) ← forallTelescope info.type fun xs r => do
      let ins ← xs.toList.flatMapM fun x => return (← inferType x).getUsedConstants.toList
      return (ins, r.getUsedConstants.toList)
    for t in shownTypes do
      if ins.contains t then out := out ++ s!"  \"{t}\" -> \"{f}\";\n"
      if outs.contains t then out := out ++ s!"  \"{f}\" -> \"{t}\";\n"
  logInfo (out ++ "}")
