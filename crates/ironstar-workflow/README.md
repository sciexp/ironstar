# ironstar-workflow

Durable execution for work that must outlive the process that accepted it.
A program hands this crate one step function and one database; the crate runs each started workflow as a sequence of calls to that function, saves what a call returns before the next begins, and after a restart continues every workflow that had not ended.
The engine is [duroxide](https://github.com/microsoft/duroxide) 0.2.1, and this crate is its storage provider on the file of [`ironstar-database`](../ironstar-database/README.md), plus a deliberately small interface in front of it.

Two things are bought by keeping the engine's state in the same file as everything else.
A workflow can be started inside the transaction that records the reason for it, so neither exists without the other.
And one copy of the file is a consistent copy of both.
The price is at-least-once execution, and making a repeated step harmless is the caller's work, not the crate's.

[`../README.md`](../README.md#durable-execution-and-the-workflow-as-a-process-manager) places this crate among the others and follows one run through a kill of the server.
This page is about the crate alone: its interface, what a kill does at each point, how to write a step, and how to change the duroxide version.

## The interface

```rust
pub struct Place { pub work: Value, pub memory: Option<Value> }

pub async fn start_in(writing: &Writing<'_>, name: &str, work: &impl Serialize)
    -> Result<(), DatabaseError>

impl Workflows {
    pub async fn carry_on<S, F, G, H>(
        database: Database, at_once: usize, step: S, given_up: G,
    ) -> Result<Self, DatabaseError>
    where S: Fn(Place) -> F + Send + Sync + 'static,
          F: Future<Output = Result<Option<Value>, String>> + Send + 'static,
          G: Fn(Value) -> H + Send + Sync + 'static,
          H: Future<Output = Result<(), String>> + Send + 'static;
    pub async fn stop(self);
}
```

| Identifier | Established term |
|---|---|
| `Workflows::carry_on` | start the duroxide runtime and resume every unfinished workflow |
| `start_in` | enqueue the start of a workflow instance inside the caller's open write transaction |
| the `at_once` argument | how many steps are done at the same time, across all workflows; duroxide's `worker_concurrency` |
| the `step` argument | the one activity: the code with side effects |
| the `given_up` argument | the handler for a workflow that duroxide has ended as failed; it receives that workflow's `work` |
| `Place` | the input of a step: `work` is the workflow's input and never changes, `memory` is what the previous step returned |
| `WorkflowStore` | the implementation of duroxide's `Provider` and `ProviderAdmin` traits |
| `WORKFLOWS_MIGRATION_SQL` | the migration that creates the provider's tables |

A step returns `Ok(Some(memory))` to be called again with that memory, `Ok(None)` to end the workflow, and `Err(text)` to be called again with the same `Place` after five seconds (`AGAIN`).
There is no limit on the number of such repetitions and no backoff.
A step that is broken off by a kill is another matter and is limited; see [the retry limit after crashes](#retry-limit-after-crashes).

duroxide's other features cannot be used through this interface, on purpose: there is one orchestration, registered as `"steps"`, and one activity, registered as `"step"`.
A program with several kinds of work tells them apart in `work`, as `application/workflows.rs` in `ironstar` does with runs and requests for datasets.

What the interface does not have:

- A question whether a workflow has ended. Record the end yourself in the last step, as `ironstar` does with the event `Ended`; the table `executions` holds duroxide's own status, and no function of this crate reads it for you.
- Places for one kind of work. All workflows share the `at_once` places, so long steps of one kind can keep the other waiting. `ironstar` takes five: at most three requests for bundled datasets are open at a time, so two places are always left for runs. Five runs can take all of them, and a dataset then waits. In which order waiting steps are taken was not established.
- A timeout for a step. A step that never returns holds one of the places for as long as the process lives.
- Removal of finished workflows. Their rows stay in `instances`, `executions` and `history`; only a workflow that was given up and taken care of is deleted.

A program that uses this crate builds with the nightly toolchain pinned in `rust-toolchain.toml` and needs `#![recursion_limit = "256"]` at its crate root, as every crate here that reaches the database has; [`../README.md`](../README.md#building-your-own-program-on-these-crates) has the rest.

## Starting a workflow in a transaction

```rust
let writing = database.write().await?;                 // BEGIN IMMEDIATE
writing.change("INSERT INTO asked VALUES (?)", [name]).await?;
start_in(&writing, name, &name).await?;                // one row in orchestrator_queue
writing.commit().await?;
```

`start_in` inserts a `StartOrchestration` item into duroxide's table `orchestrator_queue` on the caller's transaction.
If the transaction is dropped, the row is rolled back with everything else; once it commits, the runtime finds the row at its next poll.
This is a transactional outbox whose outbox is the engine's own queue and whose consumer is the same process.
With an event log, pass the open transaction of `EventRepository::write`; `Runs::request` in [`ironstar`](../ironstar/README.md) does this.

`name` is the duroxide instance id.
The comment on `start_in` says that a name is given once and that nobody checks whether it is used a second time.
What then happens is not known: `start_in` is a plain `INSERT`, no test of this crate starts a name twice, and duroxide's answer was not established.
Use a name that cannot recur, such as a UUID.
In `ironstar` the name is the id of the run.

## Crash recovery

The process may be killed at any point; "saved" below means committed to the database file.

| The process dies | In the file | At the next `carry_on` |
|---|---|---|
| before the caller's commit | nothing | there is no workflow and no reason for one |
| after the commit, before the first step | the queue row | the first step runs |
| during a step | the results of the steps before it | the step runs again from its beginning, with the same `Place`, up to the limit below |
| after a step returned, before its result was saved | the same | the step runs again, although its effects already happened once |
| after the result was saved | that result | the next step runs with it as `memory` |
| after a step returned `Err`, before that was saved | the same as during the step | the step runs again at once |
| during the five seconds after a saved `Err` | the timer | the step runs again when the timer is due |

So what survives is `work`, the `memory` returned by the last step whose result was saved, and the fact that the workflow ended.
Any step may run twice, and what a step did outside this database is not undone.
Anything else a step held in memory is gone.
A process that a step started, such as an analysis program, is not ended by the kill of the server and may still be running when the step is repeated.

`carry_on` begins with `WorkflowStore::free_all`, which deletes every instance lock and clears the lock on every queue row.
duroxide's locks expire on their own, by its defaults after 5 seconds for an orchestration turn and 30 seconds for an activity, and a restart would otherwise wait that long.
Clearing them at once is sound only under the constraint of the whole application: one process owns the file, so a lock found at startup belongs to a process that is gone.
Two `Workflows` on one file break this; the second would release work that the first is doing.

The 30 seconds are no limit on a step.
While a step runs, duroxide renews its lock five seconds before each expiry (the activity manager in `runtime/dispatchers/worker.rs` of 0.2.1), so a step of fifteen minutes is not handed out a second time in the same process.
This was read and has no test here with a step longer than the lock.

`stop` is the orderly end.
It gives running steps one second, aborts them, and then gives back what the runtime still held (`WorkflowStore::give_back`): the locks are cleared and the fetch count of each such item is lowered by one, as if it had not been fetched.
An aborted step is repeated by the next `carry_on`, like a killed one, and unlike a killed one it is not counted.
`Workflows` has no `Drop` of its own; dropped without `stop`, nothing is given back, so call `stop`.

### Retry limit after crashes

duroxide counts how often a queue item was fetched and treats one that was fetched more than ten times as a poison message.
The first start of a step is its first fetch, so the tenth kill during one step is the last: the next start begins the eleventh fetch, and that fetch ends the whole workflow as failed.
duroxide never takes such a workflow up again, and the step is not called.
An `Err` that the step returns does not add up in this way, because `continue_as_new` schedules the step as a new item with a new count, and neither does an orderly `stop`.

The limit is kept for kills on purpose.
A step that brings the process down would otherwise do so again at every start, without end.

A workflow that duroxide has ended as failed is reported to `given_up`.
At the start and every five seconds after it (`AGAIN`, the same interval as for a failed step), the crate lists the failed instances and calls `given_up` for each with the `work` the workflow was started with.
The first look comes at the start, before duroxide has fetched anything, so a workflow that this start gives up is told five seconds later, or by the next program if this one ends sooner.
When `given_up` returns `Ok`, the instance is deleted; when it returns `Err`, it is called again at every look.
It can therefore be called more than once for one workflow, also after `Ok` if the process dies before the deletion, and must be as safe to repeat as a step.
The log names each such workflow once in a program, however often it is told: one error with duroxide's reason, and one warning if it was not taken care of.

The list is of every failed instance, whatever the reason.
Besides the killed step there are three more, all read in the code and in duroxide 0.2.1 and none tried:

- When the result of an orchestration turn cannot be written, duroxide tries six times within about a third of a second, plus the wait for the write lock, and then fails the workflow.
- `carry` ends with an error when the `Place` it was started with, or the result a step saved, no longer parses.
- duroxide gives up a turn whose history it cannot read.

In `ironstar`, `given_up` ends a request for a dataset as broken off, and for a run it is `Runs::broken_off`, which ends the run in the log: as canceled where a cancel was asked for, and otherwise as failed with "it could not be carried on; ask for it again".
A command of its that the rules refuse, because something else was written since the run was read, comes back as an `Err`, so it is asked again five seconds later and reads the run anew.
[`ironstar-run`](../ironstar-run/README.md) has the rule.

A step still loses all its work when it is broken off, by a stop as by a kill, so the remedy for a long one is to divide it: do a part, return what is done in `memory`, and let the next call go on from there.
Each part is then a step with a count of its own, and a restart costs one part.
`Runs` in `ironstar` does not do this: one attempt of an analysis is one step of up to fifteen minutes.

## Writing a step that is safe to repeat

A step must be idempotent in its effects: running it twice from the same `Place` must leave the same durable state as running it once.
Three techniques cover the cases in this repository, and `Runs::step` in `ironstar` uses all of them.

- Decide what to do from durable state read at the start of the step, not from `memory` alone.
  A step that appends an event reads the stream first; if the event is there, the step does something else or nothing.
- Give an effect a name derived from `work`, and look for it before producing it.
  The table of a run is named after the run, so a repeated step finds it and computes nothing.
- Let the receiver answer a repetition with success.
  `Run::decide` in [`ironstar-run`](../ironstar-run/README.md) returns no events for a second `Start` and for the same `Finish` again.

Keep `memory` to what cannot be read back from elsewhere, for example how many attempts were made.
It is stored as JSON in duroxide's `history` table after every step, and `work` is stored again with every scheduled step.

Return `Err` only for what may succeed later without anyone acting, such as a database that is busy.
A failure that will repeat, such as `work` that the present program cannot deserialize, is retried every five seconds for as long as the program runs, with one warning in the log each time.
A step must not bring the process down on the same input every time: after the tenth kill the workflow is given up.
An effect outside the database, such as a message sent, cannot be looked for and recorded in one transaction; a kill between the effect and its record repeats it, and only an idempotency key that the receiver honors prevents that.
A failure of the work itself is a result: return it in `memory` and let the next step decide, as `Plan::next` does with `Attempted::Failed`.

Do not change `carry`.
duroxide replays an orchestration from its beginning after every activity, feeding it the saved results, so the function must take the same path each time; that is why it contains nothing but the loop.
After an `Err` it waits and then calls `continue_as_new`, which begins a fresh history with the present `Place`, so that failed tries do not accumulate in the history.

## Storage provider

`store.rs` is duroxide's own SQLite provider (`src/providers/sqlite.rs` of 0.2.1, MIT license) with its SQL carried over to `ironstar-database`.
It differs in three points.

- `WorkflowStore::start_in` writes a start on a transaction of the caller.
- `fetch_orchestration_item` and `fetch_work_item` first ask without a transaction whether a queue has a visible row, and take the write lock only if it has.
  The database has one writer at a time, so a runtime that polled inside a write transaction would compete with every command.
- The table duroxide calls `sessions` is `workflow_sessions`, because the application has a table `sessions`.

`workflows_migration.sql` is the schema that duroxide's 13 migration scripts for SQLite leave behind, as one script.
A program runs it among its own migrations through `Database::bring_up_to_date`; `ironstar` lists it in `MIGRATIONS`.

## Upgrading duroxide

The workspace pins `duroxide = "=0.2.1"`, because three things in a database file are in that version's form: the tables, the JSON of queue items and history events, and the names `"steps"` and `"step"`.
No upgrade has been done yet, so what follows is derived from how the crate is built and has not been tried.

1. Compare the `migrations/` directory of the new version with that of 0.2.1.
   Each new script becomes a new SQL script in this crate, with `sessions` renamed, exported beside `WORKFLOWS_MIGRATION_SQL` and appended to the program's migration list.
   Never edit `workflows_migration.sql`: a file that exists has already run it, and `no_script_has_changed_since_it_was_published` in `ironstar` pins its hash.
2. Carry the changes of `src/providers/sqlite.rs` between the two versions into `store.rs`, and keep the three differences above.
3. Replace the list of tests in `tests/duroxide.rs` with that of the new version's `tests/sqlite_provider_validations.rs`.
4. Leave `WORKFLOW`, `STEP` and the fields of `Place` as they are, or unfinished workflows no longer find their code or their input.

What nothing guards is the unfinished workflow.
Its queue rows and history were serialized by the old version, and its execution row carries the old version number, which duroxide's dispatcher compares with the range it supports before it takes the work.
No test here opens a file with unfinished workflows of an older duroxide; `kept_file.rs` in `ironstar` covers stored events, not workflow state.
Until such a test exists, the safe upgrade is on a file in which every workflow has ended.

## Tests

| Claim | Test | Evidence |
|---|---|---|
| A workflow whose transaction was dropped never runs, and one whose transaction was committed runs its steps once each, in order | `a_workflow_begins_only_with_what_asked_for_it` in `tests/carry.rs` | Open |
| After `stop` during the second step, a second `Workflows` on the same file repeats that step and finishes within five seconds, with the first and third step run once | `the_next_program_goes_on_with_the_step_that_was_broken_off` | Open; it calls `stop` inside one process and kills nothing |
| A step that returns `Err` once is called a second time and no third | `a_step_that_cannot_be_done_is_done_again` | Open |
| The provider satisfies duroxide's contract for providers | `tests/duroxide.rs`, 234 tests taken from duroxide 0.2.1 | Open |
| A killed server continues its runs | `a_killed_server_takes_its_runs_up_again` in `ironstar` | Open |
| Eleven stops during one step do not end the workflow, and the twelfth program finishes it | `a_stop_does_not_count_against_a_step` | Open |
| A workflow whose program is killed ten times in its first step is given up, and an orderly stop between the kills takes none of them back: the program is killed five times, stopped once, killed five more times; the next program does not run the step, is told, answers `Err`, is told again five seconds later and answers `Ok`; the program after it is not told | `a_workflow_that_is_killed_again_and_again_is_given_up`, which starts and kills a second process | Open |
| A write transaction held for twelve seconds, longer than duroxide's lock on an orchestration and than a connection's wait for the write lock, ends no workflow | `a_database_that_is_busy_for_long_ends_no_workflow` | Open |
| A run whose attempt the server never survives ends as failed, with three events | `a_run_that_the_server_never_survives_ends_as_failed` in `ironstar`, which kills the built server again and again until the run is given up, at most 60 times | Open |

"Open" is used as in [`../README.md`](../README.md#conformance-to-the-specification): the test passes, and no planted fault is kept that shows it can fail.
The specification proves, for its own model of a file that holds a log and its workflows, that every append leaves exactly the workflows the events ask for (`File.append_complete` in `spec/Ironstar/Laws.lean`).
That is a theorem about the Lean model; the Rust is tied to it by the first test above.

Not established:

- No test kills the process between two chosen database writes of the provider.
- The power-failure test of the event log did not include workflow state.
- The six tries to write the result of a turn, and the renewal of a running step's lock, were read and not tried as such; the test with a busy database shows that twelve seconds of a held write lock do not reach that end.
- Which kill is the fatal one is exact only when every kill falls inside the step. The test in `ironstar` therefore counts no kills: it waits longer before each kill as time goes on, and stops when the run is given up.
- A `given_up` that always answers `Err`, for example because `work` cannot be deserialized, is called every five seconds for as long as the program runs; the log says so once.
- If the first event of a failed workflow's history cannot be read, the crate cannot recover its `work`, and `given_up` is not called. Only the log says so, once in a program, the instance stays, and in `ironstar` the run stays open.
