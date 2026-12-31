# Installation

How to build ironstar, start it as a service behind a web server, and update it later.

## Installing

Everything under "Installing" is an example that was written from the source and never run as a whole.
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
[All settings](settings-and-limits.md#all-settings) explains each line and the ones left at their defaults.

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
- Every open page that updates itself, such as `/todos` and `/runs`, holds one response of the type `text/event-stream` open for as long as it is shown, so buffering must be off. ironstar writes to it at least every 15 seconds, which makes a read timeout of a minute safe.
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

## Updating

A newer ironstar migrates the database at its first start, and an older ironstar refuses a database that a newer one has migrated.
A folder of tables from before ironstar kept a list of them gets one at the first start; the tables stay where they are, and an older ironstar does not see tables made after that.
So whoever goes back to an older ironstar [restores the backup](backup-and-restore.md); otherwise two tables can get the same name.

1. `ironstar-backup keep-stopped`, the script of [Backup and restore](backup-and-restore.md), makes the copy with the old program, leaves the service stopped and keeps the nightly job out. A reboot would still start the service.
2. Build the new commit into its own out-link, as under [Installing](#installing), and point `/opt/ironstar/current` at it. Leave the old out-link where it is. The code that loads your tables must be built from the same commit.
3. `systemctl start ironstar`, and read the log: the migrations run before the line `Database is up to date`.
4. Do the two `curl` checks, then open `/data`, a chart, `/runs` and `/todos` as a person who has entries there.
5. `rm /run/ironstar-maintenance`

**If it failed:** point `/opt/ironstar/current` back at the old out-link, and then [restore the backup](backup-and-restore.md) of step 1. What was done since the update is lost.

A start can succeed while older records are unreadable.
ironstar does not convert stored records when their form changes between versions, and nothing announces such a change. The start does not fail on a record it cannot read: it reads only the SQL query records and those of unfinished runs, and a page reads the rest when it needs them. The log names an unreadable record only once something has read it, and `/health` never does.
Step 4 is the only check there is, and it covers only what you open.
