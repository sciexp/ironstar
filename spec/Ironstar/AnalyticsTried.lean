import Ironstar.Analytics

/-!
# Queries, tried, and their flows
-/
namespace Ironstar.TriedAnalytics

def nth {Command State Event Refusal : Type} (area : Area Command State Event Refusal) (stream : String) (n : Nat)
    (command : Command) : Deed Command :=
  { stream, command, id := match area.giver command with | .person => .given ⟨"ada"⟩ s!"{n}" | .program => .step s!"{n}" }

def numbers : DatasetInfo := ⟨"numbers", 1, "1"⟩
def catalog : Course CatalogCommand := ⟨"A catalog is chosen, and exchanged for another",
  [nth catalogs "c" 1 (.refresh [numbers]), nth catalogs "c" 2 (.select "ducklake:a"), nth catalogs "c" 3 (.refresh [numbers]),
   nth catalogs "c" 4 (.select "ducklake:a"), nth catalogs "c" 5 (.select "ducklake:b")]⟩

def years : Question := ⟨"q1", "select year from numbers", some "hf://numbers"⟩
def all : Question := ⟨"q2", "select * from numbers", none⟩
def q := nth querySessions "s"
def answered : Course QueryCommand := ⟨"A query is answered, and the next one asked",
  [q 1 (.start years), q 2 (.begin "q1"), q 3 (.start all), q 4 (.complete "q1" 21 8), q 5 (.start all), q 6 (.begin "q2")]⟩
def late : Course QueryCommand := ⟨"A query is canceled, and its answer comes too late",
  [q 1 (.start years), q 2 (.begin "q1"), q 3 (.cancel "q1" none), q 4 (.complete "q1" 21 8), q 5 (.start all), q 6 (.begin "q2"),
   q 7 (.complete "q1" 21 8), q 8 (.fail "q2" "no such table")]⟩

def cutOff : Course QueryCommand := ⟨"The program stops while a query runs, and starts again",
  [q 1 (.start years), q 2 (.begin "q1"), q 3 (.fail "q1" "the program stopped"), q 4 (.start all)]⟩

section
variable {Command State Event Refusal : Type} [IsFinal Event]
def answers (area : Area Command State Event Refusal) (c : Course Command) := (area.play c).map (·.answer)
def last (area : Area Command State Event Refusal) (c : Course Command) := ((area.play c).getLast?.map (·.page)).getD []
end

#guard answers catalogs catalog = [.refused .noneSelected, .wrote [.selected "ducklake:a"], .wrote [.refreshed [numbers]], .nothingToDo,
  .wrote [.selected "ducklake:b"]]
#guard last catalogs catalog = [("c", .active "ducklake:b" [])]
#guard answers querySessions answered = [.wrote [.started years], .wrote [.began "q1"], .refused .alreadyInProgress, .wrote [.completed "q1" 21 8],
  .wrote [.started all], .wrote [.began "q2"]]
#guard last querySessions answered = [("s", ⟨.executing all, 1⟩)]
#guard answers querySessions late = [.wrote [.started years], .wrote [.began "q1"], .wrote [.canceled "q1" none], .refused .notNow,
  .wrote [.started all], .wrote [.began "q2"], .refused .otherQuery, .wrote [.failed "q2" "no such table"]]
#guard last querySessions late = [("s", ⟨.failed "q2" "no such table", 1⟩)]

#guard answers querySessions cutOff = [.wrote [.started years], .wrote [.began "q1"], .wrote [.failed "q1" "the program stopped"], .wrote [.started all]]
#guard [QueryStatus.idle, .pending years, .executing years, .completed "q1" 21 8].map (fun s => (QuerySession.mk s 0).onStart) =
  [none, some (.fail "q1" "the program stopped"), some (.fail "q1" "the program stopped"), none]
-- Also one that was not taken up yet.
#guard (querySessions.decider.replay [.started years, .failed "q1" "the program stopped"]).status = .failed "q1" "the program stopped"
#guard (queryHistory.replay [.started years, .failed "q1" "the program stopped"]).2.length = 1

-- A person cannot say that a query was answered.
#guard (querySessions.give ⟨⟨"first"⟩, []⟩ "s" (.given ⟨"ada"⟩ "1") (.complete "q1" 21 8) ⟨0⟩).2 = .notYours

#guard (queryHistory.replay [.started years, .began "q1", .completed "q1" 21 8, .started all, .canceled "q1" none, .canceled "q2" none]).2 =
  [⟨years, .completed "q1" 21 8⟩, ⟨all, .canceled "q2" none⟩]

end Ironstar.TriedAnalytics
