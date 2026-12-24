#!/usr/bin/env bash
# The browsers come from the flake input playwright-web-flake, so the packages
# of Playwright need its version: check compares them, pin sets them.
set -euo pipefail
command=${1:?usage: playwright-version.sh check|pin}
want=$(jq -r '.nodes."playwright-web-flake".original.ref // empty' flake.lock)
if [ -z "$want" ]; then echo "flake.lock names no version of playwright-web-flake" >&2; exit 1; fi
bad=0
while read -r file package; do
  have=$(jq -r --arg p "$package" '.devDependencies[$p] // "missing"' "$file")
  if [ "$have" = "$want" ]; then continue; fi
  case $command in
    check) echo "$file: $package is $have, the flake has $want" >&2; bad=1 ;;
    pin)
      new=$(jq --tab --arg p "$package" --arg v "$want" '.devDependencies[$p] = $v' "$file")
      printf '%s\n' "$new" >"$file"
      echo "$file: $package $have -> $want"
      ;;
    *) echo "unknown: $command" >&2; exit 2 ;;
  esac
done <<'EOF'
package.json @playwright/test
packages/docs/package.json @playwright/test
packages/docs/package.json playwright
EOF
if [ "$bad" = 1 ]; then echo "repair it with: just bun playwright-pin" >&2; exit 1; fi
echo "Playwright has the flake's version, $want"
