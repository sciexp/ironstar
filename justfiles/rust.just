set working-directory := '..'

import 'common.just'

[default]
[private]
list:
    @just --list rust

[doc('Formatting, lints and tests')]
check: fmt-check clippy test

[private]
fmt-check:
    cargo fmt --all -- --check

[doc('Lint every target, with warnings as errors')]
clippy:
    cargo clippy --workspace --all-targets -- -D warnings

[doc('Run the tests; arguments go to cargo nextest, for example `--run-ignored all` for those that need the network')]
[positional-arguments]
test *args:
    cargo nextest run --workspace "$@"

[doc('Run the program on http://localhost:3000/todos')]
serve:
    cargo run --package ironstar

[doc('Build the optimized program')]
build:
    cargo build --workspace --release

[doc('Build the documentation of the crates, private items included')]
doc:
    cargo doc --workspace --no-deps --document-private-items

[doc('Generate the TypeScript types; the tests write them')]
types:
    cargo test --workspace
