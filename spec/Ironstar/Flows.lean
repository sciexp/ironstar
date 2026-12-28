import Ironstar.Flow
import Ironstar.DataTried

/-!
# The flows of the first path

With the small table of `DataTried`, and with words in place of tables. What each must come to
stands below it. `flows` draws them.
-/
namespace Ironstar.Flows
open Ironstar.TriedData (daysId file layout)

abbrev F := Flow String String String
abbrev P := Played String String String String

def first : DataRef := ⟨daysId, 1⟩
def table : MayBeUsed := ⟨⟨"somebody", [file], layout⟩, ⟨first, 1⟩, "a program"⟩
def analysis : Analysis String := ⟨first, "compute"⟩

def plan : Plan (Analysis String) String String (Drawn String) String :=
  .forAnalysis 2 (fun _ => true) "too slow" (fun _ rows => if rows = "" then .error "bad rows" else .ok rows)
    (fun _ table => s!"from {table}")

def play (f : F) : List P := f.play plan ⟨"r1"⟩
/-- The events of the run, in their order. -/
def wrote (f : F) := (play f).flatMap (·.wrote)
def page (f : F) := (play f).getLast?.map (·.page)

def answered : F := ⟨"An analysis is asked for and answered",
  [.allows daysId table, .asks analysis, .goesOn .timedOut, .goesOn (.made "table A"), .goesOn .timedOut]⟩
#guard wrote answered = [.requested analysis, .started, .ended (.finished ⟨first, "from table A"⟩)]
#guard page answered = some (.ended (.finished ⟨first, "from table A"⟩))

def notAllowed : F := ⟨"The data may not be used yet",
  [.asks analysis, .allows daysId table, .asks analysis, .goesOn .timedOut]⟩
#guard (play notAllowed).map (·.refused) = [some (.dataNotUsable [first]), none, none, none]
#guard wrote notAllowed = [.requested analysis, .started]

def again : F := ⟨"Too slow, then bad rows, then done",
  [.allows daysId table, .asks analysis, .goesOn .timedOut, .goesOn .timedOut, .goesOn (.made ""), .goesOn (.made "table A"), .goesOn .timedOut]⟩
#guard page again = some (.ended (.finished ⟨first, "from table A"⟩))

def stopped : F := ⟨"Somebody stops it",
  [.allows daysId table, .asks analysis, .goesOn .timedOut, .goesOn .timedOut, .cancels, .goesOn (.made "table A"), .cancels]⟩
#guard wrote stopped = [.requested analysis, .started, .cancelAsked, .ended .canceled]
#guard (play stopped).getLast?.map (·.refused) = some (some .hasEnded)

def killed : F := ⟨"The program is killed after the table was kept",
  [.allows daysId table, .asks analysis, .goesOn .timedOut, .killed (.made "table A"), .goesOn (.made "table B"), .goesOn .timedOut]⟩
#guard page killed = some (.ended (.finished ⟨first, "from table A"⟩))

-- The worker is asked once: after the kill the kept table is found.
#guard (play killed).map (·.worked) = [false, false, false, true, false, false]

def all : List F := [answered, notAllowed, again, stopped, killed]

-- Nobody but the workflow writes that a run started or ended, and nobody but a person
-- asks for one or for its stop.
#guard all.all fun f => (play f).all fun p => p.wrote.all fun
  | .started | .ended _ => p.act.actor = .program
  | .requested _ | .cancelAsked => p.act.actor = .person

-- A run whose workflow is given up.
def givenUp (run : Run (Analysis String) String String) := (run.breakOff "too often").breakOff "too often"
#guard (Run.waiting analysis false : Run (Analysis String) String String).brokenOff "too often" = .start
#guard givenUp (.waiting analysis false) = .ended (.failed "too often")
#guard givenUp (.running analysis false) = .ended (.failed "too often")
#guard givenUp (.running analysis true) = .ended .canceled
#guard givenUp (.ended (.finished "b")) = .ended (.finished "b")

/-- A command from somebody who may not give it changes nothing. -/
def asked : File (RunEvent (Analysis String) (Drawn String) String) (Analysis String) :=
  File.give ⟨⟨⟨"first"⟩, []⟩, []⟩ ⟨"r1"⟩ (.given ⟨"ada"⟩ "a") (.request analysis) ⟨0⟩ [first]
#guard asked.log.events.length = 1
#guard asked.give ⟨"r1"⟩ (.given ⟨"ada"⟩ "b") .start ⟨0⟩ = asked
#guard asked.give ⟨"r1"⟩ (.step "b") .askCancel ⟨0⟩ = asked
#guard (asked.give ⟨"r1"⟩ startId .start ⟨0⟩).log.events.length = 2
-- The request sent again: the server names a new run for it, and none begins. Under a new id one does.
#guard asked.give ⟨"r2"⟩ (.given ⟨"ada"⟩ "a") (.request analysis) ⟨1⟩ [first] = asked
#guard asked.give ⟨"r2"⟩ (.given ⟨"ada"⟩ "a") (.request analysis) ⟨1⟩ [first] "something else" = asked
#guard (asked.give ⟨"r2"⟩ (.given ⟨"ada"⟩ "c") (.request analysis) ⟨1⟩ [first]).started.length = 2

end Ironstar.Flows
