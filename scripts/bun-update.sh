#!/usr/bin/env bash
# Raises every package to its latest version, except those of Playwright, which
# keep the flake's, and writes bun.lock and bun.nix to match.
set -euo pipefail
./scripts/playwright-version.sh check
bun update --latest
(cd packages/docs && bun update --latest)
./scripts/playwright-version.sh pin
bun install --lockfile-only
nix --accept-flake-config run .#regenerate-bun-nix
git --no-pager diff --stat -- package.json packages/docs/package.json bun.lock bun.nix
