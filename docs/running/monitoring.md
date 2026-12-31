# Monitoring

Two addresses say whether ironstar can answer, and its log says what went wrong.
This page also says how to stop it, and what to do before the disk is full.

`GET /health` on `127.0.0.1:3000` answers JSON:

| Field | Meaning |
|---|---|
| `status` | `healthy`; `degraded`, still with status 200, when open pages no longer update; `unhealthy`, with 503, when the database cannot be read |
| `checks.tables` | `ok` or `off`, as found at the start: `off` when the folder of tables did not exist then. It does not change `status`, and it does not notice a folder that disappears later or a mount point that is empty. |
| `version` | `0.0.0` for every build; `readlink /opt/ironstar/current` says which program runs |

`/health/ready` answers 200 or 503 for the database alone.

Neither notices: the analysis program, the provider, a single missing or damaged table, records that cannot be read, failed runs, a setting that was replaced by its default, or an empty new database after a wrong `IRONSTAR_DATABASE`.
Ask for a page through the proxy as well, since `/health` does not pass through the checks that a page does.

The log goes to the journal.

**Finding one error.**
An answer, a page too, has a number for its request in the header `x-request-id`; only a request with a wrong `Host` or `Origin` is refused before it gets one.
An error answer in JSON repeats it as `errorId`.
Search the log for it:

```sh
journalctl -u ironstar | grep 550e8400-e29b-41d4-a716-446655440000
```

A failure of ironstar, status 500 and above, is logged at the level `error`.
A refused command is logged at `debug`, so with `RUST_LOG=ironstar=info` its line is not there.
With an OpenTelemetry collector, the span of the request has the number as `request_id`.

Warnings can hold the `Host` and `Origin` of a refused request, the error text of the provider, and the last 2000 bytes that a failed analysis program wrote to standard error.

**Stopping.**
`systemctl stop` is enough, and a kill loses nothing that ironstar had answered with success.
Open pages say that the server does not answer, and find it again by themselves within about half a minute, also when the proxy answers with a status of 500 or above meanwhile. After one from 400 to 499 a page has to be loaded again.
One case is not noticed: when a connection is lost without being closed, as after a change of the network, a page can go on showing old data without saying so, until its tab is hidden and shown again or the page is loaded again.
At the next start a run continues, and an SQL query that was running is recorded as ended.
When a request gets no answer at all, the page repeats it under the same idempotency key, so a to-do entry or a run that was stored the first time is not stored again.
After its message "Load the page again to see what was done", look whether the entry or the run is there before entering it again: the page that is loaded sends under a new key, and what is entered twice there is stored twice.

**When the disk fills.**
What grows:

- the database file, with every request that changes something; it never shrinks;
- the folder of tables, by one folder per dataset version and one per computed table, and by what a killed server has left half made; ironstar never removes one;
- the backups, and the builds under `/opt/ironstar` with what they hold in the Nix store.

You may delete old backups, and old out-links followed by `nix-collect-garbage`.
You may not delete anything in `/var/lib/ironstar` by hand.
During `ironstar copy` the folder of the database needs room for a second copy of it.
What ironstar does when the disk is full was not tried; watch the free space and enlarge the disk before it is.
