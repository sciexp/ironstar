# Running ironstar

One ironstar process owns one database file and one folder of tables, on one machine.
There is nothing to scale out, and a backup is a copy of those two things.
The root [`README`](../README.md) says what ironstar is for and what state it is in.

## Before you begin

You need:

- A machine with x86_64 Linux, or a Mac with Apple silicon.
- Nix with flakes, to build the program. A default installation has flakes switched off: the line `experimental-features = nix-command flakes` in `~/.config/nix/nix.conf` switches them on.
- Time and space for the first build. On an Ubuntu machine with 4 cores and nothing cached, building from a clone up to the first table took 28 minutes, 23 GB of disk and at most 5.5 GB of memory. The binary caches that [Getting started](guides/getting-started.md) names shorten this; Nix uses them only if you answer yes and the Nix daemon trusts your account.
- For more than one person: a reverse proxy with a certificate on the same machine, and an OpenID Connect provider that states in the ID token, for a sign-in made just now, `auth_time` and an `amr` claim containing `mfa`. Check this first. Without it the first person gets in and nobody else ever does; [Identity provider](#identity-provider) has the detail.
- Somebody who writes Rust, for every table that is to be loaded: a program of a few dozen lines per table, run while the service is stopped. [`crates/ironstar/README.md`](../crates/ironstar/README.md) has the steps.

Four things cannot be undone or limited later, so decide them now:

- Nothing that was entered is ever erased: to-do texts, SQL texts, who was given which right.
- An update has no way back except a copy made before it with the old program.
- Nothing under the folder of tables may ever be deleted or changed by hand.
- Everyone who is given the right to use ironstar can make it use as much memory as the machine has, with one SQL query, and sees every dataset.

No release exists, and sign-in was never run on a public server or behind a proxy.

## Installing

Everything in this section is an example that was written from the source and never run as a whole.
It uses the user `ironstar`, the folder `/var/lib/ironstar` for the state, `/etc/ironstar` for the settings and `/opt/ironstar` for the program.

**The program.**
There are no releases, so take a commit of `main` whose checks are green on GitHub, and write it down.

```sh
nix --extra-experimental-features 'nix-command flakes' build \
  "github:sciexp/ironstar/$COMMIT#ironstar-release" --out-link "/opt/ironstar/$COMMIT"
ln -sfn "/opt/ironstar/$COMMIT" /opt/ironstar/current
```

The out-link keeps the build from being collected as garbage, and the earlier one stays beside it for the way back.
Do not serve other people with the default package, which `nix run github:sciexp/ironstar` starts: it is the development build, in which every open page holds a second connection.

**User, folders, secret.**

```sh
useradd --system --home-dir /var/lib/ironstar ironstar
install -d -o ironstar -m 0750 /var/lib/ironstar /var/lib/ironstar/tables
install -d -m 0755 /etc/ironstar
install -o ironstar -m 0400 client-secret /etc/ironstar/client-secret
```

The folder of tables must exist before the start.
ironstar does not check the mode of the secret file, and cuts white space off both ends of its content.

**Settings**, in `/etc/ironstar/env`:

```sh
IRONSTAR_DATABASE=/var/lib/ironstar/ironstar.db
IRONSTAR_DATA_DIR=/var/lib/ironstar/tables
IRONSTAR_ADDRESS=https://ironstar.example.org
IRONSTAR_SIGN_IN_SERVER=https://idp.example.org/realms/institute
IRONSTAR_SIGN_IN_CLIENT=ironstar
IRONSTAR_SIGN_IN_SECRET_FILE=/etc/ironstar/client-secret
IRONSTAR_SIGN_IN_ADMIN=<sub of the first administrator>
RUST_LOG=ironstar=info,tower_http=warn
```

systemd and the wrapper below both read this file, and `sh` reads it differently: put a value that has a space, `|`, `<` or `(` in single quotes, which both accept.
[All settings](#all-settings) explains each line and the ones left at their defaults.

**The service**, in `/etc/systemd/system/ironstar.service`:

```ini
[Unit]
Description=ironstar
After=network-online.target

[Service]
User=ironstar
WorkingDirectory=/var/lib/ironstar
EnvironmentFile=/etc/ironstar/env
ExecStart=/opt/ironstar/current/bin/ironstar
Restart=on-failure
# longer than IRONSTAR_SHUTDOWN_TIMEOUT_SECS, which is 30
TimeoutStopSec=45
# see "Memory" below
MemoryMax=8G
ProtectSystem=strict
ReadWritePaths=/var/lib/ironstar
PrivateTmp=true
NoNewPrivileges=true

[Install]
WantedBy=multi-user.target
```

ironstar's own code writes only into the folder of its database and the folder of tables; the database library can also write large sorts into the temporary folder, which `PrivateTmp` gives it.
An analysis program is a child of this service and runs under the same restrictions.

**The proxy.**
ironstar listens on `127.0.0.1:3000` and does not speak TLS.
For nginx, with the certificate lines left out:

```nginx
server {
  listen 443 ssl;
  http2 on;
  server_name ironstar.example.org;
  location / {
    proxy_pass http://127.0.0.1:3000;
    proxy_http_version 1.1;
    proxy_set_header Host $host;
    proxy_set_header X-Forwarded-For $remote_addr;
    proxy_buffering off;
    proxy_read_timeout 60s;
  }
  location /health { return 404; }
}
```

Each line is there for a reason.

- `Host` must be the name in `IRONSTAR_ADDRESS`; nginx does not pass the browser's `Host` on by itself. Without this line pages open, and every button and form, "Sign in" first of all, is refused with 403.
- `X-Forwarded-For` is a safeguard. If ironstar was started with `--local`, which means without sign-in, it refuses every request that carries `Forwarded`, `X-Forwarded-For` or `X-Forwarded-Host`, so the mistake shows as 403 on every page and opens nothing.
- Every open page holds one response of the type `text/event-stream` open for as long as it is shown, so buffering must be off. ironstar writes to it at least every 15 seconds, which makes a read timeout of a minute safe.
- HTTP/2 to the browser, because over HTTP/1.1 a browser opens about six connections to one host, each open page occupies one, and a further tab waits without a sign.
- `/health` needs no sign-in and is not for the outside; a monitor asks `127.0.0.1:3000` directly.

**First start.**

```sh
systemctl daemon-reload && systemctl enable --now ironstar
journalctl -u ironstar          # warnings; "Listening" with no error after it
curl -s -o /dev/null -w '%{http_code} %{redirect_url}\n' -H 'Accept: text/html' \
  https://ironstar.example.org/           # 303 and .../sign-in?back=%2F
curl -s 127.0.0.1:3000/health              # "tables":"ok"
```

Do the two `curl` checks after every start and every change of the settings.
A 403 from the first means that ironstar runs without its sign-in settings.
The lines `Starting ironstar` and `Listening` also stand in the log of a start that failed just after them.
A value that ironstar cannot use is, for most settings, only a warning in the log, and ironstar goes on with the default.

**Memory.**
All SQL queries together are held to 1 GiB for sorting, grouping and joining, but one large value in a query, such as `repeat('x', 1000000000)`, is not counted and can also outlast the limit of 60 seconds.
Without `MemoryMax` such a query can exhaust the machine.
With it, the service is ended and started again for everybody, and runs that were under way are taken up again.
Choose the limit for what the machine can spare, and give the right to use ironstar to people you would trust with that.

**How to run a subcommand.**
`ironstar copy`, `ironstar end-sessions` and `ironstar try` must run as the service's user with its settings and working directory.
Save this as `/usr/local/bin/ironstar-as-service` and call it as root:

```sh
#!/bin/sh
exec runuser -u ironstar -- sh -c \
  'set -a; . /etc/ironstar/env; set +a; cd /var/lib/ironstar; exec /opt/ironstar/current/bin/ironstar "$@"' sh "$@"
```

`ironstar try` says whether this version can work with a database and its tables, before they are the ones that count.
Point `IRONSTAR_DATABASE` and `IRONSTAR_DATA_DIR` at a copy of both, because the copy is brought up to date by it.
It does what a start does, but opens no port and carries on no run; it ends with 0, or with 1 and the reason.

## Identity provider

ironstar is a client of one OpenID Connect provider.
Register there:

| Point | Value |
|---|---|
| Redirect URI | `https://ironstar.example.org/callback` |
| Back-channel logout URI, if the provider has it | `https://ironstar.example.org/sign-out/server` |
| Flow | authorization code with PKCE, method `S256` |
| Client authentication | the secret in the body of the token request (`client_secret_post`) |
| Scope | `openid` only. ironstar knows an account by issuer and `sub` and reads no name or e-mail address. |
| ID token | signed with `EdDSA`, `ES256`, `ES384`, `RS256` or `PS256` |
| Issuer | `IRONSTAR_SIGN_IN_SERVER` must be exactly the `issuer` of the provider's discovery document |

The discovery document is fetched at the first sign-in, not at start: ironstar starts while the provider is down, and sign-in fails until it is back.
For a provider with a certificate of your own authority, `SSL_CERT_FILE` names the file of authorities; this was not tried. Without it the log says "the sign-in server cannot be asked".

**The requirement that many providers do not meet by default.**
Before every change of rights and every linking of accounts, ironstar sends the person who asks for it to the provider to sign in anew, with `prompt=login` and `max_age=0`.
It carries the change out only if the ID token that comes back has `mfa` among the values of `amr` and an `auth_time` that is not earlier than this request and at most one minute ahead of ironstar's clock.
So configure the provider to issue `amr` with `mfa` for a sign-in with a second factor or a passkey, give the administrators such a factor, and keep the clocks right: a provider whose clock is behind ironstar's by more than the seconds a sign-in takes fails every change.
ironstar does not show the token it received; look at one with the provider's own tools.
Each change needs its own new sign-in.

## Users and permissions

**The first administrator** is the account whose `sub` stands in `IRONSTAR_SIGN_IN_ADMIN`.
It may use ironstar and give and take rights, and nobody can take that away in the browser.
The setting is read at every start, so it can be set or changed later with a restart.
If you do not know the `sub`, start without the setting and sign in: the page that refuses you shows it.

**Everybody else:**

1. The person signs in once and gets a page, with status 403, that shows a number.
2. The person sends you the number. `/people` lists numbers and no names, so keep your own list.
3. You open `/people`, press "Give" under "Use ironstar" for that number, and sign in anew at the provider.

Try step 3 with a second account before you invite anyone; it is where a provider without `amr` fails.

**When somebody cannot get in:**

| What the person sees | Cause | What to do |
|---|---|---|
| A page "You are signed in" with a number | no right yet | give it on `/people` |
| You, after pressing "Give" or "Take": "This needs a new sign-in" | the token lacks `mfa` in `amr`, or `auth_time`; the provider's clock is behind ironstar's, or more than a minute ahead; or you signed in there with an account that is not yours here | the provider's configuration, the clocks |
| "Signing in took too long." | more than two minutes at the provider for such a change, ten for an ordinary sign-in | again |
| 403 on pressing a button, pages open | the proxy does not send the `Host` of `IRONSTAR_ADDRESS` | the proxy block |
| 403 on every page | ironstar was started with `--local` | the unit; the log of the start |
| "The sign-in server does not answer as it should" | the provider is down, or the issuer differs from the setting | the provider; `IRONSTAR_SIGN_IN_SERVER` |
| A further tab stays empty | the proxy speaks HTTP/1.1 to the browser | HTTP/2 |

**When somebody leaves:**

1. Disable the account at the provider. That alone does not end a session here: a session lasts 12 hours from sign-in, unless the provider sends a back-channel logout.
2. If the person is the administrator of the settings, change `IRONSTAR_SIGN_IN_ADMIN` and restart; until then `/people` has no button for that person.
3. Press "Take" under "Use ironstar" on `/people`. It holds from the person's next request.

The person's to-do entries and runs stay in the database and cannot be erased; nobody else sees them in ironstar.
Tables that the person's runs computed stay in the folder of tables.

**Accounts and persons.**
Rights and entries belong to a person, and a person can have several accounts.
On `/you`, "Add another account" links a further account: first a new sign-in with an account the person has, then the sign-in with the new one.
When an account is going to be made anew at the provider, which gives it a new `sub`, link the new account while the old one still works.
Afterwards the new account is a new person without rights and without the old entries, and nothing in ironstar moves them.
Entries made while ironstar ran without sign-in are shown to nobody who signs in.

ironstar gives out no API keys.
A script reaches it only without sign-in, from the same machine, or with a browser's session cookie.

## Backup and restore

The database file holds ironstar's record of everything that was done, with the sessions, the rights and the state of unfinished runs.
The folder of tables holds the rows of every dataset version and every computed table.
A backup that leaves one out is not a backup.

Never copy the database file itself while ironstar runs, and never open it with `sqlite3` or another program: nothing stops such a program, and both would write as if they were alone.
Never delete, rename or edit anything under the folder of tables: the database names those tables, the list `__manifest` in the folder says where they lie, and nothing repairs it when one is gone.

**Every night**, as root; it costs a few minutes without the service:

```sh
#!/bin/sh
# ironstar-backup [keep-stopped]
set -eu
after=${1:-start}
mark=/run/ironstar-maintenance
if [ -e "$mark" ]; then
  echo "$mark exists: an update or a restore is under way" >&2
  exit 1
fi
again() { [ "$after" = keep-stopped ] || [ -e "$mark" ] || systemctl start ironstar; }
trap again EXIT
trap 'exit 1' HUP INT TERM
[ "$after" = keep-stopped ] && touch "$mark"
systemctl stop ironstar
to=/backup/ironstar/$(date +%F-%H%M%S)
install -d -o ironstar -m 0700 "$to"
ironstar-as-service copy "$to/ironstar.db"
cp -a /var/lib/ironstar/tables "$to/tables"
readlink /opt/ironstar/current > "$to/program"
cp /etc/ironstar/env "$to/env"
touch "$to/COMPLETE"
```

The script stops at the first step that fails and writes `COMPLETE` only when every step succeeded; watch for that file.
It starts the service again however it ends, also after a failed stop or a signal, except when an update or a restore has begun meanwhile, and with `keep-stopped`, which leaves the service stopped and the file `/run/ironstar-maintenance` behind.
While that file exists the script refuses to run, so a nightly job cannot start the service in the middle of an update or a restore. If `ironstar-backup keep-stopped` fails, the file is still there: remove it by hand before the next try.
It was tried with stand-ins for `systemctl` and `ironstar-as-service`, under dash and bash, on these paths: all well, a failed copy, a failed stop, `keep-stopped`, the file present, the file appearing during the copy, and a signal. It was never run against a real service.
`ironstar copy` checks the integrity of its copy and refuses a target that exists.
Keep the analysis program and the code that loads your tables with the backups as well.

No test of the project restores a database together with a folder of tables, and the tables have no integrity check.
Restore a backup once on another machine before you rely on it.

**Restore:**

1. `touch /run/ironstar-maintenance`, then `systemctl stop ironstar`
2. Move `ironstar.db`, `ironstar.db-wal` and `tables` out of `/var/lib/ironstar`. A `-wal` file left beside an older database would be applied to it.
3. Copy `ironstar.db` and `tables` from the backup into place and give them to the user `ironstar`.
4. `ironstar-as-service end-sessions`, with the program version you are going to run.
5. `systemctl start ironstar`, then `rm /run/ironstar-maintenance`

Step 4 ends every session, so everybody signs in again.
It is needed because the copy is older than the present: a session that was ended since then is open again in it.
Rights are as they were at the time of the backup, so take again what was taken since.

## Updating

A newer ironstar migrates the database at its first start, and an older ironstar refuses a database that a newer one has migrated.
A folder of tables from before ironstar kept a list of them gets one at the first start; the tables stay where they are, and an older ironstar does not see tables made after that.
So whoever goes back to an older ironstar restores the backup, as below; otherwise two tables can get the same name.

1. `ironstar-backup keep-stopped`, which makes the copy with the old program, leaves the service stopped and keeps the nightly job out. A reboot would still start the service.
2. Build the new commit into its own out-link, as under [Installing](#installing), and point `/opt/ironstar/current` at it. Leave the old out-link where it is. The code that loads your tables must be built from the same commit.
3. `systemctl start ironstar`, and read the log: the migrations run before the line `Database is up to date`.
4. Do the two `curl` checks, then open `/data`, a chart, `/runs` and `/todos` as a person who has entries there.
5. `rm /run/ironstar-maintenance`

**If it failed:** restore the backup of step 1 as above, pointing `/opt/ironstar/current` back at the old out-link before its step 4. What was done since the update is lost.

A start can succeed while older records are unreadable.
ironstar does not convert stored records when their form changes between versions, and nothing announces such a change. The start does not fail on a record it cannot read: it reads only the SQL query records and those of unfinished runs, and a page reads the rest when it needs them. The log names an unreadable record only once something has read it, and `/health` never does.
Step 4 is the only check there is, and it covers only what you open.

## Monitoring and maintenance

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

## Tables, analysis programs and SQL

What the people who use ironstar will ask you about.

**Tables.**
A table is loaded by a Rust program of its own, run as the service's user while the service is stopped, with the same settings and built from the same commit.
Loaded again with anything changed, it becomes a new version; earlier versions stay.
The three datasets that come with ironstar need no such program: `IRONSTAR_BUNDLED_DATASETS` has the server bring them in.
Their pages say while that goes on, and why it has failed; the next start tries it again.

**An analysis program.**
`IRONSTAR_WORKER` names one executable, and the runs page then offers to hand a table to it.
[Analysis programs](guides/analysis-programs.md) says how to write one.

| Limit | Value |
|---|---|
| Environment | empty: no `PATH`, no `HOME`, none of ironstar's settings |
| User | the service's user, with no sandbox of its own: it can read what that user can, the database included |
| Input | at most 10,000 rows; a larger table fails with "the data cannot be read" |
| Output | at most 256 MiB |
| Time | 15 minutes per attempt, three attempts |
| At once | five attempts at a time, less one for each bundled dataset that is being brought in; another run waits. The machine needs the memory for all of them |
| The file | must not be replaced while runs compute; an attempt whose file changed fails |

An attempt that a stop interrupts is made again from the beginning, so the program must have no side effect that must not happen twice.
A stop does not count against the run.
A kill does: after the tenth kill during one attempt the run ends as failed with "it could not be carried on; ask for it again", about five seconds after the next start.
A request to cancel takes effect before the next attempt and does not interrupt one.

**SQL.**
`POST /analytics/api/queries` starts a query on the newest version of every dataset.
The caller gets the number of rows and never the rows, so `select count(*)` answers 1 whatever it counts; there is no export.
A query ends after 60 seconds; the paragraph on memory under [Installing](#installing) has the limit that does not hold.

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
| `IRONSTAR_ENABLE_ZENOH` | on | `false`, `0` or `no` turn the updates of open pages off: each of them then says all the time that the server does not answer, and `/health` says `degraded`. Leave it. |
| `IRONSTAR_ADDRESS` | none | Where browsers reach ironstar: `https`, no path. |
| `IRONSTAR_SIGN_IN_SERVER` | none | The provider's issuer. |
| `IRONSTAR_SIGN_IN_CLIENT` | none | The client id. |
| `IRONSTAR_SIGN_IN_SECRET_FILE` | none | The file with the client secret, read at start. |
| `IRONSTAR_SIGN_IN_ADMIN` | none | The `sub` of the first administrator. |
| `RUST_LOG` | `ironstar=debug,tower_http=debug` | Filter of the log. The default is a developer's. |
| `OTEL_EXPORTER_OTLP_ENDPOINT` | none | An OpenTelemetry collector on the same machine; the connection is not encrypted. What is sent holds no identifier of a person, no text anybody typed and no SQL. |
| `OTEL_SERVICE_NAME` | `ironstar` | The name under which ironstar reports to that collector. Give each its own when several report to the same one. |

These stop the start with an error: neither the settings for signing in nor `--local`, or both; a port in use; a database that another ironstar has open, that is damaged or that a newer ironstar has migrated, or whose folder cannot be made; only some of the four sign-in settings from `IRONSTAR_ADDRESS` to `IRONSTAR_SIGN_IN_SECRET_FILE`, or the administrator without them; an `IRONSTAR_ADDRESS` that is not `https` or has a path, or an `IRONSTAR_SIGN_IN_SERVER` that is not `https` (both may be `http` on `localhost` or `127.0.0.1`); a secret file that cannot be read; a machine without certificates of authorities; an address other than loopback without sign-in; OpenTelemetry settings that cannot be used; and the old variable `IRONSTAR_DATABASE_URL`.

What else is wrong is replaced: a port, host, timeout or `IRONSTAR_BUNDLED_DATASETS` that does not parse by its default, and an `IRONSTAR_WORKER` that is not the full path of a file by none.
Each of these is named in the log as a warning, and that is the only sign; a `RUST_LOG` that cannot be used is replaced without one.

With `--local` ironstar starts without sign-in, for one person on the same machine: every request is the same user. With neither this word nor the settings it does not start, so a settings file that is not read stops it.
The first start still ends with a check that `/` sends a browser to sign in.
