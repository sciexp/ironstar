# Decisions

What ironstar is made of today, and why. The reasons are an account of December 2026, written from the code and the old notes. This is the only record of it. A decision that is replaced leaves this page; the history of the file keeps it.

The check `decisions` compares this page with `Cargo.toml`. It fails if a package from outside is missing from the first table, or if no crate uses a package that stands there. It also fails if a package from the second table has come in. Whoever adds a package adds its line here.

## What is used

| For | Packages | Instead of what, and why |
|---|---|---|
| The log | `turso`, and `branches` for it | One file in the program's own folder. A server for a database would be a second thing to run. The sessions lie in the same file, so there is one to save. The runs lie there too, so a run starts in the same transaction as the request for it. SQLite would do all this as well. Turso is chosen for the direction of the whole: one program, in Rust throughout, on files in SQLite's format. The database is part of that program, and no database in C is linked beside it. This has a price. With the last pre-release, a copy made while the program writes can be wrong. So until version 0.9.0 is out, Turso is taken from its main branch at one commit. Its sources therefore come from GitHub and not from crates.io, and `Cargo.lock` and `crate-hashes.json` fix them to that commit. Each time the commit moves, our own tests of the log, of its copies and of the store of the runs have to pass first. If they fail and stay so, or 0.9.0 does not come, SQLite comes back. That way is open: `sqlite3` reads a copy whole, and ironstar goes on with a file that `sqlite3` made; the check `sqlite` tries both. Only one program has the file open; the setting for several is experimental and not used. `branches` is one of Turso's own packages and not used in the code. It is named to switch on its feature `std`, without which it does not compile on the pinned nightly. |
| Runs that survive | `duroxide`, `semver` | A run goes on after the program was killed, with the step that had not ended. duroxide saves what each step left behind and does the rest again. Its own store needs `sqlx` and a second pool of connections. Ours is the same SQL in the file of the log, and passes duroxide's 234 tests for stores. It also lets a request and the start of its run be saved together. duroxide is fixed at one version, since a new one can bring other tables. |
| Waking the pages | `zenoh` | The bus only says that something was saved; the page then reads the log. Therefore a page is not wrong when a notice is lost, late or repeated. Inside one program a channel of `tokio` could do this too. Zenoh is kept for several programs that wake each other without a server between them, which do not exist yet. |
| Tables and SQL | `datafusion`, `lance`, `lance-namespace`, `lance-namespace-impls` | A table is a folder that keeps its versions, and a catalog without a server, itself a Lance table, says which folder has which name. A query reads the tables and nothing else on the machine. With DuckDB a query could write a file, and canceling it stopped nothing. |
| Web server | `axum`, `axum-extra`, `cookie`, `http`, `mime_guess`, `tower`, `tower-http` | Each handler names in its signature what it needs from the request. |
| Pages | `datastar`, `hypertext` | The server sends finished HTML and pushes changes; the browser holds none of the page's data. `hypertext` finds a tag that is not closed when it is compiled, and escapes what is put in. |
| Files of the frontend | `rust-embed` | They are part of the program, so it is one file to copy. |
| What the program tells of itself | `opentelemetry`, `opentelemetry_sdk`, `opentelemetry-otlp`, `tracing-opentelemetry` | It sends the course of its requests and a few measurements to a collector, if one is named. Before, `metrics` and `metrics-exporter-prometheus` kept a page with numbers that something had to fetch, and that anybody could read. The exporter needs `reqwest` 0.13, Lance 0.12, so there are two. |
| Its log | `tracing`, `tracing-subscriber` | |
| Signing in | `aws-lc-rs`, `base64`, `jsonwebtoken`, `rand`, `reqwest`, `url` | A server of its own knows the accounts and the passkeys; ironstar asks it with OpenID Connect and does not keep passwords. `aws-lc-rs` makes keys for the tests. |
| Checksums of data files | `sha2` | A file that differs from the one named is refused. |
| Running at once | `async-trait`, `futures`, `tokio` | |
| Common ground | `chrono`, `serde`, `serde_json`, `thiserror`, `uuid` | |

Outside of Rust: what a run computes comes from a program of its own, in any language that reads and writes Arrow. So whoever computes is free in what he uses, and none of it has to be in ironstar. Styles are plain CSS with Open Props, because Tailwind has to scan every template and cannot see a class name that the server puts together. The frontend is bundled with Rolldown. Everything is built with Nix, each crate on its own through crate2nix, so a changed line does not build the dependencies again.

## What is not used

| Package | Why |
|---|---|
| `fmodel-rust`, `cqrs-es` | A command and the state give events, without waiting and without a database, so the rules can be tested alone and compared with their Lean. The structs for that, `Decider` and `View`, are about a hundred lines in `ironstar-core`. Until December 2026 they came from `fmodel-rust`, of which nothing else was used: its handler reads and saves in two calls, and another writer can come in between. `cqrs-es` changes its state in place. A refused command is an error and no event: the log holds what happened. |
| `duckdb` | See tables and SQL. |
| `moka`, `rkyv` | They kept answers of DuckDB, which is gone. See caches. |
| `redb` | It was meant for the sessions, for which the file of the log is enough. |

## Caches

There is none today, on purpose. Every query opens its tables and is computed anew. A cache comes when a measurement on a table of real size asks for it, and not before.

| What could be kept | By which key | Wrong when | What would call for it |
|---|---|---|---|
| Descriptions of tables and opened indices, in one session of Lance for all queries | kept by Lance | Never. Its limits, 6 GiB and 1 GiB, lie outside the memory limit of the queries and have to be set. | Opening a table takes a noticeable part of a query. |
| Finished answers | the query, its parameters, and the version of each table with its e_tag | The e_tag is missing, since a table that was deleted and made again begins at version 1 again; or the query uses `now()` or `random()`. | Slow answers are asked for again while the table has not changed. |
| The newest version of a table, kept open | the table | Another program writes the table. | Opening a table takes a noticeable part of a query. |
| Pieces of the files of a table | file and place | Never for files with data. The list of versions must not be kept. | Tables lie in object storage. |

Finished answers would not have to be emptied by a message: a changed table has another version, and so another key.

## Archived notes

`docs/notes` holds plans, comparisons and guides, most of them from the winter of 2025. Many describe what was planned and never built, or built and replaced. Where they differ from this page, this page holds.
