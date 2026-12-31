# Data storage

What ironstar must not lose is in two places: a log of what was decided, and tables with the data.
Both only grow, and nothing in them is ever changed.
The database file with the log also holds the sign-in sessions and the state of unfinished runs, which do change.

| | Event log | Data catalog |
|---|---|---|
| Holds | who asked for what, which version of a dataset may be used, how a run ended | the rows of every dataset version and of every computed table |
| Grows with | what people and programs do | the amount of data |
| Where | the table `events` in the database file | one folder |

A table is written first, and then an event in the log says that it may be read.
If the server stops between the two, there is a table that no query can see, and the next attempt finds it and goes on.

- [Event log and data catalog](log-and-catalog.md): what each holds in detail, and how a query finds its table.
- [Power loss and crashes](../reference/durability.md): what is certain after a loss of power, and the test behind it.
- [Backup and restore](../running/backup-and-restore.md): both have to be copied, never one alone.

## Versioned tables

Each version of a dataset is a Lance table of its own that is never rewritten, and the fact that the version may be used is an event.
SQL over the tables runs in [DataFusion](https://datafusion.apache.org) and reads only the tables the log names.

A dataset is constructed, not validated afterwards: one function, `accept`, makes it, and refuses a missing field of the description, a file whose SHA-256 differs from the stated one, unreadable rows and duplicate keys.
The command that admits data can be built only from its result, so no command exists for refused data.

The table store and the log are two stores without a common transaction, so they are ordered: the table is written first and the event second.
A process that dies between the two leaves a table that no query reads, and repeating the admission finds it and goes on.
A table computed by a run is stored the same way, with the dataset version it came from and the checksum of the program that made it.

More: [A dataset is constructed, not validated afterwards](../../crates/README.md#a-dataset-is-constructed-not-validated-afterwards), [Two stores, ordered and not transactional](../../crates/README.md#two-stores-ordered-and-not-transactional).
