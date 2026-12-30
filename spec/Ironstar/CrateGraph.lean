/-!
# The crates

Which there will be, what each may use, and the rules of the cut. `crates` prints
the edges of the end, `crates now` those of today, which Cargo must match. The rules
are proved for both lists. Each step of the change moves the second list toward the
first. When both are equal, `today` has done its work and is deleted.
-/
namespace Ironstar

inductive Crate where
  | core | run
  | analytics | analysis | workspace | session | todo
  | database | eventStore | sessionStore | analyticsInfra | workflow | eventBus
  | door | live | telemetry
  | program
  deriving DecidableEq, Repr

/-- Foundations are used by all. Domains only decide. Each adapter keeps one outside
thing in one place; the log, the sign-ins and the workflows lie in one file, and
`database` alone knows by what it is kept. A shared crate is there for more than one
program, and most join some of the others. The program joins them all. -/
inductive Layer where
  | foundation | domain | adapter | shared | program
  deriving DecidableEq, Repr

namespace Crate

def all : List Crate :=
  [core, run, analytics, analysis, workspace, session, todo,
   database, eventStore, sessionStore, analyticsInfra, workflow, eventBus, door, live, telemetry, program]

def name : Crate → String
  | core => "ironstar-core" | run => "ironstar-run"
  | analytics => "ironstar-analytics" | analysis => "ironstar-analysis"
  | workspace => "ironstar-workspace"
  | session => "ironstar-session" | todo => "ironstar-todo"
  | database => "ironstar-database"
  | eventStore => "ironstar-event-store" | sessionStore => "ironstar-session-store"
  | analyticsInfra => "ironstar-analytics-infra" | workflow => "ironstar-workflow"
  | eventBus => "ironstar-event-bus" | door => "ironstar-door" | live => "ironstar-live"
  | telemetry => "ironstar-telemetry" | program => "ironstar"

def layer : Crate → Layer
  | core | run => .foundation
  | analytics | analysis | workspace | session | todo => .domain
  | database | eventStore | sessionStore | analyticsInfra | workflow | eventBus => .adapter
  | door | live | telemetry => .shared
  | program => .program

/-- What a crate will name in its own manifest when the change is complete. What it names now is in `today`. -/
def uses : Crate → List Crate
  | core | database | telemetry => []
  | run | analytics | session | todo | eventBus => [core]
  | eventStore | sessionStore => [core, database]
  | analysis | analyticsInfra => [core, run]
  | workflow => [database]
  | workspace => [core, analytics]
  | door => [core, database, session, eventStore, sessionStore]
  | live => [door]
  | program => all.filter (· ≠ program)

/-- Order in which they can be built. -/
def rank : Crate → Nat
  | core | database | telemetry => 0
  | run | analytics | session | todo | eventStore | sessionStore | eventBus => 1
  | analysis | analyticsInfra | workflow | workspace | door => 2
  | live => 3
  | program => 4

theorem all_listed (c : Crate) : c ∈ all := by cases c <;> decide

/-- **No circle.** Everything a crate uses is built before it. -/
theorem no_circle : ∀ c ∈ all, ∀ d ∈ uses c, rank d < rank c := by decide

/-- **A foundation uses only foundations.** -/
theorem foundations_use_foundations : ∀ c ∈ all, layer c = .foundation →
    ∀ d ∈ uses c, layer d = .foundation := by decide

/-- **An adapter uses foundations and the one file only,** so it can be exchanged without
touching a domain. -/
theorem adapters_use_foundations : ∀ c ∈ all, layer c = .adapter →
    ∀ d ∈ uses c, layer d = .foundation ∨ d = database := by decide

/-- **A domain uses no adapter.** -/
theorem domains_use_no_adapter : ∀ c ∈ all, layer c = .domain →
    ∀ d ∈ uses c, layer d = .foundation ∨ layer d = .domain := by decide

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

/-- The crates that there are now: some of those of the end, and one that is still to go. -/
inductive Present where
  | kept (crate : Crate)
  | sharedKernel
  deriving DecidableEq, Repr

namespace Present

instance : Coe Crate Present := ⟨kept⟩

def name : Present → String
  | kept c => c.name
  | sharedKernel => "ironstar-shared-kernel"

def layer : Present → Layer
  | kept c => c.layer
  | sharedKernel => .foundation

def rank : Present → Nat
  | kept c => c.rank
  | sharedKernel => 0

end Present

/-- What each crate's manifest names now. -/
def today : List (Present × List Present) :=
  [ (program, [analytics, analyticsInfra, core, database, door, eventBus, eventStore, live, run, session,
               sessionStore, telemetry, todo, workflow, workspace]),
    (analytics, [core]), (analyticsInfra, [core]),
    (door, [core, database, eventStore, session, sessionStore]), (eventBus, [core]), (eventStore, [core, database]),
    (live, [door]),
    (run, [core]),
    (session, [core, .sharedKernel]), (sessionStore, [core, database]), (todo, [core]),
    (workflow, [database]), (workspace, [analytics, core, .sharedKernel]) ]

/-! The same rules, for the crates that there are now. -/

theorem no_circle_today : ∀ c ∈ today, ∀ d ∈ c.2, d.rank < c.1.rank := by decide

theorem foundations_use_foundations_today : ∀ c ∈ today, c.1.layer = .foundation →
    ∀ d ∈ c.2, d.layer = .foundation := by decide

theorem adapters_use_foundations_today : ∀ c ∈ today, c.1.layer = .adapter →
    ∀ d ∈ c.2, d.layer = .foundation ∨ d = database := by decide

theorem domains_use_no_adapter_today : ∀ c ∈ today, c.1.layer = .domain →
    ∀ d ∈ c.2, d.layer = .foundation ∨ d.layer = .domain := by decide

theorem shared_knows_no_program_today : ∀ c ∈ today, c.1.layer = .shared →
    ∀ d ∈ c.2, d.layer = .foundation ∨ d.layer = .adapter ∨ d.layer = .shared ∨ d = session := by decide

def edgeLinesToday : List String :=
  (today.flatMap fun (c, ds) => ds.map fun d => s!"{c.name} -> {d.name}").mergeSort fun a b => decide (a ≤ b)

end Crate
end Ironstar
