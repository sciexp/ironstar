# Backup and restore

A backup is a copy of two things made at the same time: the database file and the folder of tables.
To get the data back, go to [Restore](#restore).

The database file holds ironstar's record of everything that was done, with the sessions, the rights and the state of unfinished runs.
The folder of tables holds the rows of every dataset version and every computed table.
A backup that leaves one out is not a backup.

Never copy the database file itself while ironstar runs, and never open it with `sqlite3` or another program: nothing stops such a program, and both would write as if they were alone.
Never delete, rename or edit anything under the folder of tables: the database names those tables, the list `__manifest` in the folder says where they lie, and nothing repairs it when one is gone.

## Every night

As root; it costs a few minutes without the service:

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

## Restore

1. `touch /run/ironstar-maintenance`, then `systemctl stop ironstar`
2. Move `ironstar.db`, `ironstar.db-wal` and `tables` out of `/var/lib/ironstar`. A `-wal` file left beside an older database would be applied to it.
3. Copy `ironstar.db` and `tables` from the backup into place and give them to the user `ironstar`.
4. `ironstar-as-service end-sessions`, with the program version you are going to run.
5. `systemctl start ironstar`, then `rm /run/ironstar-maintenance`

Step 4 ends every session, so everybody signs in again.
It is needed because the copy is older than the present: a session that was ended since then is open again in it.
Rights are as they were at the time of the backup, so take again what was taken since.
