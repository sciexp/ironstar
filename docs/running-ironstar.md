# Running a server

To deploy ironstar you need one machine: one process owns one database file and one folder of tables.
There is nothing to scale out, and a backup is a copy of those two things.

| You want to | Page |
|---|---|
| install it, or update it | [Installation](running/installation.md) |
| let people in, or find out why somebody cannot get in | [Sign-in and people](running/sign-in-and-people.md) |
| copy the data, or get them back | [Backup and restore](running/backup-and-restore.md) |
| see whether it works, stop it, or make room on the disk | [Monitoring](running/monitoring.md) |
| look up a setting or a limit | [Settings and limits](running/settings-and-limits.md) |

## Before you begin

You need:

- A machine with x86_64 Linux, or a Mac with Apple silicon.
- Nix with flakes, to build the program. A default installation has flakes switched off: the line `extra-experimental-features = nix-command flakes` in `~/.config/nix/nix.conf` switches them on.
- Time and space for the first build. On an Ubuntu machine with 4 cores and nothing cached, building from a clone up to the first table took 28 minutes, 23 GB of disk and at most 5.5 GB of memory. The binary caches that [Getting started](guides/getting-started.md) names shorten this; Nix uses them only if you answer yes and the Nix daemon trusts your account.
- For more than one person: a reverse proxy with a certificate on the same machine, and an OpenID Connect provider that states in the ID token, for a sign-in made just now, `auth_time` and an `amr` claim containing `mfa`. Check this first. Without it the first person gets in and nobody else ever does; [Identity provider](running/sign-in-and-people.md#identity-provider) has the detail.
- Somebody who writes Rust, for every table that is to be loaded: a program for each table, about 170 lines for a file with three columns, run while the service is stopped. [`crates/ironstar/README.md`](../crates/ironstar/README.md) has the steps.

Four things cannot be undone or limited later, so decide them now:

- Nothing that was entered is ever erased: to-do texts, SQL texts, who was given which right.
- An update has no way back except a copy made before it with the old program.
- Nothing under the folder of tables may ever be deleted or changed by hand.
- Everyone who is given the right to use ironstar can make it use as much memory as the machine has, with one SQL query, and sees every dataset.

No release exists, and sign-in was never run on a public server or behind a proxy.
