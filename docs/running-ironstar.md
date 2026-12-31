# Running a server

To deploy ironstar you need one machine: a single process owns one database file and one directory of tables.
There is no horizontal scaling, and a backup is a copy of the database file and the directory.

| You want to | Page |
|---|---|
| install it, or update it | [Installation](running/installation.md) |
| give users access, or find out why a user has none | [Sign-in and permissions](running/sign-in-and-permissions.md) |
| back up the data, or restore them | [Backup and restore](running/backup-and-restore.md) |
| check its health, stop it, or manage disk space | [Monitoring and maintenance](running/monitoring.md) |
| look up a setting or a limit | [Settings and limits](running/settings-and-limits.md) |

## Before you begin

You need:

- A machine with x86_64 Linux, or a Mac with Apple silicon.
- Nix with flakes, to build the program. A default installation has flakes disabled: the line `extra-experimental-features = nix-command flakes` in `~/.config/nix/nix.conf` enables them.
- Time and disk space for the first build. On an Ubuntu machine with 4 cores and nothing cached, building from a clone and loading the first table took 28 minutes, 23 GB of disk and at most 5.5 GB of memory. The binary caches that [Getting started](guides/getting-started.md) names shorten this; Nix uses them only if you accept them at the prompt and the Nix daemon trusts your operating-system user.
- For more than one user: a reverse proxy with a TLS certificate on the same machine, and an OpenID Connect provider that, after a new authentication, returns an ID token with `auth_time` and an `amr` claim containing `mfa`. Check this first. Without it the first administrator gets access and nobody else ever does; [Identity provider](running/sign-in-and-permissions.md#identity-provider) has the details.
- A Rust developer, for every dataset to be loaded: each dataset needs its own loading program, about 170 lines for a file with three columns, run while the service is stopped. [`crates/ironstar/README.md`](../crates/ironstar/README.md) has the steps.

Four things cannot be undone or restricted later, so decide on them now:

- Entered data is never erased: to-do texts, SQL texts, the history of granted permissions.
- An update can be rolled back only by returning to the previous build and restoring a backup made before the update.
- Nothing under the directory of tables may ever be deleted or changed by hand.
- Every user with permission to use ironstar can exhaust the memory of the machine with one SQL query, and sees every dataset.

There is no release.
ironstar runs with sign-in behind nginx and Caddy, with Rauthy as the provider, in a private network; it has not run on a server open to the internet.
