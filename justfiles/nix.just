set working-directory := '..'

import 'common.just'

[default]
[private]
list:
    @just --list nix

[doc('Run all checks of the flake, as CI does')]
check:
    {{ nix_cmd }} flake check

[doc('Run all checks for this system in parallel; one that fails does not stop the others')]
check-fast:
    nix-fast-build --no-link --option accept-flake-config true --eval-workers 4 --niks3-server https://niks3.scientistexperience.net --flake ".#checks.$(nix eval --raw --impure --expr builtins.currentSystem)"

[doc('Delete the builds of our own crates, build them again and time it; dependencies stay. With --dry-run it only says what it would delete')]
recheck *args:
    {{ nix_cmd }} run .#crate2nix-rebuild-cost -- again {{ args }}

[doc('Build the checks as the files are now, and say what had to be built and whether the change asked for it')]
changed:
    {{ nix_cmd }} run .#crate2nix-rebuild-cost -- changed

[doc('Format every file with treefmt')]
fmt:
    {{ nix_cmd }} fmt

[doc('Regenerate Cargo.nix after Cargo.lock or a Cargo.toml changed')]
cargo-nix:
    {{ nix_cmd }} run .#crate2nix-regen

[doc('Regenerate bun.nix after bun.lock changed')]
bun-nix:
    {{ nix_cmd }} run .#regenerate-bun-nix

[doc('List what the flake gives (checks, packages, apps, …) and what it takes')]
io:
    ./scripts/nix-io.sh

[doc("Raise a part of the packages to its newest version, or name the parts: `just nix update crates`, or a crate's name after `crate:`")]
update part='list':
    ./scripts/update.sh {{ quote(part) }}
