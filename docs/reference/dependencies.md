# Dependencies

These are the direct Rust dependencies of ironstar, except those that are common to most Rust programs of its kind, with our thanks to their authors.
Common ones, such as serde, tokio or axum, are omitted; `STANDARD` in [`modules/checks/decisions.py`](../../modules/checks/decisions.py) lists them.
[Library choices](../decisions.md) says why each was chosen, and `Cargo.lock` has the versions.

| Crate | What ironstar uses it for | License |
|---|---|---|
| [`aws-lc-rs`](https://github.com/aws/aws-lc-rs) | computes the SHA-256 checksums of program files, and generates the signing keys for the sign-in tests | ISC AND (Apache-2.0 OR ISC) |
| [`branches`](https://github.com/fereidani/branches) | is a dependency of Turso, listed here to enable a feature that newer compilers need | MIT |
| [`datafusion`](https://github.com/apache/datafusion) | executes the read-only SQL queries on the tables | Apache-2.0 |
| [`datastar`](https://github.com/starfederation/datastar-rust) | writes the server-sent events that update an open page | MIT |
| [`duroxide`](https://github.com/microsoft/duroxide) | executes the durable workflows | MIT |
| [`hypertext`](https://github.com/vidhanio/hypertext) | renders the HTML, checked at compile time | MIT |
| [`jsonwebtoken`](https://github.com/Keats/jsonwebtoken) | verifies the signed tokens of the identity provider | MIT |
| [`lance`](https://github.com/lance-format/lance) | stores the tables and their versions | Apache-2.0 |
| [`lance-namespace`](https://github.com/lance-format/lance) | defines the catalog interface: names tables and finds them by name | Apache-2.0 |
| [`lance-namespace-impls`](https://github.com/lance-format/lance) | implements the catalog as a directory | Apache-2.0 |
| [`opentelemetry`](https://github.com/open-telemetry/opentelemetry-rust) | records traces and metrics | Apache-2.0 |
| [`opentelemetry-otlp`](https://github.com/open-telemetry/opentelemetry-rust) | exports them to a collector, if one is configured | Apache-2.0 |
| [`opentelemetry_sdk`](https://github.com/open-telemetry/opentelemetry-rust) | buffers them in the process until they are exported | Apache-2.0 |
| [`rust-embed`](https://pyrossh.dev/repos/rust-embed) | embeds the style sheet, the scripts and the fonts in the binary | MIT |
| [`tracing-opentelemetry`](https://github.com/tokio-rs/tracing-opentelemetry) | converts the spans of `tracing` to OpenTelemetry traces | MIT |
| [`turso`](https://github.com/tursodatabase/turso) | is the embedded database that stores the event log in one file | MIT |
| [`zenoh`](https://github.com/eclipse-zenoh/zenoh) | notifies open pages, within the process, that something has changed | EPL-2.0 OR Apache-2.0 |

The check `decisions` fails when a crate that a `Cargo.toml` lists is neither here nor in `STANDARD`, and when a crate is listed here that ironstar no longer uses.
[`THIRD-PARTY.md`](../../THIRD-PARTY.md) lists the files that were copied into this repository.
