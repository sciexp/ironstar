# Library choices

The libraries that ironstar uses today, and the reasons for each choice. A decision that no longer applies is removed.

The check `decisions` compares this page with `Cargo.toml`. It fails if an external package is missing from the first table, or if no crate uses a package that is listed there. It also fails if a package from the second table has become a dependency. Whoever adds a package adds its line here.

## What is used

| For | Packages | Alternatives and reasons |
|---|---|---|
| Event store | `turso`, and `branches` for it | An embedded database in one file in the program's own directory. A database server would be a second service to operate. The sessions are stored in the same file, so there is one file to back up. The workflow state is stored there too, so a run starts in the same transaction as its request. SQLite would meet all these requirements as well. Turso is chosen for the overall direction: one program, entirely in Rust, on files in SQLite's format. The database is compiled into that program, and no database written in C is linked. This has a cost. With the latest pre-release, an online backup made during writes can be incorrect. So until version 0.9.0 is released, Turso is pinned to one commit of its main branch. Its sources therefore come from GitHub and not from crates.io, and `Cargo.lock` and `crate-hashes.json` pin them to that commit. Before the pinned commit is changed, our own tests of the event store, of online backups and of the workflow storage provider must pass. If they keep failing, or 0.9.0 is not released, ironstar returns to SQLite. That option remains open: `sqlite3` reads a complete copy, and ironstar can use a file that `sqlite3` created; the check `sqlite` tests both. Only one process has the file open; Turso's setting for access by several processes is experimental and not used. `branches` is a dependency of Turso and not used in our code. It is listed to enable its feature `std`, without which it does not compile on the pinned nightly. |
| Durable workflows | `duroxide`, `semver` | After the process was killed, a run resumes at the step that had not completed. duroxide stores the result of each completed step and executes the remaining steps. Its own storage provider needs `sqlx` and a second connection pool. Ours runs the same SQL in the database file of the event log, and passes duroxide's 234 tests for storage providers. It also allows a request and the start of its run to be committed in one transaction. duroxide is pinned to an exact version, since a new version can change the database schema. |
| Event bus for live updates | `zenoh` | The event bus only signals that something was stored; the page then reads the event log. Therefore a page is not wrong when a notification is lost, late or duplicated. Within one process a `tokio` channel could do this too. Zenoh is kept for a future deployment in which several processes notify each other without a broker; this is not implemented yet. |
| Tables and SQL | `datafusion`, `lance`, `lance-namespace`, `lance-namespace-impls` | A table is a directory that stores its versions. A catalog without a server, itself a Lance table, maps table names to directories. A query can read the tables and nothing else on the machine. With DuckDB, a query could write a file, and canceling a query did not stop its execution. |
| Web server | `axum`, `axum-extra`, `cookie`, `http`, `mime_guess`, `tower`, `tower-http` | Each handler declares in its signature what it needs from the request. |
| Pages | `datastar`, `hypertext` | The server renders the HTML and pushes updates; the browser holds none of the page's data. `hypertext` detects an unclosed tag at compile time, and escapes interpolated values. |
| Static assets of the frontend | `rust-embed` | The assets are embedded in the binary, so deployment copies a single file. |
| Telemetry | `opentelemetry`, `opentelemetry_sdk`, `opentelemetry-otlp`, `tracing-opentelemetry` | ironstar exports traces of its requests and a few metrics to a collector, if one is configured. Previously, `metrics` and `metrics-exporter-prometheus` served a metrics page that had to be scraped and that anyone could read. The exporter needs `reqwest` 0.13 and Lance needs 0.12, so both versions are compiled in. |
| Application log | `tracing`, `tracing-subscriber` | |
| Sign-in | `aws-lc-rs`, `base64`, `jsonwebtoken`, `rand`, `reqwest`, `url` | A separate identity provider manages the accounts and the passkeys; ironstar is its OpenID Connect client and does not store passwords. `aws-lc-rs` computes the checksums of program files and generates keys for the tests. |
| Checksums of data files | `sha2` | A file is rejected on a checksum mismatch. |
| Async runtime and concurrency | `async-trait`, `futures`, `tokio` | |
| Serialization, errors, time and UUIDs | `chrono`, `serde`, `serde_json`, `thiserror`, `uuid` | |

Outside of Rust: the computation of a run is done by a separate analysis program, in any language that reads and writes Arrow. So the libraries of a computation can be chosen freely, and none of them has to be a dependency of ironstar. Styles are plain CSS with Open Props, because Tailwind has to scan every template and cannot detect a class name that the server assembles at run time. The frontend is bundled with Rolldown. Everything is built with Nix, with one derivation for each crate through crate2nix, so a changed line does not rebuild the dependencies.

## What is not used

| Package | Why |
|---|---|
| `fmodel-rust`, `cqrs-es` | A decider computes events from a command and the state, synchronously and without a database, so the rules can be tested in isolation and compared with their Lean specification. The structs for that, `Decider` and `View`, are about a hundred lines in `ironstar-core`. Until December 2026 they came from `fmodel-rust`, of which nothing else was used: its handler reads and saves in two separate calls, and another writer can append events between them (a race condition). `cqrs-es` mutates its state in place. A rejected command is an error and not an event: the event log records what happened. |
| `duckdb` | See tables and SQL. |
| `moka`, `rkyv` | They cached query results of DuckDB, which has been removed. See caches. |
| `redb` | It was planned as the session store, for which the database file of the event log is sufficient. |

## Caches

There is no cache today, on purpose. Every query opens its tables and is computed from scratch. A cache will be added only when a measurement on a table of realistic size shows the need.

| What could be cached | Cache key | Invalid when | What would justify it |
|---|---|---|---|
| Table metadata and opened indices, in one Lance session for all queries | managed by Lance | Never. Its limits, 6 GiB and 1 GiB, are not counted in the memory limit of the queries and have to be set. | Opening a table takes a noticeable part of the query time. |
| Query results | the query, its parameters, and the version of each table with its ETag | The ETag is missing: without it, a table that was dropped and recreated, and so starts at version 1 again, cannot be distinguished from the old one. Or the query is nondeterministic because it uses `now()` or `random()`. | Slow queries are repeated while the table has not changed. |
| The latest version of a table, kept open | the table | Another process writes the table. | Opening a table takes a noticeable part of the query time. |
| Byte ranges of the files of a table | file and offset | Never for data files. The list of versions must not be cached. | Tables are in object storage. |

Cached query results would need no invalidation message: a changed table has another version, and so another cache key.

## Archived notes

`docs/notes` in the repository contains older plans and comparisons. Many describe what was never built or has been replaced; where they differ from this page, this page is authoritative.
