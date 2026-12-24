#!/usr/bin/env bash
# Uploads the variables that the workflows need from vars/shared.yaml to GitHub.
set -euo pipefail
repo=${1:-$(gh repo view --json nameWithOwner -q .nameWithOwner)}
sops exec-env vars/shared.yaml "gh variable set CACHIX_CACHE_NAME --repo='$repo' --body=\"\$CACHIX_CACHE_NAME\""
PAGER=cat gh variable list --repo="$repo"
