import Ironstar.Todo

/-!
# The to-do list, tried, and its flows
-/
namespace Ironstar.TriedTodo

abbrev D := Deed TodoCommand
def text (typed : String) : String := match TodoText.of typed with
  | .ok t => "taken: " ++ t.value
  | .error .emptyText => "empty"
  | .error (.textTooLong n) => s!"too long: {n}"
  | .error _ => "another refusal"
/-- The `n`th command of a person, on one entry. -/
def on (stream : String) (n : Nat) (command : TodoCommand) (request := "") (person := "ada") : D :=
  { stream, id := .given ⟨person⟩ s!"{n}", command, request }

def aDay : Course TodoCommand := ⟨"Two entries: one is done, the other is deleted",
  [on "a" 1 (.create "  Buy milk "), on "b" 2 (.create "Walk the dog"), on "a" 3 .complete, on "b" 4 .delete]⟩
def mistakes : Course TodoCommand := ⟨"What is refused, and what needs nothing",
  [on "a" 1 (.create "   "), on "a" 2 (.create "Buy milk"), on "a" 3 (.create "Buy bread"), on "a" 4 .uncomplete,
   on "a" 5 .delete, on "a" 6 .complete]⟩
def changed : Course TodoCommand := ⟨"A text is changed, and the entry is opened again",
  [on "a" 1 (.create "Buy milk"), on "a" 2 .complete, on "a" 3 (.updateText "Buy oat milk"), on "a" 4 .uncomplete]⟩
def cleared : Course TodoCommand := ⟨"What is done is cleared, and one is opened again before its turn",
  [on "a" 1 (.create "Buy milk"), on "b" 2 (.create "Walk the dog"), on "c" 3 (.create "Water the plants"),
   on "a" 4 .complete, on "b" 5 .complete, on "a" 6 .clear, on "b" 7 .uncomplete, on "b" 8 .clear]⟩
def courses := [aDay, mistakes, changed, cleared]

def answers (c : Course TodoCommand) := (todos.play c).map (·.answer)
def shown (c : Course TodoCommand) := (todos.play c).map fun d => todoItems d.page

#guard (shown aDay).getLast? = some [⟨"a", "Buy milk", true⟩]
#guard (shown aDay)[1]? = some [⟨"a", "Buy milk", false⟩, ⟨"b", "Walk the dog", false⟩]
#guard answers mistakes = [.refused .emptyText, .wrote [.created ⟨"Buy milk"⟩], .refused .alreadyExists, .nothingToDo,
  .wrote [.deleted], .refused .cannotComplete]
#guard answers changed = [.wrote [.created ⟨"Buy milk"⟩], .wrote [.completed], .wrote [.textUpdated ⟨"Buy oat milk"⟩],
  .wrote [.uncompleted]]
-- The last command sent again, with its id. Under a new id it would be `nothingToDo`.
#guard (answers ⟨"", changed.deeds ++ [on "a" 4 .uncomplete]⟩).getLast? = some .known
#guard (shown changed).getLast? = some [⟨"a", "Buy oat milk", false⟩]

/-! A command that is sent again. The number is its id, and the word after the command stands for
the checksum of its request. -/
def milk : D := on "a" 1 (.create "Buy milk") "milk"
def wrote (text : String) : Answer TodoEvent TodoRefusal := .wrote [.created ⟨text⟩]
-- The entry sent again. The server has made a new stream for it: nothing begins there.
#guard answers ⟨"", [milk, on "b" 1 (.create "Buy milk") "milk"]⟩ = [wrote "Buy milk", .known]
#guard (shown ⟨"", [milk, on "b" 1 (.create "Buy milk") "milk"]⟩).getLast? = some [⟨"a", "Buy milk", false⟩]
-- Something else under the same id is refused, also on the first stream.
#guard answers ⟨"", [milk, on "b" 1 (.create "Buy bread") "bread", on "a" 1 .complete "done"]⟩ = [wrote "Buy milk", .another, .another]
-- The same id from somebody else is another command.
#guard answers ⟨"", [milk, on "b" 1 (.create "Buy milk") "milk" "bob"]⟩ = [wrote "Buy milk", wrote "Buy milk"]
-- What was refused left nothing: its id serves for the text that was mended.
#guard answers ⟨"", [on "a" 1 (.create "  ") "blank", on "b" 1 (.create "Buy milk") "milk"]⟩ = [.refused .emptyText, wrote "Buy milk"]
-- Neither did what had nothing to do: it is decided again, and then does something.
#guard answers ⟨"", [milk, on "a" 2 .uncomplete "open", on "a" 3 .complete "done", on "a" 2 .uncomplete "open"]⟩ =
  [wrote "Buy milk", .nothingToDo, .wrote [.completed], .wrote [.uncompleted]]
#guard (shown changed)[2]? = some [⟨"a", "Buy oat milk", true⟩]

#guard (shown cleared).getLast? = some [⟨"b", "Walk the dog", false⟩, ⟨"c", "Water the plants", false⟩]
#guard (answers cleared).drop 5 = [.wrote [.deleted], .wrote [.uncompleted], .nothingToDo]
-- Before the first is cleared, two are done; afterwards there is nothing to clear.
#guard ((todos.play cleared)[4]?.map fun d => clearCompleted d.page) = some [("a", .clear), ("b", .clear)]
#guard ((todos.play cleared).getLast?.map fun d => clearCompleted d.page) = some []

def many (n : Nat) (c : Char) := String.ofList (List.replicate n c)
-- 500 and 501 are written out and not taken from `TodoText.longest`, so that a changed limit is noticed here.
#guard text (many 500 'ä') = "taken: " ++ many 500 'ä'
#guard text (many 501 'a') = "too long: 501"
#guard text (" " ++ many 500 'a' ++ "\n") = "taken: " ++ many 500 'a'
#guard text "\u00a0\u2003 a b \u3000" = "taken: a b"
#guard text "\u00a0" = "empty"

-- The program gives none of these commands.
#guard (todos.give ⟨⟨"first"⟩, []⟩ "a" (.step "x") (.create "Buy milk") ⟨0⟩).2 = .notYours

def everyCommand : List TodoCommand := [.create "a", .create " ", .updateText "b", .complete, .uncomplete, .delete, .clear]
def sequences : Nat → List (List TodoCommand)
  | 0 => [[]]
  | n + 1 => (sequences n).flatMap fun s => everyCommand.map (· :: s)
-- After every sequence of up to four commands the page knows what the entry's own events
-- say, an entry that is shown is not deleted, and nothing was written after a deletion.
#guard (List.range 5).all fun n => (sequences n).all fun s =>
  let done := todos.play ⟨"", s.zipIdx.map fun (c, n) => on "a" n c⟩
  let events := done.flatMap fun d => match d.answer with
    | .wrote es => es
    | _ => []
  let state := events.foldl Todo.evolve .absent
  (done.getLast?.map (·.page)).getD [] = (if events = [] then [] else [("a", state)]) &&
    !(events.dropLast.contains .deleted) && done.all fun d => d.answer ≠ .notSaved

end Ironstar.TriedTodo
