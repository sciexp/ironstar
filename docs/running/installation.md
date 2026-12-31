# Installation

How to build ironstar, run it as a service behind a reverse proxy, and update it later.

## Installing

Everything under "Installing" is an example that was written from the source code and has never been run as a whole.
It uses the user `ironstar`, the directory `/var/lib/ironstar` for the state, `/etc/ironstar` for the configuration and `/opt/ironstar` for the program.

**The program.**
There are no releases, so choose a commit of `main` whose checks pass on GitHub, and note its hash.

```sh
nix --extra-experimental-features 'nix-command flakes' build \
  "github:sciexp/ironstar/$COMMIT#ironstar-release" --out-link "/opt/ironstar/$COMMIT"
ln -sfn "/opt/ironstar/$COMMIT" /opt/ironstar/current
```

The out-link protects the build from Nix's garbage collection, and the previous out-link stays next to it for a rollback.
Do not deploy the default package, which `nix run github:sciexp/ironstar` starts, for other users: it is the development build, in which every open page holds a second connection for hot reloading.

**User, directories and client secret.**

```sh
useradd --system --home-dir /var/lib/ironstar ironstar
install -d -o ironstar -m 0750 /var/lib/ironstar /var/lib/ironstar/tables
install -d -m 0755 /etc/ironstar
install -o ironstar -m 0400 client-secret /etc/ironstar/client-secret
```

The directory of tables must exist before ironstar starts.
ironstar does not check the file permissions of the secret file, and trims leading and trailing white space from its content.

**Settings**, in `/etc/ironstar/env`:

```sh
IRONSTAR_DATABASE=/var/lib/ironstar/ironstar.db
IRONSTAR_DATA_DIR=/var/lib/ironstar/tables
IRONSTAR_ADDRESS=https://ironstar.example.org
IRONSTAR_SIGN_IN_SERVER=https://idp.example.org/realms/institute
IRONSTAR_SIGN_IN_CLIENT=ironstar
IRONSTAR_SIGN_IN_SECRET_FILE=/etc/ironstar/client-secret
IRONSTAR_SIGN_IN_ADMIN=<sub of the first administrator>
RUST_LOG=ironstar=info
```

systemd and the wrapper below both read this file, but `sh` has different quoting rules: put a value that contains a space, `|`, `<` or `(` in single quotes, which both accept.
[All settings](settings-and-limits.md#all-settings) explains each variable and those left at their defaults.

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

ironstar's own code writes only into the directory of its database and the directory of tables; the database library can also spill large sorts into the temporary directory, which `PrivateTmp` provides.
An analysis program is a child process of this service and runs under the same restrictions.

**The reverse proxy.**
ironstar listens on `127.0.0.1:3000` and does not support TLS.
For nginx, with the certificate directives omitted:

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

The reasons for these directives:

- `Host` must be the name in `IRONSTAR_ADDRESS`; nginx does not forward the browser's `Host` header by default. Without this line pages open, but every button and form, starting with "Sign in", is rejected with status 403.
- `X-Forwarded-For` is a safeguard. If ironstar was started with `--local`, which means without sign-in, it rejects every request that carries `Forwarded`, `X-Forwarded-For` or `X-Forwarded-Host`, so this misconfiguration shows as 403 on every page and exposes nothing.
- Every open page with live updates, such as `/todos` and `/runs`, keeps one server-sent events (SSE) connection, a response of the type `text/event-stream`, open while it is displayed, so buffering must be off. ironstar writes to it at least every 15 seconds, which makes a read timeout of a minute safe.
- HTTP/2 to the browser is needed because over HTTP/1.1 a browser opens about six connections to one host, each open page occupies one, and an additional tab waits without an error message.
- `/health` needs no sign-in and should not be public; a monitoring system queries `127.0.0.1:3000` directly.

**First start.**

```sh
systemctl daemon-reload && systemctl enable --now ironstar
journalctl -u ironstar          # warnings; "Listening" with no error after it
curl -s -o /dev/null -w '%{http_code} %{redirect_url}\n' -H 'Accept: text/html' \
  https://ironstar.example.org/           # 303 and .../sign-in?back=%2F
curl -s 127.0.0.1:3000/health              # "tables":"ok"
```

Run both `curl` checks after every start and every change of the settings.
A 403 from the first means that ironstar runs without its sign-in settings.
The lines `Starting ironstar` and `Listening` also appear in the application log of a start that failed just after them.
For some settings, an invalid value is only logged as a warning, and ironstar uses the default; [All settings](settings-and-limits.md#all-settings) lists them.

**Memory.**
All SQL queries together are limited to 1 GiB for sorting, grouping and joining, but one large value in a query, such as `repeat('x', 1000000000)`, is not counted and can also exceed the time limit of 60 seconds.
Without `MemoryMax` such a query can exhaust the memory of the machine.
With it, the service is killed and restarted, which interrupts it for all users, and unfinished runs resume.
Set the limit to what the machine can spare, and grant permission to use ironstar only to users you would trust with that.

**Running a subcommand.**
`ironstar copy` and `ironstar end-sessions` must run as the service's user with its settings and working directory.
Save this as `/usr/local/bin/ironstar-as-service` and call it as root:

```sh
#!/bin/sh
exec runuser -u ironstar -- sh -c \
  'set -a; . /etc/ironstar/env; set +a; cd /var/lib/ironstar; exec /opt/ironstar/current/bin/ironstar "$@"' sh "$@"
```

`ironstar try` checks whether a new build works with a database and its tables, before you use it on the production data.
Do not run it through this wrapper: the wrapper selects the production database, which `ironstar try` would migrate, and starts the current build, not the new one.
Run the new build on a copy of the database and the tables instead.
As root, set `COMMIT` to the commit of the new build and `BACKUP` to the directory of a complete backup, made by the script of [Backup and restore](backup-and-restore.md#nightly-backup), and run:

```sh
mkdir -m 0700 /var/lib/ironstar-try &&
cp -a "$BACKUP/ironstar.db" "$BACKUP/tables" /var/lib/ironstar-try/ &&
chown -R ironstar /var/lib/ironstar-try &&
runuser -u ironstar -- sh -c 'set -a; . /etc/ironstar/env
  IRONSTAR_DATABASE=/var/lib/ironstar-try/ironstar.db
  IRONSTAR_DATA_DIR=/var/lib/ironstar-try/tables
  set +a; cd /var/lib/ironstar-try; exec "$1" try' sh "/opt/ironstar/$COMMIT/bin/ironstar"
```

The command migrates the copy.
It performs the steps of a normal start, but opens no port and resumes no run; it exits with status 0, or with 1 and an error message.
Delete `/var/lib/ironstar-try` afterwards; the first line fails while it exists.

## Updating

A newer ironstar migrates the database at its first start, and an older ironstar refuses to open a database that a newer one has migrated.
If the directory of tables was created before ironstar kept a catalog (the table `__manifest`), the first start creates the catalog and registers the existing tables in it.
The tables stay where they are, and an older ironstar does not see tables created after that.
So a rollback to an older ironstar requires [restoring the backup](backup-and-restore.md); otherwise two tables can get the same name.

1. Build the new commit into its own out-link, as under [Installing](#installing). Keep the old out-link, and do not change `/opt/ironstar/current` yet. The programs that load your datasets must be built from the same commit.
2. `ironstar-backup keep-stopped`, the script of [Backup and restore](backup-and-restore.md), makes the backup with the old program, leaves the service stopped and blocks the nightly job. A reboot would still start the service. If the backup fails, run `systemctl start ironstar`, then `rm /run/ironstar-maintenance`.
3. Test the new build on a copy of the backup from step 2, with the `ironstar try` command under [Installing](#installing). If it fails, do not switch: start the old build again with `systemctl start ironstar`, and then `rm /run/ironstar-maintenance`.
4. Point `/opt/ironstar/current` at the new build, `systemctl start ironstar`, and read the application log: the migrations run before the line `Database is up to date`.
5. Run both `curl` checks, then open `/data`, a chart, `/runs` and `/todos` as a user who has entries there.
6. `rm /run/ironstar-maintenance`

**Rolling back a failed update:** point `/opt/ironstar/current` back at the old out-link, and then [restore the backup](backup-and-restore.md) of step 2. Everything done since the update is lost.

A start can succeed although older events are unreadable.
ironstar does not upcast stored events, that is, convert them when their schema version changes between ironstar versions, and nothing announces such a change. An unreadable event does not make the start fail: the start reads only the events of SQL queries and of unfinished runs and, if the bundled datasets are enabled, those of the datasets, and a page reads the others when it needs them. The application log reports an unreadable event only after something has read it, and `/health` never does.
`ironstar try` in step 3 checks that the new build can migrate and open the data, but it does not read the stored events either.
For the events that the start does not read, step 5 is the only check, and it covers only the pages you open.
