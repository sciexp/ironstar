# ironstar-session-store

Sessions, rights, account links and API keys are event streams, and the event log is never erased.
This crate holds the tables for what must therefore not be an event.
Two of them, `sessions` and `asked`, hold values that are credentials or that open something at the OpenID provider, and their rows are deleted when they are no longer needed; the third holds a time that changes too often to be an event.
A deleted row is out of the table and not thereby out of the file's free pages, its write-ahead log, or a backup; nothing here addresses that.

| Table | Holds | Why not in the log | Deleted |
|---|---|---|---|
| `sessions` | the SHA-256 of a session cookie's token; in the clear the id of the session it belongs to, the provider's own session id (`there`) and the end time | whoever has the token is the person; at some providers the provider's session id is what opens that session there | when the session is ended (`close`), or by the sweep after its end time |
| `asked` | one pending authorization request as JSON, by its `state`: `state`, nonce, PKCE verifier, start, return path, purpose, all in the clear | the three values are single-use secrets | when the callback arrives (`take`), or by the sweep after ten minutes |
| `keys_used` | per API key hash, when it was last used, written at most once a minute | it changes with use and says nothing about who may do what | never |

Everything else about a session is in the log: that it began, for whom, by which account, and that it ended.
[`ironstar-door`](../ironstar-door/README.md) is the only user of `SessionStore` and describes the flow; the program `ironstar` takes the two scripts and the error type directly.

## What it does

`SessionStore::open` generates the token with `random_text` (256 bits from `rand::rng()`, base64url), stores its hash and returns the token, which cannot be obtained again.
`find` maps a token to a session id, `all` lists every row, and `close` deletes the rows of a session.
`ask` stores a pending request, and `take` deletes it with `DELETE … RETURNING`, so of two callbacks with the same `state` only one gets it.
The two scripts are `SESSIONS_MIGRATION_SQL` and `KEYS_MIGRATION_SQL`; `ironstar-door` exports them as `TABLES`.

## Limitations

- A session begins in one transaction: `SessionStore::open` takes the open write transaction of the event `Created`, so the row and the event are stored together or not at all, and whoever lists the rows to end sessions misses none that has begun. Ending is still two steps: the door appends `Invalidated` and then deletes the row. A stop of the program between the two leaves a row whose session the log says is over, which lets nobody in, because the guard reads the session's stream after it found the row.
- The store never looks at `ends` when it reads. `find` and `take` return a row that is past its time, and the callers judge it: `SessionState::user_at` for a session, `take_back` for a request, which allows a link or a proof two minutes although its row is kept ten.
- `take` deletes the row before anything is compared, so a callback from the wrong browser also uses the request up.
- The sweep of expired rows runs only in `open` and `ask`, that is when a session begins or an authorization request is made, for a sign-in, a link or a proof. Until then an expired row stays.
- The store has no lock and no state per session. Requests on one session run independently, and one that is past the guard can still write after another has ended the session; see [`ironstar-door`](../ironstar-door/README.md#authentication-and-authorization).
- The hash is unsalted SHA-256. That is sufficient only because the token is 256 random bits; do not reuse `hash` for anything a person chose.
- `asked` holds `state`, nonce and PKCE verifier in the clear for up to ten minutes, and longer if no sweep follows.
- `SessionStore` does not touch `keys_used`. The crate only owns its script; `People::used` in `ironstar-door` reads and writes the table.
- `sessions_migration.sql` begins with `DROP TABLE IF EXISTS sessions`, to remove a table of an earlier version of `ironstar` that was never used. A program that already has a table of that name loses it without an error when the script runs. The script is published and `ironstar` pins its checksum, so it stays as it is: such a program renames its own table in a migration that runs before this one. An existing table `asked` or `keys_used` makes the migration fail instead, which rolls back every script of that run, the drop included.

The scripts fall under the rule for migrations in [`../README.md`](../README.md): once published, a script is never edited, and a change is a new script.

## Tests

`the_text_of_a_browser_is_not_in_the_database` and `what_was_asked_is_taken_once_and_not_kept_for_ever` in `src/store.rs`, on an in-memory database.
Neither was seen to fail on a planted fault.
