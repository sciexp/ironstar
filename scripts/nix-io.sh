#!/usr/bin/env bash
# What the flake gives on this system, by name, and what it takes.
set -euo pipefail
flake=$(nix flake metadata --json)
FLAKE=$(jq -r .resolvedUrl <<<"$flake")
export FLAKE
# shellcheck disable=SC2016 # Nix's own ${}
nix eval --impure --raw --expr '
  let
    flake = builtins.getFlake (builtins.getEnv "FLAKE");
    here = set: set.${builtins.currentSystem} or { };
    list = title: set: "## ${title}\n" + builtins.concatStringsSep "" (map (name: "${name}\n") (builtins.attrNames set)) + "\n";
  in
  list "checks" (here (flake.checks or { }))
  + list "packages" (here (flake.packages or { }))
  + list "devShells" (here (flake.devShells or { }))
  + list "apps" (here (flake.apps or { }))
  + list "overlays" (flake.overlays or { })
  + list "nixosModules" (flake.nixosModules or { })
  + "## formatter\n${(here (flake.formatter or { })).name or "none"}\n\n"
'
echo "## inputs"
jq -r '.locks | .nodes[.root].inputs | keys[]' <<<"$flake"
