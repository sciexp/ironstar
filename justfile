# Recipes run in the development shell (`nix develop`). `just` lists the areas, `just <area>` the recipes of one.

import 'justfiles/common.just'
import 'justfiles/start.just'

[doc('Check, format and lock with Nix: check, check-fast, fmt, cargo-nix, bun-nix')]
[group('modules')]
mod nix 'justfiles/nix.just'

[doc('The Rust workspace with cargo, and the program: check, clippy, test, serve, types, ...')]
[group('modules')]
mod rust 'justfiles/rust.just'

[doc('The Lean specification: build, check')]
[group('modules')]
mod spec 'justfiles/spec.just'

[doc('The program in a real browser: test, ui')]
[group('modules')]
mod e2e 'justfiles/e2e.just'

[doc('The program and its frontend, built again at each change: up, tui, down, port, reset')]
[group('modules')]
mod platform 'justfiles/platform.just'

[doc('The documentation site: dev, build, test, deploy-preview, diagrams, ...')]
[group('modules')]
mod docs 'justfiles/docs.just'

[doc('The JavaScript packages: install, outdated, update, playwright-check, datastar')]
[group('modules')]
mod bun 'justfiles/bun.just'

[doc('Try out what a release would be: preview, dry-run')]
[group('modules')]
mod release 'justfiles/release.just'

[doc('The secrets kept with sops, and their keys: edit, get, set, bootstrap, setup-github, ...')]
[group('modules')]
mod secrets 'justfiles/secrets.just'

[default]
[private]
help:
    @just --list --unsorted
