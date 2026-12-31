# Settings and limits

Every setting with its default, the errors that prevent a start, and the limits on analysis programs and SQL queries.

## All settings

All are environment variables, read at start.

| Variable | Default | Meaning |
|---|---|---|
| `IRONSTAR_DATABASE` | `./data/ironstar.db` | The database file. File and directory are created if missing, so a wrong path gives a healthy, empty ironstar. |
| `IRONSTAR_DATA_DIR` | none; with `--local`, the directory `tables` next to the database | The directory of tables. It must exist, except with `--local`, which creates it. Without the directory ironstar starts and lists the datasets it knows, but every chart, query and run fails. |
| `IRONSTAR_BUNDLED_DATASETS` | off; with `--local` always on | `true`, `1` or `yes` make the server ingest the three datasets of the pages `/dashboard`, `/dashboard/pairs` and `/dashboard/disturbed` while it already serves requests. Needs the directory of tables. Ingested datasets stay when the setting is removed. |
| `IRONSTAR_HOST` | `127.0.0.1` | IPv4 address to listen on. Keep the default. |
| `IRONSTAR_PORT` | `3000` | |
| `IRONSTAR_WORKER` | none | The analysis program, as an absolute path to an existing file. Without it a run can only count rows. |
| `IRONSTAR_SHUTDOWN_TIMEOUT_SECS` | `30` | How long open requests may take to finish after a stop, in seconds. |
| `IRONSTAR_NOTICE` | none | A sentence shown at the top of every page, the sign-in page included, such as "This is a trial copy." |
| `IRONSTAR_ENABLE_ZENOH` | on | `false`, `0` or `no` disable the live updates of open pages. Each page then keeps saying that the server does not answer, and `/health` reports `degraded`. Keep the default. |
| `IRONSTAR_ADDRESS` | none | The public URL of ironstar: `https`, no path. |
| `IRONSTAR_SIGN_IN_SERVER` | none | The provider's issuer. |
| `IRONSTAR_SIGN_IN_CLIENT` | none | The client ID. |
| `IRONSTAR_SIGN_IN_SECRET_FILE` | none | The file with the client secret, read at start. |
| `IRONSTAR_SIGN_IN_ADMIN` | none | The `sub` of the first administrator. |
| `RUST_LOG` | `ironstar=debug` | The filter of the application log. The default is meant for development. The spans sent to a collector do not depend on it. |
| `OTEL_EXPORTER_OTLP_ENDPOINT` | none | An OpenTelemetry collector on the same machine; the connection is not encrypted. The exported data contain no user identifier, no text entered by a user and no SQL. |
| `OTEL_SERVICE_NAME` | `ironstar` | The service name that ironstar reports to that collector. Give each ironstar its own when several report to the same collector. |

These errors prevent a start:

- Neither the sign-in settings nor `--local` are given, or both are.
- Only some of the four sign-in settings `IRONSTAR_ADDRESS`, `IRONSTAR_SIGN_IN_SERVER`, `IRONSTAR_SIGN_IN_CLIENT` and `IRONSTAR_SIGN_IN_SECRET_FILE` are set, or `IRONSTAR_SIGN_IN_ADMIN` is set without them.
- `IRONSTAR_ADDRESS` is not `https` or has a path, or `IRONSTAR_SIGN_IN_SERVER` is not `https`. Both may be `http` on `localhost` or `127.0.0.1`.
- The secret file cannot be read.
- The machine has no CA certificates.
- ironstar would listen on an address other than loopback without sign-in.
- The port is in use.
- The database is open in another ironstar, is damaged or was migrated by a newer ironstar, or its directory cannot be created.
- The OpenTelemetry settings are invalid.
- The old variable `IRONSTAR_DATABASE_URL` is set.

Other invalid values do not prevent a start: a port, host, timeout or `IRONSTAR_BUNDLED_DATASETS` that does not parse is replaced by its default, and an `IRONSTAR_WORKER` that is not the absolute path of a file is ignored.
Each of these is logged as a warning, and that is the only sign; an invalid `RUST_LOG` is replaced without a warning.
Any value of `IRONSTAR_ENABLE_ZENOH` other than `false`, `0` or `no`, such as `off`, counts as on, also without a warning.

With `--local` ironstar starts without sign-in, for one user on the same machine: every request acts as the same user. Without `--local` it starts only with the sign-in settings. So when the environment file with the settings (`/etc/ironstar/env` in [Installation](installation.md#installing)) is not read, ironstar exits and does not run without access control.
Even so, finish the first start by checking that `/` redirects a browser to the sign-in page.

## Tables, analysis programs and SQL

What the users of ironstar will ask you about.

**Datasets.**
Each dataset is loaded by its own Rust program, run as the service's user while the service is stopped, with the same settings and built from the same commit.
Loading it again with any change creates a new version; earlier versions stay.
The three bundled datasets need no such program: with `IRONSTAR_BUNDLED_DATASETS` the server ingests them.
Their pages show that the ingestion is running, or why it has failed; the next start tries it again.

**An analysis program.**
`IRONSTAR_WORKER` names one executable, and the runs page then offers to pass a table to it.
[Analysis programs](../guides/analysis-programs.md) says how to write one.

| Limit | Value |
|---|---|
| Environment | empty: no `PATH`, no `HOME`, none of ironstar's settings |
| User | the service's user, with no sandbox of its own: it can read everything that user can, the database included |
| Input | at most 10,000 rows; a larger table fails with "the data cannot be read" |
| Output | at most 256 MiB |
| Time | 15 minutes per attempt, three attempts |
| Concurrency | five places, shared by runs and the ingestion of bundled datasets. While two datasets are being ingested, three runs can execute; further runs wait. The machine needs enough memory for all of them |
| The program file | must not be modified or replaced while a run is executing; if its checksum changes during an attempt, the attempt fails |

An attempt that is interrupted by a stop starts again from the beginning, so the program must be idempotent.
Such an attempt does not count as one of the three.
Kills of the server have a separate limit: after the tenth during one attempt the run ends as failed with "it could not be carried on; ask for it again", or as canceled if a cancellation had been requested, about five seconds after the next start.
A cancellation takes effect before the next attempt and does not interrupt a running one.

**SQL.**
`POST /analytics/api/queries` starts a query on the newest version of every dataset.
The client gets the number of result rows and never the rows, so `select count(*)` returns 1 whatever it counts; there is no export.
A query ends after 60 seconds; the paragraph on memory under [Installing](installation.md#installing) describes a case in which this limit does not hold.
