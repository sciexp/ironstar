# Dependencies

These are the Rust crates that ironstar takes directly and that not every Rust program of its kind has, with our thanks to those who write them.
Standard ones, such as serde, tokio or axum, are left out; `STANDARD` in [`modules/checks/decisions.py`](../../modules/checks/decisions.py) names each of them.
[Decisions](../decisions.md) says why each was chosen, and `Cargo.lock` has the versions.

| Crate | What ironstar uses it for | License |
|---|---|---|
| [`aws-lc-rs`](https://github.com/aws/aws-lc-rs) | makes the signing keys of the sign-in tests | ISC AND (Apache-2.0 OR ISC) |
| [`branches`](https://github.com/fereidani/branches) | is a dependency of Turso, named here to switch on a feature that newer compilers need | MIT |
| [`datafusion`](https://github.com/apache/datafusion) | runs the read-only SQL over the tables | Apache-2.0 |
| [`datastar`](https://github.com/starfederation/datastar-rust) | writes the server-sent events that change an open page | MIT |
| [`duroxide`](https://github.com/microsoft/duroxide) | runs the durable workflows | MIT |
| [`fmodel-rust`](https://github.com/fraktalio/fmodel-rust) | gives the types of a decider and of a view, and the given-when-then tests of the rules | Apache-2.0 |
| [`hypertext`](https://github.com/vidhanio/hypertext) | writes the HTML, checked at compile time | MIT |
| [`jsonwebtoken`](https://github.com/Keats/jsonwebtoken) | checks the signed answer of the sign-in server | MIT |
| [`lance`](https://github.com/lance-format/lance) | stores the tables and their versions | Apache-2.0 |
| [`lance-namespace`](https://github.com/lance-format/lance) | names the tables of a catalog and finds them by name | Apache-2.0 |
| [`lance-namespace-impls`](https://github.com/lance-format/lance) | is the catalog that is a folder | Apache-2.0 |
| [`opentelemetry`](https://github.com/open-telemetry/opentelemetry-rust) | records traces and measurements | Apache-2.0 |
| [`opentelemetry-otlp`](https://github.com/open-telemetry/opentelemetry-rust) | sends them to a collector, if one is named | Apache-2.0 |
| [`opentelemetry_sdk`](https://github.com/open-telemetry/opentelemetry-rust) | collects them in the program until they are sent | Apache-2.0 |
| [`rust-embed`](https://pyrossh.dev/repos/rust-embed) | puts the style sheet, the scripts and the typefaces into the program | MIT |
| [`tracing-opentelemetry`](https://github.com/tokio-rs/tracing-opentelemetry) | turns the spans of `tracing` into traces | MIT |
| [`turso`](https://github.com/tursodatabase/turso) | is the database in one file that holds the event log | MIT |
| [`zenoh`](https://github.com/eclipse-zenoh/zenoh) | tells open pages inside the process that something has changed | EPL-2.0 OR Apache-2.0 |

The check `decisions` fails when a crate that a `Cargo.toml` names is neither here nor in `STANDARD`, and when one stands here that ironstar no longer takes.
[`THIRD-PARTY.md`](../../THIRD-PARTY.md) names the files that were copied into this repository.
