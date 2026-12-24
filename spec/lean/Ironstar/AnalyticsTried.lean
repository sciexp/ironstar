import Ironstar.Analytics

/-!
# Queries, tried, and their flows
-/
namespace Ironstar.TriedAnalytics

def nth {Command State Event Refusal : Type} (area : Area Command State Event Refusal) (stream : String) (n : Nat)
    (command : Command) : Deed Command :=
  ⟨stream, match area.giver command with | .person => .given s!"{n}" | .program => .step s!"{n}", command⟩

def pelts : DatasetInfo := ⟨"pelts", 1, "1"⟩
def catalog : Course CatalogCommand := ⟨"A catalogue is chosen, and kept",
  [nth catalogs "c" 1 (.refresh [pelts]), nth catalogs "c" 2 (.select "ducklake:a"), nth catalogs "c" 3 (.refresh [pelts]),
   nth catalogs "c" 4 (.select "ducklake:a"), nth catalogs "c" 5 (.select "ducklake:b")]⟩

def years : Question := ⟨"q1", "select year from pelts", some "hf://pelts"⟩
def all : Question := ⟨"q2", "select * from pelts", none⟩
def q := nth querySessions "s"
def answered : Course QueryCommand := ⟨"A query is answered, and the next one asked",
  [q 1 (.start years), q 2 (.begin "q1"), q 3 (.start all), q 4 (.complete "q1" 21 8), q 5 (.start all), q 6 .reset, q 7 (.start all)]⟩
def late : Course QueryCommand := ⟨"A query is cancelled, and its answer comes too late",
  [q 1 (.start years), q 2 (.begin "q1"), q 3 (.cancel "q1" none), q 4 (.complete "q1" 21 8), q 5 .reset, q 6 (.start all), q 7 (.begin "q2"),
   q 8 (.complete "q1" 21 8), q 9 (.fail "q2" "no such column")]⟩

section
variable {Command State Event Refusal : Type} [IsFinal Event]
def answers (area : Area Command State Event Refusal) (c : Course Command) := (area.play c).map (·.answer)
def last (area : Area Command State Event Refusal) (c : Course Command) := ((area.play c).getLast?.map (·.page)).getD []
end

#guard answers catalogs catalog = [.refused .noneSelected, .wrote [.selected "ducklake:a"], .wrote [.refreshed [pelts]], .nothingToDo,
  .refused .alreadyActive]
#guard last catalogs catalog = [("c", .active "ducklake:a" [pelts])]
-- As it is today: an ended query must be cleared away before the next can be asked, and
-- a chosen catalogue can never be exchanged.
#guard answers querySessions answered = [.wrote [.started years], .wrote [.began "q1"], .refused .alreadyInProgress, .wrote [.completed "q1" 21 8],
  .refused .ended, .wrote [.reset], .wrote [.started all]]
#guard answers querySessions late = [.wrote [.started years], .wrote [.began "q1"], .wrote [.cancelled "q1" none], .refused .notNow,
  .wrote [.reset], .wrote [.started all], .wrote [.began "q2"], .refused .otherQuery, .wrote [.failed "q2" "no such column"]]
#guard last querySessions late = [("s", ⟨.failed "q2" "no such column", 1⟩)]

-- A person cannot say that a query was answered.
#guard (querySessions.give ⟨⟨"first"⟩, []⟩ "s" (.given "1") (.complete "q1" 21 8) ⟨0⟩).2 = .notYours

#guard (queryHistory.replay [.started years, .began "q1", .completed "q1" 21 8, .reset, .started all, .cancelled "q1" none, .cancelled "q2" none]).2 =
  [⟨years, .completed "q1" 21 8⟩, ⟨all, .cancelled "q2" none⟩]

end Ironstar.TriedAnalytics
