#!/usr/bin/env bash
# Raises one part of ironstar's packages to its newest version, or names the
# parts that there are. The repository that ironstar is developed in tries each
# part by itself every week, so that one that breaks something is left out alone.
#
#   scripts/update.sh list      name the parts, each with what it raises; a
#                               crate with a breaking version is one of its own
#   scripts/update.sh <part>    raise it, with everything that is generated
set -euo pipefail
cd "$(dirname "$0")/.."

# Held back, each until its reason is gone:
#   datafusion  has to be the version that Lance uses
#   duroxide    our store is the SQL of exactly this version
#   turso       is pinned to a commit until 0.9.0 is out
held_crates=(datafusion duroxide turso)
# A package of npm is taken when it is three days old, since one with something
# bad in it passes every test and is mostly found in its first days. cargo has
# no such switch; there the commit has to be read.
days=3
# Version 15 wants the deployment described for a tool that replaces wrangler.
held_adapter=14

pkgs() { # packages of the locked nixpkgs, --, command
  local packages=()
  while [ "$1" != -- ]; do packages+=("nixpkgs#$1"); shift; done
  nix shell --inputs-from . "${packages[@]}" -c "${@:2}"
}
in_shell() { nix develop .#default -c "$@"; }

breaking_crates() {
  local exclude=()
  for crate in "${held_crates[@]}"; do exclude+=(--exclude "$crate"); done
  pkgs cargo cargo-edit -- cargo upgrade --dry-run --incompatible allow --compatible ignore "${exclude[@]}" 2>/dev/null |
    awk '/^====/ {on = 1; next} on && NF >= 5 {print $1}'
}

cargo_nix() { nix run .#regenerate-cargo-nix; }
bun_nix() { nix run .#regenerate-bun-nix; }
newest() { curl -fsS "https://registry.npmjs.org/$1" | pkgs jq -- jq -r "$2"; }

case ${1:?usage: update.sh list|<part>} in
  list)
    printf '%s\t%s\n' rust 'Rust' crates 'the crates to their newest compatible versions'
    breaking_crates | sed '/^datastar$/d; s/.*/crate:&\t&/'
    printf '%s\t%s\n' \
      datastar "Datastar's file and its crate" \
      page "the page's packages" \
      tools 'the packages for tests and releases' \
      docs "the documentation site's packages" \
      playwright 'Playwright'
    ;;
  rust)
    version=$(curl -fsS https://static.rust-lang.org/dist/channel-rust-stable.toml | sed -n '/^\[pkg.rust\]/,/^version/s/^version = "\([0-9.]*\).*/\1/p')
    sed -i.old "s/^channel = .*/channel = \"$version\"/" rust-toolchain.toml
    rm rust-toolchain.toml.old
    ;;
  crates)
    pkgs cargo -- cargo update
    cargo_nix
    ;;
  crate:*)
    pkgs cargo cargo-edit -- cargo upgrade --incompatible allow --compatible ignore --package "${1#crate:}"
    pkgs cargo -- cargo metadata --format-version 1 >/dev/null
    cargo_nix
    ;;
  datastar)
    nix run .#datastar -- fetch latest
    pkgs cargo cargo-edit -- cargo upgrade --incompatible allow --package datastar
    pkgs cargo -- cargo metadata --format-version 1 >/dev/null
    cargo_nix
    ;;
  page)
    (cd web-components && CI=true pkgs pnpm -- pnpm "--config.minimum-release-age=$((days * 1440))" update --latest --lockfile-only --ignore-scripts)
    git diff --quiet -- web-components && exit 0
    old=$(sed -n '/fetchPnpmDeps/,/hash/s/.*hash = "\(.*\)";/\1/p' modules/rust.nix)
    sed -i.old "s|$old|sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=|" modules/rust.nix
    rm modules/rust.nix.old
    # Another evaluator may answer to `nix` and not show the hash.
    new=$( ("$(command -v nix-stock || echo nix)" build --no-link .#frontendAssets 2>&1 || true) | sed -n 's/.*got: *\(sha256-.*\)/\1/p')
    [ -n "$new" ] || { echo "Nix named no hash for the packages of web-components" >&2; exit 1; }
    sed -i.old "s|sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=|$new|" modules/rust.nix
    rm modules/rust.nix.old
    ;;
  tools)
    pkgs bun -- bun update "--minimum-release-age=$((days * 86400))" --latest --ignore-scripts '!@playwright/test'
    bun_nix
    ;;
  docs)
    adapter=$(newest @astrojs/cloudflare "[.versions | keys[] | select(test(\"^${held_adapter}[.][0-9.]+\$\"))] | sort_by(split(\".\") | map(tonumber)) | last")
    (cd packages/docs && pkgs bun -- bun update "--minimum-release-age=$((days * 86400))" --latest --ignore-scripts '!@playwright/test' '!playwright' '!@astrojs/cloudflare')
    sed -i.old "s|\"@astrojs/cloudflare\": \".*\"|\"@astrojs/cloudflare\": \"$adapter\"|" packages/docs/package.json
    rm packages/docs/package.json.old
    pkgs bun -- bun install --lockfile-only --ignore-scripts
    bun_nix
    ;;
  playwright)
    # The flake with the browsers and the packages move together, and a
    # repository that builds ironstar from its root names that flake there too.
    # So this only says when it is due.
    have=$(sed -n 's|.*playwright-web-flake/\([0-9.]*\)".*|\1|p' flake.nix)
    new=$(git ls-remote --tags https://github.com/pietdevries94/playwright-web-flake | sed -n 's|.*refs/tags/\([0-9.]*\)$|\1|p' | sort -V | tail -1)
    [ "$have" = "$new" ] && exit 0
    echo "Playwright $new is out, here is $have. Set it in the URL of playwright-web-flake wherever a flake.nix names it, then run: just bun playwright-pin" >&2
    exit 1
    ;;
  *)
    echo "no part of this name: $1; see: scripts/update.sh list" >&2
    exit 2
    ;;
esac
