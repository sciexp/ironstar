# ironstar-event-store

What ironstar has confirmed must still be there after the program was killed, and nobody may change it afterwards.
This crate therefore writes each change as an event into a log, in one database file. It confirms an event only after the database has saved it, and never changes or deletes one.
The program [ironstar](../ironstar/README.md) uses it for entries and runs, and [ironstar-door](../ironstar-door/README.md) for sessions, rights and keys.

The [specification](../../spec/Ironstar/Log.lean) says what such a log owes. The [overview of the crates](../README.md) shows where this one belongs.

`EventRepository` in `event_store.rs` reads and writes the log. The table is in `events_migration.sql`.

## Reading and writing

The specification describes a log with four operations, `LogStore`. Three of them are here:

| `LogStore` | Here | What it does |
|------------|------|--------------|
| `append` | `give` | Reads a stream, decides on a command, and appends what follows, in one transaction |
| `read` | `fetch_events_by_aggregate` | Reads the events of a stream, in order |
| `after` | `fetch_since` | Reads the events of some kinds after a place in the log, for a page that looks for what is new |

What the specification says about repeated commands and a restored log is not in the Rust yet, see `spec/Ironstar/Realization.lean`.

A stream has the events of one thing, such as one to-do entry. `give` takes the write lock of the database before it reads. So two commands for the same thing at the same moment are decided one after the other, and no conflict can arise. This holds for one stream: a rule that spans two, such as "at most ten open entries", is not kept by it.

A stream belongs to whoever began it. `EventRepository::of` gives the log as one person may read and write it.

`GiveError` says why nothing was written:

- `Refused`: the rules of the area do not allow the command.
- `NotYours`: the stream belongs to somebody else.
- `NoMore`: the key by which the person came does not open any more.
- `Store`: the log cannot be used.

## The table

In each stream every event names the one before it (`previous_id`).
The column `id` orders the events of all streams. An open page remembers it as its place in the log.

| Column | Type | Purpose |
|--------|------|---------|
| `id` | `INTEGER PRIMARY KEY AUTOINCREMENT` | Place in the log; it only grows |
| `event_id` | `TEXT NOT NULL UNIQUE` | Event UUID |
| `aggregate_type` | `TEXT NOT NULL` | Kind of the stream, from `DeciderType` (e.g., "Todo") |
| `aggregate_id` | `TEXT NOT NULL` | Which one of that kind |
| `previous_id` | `TEXT UNIQUE REFERENCES events(event_id)` | The event before it in the stream (NULL for the first) |
| `event_type` | `TEXT NOT NULL` | Name of the event, from `EventType` |
| `schema_version` | `INTEGER NOT NULL DEFAULT 1` | The number of the event's form, `EventType::FORM`. A form that the program does not know is refused |
| `payload` | `TEXT NOT NULL` | The event as JSON; the table takes nothing else |
| `command_id` | `TEXT` | Always empty: no program writes it |
| `metadata` | `TEXT` | JSON: the person who acted (`actor`), the key if one was used (`key`), and what the program adds (`beside`). Empty if there is none of them |
| `final` | `INTEGER NOT NULL DEFAULT 0` | 1 if the stream ends with this event, from `IsFinal` |
| `created_at` | `TEXT NOT NULL` | When it was written, in UTC and to the second |

The database itself refuses whatever breaks one of these rules:

- An event is never changed or deleted.
- Only the first event of a stream has no `previous_id`.
- The `previous_id` of every other event names an event of the same stream.
- After a final event the stream takes no more events.
