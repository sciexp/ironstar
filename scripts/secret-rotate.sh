#!/usr/bin/env bash
# Sets one secret in vars/shared.yaml to a value it asks for.
set -euo pipefail
name=${1:?usage: secret-rotate.sh <name>}
read -rsp "New value for $name: " value
echo
if [ -z "$value" ]; then echo "no value given, $name is unchanged" >&2; exit 1; fi
printf '%s' "$value" | jq -Rs . | sops set --value-stdin vars/shared.yaml "[\"$name\"]"
echo "$name is set"
