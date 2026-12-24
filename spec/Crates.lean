import Ironstar.CrateGraph
open Ironstar
def main (args : List String) : IO Unit := do
  if args == ["again"] then
    for c in Crate.all do IO.println s!"{c.name}: {(Crate.builtAgain c).length}"
  else if args == ["now"] then
    for l in Crate.edgeLinesToday do IO.println l
  else for l in Crate.edgeLines do IO.println l
