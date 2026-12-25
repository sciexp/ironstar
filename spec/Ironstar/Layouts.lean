import Ironstar.Data

/-!
# From one layout of a table to the next

A new release of the same data can name its columns otherwise. A table of the older
layout is converted by a rule that somebody wrote, or it stays as it is.
-/
namespace Ironstar

inductive Change where
  | renamed (old new : String)
  | leftOut (column : String)
  /-- The older table has no such column. `why` stands in every row of it. -/
  | added (column : Column) (why : String)
  deriving DecidableEq, Repr

structure Conversion where
  old : Nat
  new : Nat
  changes : List Change
  deriving DecidableEq, Repr

/-- `none` when the layout is another one than the rule was written for, or when nobody has
written why an added column is empty. -/
def Change.columns (columns : List Column) : Change → Option (List Column)
  | .renamed old new =>
    let names := columns.map (·.name)
    if old ∈ names ∧ new ∉ names then
      some (columns.map fun c => if c.name = old then { c with name := new } else c)
    else none
  | .leftOut column =>
    if column ∈ columns.map (·.name) then some (columns.filter (·.name ≠ column)) else none
  | .added column why =>
    if column.name ∉ columns.map (·.name) ∧ filledIn why then some (columns ++ [column]) else none

/-- What the key is called after the change. A column of the key is never left out. -/
def Change.key (key : List String) : Change → Option (List String)
  | .renamed old new => some (key.map fun k => if k = old then new else k)
  | .leftOut column => if column ∈ key then none else some key
  | .added _ _ => some key

/-- The rule leads from the one layout to the other, in whatever order the columns stand. -/
def Conversion.leads (rule : Conversion) (old new : Layout) : Bool :=
  let came := rule.changes.foldlM (init := (old.columns, old.key)) fun (columns, key) change =>
    return (← change.columns columns, ← change.key key)
  rule.old = old.version && rule.new = new.version && old.version < new.version &&
    came.any fun (columns, key) =>
      key = new.key && columns.length = new.columns.length && columns.all (new.columns.contains ·)

/-- A row holds its values by the names of the columns. -/
structure Table (Value : Type) where
  layout : Layout
  rows : List (List (String × Cell String Value))
  deriving DecidableEq, Repr

def Change.row {Value : Type} (row : List (String × Cell String Value)) : Change → List (String × Cell String Value)
  | .renamed old new => row.map fun (name, cell) => (if name = old then new else name, cell)
  | .leftOut column => row.filter (·.1 ≠ column)
  | .added column why => row ++ [(column.name, .missing why)]

/-- Without a rule that leads there, the table stays as it is, with its own layout. -/
def Table.renew {Value : Type} (rules : List Conversion) (now : Layout) (table : Table Value) : Table Value :=
  match rules.find? (·.leads table.layout now) with
  | some rule => ⟨now, table.rows.map fun row => rule.changes.foldl Change.row row⟩
  | none => table

end Ironstar
