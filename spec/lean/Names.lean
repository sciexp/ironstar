import Ironstar
/-- One line for each Rust path: its state, and the path. -/
def main : IO Unit := do
  for (_, p) in Ironstar.inForce do IO.println s!"in-force {p}"
  for (_, p) in Ironstar.realized do IO.println s!"exists {p}"
  for (_, p) in Ironstar.planned do IO.println s!"planned {p}"
