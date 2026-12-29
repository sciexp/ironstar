# ironstar-event-store

This crate is the event log of ironstar: the table `events` and one type, `EventRepository`, that appends to it and reads from it.

It exists to rule out one failure.
Two commands that arrive together are each decided on the state they read, both append, and the log then holds a pair of events that no state would have allowed.
The usual remedy is optimistic concurrency control: every append carries the stream version it was decided on, and the writer that comes second retries.
This crate does something simpler, which the constraint of [one process per database file](../README.md) makes possible: the read of the stream, the decision and the append happen inside one write transaction, and the database has one write transaction at a time.
A command is therefore always decided on everything that was committed before it, and there is no conflict to report and no retry loop to write.

What that buys ends where the transaction ends.
A command carries no expected version, so the crate cannot tell that it was composed from an outdated reading.
It can carry an idempotency key, and only then does the crate recognize the retry of a command that was already stored; see [A command that may arrive again](#a-command-that-may-arrive-again).
[`../README.md`](../README.md#one-write-transaction-per-command-and-no-optimistic-concurrency-control) says what that means for the application; this page says what the crate does.

## Names on this page

[`../README.md`](../README.md#names-on-this-page) gives the established term for `EventRepository`, `give`, `write`, `Unsaved`, `decide`, `Actor`, `CameBy`, `GiveError` and `EventType::FORM`.
These are the further identifiers of this crate.

| Identifier | Established term |
|---|---|
| stream | the events of one aggregate instance: the rows with one pair of `aggregate_type` and `aggregate_id` |
| `event_id`, the `String` beside each returned event | the event's identifier, a random UUID; the doc comments call it a version, and nothing uses it as one |
| `beside`, `Noted` | free metadata as JSON, stored with each event of one append and read by no rule; an event read back with its identifier, its time and that metadata |
| `EventRepository::of`, `Actor::himself` | the same repository scoped to a principal; the same principal without the credential that is checked again |
| `EventRepository::own` | the stream identifier of a per-principal stream, `{stream}/{principal}` |
| `owners` | the principals that began a stream of one aggregate type |
| `everybodys`, `everybodys_stream`, `all` | reads that bypass the scoping to a principal |
| `event_from`, `EventStoreErrorKind::UnknownForm` | deserialization of one payload after a check of its schema version; the error when the version is not the one the program knows |
| `EVENTS_MIGRATION_SQL` | the migration script that creates the table |
| `COMMAND_IDS_MIGRATION_SQL` | the migration script that adds the index by which an idempotency key is found |
| `NO_REPLACE_MIGRATION_SQL` | the migration script that adds the triggers against replacing an event and against an event before the last one |
| `Sent`, `write_once`, `decide_once`, `Unsaved::before`, `GiveError::Another` | an idempotency key with a checksum of the request it came with; `write` and `decide` for a command that has one; the stream of the events that were stored when the command came the first time; the error when the key was used for another request |

## The table

`src/events_migration.sql` creates the table, its indexes and its first five triggers; `src/no_replace_migration.sql` adds three.
It is adapted from [fstore-sql](https://github.com/fraktalio/fstore-sql), and several of its comments describe that origin and not this crate.
`src/command_ids_migration.sql` adds one index, on `command_id`, by which an idempotency key is found.

| Column | Written with | Read by |
|---|---|---|
| `id` | `AUTOINCREMENT`; the global position of the event in the log | every read orders by it; `fetch_since` filters on it and returns it as `StoredEvent::sequence` |
| `event_id` | a UUID v4 made in `append` | returned beside each event |
| `aggregate_type` | `DeciderType::decider_type` of the command in `give` and `write`; the caller's string in `decide` | every read |
| `aggregate_id` | the `stream` argument | every read |
| `previous_id` | the `event_id` of the stream's last event, `NULL` for the first; `UNIQUE` | `previous_id IS NULL` finds the first event of a stream, which names its owner |
| `event_type` | `EventType::event_type` of the event | returned by `fetch_since` only; deserialization does not look at it |
| `schema_version` | `EventType::FORM` of the event type | `event_from`, before the payload is deserialized |
| `payload` | the event as JSON through serde | every read |
| `metadata` | a JSON object with `actor`, `key`, `beside` and `request`, or `NULL` when there is no principal, no metadata and no idempotency key | ownership reads `actor`; `noted` returns `beside`; `decide_once` compares `request` |
| `final` | `IsFinal::is_final` of the event | the trigger `check_not_final` |
| `created_at` | the column default `datetime('now', 'utc')`, to the second | `noted` |
| `command_id` | the idempotency key in `write_once` and `decide_once`, `NULL` without one; the other methods leave it `NULL` | `decide_once`, before it decides |

Eight triggers hold what the application code is not trusted with.
`prevent_event_update` and `prevent_event_delete` abort every `UPDATE` and `DELETE` statement, the program's own included.
`INSERT OR REPLACE` would fire neither of them, so `prevent_event_replace` aborts an insert whose `id`, `event_id` or `previous_id` is in the table already.
That makes the table append-only against a mistake, not against intent: a connection can drop a trigger.
`check_event_is_last` aborts an insert with an explicit `id` that is not above all others, because a feed that reads on from an `id` would never see that event.
An explicit `id` far above the others passes, and with the largest possible one, 9223372036854775807, every later append fails.
Both triggers find their rows through the indexes, so an append takes as long with 100,000 events as with 1,000.
`check_first_event` and `check_previous_id_same_aggregate` make each stream one chain: only its first event may have no predecessor, and a predecessor must belong to the same stream.
`check_not_final` aborts an insert into a stream that holds an event marked `final`, and `check_final_is_yes_or_no` one whose `final` is neither 0 nor 1.
The test `no_statement_changes_an_event` sends such statements to Turso.

The chain and the `UNIQUE` on `previous_id` are what an append with an expected version would rest on: a second successor of the same event would be rejected by the table.
Under the write lock that rejection cannot happen, because `append` takes the predecessor from the stream it has just read in the same transaction.

## Appending

A program appends through one of five methods, which are one path with four entry points in front of it.

```rust
// with a Decider: load, fold, decide, append, commit
pub async fn give<S, W>(&self, decider: &Decider<'_, C, S, E, W>, stream: &str, command: &C)
    -> Result<Vec<(E, String)>, GiveError<W>>

// the same without the commit
pub async fn write<S, W>(&self, decider: &Decider<'_, C, S, E, W>, stream: &str, command: &C)
    -> Result<Unsaved<'_, E>, GiveError<W>>

// for rules of any other shape
pub async fn decide<W>(&self, aggregate_type: &str, stream: &str, beside: Option<&str>,
    rules: impl FnOnce(&[(E, String)]) -> Result<Vec<E>, W>)
    -> Result<Unsaved<'_, E>, GiveError<W>>

// `write` and `decide` for a command with an idempotency key, which may arrive again
pub async fn write_once<S, W>(&self, decider: &Decider<'_, C, S, E, W>, stream: &str, command: &C,
    sent: Option<&Sent>) -> Result<Unsaved<'_, E>, GiveError<W>>
pub async fn decide_once<W>(&self, aggregate_type: &str, stream: &str, beside: Option<&str>,
    sent: Option<&Sent>, rules: impl FnOnce(&[(E, String)]) -> Result<Vec<E>, W>)
    -> Result<Unsaved<'_, E>, GiveError<W>>
```

`decide_once` is where everything happens, in this order.
It begins a write transaction with `Database::write`.
If the repository's `Actor` has a `CameBy`, it asks `still_holds` on that transaction, and returns `GiveError::NoMore` if the answer is no.
If it was given an idempotency key, it looks for events that were stored under that key; if there are any, it returns them, or `GiveError::Another`, and does none of what follows.
It selects the whole stream, ordered by `id`, and deserializes every event.
It calls `rules` with those events, or with an empty slice if the stream belongs to another principal.
It inserts the events that `rules` returned, each with the previous one as its predecessor.
It returns the open transaction and the inserted events as an `Unsaved`.

`write_once` calls `decide_once` with a closure that folds `evolve` over the events from `initial_state` and then calls the decider's `decide`.
`write` and `decide` are `write_once` and `decide_once` without a key.
`give` calls `write` and then `Unsaved::save`, which commits.

### A complete program with a `Decider`

This is everything a program needs from an empty folder to a list read back.
The types `Seat` and `Take`, their trait implementations and `decider()` are copied line by line from the test module at the end of `src/event_store.rs`, where they compile and run.
The function `main` is put together from that module's tests `a_command_is_decided_on_what_was_written` and `of_many_at_once_one_gets_the_seat`; in this form it was not compiled.

```rust
use ironstar_core::{Decider, DeciderType, EventType, IsFinal};
use ironstar_database::Database;
use ironstar_event_store::{EVENTS_MIGRATION_SQL, EventRepository, GiveError, StoredEvent};

// The event. It is stored as JSON through serde.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
enum Seat {
    Taken(String),
    Closed,
}

// Written to the column `event_type`. `FORM` keeps its default, 1.
impl EventType for Seat {
    fn event_type(&self) -> String {
        "Seat".to_owned()
    }
}

// An event for which this is true closes its stream for good.
impl IsFinal for Seat {
    fn is_final(&self) -> bool {
        *self == Self::Closed
    }
}

// The command, and the aggregate type under which its events are stored.
struct Take(&'static str);

impl DeciderType for Take {
    fn decider_type(&self) -> String {
        "Seat".to_owned()
    }
}

/// A seat is taken once. "close" closes it, whether or not it is taken.
/// The type parameters are command, state, event, refusal.
fn decider() -> Decider<'static, Take, bool, Seat, &'static str> {
    Decider {
        decide: Box::new(|Take(who), taken| match (*who, taken) {
            ("close", _) => Ok(vec![Seat::Closed]),
            ("nobody", _) => Ok(vec![]),
            (_, true) => Err("taken"),
            (who, false) => Ok(vec![Seat::Taken(who.to_owned())]),
        }),
        evolve: Box::new(|_, _| true),
        initial_state: Box::new(|| false),
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // `open` creates the file, not its folder.
    std::fs::create_dir_all("data")?;
    let database = Database::open(std::path::Path::new("data/log.db")).await?;
    // The whole ordered list of your scripts, every time; your own come after this one.
    database.bring_up_to_date(&[EVENTS_MIGRATION_SQL]).await?;
    let log: EventRepository<Take, Seat> = EventRepository::new(database);

    match log.give(&decider(), "1", &Take("ada")).await {
        // Vec<(Seat, String)>: each event with its event_id; empty if the command changed nothing.
        Ok(events) => println!("{events:?}"),
        // The decider's own error. Nothing was stored. A second start of this program ends here.
        Err(GiveError::Refused(why)) => println!("refused: {why}"),
        // None of these can happen to a repository without a principal and a credential
        // that gives its command without an idempotency key.
        Err(GiveError::NotYours | GiveError::NoMore | GiveError::Another) => unreachable!(),
        // See "What `GiveError::Store` lets you conclude" below.
        Err(GiveError::Store(e)) => return Err(e.into()),
    }

    // One stream, and every stream of the aggregate type.
    let one: Vec<(Seat, String)> = log.fetch_events_by_aggregate("Seat", "1").await?;
    let all: Vec<(Seat, String)> = log.fetch_all_events_by_type("Seat").await?;
    // Everything after the global position 0, with that position in `sequence`.
    let since: Vec<StoredEvent<Seat>> = log.fetch_since(&["Seat"], 0).await?;
    // State is a fold, exactly as `write` does it before it decides.
    let rules = decider();
    let taken = one
        .iter()
        .fold((rules.initial_state)(), |state, (event, _)| (rules.evolve)(&state, event));
    println!("{taken} {} {}", all.len(), since.len());
    Ok(())
}
```

`give` asks `DeciderType` of the command only, and `EventType`, `IsFinal`, `Serialize`, `DeserializeOwned`, `Clone`, `Send` and `Sync` of the event.
`DeciderType` on the event type is needed only to publish it on [`ironstar-event-bus`](../ironstar-event-bus/README.md), and fmodel-rust's `Identifier` is not needed at all, because the stream identifier is an argument.
The error and value types of [`ironstar-core`](../ironstar-core/README.md) are not needed either.
`CameBy`, `NoMore` and `NotYours` concern only a program that scopes repositories to principals with `of`; a program for one person never meets them.
`Another` concerns only a command that is given with an idempotency key.

### What the program's manifest needs

No release exists, so the three crates are git dependencies on one commit.

```toml
[dependencies]
ironstar-core = { git = "https://github.com/sciexp/ironstar", rev = "<commit>" }
ironstar-database = { git = "https://github.com/sciexp/ironstar", rev = "<commit>" }
ironstar-event-store = { git = "https://github.com/sciexp/ironstar", rev = "<commit>" }
serde = { version = "1", features = ["derive"] }
tokio = { version = "1", features = ["full"] }
```

Turso and fmodel-rust do not have to be named: Cargo reads them from ironstar's own workspace manifest, which fixes Turso at one git commit, and `Decider` comes through `ironstar-core`.
Take the toolchain from ironstar's `rust-toolchain.toml`, a dated nightly, and the edition 2024.
Put `#![recursion_limit = "256"]` at the root of your crate if the compiler reports a recursion overflow while it checks that a future can move between threads, as when a handler that calls the database is spawned or given to axum.
[`ironstar-database`](../ironstar-database/README.md) names the crates that set it and why; this crate and its tests, which spawn nothing, compile without.
None of this was tried from a workspace outside the repository.

### With something else in the same transaction

`write` and `decide` return before the commit so that the caller can put more into the transaction.
`Unsaved::writing` is the open `Writing` of [`ironstar-database`](../ironstar-database/README.md), and any statement run on it is committed or rolled back together with the events.
`Runs::request` in `ironstar` uses this to enqueue the start of a workflow with the event that requests it.
An `Unsaved` that is dropped rolls back; nothing was appended.

### With rules of another shape

`decide` takes the rules as a closure over the stream's events, each with its `event_id`, and takes the aggregate type as a string.
It is for rules that are not a fold over a state, for example rules that need the identifiers or the order of earlier events.
`beside` is a JSON text that is stored in the metadata of every event of this append; `noted` returns it, after a round trip through the database's JSON functions that may change its whitespace.
The aggregate type is not checked against the type parameters.
A program names its own aggregate types and must avoid `Account`, `Rights`, `Session` and `Key` if it also uses [`ironstar-door`](../ironstar-door/README.md), which writes streams under these names into the same table.
Within this repository only tests call `decide` and `noted` directly.

### A command that may arrive again

`write_once` and `decide_once` take an idempotency key beside the command, as a `Sent`.

```rust
// None when the key is empty or longer than Sent::LONGEST, 200 bytes
pub fn new(id: &str, request: impl Into<String>) -> Option<Sent>
```

`id` is the key: a string that the sender makes once and sends again with every repetition of the command.
The crate compares it and does not interpret it.
`request` is a checksum of the request as the sender sent it, which the caller computes; `ironstar` takes SHA-256 over the method, the path and the body.
It is not taken over the command, because a handler puts a new id into a command that begins something.

Inside the transaction, after `still_holds` and before the stream is read, `decide_once` selects the events whose `command_id` is the key and whose `actor` is the repository's principal, in the streams of every aggregate type.

| What it finds | What the crate does | What the caller sees |
|---|---|---|
| Nothing | It decides and appends as without a key, and writes the key into `command_id` and the checksum into `request` in the metadata of every event. | An `Unsaved` whose `before` is `None`. |
| Events with the same checksum, in a stream of the aggregate type it was called with | The rules are not called and nothing is inserted. | An `Unsaved` with the events of the first time, each with its `event_id`, and with their stream in `before`. `save` commits a transaction that wrote nothing and counts no event. |
| Events with another checksum, or in a stream of another aggregate type | Nothing. | `GiveError::Another`. |

The key is kept on the events and nowhere else, and four things follow from that.

- A command that stored no event leaves no key. Refused, or answered with an empty list, it is decided again when it arrives again, and its key can then go with another request.
- The stream is not compared. A repeated command that begins something names a new stream, and is answered with the events of the stream that the first one began; take the identifier from those events or from `before`, not from the command.
- A key is one principal's, and a repository without a principal has the keys of the events that have none. Two people can use the same string. Two credentials of one person, such as two API keys, are one principal and share its keys.
- A key is known for as long as its events exist, which is as long as the file does. None expires.
- A repetition deserializes the events of the first time. After a release that raised their `FORM` it ends in `GiveError::Store` with `UnknownForm`, although it names a new stream.

A caller that puts more into the transaction, as `Runs::request` does, does so only when `before` is `None`; otherwise that was committed with the first command.
`before(aggregate_type, &sent)` asks the same question and decides nothing: it returns the stream and the events of the first time, `None` for a key that is not known, or `GiveError::Another`.
A caller that looks at something of its own before it gives a command, as `Runs::request` looks for the worker, calls it first, so that a command that was stored is answered whatever has changed since.
The lookup uses the index of `COMMAND_IDS_MIGRATION_SQL`, which the test `a_key_is_found_by_its_index` reads from the query plan.
Without that script in the program's list of migrations the same answers come from a search of the whole table, as the tests in `ironstar` that leave it out show; how long that takes was not measured.

## What happens when

| Situation | What the crate does | What the caller sees |
|---|---|---|
| Two commands at once, on the same stream or on different ones | The second `BEGIN IMMEDIATE` waits for the first transaction to end, then reads what it committed. | Both are answered in turn. The second may be refused by the rules because of what the first stored. |
| The write lock does not become free | Each connection is given a busy timeout of five seconds (`TURN` in `ironstar-database`). That this timeout is what bounds the wait was not tried. | `GiveError::Store` with the database's error; nothing is stored, but see below for what the value alone lets you conclude. |
| The rules refuse | The transaction is dropped and rolled back. Nothing about the command is stored, not even that it was refused. | `GiveError::Refused(W)` with the rules' own error. |
| The rules return no events | The transaction is committed empty. | `Ok` with an empty list. |
| The stream belongs to another principal | The rules run on an empty stream. If they return events, nothing is written. | `GiveError::NotYours` if the rules returned events; otherwise the refusal or the empty `Ok` that an empty stream would give. |
| The credential ended while the command waited | `CameBy::still_holds` is asked first thing inside the transaction. | `GiveError::NoMore`; nothing is stored. |
| The rules return events for a stream that has a final event | The trigger `check_not_final` aborts the insert. | `GiveError::Store`, a storage error and not a refusal. The rules are expected to refuse a command on a closed stream themselves. |
| A stored event has another `schema_version` than `E::FORM` | `event_from` fails before deserializing. | `GiveError::Store` with `UnknownForm`, for every command on that stream, every read that returns the event, and every repetition of the command that stored it. |
| The process is killed before the commit reaches the disk | The transaction was never committed. | No answer. After a restart the events are absent. |
| The process is killed, or the connection is lost, after the commit reached the disk and before the caller has its answer, which includes the moment before `commit` returns | The events are stored. | No answer. The caller cannot tell this case from the one above: the events are absent or whole. Given again under its idempotency key, the command is answered with the stored events, or decided if there are none. Without a key, read the stream before repeating: a blind retry is a new command and is decided again, on a state that may include the first attempt. |
| A command arrives again under its idempotency key | The key is found before the stream is read. The rules are not called, and nothing is written. | `Ok` with the events that were stored the first time; `Unsaved::before` names their stream. |
| Another request arrives under a key whose command stored events | Nothing is decided and nothing is written. | `GiveError::Another`. |
| `Unsaved::save` returns an error | Either nothing was stored, or the disk failed during the commit and it is not known. | `EventStoreError`, which `give` returns as `GiveError::Store`. |
| Power is lost | A transaction whose commit had returned is in the file; one that was under way is absent or whole. | Every answered command is stored, and at most the one that was being answered besides. This is the tested claim, for ironstar's own commands; see [Evidence](#evidence). |

### What `GiveError::Store` lets you conclude

`give` returns the same variant for a failure before the commit and for a failed commit.
Before the commit are the lock that did not come, a row that could not be read, an event of an unknown form, and an insert that a trigger aborted; after all of these nothing is stored.
A failed commit leaves it unknown.
`EventStoreError::kind()` separates serde's errors and `UnknownForm`, which can only come before the commit, from `Database`, which can come from either side.
So after `GiveError::Store` with the kind `Database`, treat the outcome as unknown: give the command again under the same idempotency key, or, if it has none, read the stream first.
A program that needs to tell the two apart calls `write` and `save` itself: an error from `write` means that nothing is stored, and only an error from `save` is in doubt.

### Three further consequences

The only `CameBy` in this repository is the API key of `ironstar-door`.
A browser session is checked when the request arrives and not again inside the transaction, so a command that was waiting when its session ended is still stored.

`NotYours` appears only when the rules would write on an empty stream.
A handler that creates a stream under an identifier the client chose therefore tells a client that the identifier is taken by someone else; `ironstar` turns `NotYours` into "not found".

Only the read inside `decide_once` is protected by the lock.
A handler that reads with one of the methods below and then gives a command based on what it read has an ordinary race between the two, and nothing here detects it.

## Ownership

The principal whose repository appends the first event of a stream owns the stream.
The owner is the `actor` in the metadata of the event with `previous_id IS NULL`, and it is never changed, because no event is.
`EventRepository::new` gives a repository without a principal, and `of(Actor::person(id))` gives the same repository for one.
The principal is a string that this crate compares and does not interpret; `ironstar-door` passes the user's identifier.

A repository reads and writes the streams whose owner equals its own principal, and a repository without a principal reads and writes the streams that have no owner.
The rule is equality, so an unscoped repository is not an administrator: it cannot see or extend a stream that a person began.
`all`, `everybodys` and `everybodys_stream` ignore the owner, and `owners` lists the owners of one aggregate type; whoever calls these decides what a person gets to see.

The specification states this rule as `Log.begunBy` in `spec/Ironstar/People.lean`, and its list of Rust counterparts names a planned `ironstar_core::Log::begun_by` that does not exist; the rule is implemented here, in `decide_once` and in the SQL of the reads.

## Reading, and what it costs

| Method | Returns | Scoped to the principal |
|---|---|---|
| `fetch_events_by_aggregate(type, id)` | one stream; empty if it belongs to someone else | yes |
| `fetch_all_events_by_type(type)` | every event of the principal's streams of one aggregate type | yes |
| `fetch_since(types, since)` | the events of the principal's streams of several aggregate types with `id > since`, as `StoredEvent` with the global position | yes |
| `noted(type, id)` | one stream with `event_id`, `created_at` and `beside` | yes |
| `everybodys(type)` | every event of streams that some principal owns | no |
| `everybodys_stream(type, id)` | one stream, whoever owns it | no |
| `all(type)` | every event of one aggregate type, owned or not | no |

```rust
// E is the repository's event type; the String is the event_id.
pub async fn fetch_events_by_aggregate(&self, aggregate_type: &str, aggregate_id: &str)
    -> Result<Vec<(E, String)>, EventStoreError>
pub async fn fetch_all_events_by_type(&self, aggregate_type: &str)
    -> Result<Vec<(E, String)>, EventStoreError>
pub async fn fetch_since(&self, aggregate_types: &[&str], since: i64)
    -> Result<Vec<StoredEvent<E>>, EventStoreError>
pub async fn noted(&self, aggregate_type: &str, stream: &str)
    -> Result<Vec<Noted<E>>, EventStoreError>
pub async fn everybodys(&self, aggregate_type: &str) -> Result<Vec<(E, String)>, EventStoreError>
pub async fn everybodys_stream(&self, aggregate_type: &str, stream: &str)
    -> Result<Vec<(E, String)>, EventStoreError>
pub async fn all(&self, aggregate_type: &str) -> Result<Vec<(E, String)>, EventStoreError>

pub struct StoredEvent<E> {
    pub sequence: i64,        // the column id, the global position
    pub aggregate_id: String,
    pub event_type: String,
    pub event: E,
}

pub struct Noted<E> {
    pub event: E,
    pub id: String,           // the event_id
    pub at: DateTime<Utc>,    // created_at
    pub beside: Option<String>,
}
```

Every result is in the order of `id`.
A repository made with `EventRepository::new` and never scoped reads the streams that nobody owns, which in a program without principals is all of them.

`fetch_since` takes several aggregate types in one statement so that the result is one consistent reading.
Two statements could return an event with a later position from the second while the first had missed an earlier one.

There are no snapshots, no stored read models and no `LIMIT`.
The cost of each call has three parts.

- Every command selects and deserializes its whole stream before it decides, inside the write transaction, so a long stream lengthens the time during which no other command of the process can be decided.
- A read by aggregate type returns, deserializes and holds in memory every event in the calling principal's streams of that type. A list page that folds a `View` over the result therefore grows with what one person did, not with the whole log.
- The database does more than it returns. The scoped reads select by `aggregate_type`, and by `id > since` in `fetch_since`, and then test each candidate row with a subquery for the first event of its stream. No index contains the owner. By reading the SQL, the database visits every event of the type, whoever owns it; no query plan was looked at.

`fetch_since` with a position is the only incremental read.
The to-do list's page feed calls it with 0 every time and so reads the principal's whole list for each refresh.
None of this was measured on a large log.

## The schema version of an event

`EventType::FORM` is the version number of the JSON form of an event type, 1 unless the type overrides it, and it is stored with every event.
`event_from` refuses an event whose stored number differs from the running program's, in either direction.
That is the whole mechanism: there is no upcasting, and no event type in this repository has raised its number.
What it buys is that a program which is rolled back to an older release returns an error for events of a newer form and does not decide on a guess at their meaning.
What it costs is that raising `FORM` makes every older event of that type unreadable until a conversion is written, and `event_from` is the place for it.

The ordinary change needs none of this.
A field added to an event is given `#[serde(default)]`, or is an `Option`, so that the events stored without it still deserialize, and `FORM` stays as it is.
No SQL is involved: the payload is one JSON column.
A stored field is never renamed or removed.
What the absence of the field means for an old event is decided in the code that reads it and is recorded nowhere.

## Evidence

*Tested* means a check that was seen to fail on a planted fault; *Open* means a test that passes and was not.

| What must hold | Check | Evidence |
|---|---|---|
| An event whose command was answered with success is in the log after loss of power | the virtual-machine test `modules/database/power-cut.nix`, described in [`modules/README.md`](../../modules/README.md#the-power-failure-test) | Tested, for creating to-do entries, on ext4, on the source it names |
| Concurrent commands on one stream are decided one after the other | `of_many_at_once_one_gets_the_seat` here (forty commands for ten streams give ten events and thirty refusals); `the_same_wish_twenty_times_is_written_once` in `ironstar/tests/all/at_once.rs`, whose comment says it finds twenty events when the decision and the append are in separate transactions | Open: no such fault is kept |
| A refusal and a dropped `Unsaved` store nothing; ownership hides and protects a stream; `beside` and the time are read back | `a_command_is_decided_on_what_was_written`, `what_stands_beside_an_event_is_kept_with_it` | Open |
| No statement changes, removes or replaces an event, and none puts one before the last | `no_statement_changes_an_event` | Tested: it fails without any one of the three triggers of `no_replace_migration.sql`, and without any one of the three columns that `prevent_event_replace` compares |
| Nothing is appended after a final event | `nothing_is_written_after_the_last_event` | Open |
| An event of an unknown form is refused by every read and by `give` | `an_event_of_a_form_that_is_not_known_is_refused` | Open |
| A command under a revoked API key is not stored | `what_was_under_way_is_not_written_after_the_end` in `ironstar/tests/all/sign_in.rs` | Open |
| Events stored by an earlier version are read as they were written | `kept_file.rs` in `ironstar`, `kept_log.rs` in `ironstar-door` | Open, for six aggregate types |
| A command that arrives again under its idempotency key is not decided again and is answered with the stored events; another request under the key is refused; a key is one principal's; a command that stored nothing leaves none | the tests from `a_command_that_comes_again_is_answered_with_what_was_stored` to `a_key_has_a_longest_length_and_is_not_empty` here; `tests/sent_cases.rs`, which replays the 584 cases that the specification prints; `sent_again.rs` in `ironstar/tests/all` | Tested: eight faults were planted by hand in `decide_once`, the lookup, the `INSERT` and the list of scripts, and each made one of these fail, five of them the replay. No such fault is kept. |

The specification describes a different append, `Log.append` in `spec/Ironstar/Log.lean`, with an expected version, a command identifier that is recognized when it comes again, and an identity of the log that changes with a restore.
`spec/Ironstar/Realization.lean` lists it among what the Rust does not have, under the name `ironstar_event_store::EventStore::append`.
The theorems about it are results about that design and say nothing about this crate.
The recognition of a command that comes again is the exception: `Log.before` in the same file is what `decide_once` does, `Realization.lean` lists it among what is in force, and `tests/sent_cases.rs` compares the two.

### The power-failure result is about ironstar, not about your program

The test starts the program `ironstar`, sends it commands that create to-do entries one after the other, and cuts the power.
Its result therefore covers ironstar's own use of this crate, on the source and the `Cargo.lock` that [`modules/README.md`](../../modules/README.md#the-power-failure-test) names.
A program of your own has its own lock file, its own commands and possibly other statements in the same transaction, and the result does not cover it.
It gives a reason to expect the same of a program that commits through `give` or `Unsaved::save` on the same Turso commit, and no more; to have evidence, adapt `modules/database/power-cut.nix` to start your program and send your commands.
Commands that arrive at the same moment are not part of the test either.

### The power-failure test covers this source

The result holds for one state of `crates/ironstar-database/src`, `crates/ironstar-event-store/src` and `Cargo.lock`, which [`modules/README.md`](../../modules/README.md#the-power-failure-test) identifies by three hashes, and the rule there is that a change of any of the three ends it.
Whoever changes a file under this crate's `src`, or under that of [`ironstar-database`](../ironstar-database/README.md), or lets `Cargo.lock` change, which includes a new Turso revision, has to run the test again and replace the date, the Turso version and the hashes there.
The rule is by hash and makes no exception for a comment or an unrelated package.
The test needs an x86_64 Linux machine with KVM, and continuous integration does not run it:

```sh
nix build .#legacyPackages.x86_64-linux.power-cut
```

## Changing this crate

| What changes | Where | What stops a mistake | What nothing guards |
|---|---|---|---|
| The table: a column, an index, a trigger. A new field of an event is not this; see [The schema version of an event](#the-schema-version-of-an-event). | a new script beside `events_migration.sql`, exported as a constant and appended to the program's list of migrations; see [`ironstar-database`](../ironstar-database/README.md). To have the column filled, `append` and `INSERT` in `src/event_store.rs` change too, and a read to get it back. | In `ironstar`, the test `no_script_has_changed_since_it_was_published` pins the SHA-256 of `EVENTS_MIGRATION_SQL`. | Existing rows cannot be backfilled, because the table rejects `UPDATE`: the column is `NULL` or a default for every old event, and that has to be right. A program other than `ironstar` has no such pin. Whether Turso accepts `ALTER TABLE` on this table was not tried; no script here does it. |
| What is written with an event | `append` and `INSERT` in `src/event_store.rs` | `kept_file.rs` fails if events of the six recorded aggregate types are no longer read as before. | The keys of `metadata` are written in one SQL expression and read in seven others; nothing ties them together but the tests above. |
| A read | the methods of `EventRepository` | | Whether a new read is scoped. A read written without the subquery on the first event returns everybody's events, and the type system does not distinguish the two kinds. |
| The transaction | `decide_once`, `Unsaved::save` | the power-failure test, if it is run | Continuous integration cannot run it. |

Further things that nothing guards, by reading the source:

- The `aggregate_type` string. A repository's type parameters and the string it is called with are independent, so a command type whose `decider_type` differs from the string its queries pass stores events that no query finds.
- `event_type`. Nothing compares the column with the serde tag in the payload.
- `created_at`. It is the database's clock at the insert, in whole seconds and in UTC, and the only time the store records.
- Personal data. An event is never changed or removed, by design and by trigger, so whatever a command carried stays in the file and in every copy of it.
- The file itself. The triggers bind SQL statements, not whoever can write the file; [`ironstar-database`](../ironstar-database/README.md) says what protects it.

`Unsaved::save` also counts the committed events in the OpenTelemetry counter `ironstar.events`, with the aggregate type as the attribute `ironstar.kind`, and the reads and `give` open tracing spans named `event_store.*`.

A program that depends on this crate can add a column to `events` by a script of its own, and the crate's `INSERT` will never fill it.
Without a fork, the way to store something more with an event is `beside`, or a table of the program's own that is written on `Unsaved::writing` in the same transaction and names the `event_id`.

One comment in the source is to be disregarded when changing it.
The comments in `events_migration.sql` speak of optimistic locking through `previous_id`; no caller supplies a version.
