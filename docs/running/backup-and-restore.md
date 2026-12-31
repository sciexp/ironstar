# Backup and restore

A backup is a copy of two things made at the same time: the database file and the directory of tables.
To restore the data, go to [Restore](#restore).

The database file contains the event log, the sessions, the permissions and the state of unfinished runs.
The directory of tables contains the rows of every dataset version and every computed table.
A copy without one of them is not a valid backup.

Never copy the database file itself while ironstar runs, and never open it with `sqlite3` or another program: no lock stops such a program, and both would write as if they had exclusive access.
Never delete, rename or edit anything under the directory of tables: the database refers to those tables, the catalog `__manifest` in the directory records their locations, and a missing table is not restored.
There is one exception: if the table of the newest version of a bundled dataset is missing, the next start with `IRONSTAR_BUNDLED_DATASETS` or `--local` ingests that dataset again as a new version.

## Nightly backup

Run this script as root; the service is stopped for a few minutes:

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
sync -f "$to"
touch "$to/COMPLETE"
```

The script exits at the first step that fails and creates `COMPLETE` only when every step succeeded; monitor that file.
`cp` does not wait until the disk has its copy, so `sync -f` flushes the file system of the backup before `COMPLETE` is created. Without it, a power failure could leave a file `COMPLETE` beside incomplete tables. If you wrote your own script after an earlier version of this page, add that line.
It restarts the service on every exit, even after a failed stop or a signal, with two exceptions: when an update or a restore has begun in the meantime, and with `keep-stopped`, which leaves the service stopped and the lock file `/run/ironstar-maintenance` in place.
While the lock file exists the script exits with an error, so a nightly job cannot start the service in the middle of an update or a restore. If `ironstar-backup keep-stopped` fails, the lock file is still there and the service may be stopped: start the service with `systemctl start ironstar`, then remove the file.
The script was tested with stubs for `systemctl` and `ironstar-as-service`, under dash and bash, on these paths: success, a failed copy, a failed `sync`, a failed stop, `keep-stopped`, the lock file present, the lock file appearing during the copy, and a signal. It was never run against a real service, and no power failure was simulated during a backup.
`ironstar copy` checks the integrity of its copy and fails if the target file exists.
Back up the analysis program and the code that loads your datasets as well.

No test of the project restores a database together with a directory of tables, and the tables have no integrity check.
Test a restore once on another machine before you rely on your backups.

## Restore

1. `touch /run/ironstar-maintenance`, then `systemctl stop ironstar`
2. Move `ironstar.db`, `ironstar.db-wal` and `tables` out of `/var/lib/ironstar`. A write-ahead log (`-wal`) left next to an older database would be applied to it.
3. Copy `ironstar.db` and `tables` from the backup into place, make the user `ironstar` their owner, and run `sync -f /var/lib/ironstar`.
4. `ironstar-as-service end-sessions`, with the ironstar version you are going to run.
5. `systemctl start ironstar`, then `rm /run/ironstar-maintenance`

Step 4 ends every session, so every user has to sign in again.
It is needed because a session that was ended after the backup is valid again in the restored database.
Permissions are as they were at the time of the backup, so revoke again those that were revoked since.
