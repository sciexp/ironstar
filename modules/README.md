# The Nix modules

Every build and every check of ironstar is an output of the flake in [`../flake.nix`](../flake.nix), and each of those outputs is defined by one file in this directory.
`nix flake check` builds the checks for your system, and [`../nixbot.toml`](../nixbot.toml) names `checks.x86_64-linux` as the set for a build service.
[`../.github/workflows/README.md`](../.github/workflows/README.md) says what GitHub runs besides, also in a fork.
A failed check therefore has a name, the name leads to one file here, and the check can be built alone.

Three decisions explain most of what the files do.

- **One derivation per crate.**
  [crate2nix](https://github.com/nix-community/crate2nix) turns the Cargo workspace into a Nix expression, `Cargo.nix`, with one derivation for every crate in the dependency graph and further derivations for the tests and the lints of each of ironstar's own crates.
  A changed line rebuilds that crate and the crates that depend on it, and never an external dependency.
  The price is that `Cargo.nix` is a committed, generated file, and a check fails when a manifest, the lock or the set of test files changed without it.
- **A check sees only the files it reads.**
  Most checks build their source with `lib.fileset.toSource` from the paths they need, not from the whole repository, so a change elsewhere leaves their result in the store.
  `gitleaks` and `treefmt` are the exceptions: they take the whole tree, and any change runs them again.
- **A check that looks for faults must first find a planted one.**
  Where a check could pass by finding nothing, it first runs on a fault planted in its own derivation and fails when it does not report it.

## How modules are loaded

The outputs of `flake.nix` are one expression:

```nix
outputs = inputs@{ flake-parts, ... }:
  flake-parts.lib.mkFlake { inherit inputs; } (inputs.import-tree ./modules);
```

[flake-parts](https://flake.parts) applies the module system of NixOS to the outputs of a flake.
Each file is a module: a function that returns definitions of options such as `perSystem.checks`, and flake-parts merges the definitions of all modules into the outputs.
[import-tree](https://github.com/vic/import-tree) is what collects the modules: it imports every `.nix` file below `modules/`, at any depth.
What follows from the two together:

- A file takes effect by existing. There is no list of imports to add it to, and its path and name mean nothing to Nix; the subdirectories group the files by the part of ironstar they build.
- A file whose name, or whose directory's name, begins with `_` is not imported, and no error says so. No Nix file here has such a name, and this project takes no commit that brings one. A function that several modules share is set by a module, as `flake.lib.<name>`.
- Nix copies only files that Git tracks into the source of a flake in a Git checkout. A new module does nothing until `git add` has seen it, and no error says so; an untracked file that a tracked module names, such as the manifest of a new crate, gives the error that the path does not exist.
- What a module puts under `perSystem` is evaluated once for each of `x86_64-linux`, `aarch64-linux`, `x86_64-darwin` and `aarch64-darwin`, and `checks.<name>` there becomes the output `checks.<system>.<name>`. ironstar was built on `x86_64-linux` and `aarch64-darwin` only.

## List of checks

`just nix io` prints the names of all checks, packages and apps of your system.
`<crate>` stands for each of the seventeen workspace members named in [`../crates/README.md`](../crates/README.md).

| Check | File | Passes when |
|---|---|---|
| `<crate>-tests` | `rust/workspace.nix` (from `Cargo.nix`) | the unit and integration tests of the crate pass, as `just rust test` runs them with cargo; doctests are not run |
| `ironstar-workflow-test-integration-duroxide` | `rust/workspace.nix` | duroxide's own tests of a storage provider pass on ironstar's; this one test target is not part of `ironstar-workflow-tests` |
| `<crate>-clippy`, `<crate>-clippyTests` | the same | clippy accepts the crate, and its test targets, as `just rust clippy` does with cargo; in a plain Nix build of a crate a lint only warns |
| `lints-refuse` | `rust/workspace.nix` | both clippy checks fail on `ironstar-core` when its source is replaced by one file with a planted `unwrap()`; a wrong setting can otherwise silence clippy without a sign |
| `ironstar` | `rust/workspace.nix` | the program builds in Cargo's `dev` profile, with the built web files embedded |
| `ironstar-web` | `rust/workspace.nix` | `tsc --noEmit` and the Vitest tests of `crates/ironstar/web` pass |
| `crate2nix-regen` | `crate2nix-regen/` | `Cargo.nix` was generated from the present manifests and lock |
| `ironstar-e2e` | `web/e2e.nix` | the browser tests pass against the built program; see [`../e2e/README.md`](../e2e/README.md) |
| `lean-spec` | `spec/lean-spec.nix` | the specification builds and `spec/check.sh source` finds its names, cases and crate graph in the Rust |
| `lean-spec-faults` | `spec/lean-spec.nix` | `spec/check.sh faults` sees every fault it plants in the specification noticed; takes minutes |
| `sqlite` | `database/sqlite.nix` | `ironstar copy` reads a database file that `sqlite3` wrote, in both journal modes, and `sqlite3` reads the copy |
| `decisions` | `checks/decisions.nix` | the packages named in [`../docs/decisions.md`](../docs/decisions.md) are those in the manifests, those that are not standard have their credit in [`../docs/reference/dependencies.md`](../docs/reference/dependencies.md), and cargo-machete finds no unused dependency |
| `gitleaks` | `checks/gitleaks.nix` | gitleaks finds no secret in the tree |
| `effects-off` | `checks/effects-off.nix` | the flake gives a build server no effect to run, on a push, on a tag, on an event or by the clock |
| `treefmt` | `formatting.nix` (added by the module of treefmt-nix) | every file that `formatting.nix` names a formatter for is formatted; `../e2e/` is not among them |
| `structure-package-set-invariant` | `checks/package-set-invariant.nix` | every package of the flake, except those in its `excluded` list, has a check of the same name |
| `justfile-lint-recipes`, `justfile-lint-references` | [`checks/justfile-lint/`](checks/justfile-lint/) | each `just` recipe is a call and not a program, and every `just` or `make` command written as code in the scanned texts exists |
| `datastar-pin` | `datastar-pin/` | the vendored browser file of Datastar, the crate in `Cargo.lock` and the options the pages use belong to the release that `../datastar.json` pins |
| `aeneas-toolchain-rust-parity`, `aeneas-toolchain-lean-parity`, `aeneas-toolchain-unstable-features`, `aeneas-toolchain-aeneas`, `aeneas-toolchain-charon` | `aeneas-toolchain/` | the Rust nightly and the Lean are the ones the pinned tools for translating Rust to Lean were built for, and no crate switches on a feature that only a nightly has |
| `prose-gate`, `crate2nix-rebuild-cost` | [`prose-gate/`](prose-gate/), `crate2nix-rebuild-cost/` | the own tests of the two tools pass; `prose-gate` does not judge your text, the commit hook does |
| `look` | `look/` | the program behind `just look` starts ironstar with data in the home directory, and refuses another host than this machine and a port that is taken |
| `ironstar-book` | [`book/`](book/default.nix) | every link in the book, and every link from its pages to a file of this repository, leads to a file and a heading that exist; the contents name every page of `docs/`; no page loads a file from another server; see [The book](#the-book) |
| `ironstar-docs`, `ironstar-docs-unit`, `ironstar-docs-e2e`, `dev-platform` | `checks/docs.nix`, `rust/workspace.nix` | the site under `packages/docs` builds and its tests pass, and the setup behind `just platform up` builds |

`lean-spec` and `lean-spec-faults` exist only on `x86_64-linux` and `aarch64-darwin`, for which `lean-spec.nix` has a hash of the Lean release.

## The Rust build

```mermaid
flowchart LR
  %% names: frontendAssets, webCheck, ironstarSrc, sqlite, lean-spec, crate2nix-regen
  web["crates/ironstar/web<br/>without __tests__"] --> assets["frontendAssets"]
  webtests["crates/ironstar/web<br/>with __tests__"] --> webcheck["webCheck<br/>(check ironstar-web)"]
  assets --> src["ironstarSrc<br/>crate source with web/dist"]
  cargonix["Cargo.nix"] --> dep["one derivation per dependency"]
  cargonix --> member["one derivation per member"]
  dep --> member
  member --> tests["member-tests<br/>member-clippy<br/>member-clippyTests"]
  member --> program["package ironstar"]
  src --> program
  program --> e2e["browser tests<br/>(web/e2e.nix)"]
  specs["e2e/, playwright.config.ts"] --> e2e
  program --> sqlite["sqlite"]
  rust["crates: .rs, .toml, .jsonl"] --> spec["lean-spec"]
  manifests["Cargo.lock, every Cargo.toml,<br/>cargo-nix.sum"] --> current["crate2nix-regen"]
```

An arrow means that the right side is built from the left, so a change on the left rebuilds it.
From `Cargo.nix` that holds crate by crate: a regeneration rebuilds the crates whose entry changed and what depends on them.
Only the crate `ironstar` gets `ironstarSrc`, a source in which `web/dist` holds the built web files, because `rust-embed` reads that directory at compile time and the program would otherwise compile and have no pages.

### Native build dependencies

The build of a crate has no network and sees only the tools its derivation declares.
A build script that calls `cmake` or fetches a file therefore works with cargo in the development shell and fails in the Nix build.
What a crate needs is declared under `crates` in `crateSettings` of `rust/workspace.nix`, by the name of the crate whose build needs it, which is often a `-sys` dependency and not one of ironstar's own:

```nix
crates = {
  aws-lc-sys.nativeBuildInputs = [
    pkgs.cmake
    pkgs.perl
  ];
  ring.nativeBuildInputs = [ pkgs.perl ];
```

`pkgs` is in scope there.
`nativeBuildInputs` are programs that run during the build.
crate2nix also has `buildInputs` for a library to link and `env` for an environment variable; the file uses `env` under `localCrates` and has no entry with `buildInputs`, so that form was not tried here.
An entry for a dependency rebuilds it and every crate above it; what stands under `localCrates` reaches ironstar's crates only.

The development shell does not need such an entry a second time: `devshell.nix` takes the inputs and environment of all crates from `config.ironstar.crateInputs`.
Two things do not travel that way and are written twice.
A compiler option is one: the linker for macOS stands in `workspace.nix` as `extraRustcOpts` and in `devshell.nix` as `CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS`.
The other is `just platform up`, which runs cargo outside the shell with the inputs listed in `process-compose.nix` (`rustCompileInputs`).

The flake has no output for one dependency alone.
Build the smallest check of a crate that uses it, such as `<crate>-clippy`; the error names the derivation that failed, and `nix log` with that path prints its whole log.

### Generated files

All of these are committed, and none is edited by hand.

| File | Generated from | By | Regenerate when |
|---|---|---|---|
| `../Cargo.nix`, with its checksums in `../cargo-nix.sum` | `Cargo.lock`, the workspace `Cargo.toml`, every `crates/*/Cargo.toml`, and the test, example and bench targets found by their place | `just nix cargo-nix` | a manifest or the lock changed, a feature included; a file was added, removed or renamed as `tests/<name>.rs`, `tests/<name>/main.rs` or the same under `examples/` or `benches/`; a crate was added; Git merged the file from two branches |
| `../bun.nix` | `../bun.lock`: Playwright, the release tools and the site under `packages/docs` | `just nix bun-nix` | `bun.lock` changed |
| `../crates/ironstar/web/bun.nix` | `bun.lock` beside it: the packages of the web pages | the same command | that `bun.lock` changed |

`just nix update` with the name of a part raises versions and runs both regenerations itself.
The regeneration of `Cargo.nix` runs crate2nix on a copy of the files that Git tracks, so the manifest of a new crate must be added to Git first.
`../crate-hashes.json` holds the hashes of the nine Turso crates; crate2nix reads and updates it, and the regeneration takes it back together with `Cargo.nix`.
`Cargo.nix` carries the hash itself, so after a new Turso commit the build uses the new one; whether the stale file then matters was not tried.
`crate2nix-regen` does not notice a moved flake input `crate2nix`, because `flake.lock` is not among the checksums.
A `bun.nix` that does not fit its `bun.lock` stops every build that installs those packages, before it starts bun ([`web/bun-nix-fits.nix`](web/bun-nix-fits.nix)).

## Running one check

```sh
nix build -L .#checks.x86_64-linux.ironstar-todo-tests
```

Put `aarch64-darwin` for a Mac with Apple silicon.
`-L` prints the log of the build; without it Nix names a failed derivation and shows the last lines.
A check that passed before is not built again, so the command returns at once and prints nothing; `--rebuild` runs it once more.

| Command | Runs |
|---|---|
| `just nix check` | `nix flake check`: every check of your system |
| `just nix check-fast` | the same checks in parallel with nix-fast-build, without stopping at the first failure; the recipe names an upload server of the authors, and what it does for someone without access was not tried |
| `just nix fmt` | treefmt on every file, which is the repair for the check `treefmt` |

## Adding a check

A check is a derivation that succeeds, and a module that adds one is a file of this shape; this is `checks/gitleaks.nix`, whole:

```nix
{ lib, ... }:
{
  perSystem =
    { pkgs, ... }:
    {
      checks.gitleaks =
        pkgs.runCommand "gitleaks-check"
          {
            nativeBuildInputs = [ pkgs.gitleaks ];
            # Not self: the check would be another derivation in every repository
            # that holds this directory.
            src = lib.fileset.toSource {
              root = ../../.;
              fileset = ../../.;
            };
          }
          ''
            cd $src
            gitleaks detect --no-git --source . --verbose --redact
            touch $out
          '';
    };
}
```

`lib` comes from the arguments of the module and `pkgs` from those of `perSystem`; the script must create `$out`.

1. Put the file under the directory of the part it belongs to, and `git add` it.
2. Give it only the files it reads: replace `fileset` by the paths, or by a filter as in `spec/lean-spec.nix`.
3. To run the built program, take `self'` among the arguments of `perSystem` and use `${self'.packages.ironstar}/bin/ironstar`, as `database/sqlite.nix` does.
4. If the check can pass by finding nothing, plant a fault and require that it is found, as `checks/decisions.nix` does with an unused dependency.
5. If it builds one of ironstar's crates with a deliberate fault, take the crates from `config.ironstar.withCrates`, as `database/power-cut.nix` does; the dependencies are then shared with the normal build.

A new package needs a check of the same name or an entry in `excluded` of `checks/package-set-invariant.nix`.
The build service evaluates `checks.x86_64-linux` only, so a check that exists on another system alone is never run by it.

## The book

`packages.ironstar-book` is a folder of static files for the root of a web server, made with [mdBook](https://rust-lang.github.io/mdBook/) from the [project README](../README.md) and `../docs/`:

```sh
nix build .#ironstar-book
python3 -m http.server --directory result
```

While you write, this serves the book on port 3001 and builds it again at each change; run it in the directory of `flake.nix`:

```sh
nix run .#ironstar-book.serve
```

[`../docs/SUMMARY.md`](../docs/SUMMARY.md) is the table of contents.
A new page needs its line there, or the build fails and names the page; `../docs/notes/` is left out.
A link from a page to a file outside `../docs/` leads to that file on GitHub, and a picture from there is copied into the book ([`book/pages.py`](book/pages.py)).
Colors and typefaces are those of the web pages, from `../crates/ironstar/web/styles/look/`, and [`book/book.css`](book/book.css) applies them to mdBook.
The Markdown of a page lies beside it, with `.md` in place of `.html`.

## The power-failure test

[Power loss and crashes](../docs/reference/durability.md) says what the test ([`database/power-cut.nix`](database/power-cut.nix)) does and what its result covers.

Last run: December 31, 2026, with Turso 0.9.0-pre.10 at its commit `c1021adcf0f9`, Lance 15.0.0 and Tokio 1.55.1.
At 100 cuts while commands were sent, 96 of them between two answers, nothing that had been answered was lost.
At 100 cuts while 40 versions of a dataset were published, 97 of them between two versions, every version that the log named had its rows.
The result holds for the code it ran on.
Compare your checkout with it:

```sh
git rev-parse HEAD:./crates/ironstar-database/src HEAD:./crates/ironstar-event-store/src \
  HEAD:./crates/ironstar-analytics-infra/src HEAD:./crates/ironstar-analytics-infra/Cargo.toml \
  HEAD:./crates/ironstar/src/application/data.rs
grep -A2 -E '^name = "(tokio|turso_core|lance)"' Cargo.lock
```

The five hashes of the tested code begin with `eac026ad212e`, `dbdc59c82220`, `b54ce04057b7`, `e3378ab4d6a2` and `80d9007ed122`.
If one of yours differs, or one of the three versions, the result above does not cover your code until the test is run again.
The versions are published by [`../crates/ironstar/examples/power_cut.rs`](../crates/ironstar/examples/power_cut.rs), which also compares the rows after each cut.
The other crates of `Cargo.lock` change every few days and are not compared, so this result does not cover a change in one of them.
It needs an x86_64 Linux machine with KVM, and it is no check of the flake, so nothing runs it by itself:

```sh
nix build .#legacyPackages.x86_64-linux.power-cut
```

## Troubleshooting

| What you see | Cause | Repair |
|---|---|---|
| `crate2nix-regen`: "Cargo.nix is not what these files give" | a manifest, the lock or `Cargo.nix` changed without the others | `just nix cargo-nix`, and commit `Cargo.nix` with `cargo-nix.sum` |
| `crate2nix-regen`: "lists other tests or examples than there are" | a test, example or bench file was added, removed or renamed | the same |
| a crate or its build script compiles with cargo and fails in a check | the build has no network and only declared tools | an entry under `crates`, see [Native build dependencies](#native-build-dependencies) |
| a new module has no effect, or the path of a new crate or test "does not exist" | the file is not tracked by Git | `git add` |
| `treefmt` | an unformatted file | `just nix fmt` |
| `structure-package-set-invariant` prints one line with `-` and one with `+`, each a whole list | the name that only the `+` line has is a package without a check | add the check, or the name to `excluded` |
| `justfile-lint-references` names a file and a line | a text writes a `just` or `make` command as code that does not exist; scanned are the justfiles and the paths in `scan` of `checks/justfile-lint.nix`, among them `crates`, `modules`, `spec`, `scripts` and `.github/workflows` with their README files, and not the root `README.md` or `e2e/` | correct the command, or record an allowance with its reason in `checks/justfile-lint.nix` |
| `justfile-lint-recipes` | a recipe is a program and not a call (more than three lines, a pipe, `&&`, a shell keyword), stands in the root `justfile`, or its module does not run in the root directory | move the body into a script or a flake app; an exception takes the hash the check prints and a reason |
| `decisions` | a dependency was added or removed without its row in `docs/decisions.md`, or is unused; or it has no row in `docs/reference/dependencies.md` and is not in `STANDARD` in `checks/decisions.py` | change the rows, or remove the dependency; `STANDARD` is only for crates that any Rust web program is expected to have |
| `datastar-pin` | the vendored file differs from the pinned release; or a page uses an option the release does not have, the crate in `Cargo.lock` is made for another release, or the license is missing | `just bun datastar` for the first; the others are edits of the page, the lock or `THIRD-PARTY.md` |
| `aeneas-toolchain-rust-parity`, `aeneas-toolchain-lean-parity` | a toolchain file names another version than the Aeneas bundle in `aeneas-toolchain/pin.json`, or the Lean pinned there is not the one in `spec/lean-toolchain` | the message says which file to change: the bundle decides the toolchain files, and `spec/lean-toolchain` decides the Lean in `pin.json` |
| `lean-spec` | a name, a case file or a dependency between crates differs from the specification | [`../spec/README.md`](../spec/README.md) |
| `ironstar-workflow-test-integration-duroxide` prints "a third try" and fails | one of the seven timed tests failed three times, which a fully loaded machine can cause | build the check again |
| a commit is refused by `prose-gate` | this is a Git hook and no flake check; the development shell installs it with treefmt and gitleaks, and it judges new or changed Markdown, comments and the commit message against `prose-gate/rules.ini` and `../.prose-rules` | reword, or record an exception with its reason in `../.prose-exceptions` |

## Vendored directories

Six directories are copies of an original that is kept elsewhere, and are not edited here: `prose-gate/`, `aeneas-toolchain/`, `datastar-pin/`, `crate2nix-regen/`, `crate2nix-rebuild-cost/` and `checks/justfile-lint/`.
An edit to a copy is lost when the copy is next replaced, and nothing in this repository compares a copy with its original.
To change what one of them does for ironstar, change its settings, which are ironstar's: the file of the same name beside the directory (`prose-gate.nix`, `aeneas-toolchain.nix`, `datastar-pin.nix`, `checks/justfile-lint.nix`; for `crate2nix-regen/` it is `rust/crate2nix-regen.nix`), and for the prose gate also `../.prose-rules`, `../.prose-exceptions` and the paths that `../.gitattributes` exempts.
ironstar is developed in a private monorepo; the files here do not say how a change proposed against this repository reaches it.

## Packages and development shell

`packages.ironstar` in `rust/workspace.nix` is the program in Cargo's `dev` profile, which `nix run` starts; `packages.ironstar-release` is the `release` profile and is not a check.
`devShells.default` in `devshell.nix` is the shell of `nix develop`: the pinned toolchain, Lean, bun, just, the browsers for Playwright and the Git hooks.
A tool for the shell alone goes into its `packages` list.
Entering the shell writes `.env` and a link `biome.json` at the root, both untracked.
