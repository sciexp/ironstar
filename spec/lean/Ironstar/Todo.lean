import Ironstar.Area

/-!
# The to-do list

The smallest area, and the example for the others.
-/
namespace Ironstar

/-- What Unicode calls white space. -/
def isBlank (c : Char) : Bool :=
  let n := c.toNat
  (9 ≤ n && n ≤ 13) || n = 0x20 || n = 0x85 || n = 0xA0 || n = 0x1680 || (0x2000 ≤ n && n ≤ 0x200A) ||
    n = 0x2028 || n = 0x2029 || n = 0x202F || n = 0x205F || n = 0x3000

def trimBlanks (text : String) : String :=
  String.ofList ((text.toList.dropWhile isBlank).reverse.dropWhile isBlank).reverse

/-- At most so many characters. -/
def TodoText.longest : Nat := 500

/-- Without blanks around it, not empty, and not too long. -/
structure TodoText where
  value : String
  deriving DecidableEq, Repr

inductive TodoRefusal where
  | emptyText
  | textTooLong (characters : Nat)
  | alreadyExists
  | notFound
  | cannotComplete
  | cannotUncomplete
  | cannotDelete
  deriving DecidableEq, Repr

def TodoText.of (typed : String) : Except TodoRefusal TodoText :=
  let text := trimBlanks typed
  if text.isEmpty then .error .emptyText
  else if longest < text.length then .error (.textTooLong text.length)
  else .ok ⟨text⟩

inductive TodoCommand where
  | create (typed : String)
  | updateText (typed : String)
  | complete
  | uncomplete
  | delete
  /-- Delete it if it is done. -/
  | clear
  deriving DecidableEq, Repr

/-- Which entry it is about is said by the stream, and when it was by the log. -/
inductive TodoEvent where
  | created (text : TodoText)
  | textUpdated (text : TodoText)
  | completed
  | uncompleted
  | deleted
  deriving DecidableEq, Repr

inductive Todo where
  | absent
  | active (text : TodoText)
  | completed (text : TodoText)
  | deleted
  deriving DecidableEq, Repr

instance : IsFinal TodoEvent where
  isFinal
    | .deleted => true
    | _ => false

/-- An event that does not fit changes nothing. -/
def Todo.evolve : Todo → TodoEvent → Todo
  | .absent, .created text => .active text
  | .active _, .textUpdated text => .active text
  | .completed _, .textUpdated text => .completed text
  | .active text, .completed => .completed text
  | .completed text, .uncompleted => .active text
  | .active _, .deleted | .completed _, .deleted => .deleted
  | todo, _ => todo

/-- What is so already needs no event. -/
def Todo.decide : TodoCommand → Todo → Except TodoRefusal (List TodoEvent)
  | .create typed, .absent => do return [.created (← TodoText.of typed)]
  | .create _, _ => .error .alreadyExists
  | .updateText typed, .active _ | .updateText typed, .completed _ => do
    return [.textUpdated (← TodoText.of typed)]
  | .updateText _, _ => .error .notFound
  | .complete, .active _ => .ok [.completed]
  | .complete, .completed _ => .ok []
  | .complete, _ => .error .cannotComplete
  | .uncomplete, .completed _ => .ok [.uncompleted]
  | .uncomplete, .active _ => .ok []
  | .uncomplete, _ => .error .cannotUncomplete
  | .delete, .active _ | .delete, .completed _ => .ok [.deleted]
  | .delete, .deleted => .ok []
  | .delete, .absent => .error .cannotDelete
  | .clear, .completed _ => .ok [.deleted]
  | .clear, .active _ | .clear, .deleted => .ok []
  | .clear, .absent => .error .cannotDelete

def todos : Area TodoCommand Todo TodoEvent TodoRefusal where
  kind := "todo"
  decider := ⟨Todo.decide, Todo.evolve, .absent⟩
  giver _ := .person

/-! ## The page -/

structure TodoItem where
  id : String
  text : String
  completed : Bool
  deriving DecidableEq, Repr

/-- The list as it is shown: in the order of creation, without what was deleted. -/
def todoItems (all : List (String × Todo)) : List TodoItem :=
  all.filterMap fun
    | (id, .active text) => some ⟨id, text.value, false⟩
    | (id, .completed text) => some ⟨id, text.value, true⟩
    | _ => none

/-- "Clear completed": one command for each entry that is done when the program looks. Each
is decided on what the entry is by then, so one that was opened again meanwhile stays. -/
def clearCompleted (all : List (String × Todo)) : List (String × TodoCommand) :=
  ((todoItems all).filter (·.completed)).map fun item => (item.id, .clear)

def leftToDo (items : List TodoItem) : Nat := (items.filter (!·.completed)).length

end Ironstar
