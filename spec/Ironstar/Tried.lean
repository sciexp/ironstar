import Ironstar.Log
import Ironstar.Feed
import Ironstar.Workflow
import Ironstar.Path

/-!
# Tried on small cases

Values and not proofs. A changed definition is noticed here by its result, while a
law can also fail only because its proof no longer fits.
-/
namespace Ironstar.Tried

/-- Money in an account; 0 ends it. -/
abbrev Event := Nat
instance : IsFinal Event := ⟨(· == 0)⟩

def one : StreamId := ⟨"account", "1"⟩
def two : StreamId := ⟨"account", "2"⟩
def empty : Log Event := ⟨⟨"first"⟩, []⟩

def request (id : String) (expected : Version) (events : List Event) (stream := one)
    (life : Life := ⟨"first"⟩) (h : events ≠ [] := by decide) : Append Event :=
  ⟨stream, life, expected, .given ⟨"ada"⟩ id, "", events, h⟩

def add (log : Log Event) (a : Append Event) : Log Event := (log.append a ⟨0⟩).1
def answer (log : Log Event) (a : Append Event) : Appended := (log.append a ⟨0⟩).2
def shows (log : Log Event) : List (Position × Version × Event) :=
  log.events.map fun r => (r.position, r.version, r.event)
def receipt (position : Position) (version : Version) : Receipt := ⟨⟨⟨"first"⟩, position⟩, version⟩

def a := request "a" 0 [10, 11]
def b := request "b" 0 [20]
def other := request "a" 0 [30] two
def log := add (add empty a) other

example : shows log = [(1, 1, 10), (2, 2, 11), (3, 1, 30)] := by decide
example : answer empty a = .saved (receipt 2 2) := by decide
/-- The same request again, also after others have added. -/
example : answer log a = .known (receipt 2 2) ∧ add log a = log := by decide
/-- Two decisions on one version. -/
example : answer log b = .conflict 2 ∧ add log b = log := by decide
/-- A decision on more events than there are, or on another life. -/
example : answer empty (request "c" 1 [5]) = .otherLog ⟨"first"⟩ := by decide
example : answer empty (request "c" 0 [5] one ⟨"second"⟩) = .otherLog ⟨"first"⟩ := by decide
/-- A stream that has ended, even if the end was not the last of its request. -/
example : answer (add log (request "c" 2 [0, 7])) (request "d" 4 [5]) = .closed := by decide

/-- A person's command is looked for in the whole log, and found with its stream and its events. -/
example : (add empty a).before "account" ⟨.given ⟨"ada"⟩ "a", ""⟩ = .same one (add empty a).events := by decide
/-- With another request, or for another kind of stream, the id is taken. -/
example : (add empty a).before "account" ⟨.given ⟨"ada"⟩ "a", "another"⟩ = .another := by decide
example : (add empty a).before "run" ⟨.given ⟨"ada"⟩ "a", ""⟩ = .another := by decide
/-- Somebody else's id of the same value is not his. -/
example : (add empty a).before "account" ⟨.given ⟨"bob"⟩ "a", ""⟩ = .never := by decide
/-- A step of the program is known in its stream only. -/
example : (add empty { a with command := .step "a" }).before "account" ⟨.step "a", ""⟩ = .never := by decide

example : log.after ⟨⟨"first"⟩, 0⟩ = .events log.events := by decide
example : log.after ⟨⟨"first"⟩, 2⟩ = .events (log.events.drop 2) := by decide
example : log.after ⟨⟨"first"⟩, 3⟩ = .events [] := by decide
example : log.after ⟨⟨"first"⟩, 4⟩ = .startAgain ⟨"first"⟩ := by decide
example : log.after ⟨⟨"second"⟩, 1⟩ = .startAgain ⟨"first"⟩ := by decide

/-- Takes money out if there is enough. -/
def takeOut : Decider Nat Nat Event Unit :=
  ⟨fun n s => if n ≤ s then .ok [n] else .error (), (· + ·), 0⟩

example : (match decideOn takeOut one (log.read one) (.given ⟨"ada"⟩ "b") 21 with
    | .append r => some (r.expected, r.life, r.events) | _ => none) = some (2, ⟨"first"⟩, [21]) := by decide
/-- The command came again after a kill, and could now be refused. -/
example : (match decideOn takeOut one (log.read one) (.given ⟨"ada"⟩ "a") 99 with
    | .known r => some r | _ => none) = some (receipt 2 2) := by decide

/-! A page that shows the money in the first account. -/

def sum : View Nat (Recorded Event) := ⟨fun s r => if r.stream = one then s + r.event else s, 0⟩
def page := (Page.blank sum ⟨"first"⟩).look sum (add empty a)
def after := add log (request "c" 2 [5])

example : page = ⟨⟨⟨"first"⟩, 2⟩, 21⟩ := by decide
/-- An event of another stream moves the page on and changes nothing it shows. -/
example : page.look sum log = ⟨⟨⟨"first"⟩, 3⟩, 21⟩ := by decide
/-- Three wakes lost, then one look; and a look too many. -/
example : (page.look sum after).state = 26 ∧ (page.look sum after).look sum after = page.look sum after := by decide
/-- An old page arrives late, then a newer one. -/
example : (page.look sum after).newest page = page.look sum after ∧
    page.newest (page.look sum after) = page.look sum after := by decide
/-- The log was put back: a page of its new life is taken, though it has read less. -/
example : page.newest ⟨⟨⟨"second"⟩, 1⟩, 7⟩ = ⟨⟨⟨"second"⟩, 1⟩, 7⟩ := by decide
/-- The log was put back: the page is built again and not added to. -/
example : page.look sum (add ⟨⟨"second"⟩, []⟩ (request "x" 0 [7] one ⟨"second"⟩)) = ⟨⟨⟨"second"⟩, 1⟩, 7⟩ := by decide

example : woken [("p", [.stream one]), ("q", [.kind "account"]), ("r", [.kind "run"]), ("s", [])] two = ["q"] := by decide
example : (page.beside (· < 100) (some "80 %")).2 = some "80 %" ∧
    (page.beside (· < 20) (some "80 %")).2 = none := by decide

end Ironstar.Tried

namespace Ironstar

/-! ## One run -/
namespace TriedRun

abbrev Ev := RunEvent String String String
/-- The inputs here are plain words and use no data. -/
instance : UsesData String := ⟨fun _ => []⟩
def life : Life := ⟨"first"⟩
def id : RunId := ⟨"r1"⟩

/-- Reads, decides and appends, as a program does. -/
def send (file : File Ev String) (command : CommandId) (what : RunCommand String String String) :
    File Ev String :=
  match decideOn (Run.decider []) id.stream (file.log.read id.stream) command what with
  | .append a => (file.append a ⟨0⟩).1
  | _ => file

def requested := send ⟨⟨life, []⟩, []⟩ (.given ⟨"ada"⟩ "page 1") (.request "input")
def started := send requested startId .start
def ended := send started finishId (.finish (.finished "table"))

example : requested.started = [(⟨id.stream, 1⟩, "input")] ∧ requested.log.run id = .waiting "input" false := by decide
/-- Sent again past the decision, and asked for by another command: nothing starts. -/
def again (command : String) : Append Ev :=
  { stream := id.stream, life, expected := 0, command := .given ⟨"ada"⟩ command, request := "", events := [.requested "input"], notEmpty := by simp }
example : (requested.append (again "page 1") ⟨1⟩).1 = requested := by decide
example : (requested.append (again "page 2") ⟨1⟩).1 = requested := by decide
example : started.log.run id = .running "input" false ∧ started.started = requested.started := by decide
example : ended.log.run id = .ended (.finished "table") := by decide
/-- Every command once more, and another end: nothing is added. -/
example : send (send (send (send ended (.given ⟨"ada"⟩ "page 1") (.request "input")) startId .start)
    finishId (.finish (.finished "table"))) (.given ⟨"ada"⟩ "other") (.finish (.failed "late")) = ended := by decide
example : Run.decide [] (.finish .canceled) (.running "input" false : Run String String String)
    = .error .notAskedToCancel := rfl
/-- Asked to stop before it began: no attempt is made. -/
example : (beforeAttempt true : Next String String) = .finish .canceled := rfl
/-- The state alone: the first end stands. -/
example : Run.evolve (.ended (.finished "table") : Run String String String) (.ended (.failed "late"))
    = .ended (.finished "table") := by decide
/-- The decision alone, without the log that would also refuse. -/
example : Run.decide [] .start (.running "input" false : Run String String String) = .ok [] := rfl
example : Run.decide [] (.finish (.failed "late")) (.ended (.finished "table") : Run String String String)
    = .error .hasEnded := rfl
example : Run.decide [] (.finish .canceled) (.waiting "input" true : Run String String String)
    = .error .notStarted := rfl
/-- A cancel that is asked for between reading and writing makes the end wait for a
second look; the table still counts. -/
example : (send (send started (.given ⟨"ada"⟩ "page 2") .askCancel) finishId (.finish (.finished "table"))).log.run id
    = .ended (.finished "table") := by decide
example : afterAttempt (fun _ => true) "too slow" false 2 (.timedOut : Attempted String String) = .attempt := by decide
/-- The one rule holds for "too slow" as well. -/
example : afterAttempt (fun f => f != "too slow") "too slow" false 2 (.timedOut : Attempted String String) = .finish (.failed "too slow") := by decide
example : afterAttempt (fun _ => true) "too slow" true 2 (.timedOut : Attempted String String) = .finish .canceled := by decide
example : afterAttempt (fun _ => false) "too slow" false 2 (.failed "bad" : Attempted String String) = .finish (.failed "bad") := by decide

/-! ## The whole path -/

def plan : Plan String Nat Nat String String :=
  { retries := 2, again := (· != "hopeless"), timeout := "too slow"
    check := fun _ rows => if rows = 0 then .error "empty" else .ok rows
    conclude := fun input table => s!"{input}: {table}" }

abbrev State := Going String Nat String String
def asked : State := ⟨requested, [], .fresh⟩

/-- One thing after another, on the file. -/
def happened (state : State) (all : List (Happens Nat String)) : State :=
  all.foldl (fun s h => match h with
    | .carried answer => plan.carry id answer ⟨0⟩ s
    | .cancelAsked => { s with file := s.file.give id (.given ⟨"ada"⟩ "page 2") .askCancel ⟨0⟩ }) state

def outcome (all : List (Happens Nat String)) := (happened asked all).file.log.run id

/-- Start, one attempt, the end. -/
example : outcome [.carried .timedOut, .carried (.made 7), .carried .timedOut] = .ended (.finished "input: 7") := by decide
/-- The second attempt succeeds. -/
example : outcome [.carried .timedOut, .carried .timedOut, .carried (.made 7), .carried .timedOut]
    = .ended (.finished "input: 7") := by decide
/-- Three attempts, no more. -/
example : outcome [.carried .timedOut, .carried .timedOut, .carried (.failed "a"), .carried (.failed "b"), .carried (.made 7)]
    = .ended (.failed "b") := by decide
example : outcome [.carried .timedOut, .carried (.failed "hopeless"), .carried (.made 7)] = .ended (.failed "hopeless") := by decide
/-- The rows do not pass the check: that is a failure like others, and they are not kept. -/
example : outcome [.carried .timedOut, .carried (.made 0), .carried (.made 7), .carried .timedOut]
    = .ended (.finished "input: 7") := by decide
/-- A cancel before the first attempt, and one while the table is being made. -/
example : outcome [.carried .timedOut, .cancelAsked, .carried (.made 7)] = .ended .canceled := by decide
example : outcome [.carried .timedOut, .carried (.made 7), .cancelAsked, .carried .timedOut]
    = .ended (.finished "input: 7") := by decide

/-- Every sequence of a length, of what can happen to a run. -/
def sequences : Nat → List (List (Happens Nat String))
  | 0 => [[]]
  | n + 1 => (sequences n).flatMap fun s =>
      [.carried (.made 7), .carried (.failed "bad"), .carried (.failed "hopeless"), .carried .timedOut, .cancelAsked].map (· :: s)

/-- On the file it goes as without it; the page shows what the log says; the request
sent again changes nothing; and nothing is started twice. -/
def agrees (all : List (Happens Nat String)) : Bool :=
  let state := happened asked all
  let file := state.file
  let plain := all.foldl plan.happen (.waiting "input" false, .fresh)
  let page := (Page.blank id.view life).look id.view file.log
  file.log.run id = plain.1 && state.carried = plain.2 && page.state = plain.1 &&
    send file (.given ⟨"ada"⟩ "page 1") (.request "input") = file && file.started = requested.started
/-- The program is killed after a table was kept and before the workflow remembered it.
The next attempt brings other rows. The first table counts, and there is one. -/
def killed : State :=
  let before := happened asked [.carried .timedOut]
  let after := happened before [.carried (.made 7)]
  happened { after with carried := before.carried } [.carried (.made 8), .carried .timedOut]
#guard killed.file.log.run id = .ended (.finished "input: 7") ∧ killed.kept = [((id, "input"), 7)]
/-- Rows that were refused are not kept. -/
example : (happened asked [.carried .timedOut, .carried (.made 0)]).kept = [] := by decide
/-- Two workers at once: the first table stays, and the second gets it as its answer. -/
example : Kept.keep [((id, "input"), 7)] id "input" 8 = ([((id, "input"), 7)], 7) := by decide
/-- The same run with another input, after an older copy was put back: another table. -/
example : (Kept.keep [((id, "input"), 7)] id "other" 8).2 = 8 := by decide

#guard (List.range 6).all fun n => (sequences n).all agrees
-- After five steps of the workflow every one of them has ended.
#guard (sequences 5).all fun s => (outcome (s ++ List.replicate 5 (.carried .timedOut))).goesOn = false

end TriedRun

end Ironstar
