#!/usr/bin/env bash
# Every encrypted file under vars/: validate says whether you can read it,
# update-keys encrypts it for the keys that .sops.yaml names, without asking.
set -euo pipefail
command=${1:?usage: sops-files.sh validate|update-keys}
case $command in validate | update-keys) ;; *) echo "unknown: $command" >&2; exit 2 ;; esac
bad=0
while IFS= read -r file; do
  case $command in
    validate) if sops -d "$file" >/dev/null; then echo "readable: $file"; else echo "NOT readable: $file"; bad=1; fi ;;
    update-keys) sops updatekeys -y "$file" ;;
  esac
done < <(find vars -name '*.yaml' -o -name '*.json')
exit "$bad"
