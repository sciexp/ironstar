# What the build checks

The checks are Nix builds. `just nix check-fast` builds them all for the system you are on, and `nix build .#checks.<system>.<name>` builds one of them.

## Each crate is a build of its own

```mermaid
flowchart TD
  lock["Cargo.nix<br/>which crates there are"] --> crates["a build for each crate,<br/>ours and others'"]
  source["crates/<br/>our source"] --> crates
  web["web-components/<br/>styles and scripts"] --> crates
  crates --> tests["for each of ours:<br/>its tests, and clippy"]
  crates --> program["ironstar<br/>the program"]
  program --> browser["ironstar-e2e<br/>in a browser"]
```

So a change builds the crate it is in and those that use it, and nothing else; a new version of a dependency builds that one and whatever uses it. `web-components/` is built into the crate `ironstar` alone, which holds the finished styles and scripts.

`Cargo.nix` is made from `Cargo.lock` by `just nix cargo-nix` and committed. The build is described in [modules/rust.nix](../../modules/rust.nix).

## The checks

Each of our crates has three: `<crate>-tests`, `<crate>-clippy`, and `<crate>-clippyTests`, which is clippy on its tests.

| Check | What it finds |
|-------|---------------|
| **The program** | |
| `ironstar` | the program does not build |
| `ironstar-e2e` | a page does not do in a browser what it should |
| `ironstar-fit` | the program for a fit does not find the known parameters of invented data |
| `sqlite` | a file made with SQLite cannot be taken over, or a copy cannot be read |
| **The specification** | |
| `lean-spec` | the Lean does not build, or its names, cases, pictures or crates are not those of the source |
| `lean-spec-faults` | a fault planted in the specification stays unnoticed |
| `decisions` | [docs/decisions.md](../../docs/decisions.md) names other packages than the manifests, or a manifest one that the code does not use |
| **The build itself** | |
| `cargo-nix-current` | `Cargo.lock` or a manifest changed after `Cargo.nix` was made |
| `lints-refuse` | clippy lets a planted fault pass |
| `crate2nix-configure-calls` | crate2nix sets up a build with calls that `modules/rust.nix` does not know |
| `structure-package-set-invariant` | a package has no check |
| `recheck` | a test of the program behind `just nix recheck` fails |
| `justfile-entry-points`, `justfile-references` | a recipe is missing, or a text names one that does not exist |
| `effect-run-context` | a pull request would be published as if it were the main branch, or the main branch as a preview |
| `dev-platform` | the services for development do not build |
| **The guides** | |
| `ironstar-docs`, `ironstar-docs-unit`, `ironstar-docs-e2e` | the site does not build, a test of it fails, or a page does not work in a browser |
| **Every file** | |
| `treefmt` | a file is not formatted |
| `gitleaks` | a secret stands in a file |
