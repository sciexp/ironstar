# Monitoring and maintenance

Two health endpoints report whether ironstar can serve requests, and its application log records what went wrong.
This page also describes how to stop ironstar, and what to do before the disk is full.

`GET /health` on `127.0.0.1:3000` returns JSON:

| Field | Meaning |
|---|---|
| `status` | `healthy`; `degraded`, still with status 200, when live updates of open pages are disabled or could not be started; `unhealthy`, with 503, when the database cannot be read |
| `checks.tables` | `ok` or `off`, as determined at the start: `off` when `IRONSTAR_DATA_DIR` was not set, or when the directory of tables did not exist or could not be opened. It does not affect `status`, and it does not detect a directory that disappears later or an empty mount point. |
| `version` | `0.0.0` for every build; `readlink /opt/ironstar/current` shows which build runs |

`/health/ready` returns 200 or 503 for the database alone.

Neither endpoint detects a problem with the analysis program or the provider, a single missing or damaged table, events that cannot be read, failed runs, an invalid setting that was replaced by its default, or an empty new database after a wrong `IRONSTAR_DATABASE`.
Request a page through the reverse proxy as well, since `/health` bypasses the checks that a request for a page passes through.

The application log goes to the systemd journal.
It is separate from the event log, which is stored in the database file.

**Finding the log entry for an error.**
Every response, pages included, has a request ID in the header `x-request-id`; only a request that is rejected because of its `Host`, `Origin` or `Sec-Fetch-Site`, or with `--local` because of a forwarding header, gets none.
An error response in JSON repeats it as `errorId`.
Search the application log for it:

```sh
journalctl -u ironstar | grep 550e8400-e29b-41d4-a716-446655440000
```

A server error, status 500 and above, is logged at the level `error`, except failures of sign-in, of permission changes and of the session check before every page, and those of live-update connections, which are logged as warnings.
A 503 from `/health` is not logged, so monitor that address as well as the log.
A rejected command is logged at `debug`, so with `RUST_LOG=ironstar=info` it does not appear; a rejected request or cancellation of a run is not logged at all.
With an OpenTelemetry collector, the span of the request has the ID as `request_id`.

Warnings can contain the `Host` and `Origin` of a rejected request, the error text of the provider, and the last 2000 bytes that a failed analysis program wrote to standard error.

**Stopping.**
`systemctl stop` is enough, and killing the process loses nothing that ironstar had acknowledged with success.
Open pages report that the server does not answer, and reconnect automatically within about half a minute, even when the reverse proxy returns a status of 500 or above in the meantime. After a status from 400 to 499 a page has to be reloaded.
One case is not detected: when a connection is lost without being closed, as after a network change, a page can keep showing stale data without saying so, until its tab is hidden and shown again or the page is reloaded.
At the next start an unfinished run resumes, and an SQL query that was running is recorded as failed.
When a request gets no response at all, the page retries it with the same idempotency key, so a to-do entry or a run that was stored the first time is not stored again.
After the message "Load the page again to see what was done", check whether the entry or the run is there before entering it again: the reloaded page sends a new idempotency key, so a second submission is stored as a second entry or run.

**Disk usage.**
These grow:

- the database file, with every request that changes data; it never shrinks;
- the directory of tables, by one subdirectory per dataset version and one per computed table, and by incomplete tables that a killed server has left; ironstar never removes one;
- the backups, and the builds under `/opt/ironstar` with their dependencies in the Nix store.

You may delete old backups, and old out-links followed by `nix-collect-garbage`.
You must not delete anything in `/var/lib/ironstar` by hand.
During `ironstar copy` the directory of the database needs free space for a second copy of the database.
The behavior of ironstar on a full disk was not tested; monitor the free space and enlarge the disk before it is full.
