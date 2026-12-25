/-!
# The crates

Which there will be, what each may use, and the rules of the cut. `crates` prints
the edges of the end, `crates now` those of today, which Cargo must match. Each step
of the change moves the second list towards the first. When both are equal, `today`
has done its work and is deleted.
-/
namespace Ironstar

inductive Crate where
  | core | run
  | analytics | analysis | predatorPrey | workspace | session | todo
  | database | eventStore | sessionStore | analyticsInfra | workflow | eventBus
  | door | live
  | program
  deriving DecidableEq, Repr

/-- Foundations are used by all. Domains only decide. Each adapter keeps one outside
thing in one place; the log, the sign-ins and the workflows lie in one file, and
`database` alone knows by what it is kept. A shared crate joins some of them for more than one
program, and the program joins them all. -/
inductive Layer where
  | foundation | domain | adapter | shared | program
  deriving DecidableEq, Repr

namespace Crate

def all : List Crate :=
  [core, run, analytics, analysis, predatorPrey, workspace, session, todo,
   database, eventStore, sessionStore, analyticsInfra, workflow, eventBus, door, live, program]

def name : Crate → String
  | core => "ironstar-core" | run => "ironstar-run"
  | analytics => "ironstar-analytics" | analysis => "ironstar-analysis"
  | predatorPrey => "ironstar-predator-prey" | workspace => "ironstar-workspace"
  | session => "ironstar-session" | todo => "ironstar-todo"
  | database => "ironstar-database"
  | eventStore => "ironstar-event-store" | sessionStore => "ironstar-session-store"
  | analyticsInfra => "ironstar-analytics-infra" | workflow => "ironstar-workflow"
  | eventBus => "ironstar-event-bus" | door => "ironstar-door" | live => "ironstar-live" | program => "ironstar"

def layer : Crate → Layer
  | core | run => .foundation
  | analytics | analysis | predatorPrey | workspace | session | todo => .domain
  | database | eventStore | sessionStore | analyticsInfra | workflow | eventBus => .adapter
  | door | live => .shared
  | program => .program

/-- What a crate names in its own manifest. -/
def uses : Crate → List Crate
  | core | database => []
  | run | analytics | session | todo | eventBus => [core]
  | eventStore | sessionStore => [core, database]
  | analysis | analyticsInfra => [core, run]
  | workflow => [database]
  | predatorPrey => [core, run, analysis]
  | workspace => [core, analytics]
  | door => [core, database, session, eventStore, sessionStore]
  | live => [door]
  | program => all.filter (· ≠ program)

/-- Order in which they can be built. -/
def rank : Crate → Nat
  | core | database => 0
  | run | analytics | session | todo | eventStore | sessionStore | eventBus => 1
  | analysis | analyticsInfra | workflow | workspace | door => 2
  | predatorPrey | live => 3
  | program => 4

theorem all_listed (c : Crate) : c ∈ all := by cases c <;> decide

/-- **No circle.** Everything a crate uses is built before it. -/
theorem no_circle : ∀ c ∈ all, ∀ d ∈ uses c, rank d < rank c := by decide

/-- **An adapter uses foundations and the one file only,** so it can be exchanged without
touching a domain. -/
theorem adapters_use_foundations : ∀ c ∈ all, layer c = .adapter →
    ∀ d ∈ uses c, layer d = .foundation ∨ d = database := by decide

/-- **A domain uses no adapter.** -/
theorem domains_use_no_adapter : ∀ c ∈ all, layer c = .domain →
    ∀ d ∈ uses c, layer d = .foundation ∨ layer d = .domain := by decide

/-- **The general does not know the first model.** Only the program uses it. -/
theorem only_program_uses_the_model : ∀ c ∈ all, predatorPrey ∈ uses c → c = program := by decide

/-- **A shared crate knows no program.** Of the domains it uses only that of signing in, so another
program takes nothing of ironstar's own with it. -/
theorem shared_knows_no_program : ∀ c ∈ all, layer c = .shared →
    ∀ d ∈ uses c, layer d = .foundation ∨ layer d = .adapter ∨ layer d = .shared ∨ d = session := by decide

/-- What is built again after a change in a crate: itself, and all that use it, also
through others. -/
def builtAgain (changed : Crate) : List Crate :=
  (List.range 4).foldl
    (fun found _ => all.filter fun c => c ∈ found || (uses c).any (· ∈ found)) [changed]

def edgeLines : List String :=
  (all.flatMap fun c => (uses c).map fun d => s!"{c.name} -> {d.name}").mergeSort fun a b => decide (a ≤ b)

/-- What each crate's manifest names now, without the prefix `ironstar-`. -/
def today : List (String × List String) :=
  [ ("", ["analytics", "analytics-infra", "core", "database", "door", "event-bus", "event-store", "live", "predator-prey", "run", "session",
          "session-store", "todo", "workflow", "workspace"]),
    ("analytics", ["core"]), ("analytics-infra", ["core"]),
    ("door", ["core", "database", "event-store", "session", "session-store"]), ("event-bus", ["core"]), ("event-store", ["core", "database"]),
    ("live", ["door"]),
    ("predator-prey", ["run"]), ("run", ["core"]),
    ("session", ["core", "shared-kernel"]), ("session-store", ["core", "database"]), ("todo", ["core"]),
    ("workflow", ["database"]), ("workspace", ["analytics", "core", "shared-kernel"]) ]

def edgeLinesToday : List String :=
  (today.flatMap fun (c, ds) => ds.map fun d =>
    s!"ironstar{if c.isEmpty then "" else "-" ++ c} -> ironstar-{d}").mergeSort fun a b => decide (a ≤ b)

end Crate
end Ironstar
