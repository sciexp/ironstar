# Settings and limits

Every setting with its default, what stops the start, and the limits that analysis programs and SQL queries meet.

## All settings

All are environment variables, read at start.

| Variable | Default | Meaning |
|---|---|---|
| `IRONSTAR_DATABASE` | `./data/ironstar.db` | The database file. File and folder are created if missing, so a wrong path gives a healthy, empty ironstar. |
| `IRONSTAR_DATA_DIR` | none; with `--local`, the folder `tables` beside the database | The folder of tables. It must exist, except with `--local`, which makes it. Without the folder ironstar starts, lists the datasets it knows, and every chart, query and run fails. |
| `IRONSTAR_BUNDLED_DATASETS` | off; with `--local` always on | `true`, `1` or `yes` bring in the three datasets of the pages `/dashboard`, `/dashboard/pairs` and `/dashboard/disturbed`, while the server already answers. Needs the folder of tables. What was brought in stays when the setting is taken away. |
| `IRONSTAR_HOST` | `127.0.0.1` | IPv4 address to listen on. Leave it. |
| `IRONSTAR_PORT` | `3000` | |
| `IRONSTAR_WORKER` | none | The analysis program, as a full path to an existing file. Without it a run can only count rows. |
| `IRONSTAR_SHUTDOWN_TIMEOUT_SECS` | `30` | How long requests may finish after a stop. |
| `IRONSTAR_NOTICE` | none | A sentence that stands on top of every page, the one for signing in included, such as "This is a trial copy." |
| `IRONSTAR_ENABLE_ZENOH` | on | `false`, `0` or `no` turn the updates of open pages off. Each page then keeps saying that the server does not answer, and `/health` says `degraded`. Leave it. |
| `IRONSTAR_ADDRESS` | none | Where browsers reach ironstar: `https`, no path. |
| `IRONSTAR_SIGN_IN_SERVER` | none | The provider's issuer. |
| `IRONSTAR_SIGN_IN_CLIENT` | none | The client id. |
| `IRONSTAR_SIGN_IN_SECRET_FILE` | none | The file with the client secret, read at start. |
| `IRONSTAR_SIGN_IN_ADMIN` | none | The `sub` of the first administrator. |
| `RUST_LOG` | `ironstar=debug` | Filter of the log. The default is a developer's. The spans for a collector do not depend on it. |
| `OTEL_EXPORTER_OTLP_ENDPOINT` | none | An OpenTelemetry collector on the same machine; the connection is not encrypted. What is sent holds no identifier of a person, no text anybody typed and no SQL. |
| `OTEL_SERVICE_NAME` | `ironstar` | The name under which ironstar reports to that collector. Give each its own when several report to the same one. |

These stop the start with an error: neither the settings for signing in nor `--local`, or both; a port in use; a database that another ironstar has open, that is damaged or that a newer ironstar has migrated, or whose folder cannot be made; only some of the four sign-in settings from `IRONSTAR_ADDRESS` to `IRONSTAR_SIGN_IN_SECRET_FILE`, or the administrator without them; an `IRONSTAR_ADDRESS` that is not `https` or has a path, or an `IRONSTAR_SIGN_IN_SERVER` that is not `https` (both may be `http` on `localhost` or `127.0.0.1`); a secret file that cannot be read; a machine without certificates of authorities; an address other than loopback without sign-in; OpenTelemetry settings that cannot be used; and the old variable `IRONSTAR_DATABASE_URL`.

What else is wrong is replaced: a port, host, timeout or `IRONSTAR_BUNDLED_DATASETS` that does not parse by its default, and an `IRONSTAR_WORKER` that is not the full path of a file by none.
Each of these is named in the log as a warning, and that is the only sign; a `RUST_LOG` that cannot be used is replaced without one.

With `--local` ironstar starts without sign-in, for one person on the same machine: every request is the same user. Without `--local` it starts only with the settings for sign-in. So when the settings file is not read, ironstar stops and does not open to everybody.
The first start still ends with a check that `/` sends a browser to sign in.

## Tables, analysis programs and SQL

What the people who use ironstar will ask you about.

**Tables.**
A table is loaded by a Rust program of its own, run as the service's user while the service is stopped, with the same settings and built from the same commit.
Loaded again with anything changed, it becomes a new version; earlier versions stay.
The three datasets that come with ironstar need no such program: `IRONSTAR_BUNDLED_DATASETS` has the server bring them in.
Their pages say while that goes on, and why it has failed; the next start tries it again.

**An analysis program.**
`IRONSTAR_WORKER` names one executable, and the runs page then offers to hand a table to it.
[Analysis programs](../guides/analysis-programs.md) says how to write one.

| Limit | Value |
|---|---|
| Environment | empty: no `PATH`, no `HOME`, none of ironstar's settings |
| User | the service's user, with no sandbox of its own: it can read what that user can, the database included |
| Input | at most 10,000 rows; a larger table fails with "the data cannot be read" |
| Output | at most 256 MiB |
| Time | 15 minutes per attempt, three attempts |
| At once | five attempts at a time, less one for each bundled dataset that is being brought in; another run waits. The machine needs the memory for all of them |
| The file | must not be replaced while runs compute; an attempt whose file changed fails |

An attempt that a stop interrupts is made again from the beginning, so the program must be safe to repeat.
Such an attempt is not one of the three.
Kills have a limit of their own: after the tenth during one attempt the run ends as failed with "it could not be carried on; ask for it again", about five seconds after the next start.
A request to cancel takes effect before the next attempt and does not interrupt one.

**SQL.**
`POST /analytics/api/queries` starts a query on the newest version of every dataset.
The caller gets the number of rows and never the rows, so `select count(*)` answers 1 whatever it counts; there is no export.
A query ends after 60 seconds; the paragraph on memory under [Installing](installation.md#installing) has the limit that does not hold.
