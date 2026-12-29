set working-directory := '..'

import 'common.just'

[default]
[private]
list:
    @just --list secrets

[doc('Print every secret in vars/shared.yaml')]
show:
    @sops -d vars/shared.yaml

[doc('Edit vars/shared.yaml in your editor')]
edit:
    @sops vars/shared.yaml

[doc('Print one secret')]
get name:
    @sops -d --extract '["{{ name }}"]' vars/shared.yaml

[doc('Set one secret; the value stays in the history of your shell, `rotate` asks for it instead')]
set name value:
    @sops set vars/shared.yaml '["{{ name }}"]' '"{{ value }}"'

[doc('Set one secret to a value it asks for')]
rotate name:
    @./scripts/secret-rotate.sh {{ name }}

[doc('Run a command with every secret in its environment')]
run +command:
    @sops exec-env vars/shared.yaml '{{ command }}'

[doc('Say of each encrypted file whether you can read it')]
validate:
    @./scripts/sops-files.sh validate

[doc('Encrypt each file for the keys that .sops.yaml names now, without asking')]
update-keys:
    @./scripts/sops-files.sh update-keys

[doc('Add an age key you have to your own key file')]
add-key:
    @./scripts/sops-add-key.sh

[doc('Make the first or a new age key for dev or ci, from ssh or age')]
bootstrap role="dev" method="ssh":
    @./scripts/sops-bootstrap.sh {{ role }} {{ method }}

[doc('Exchange the age key of dev or ci: a new key, then the old one goes')]
rotate-key role="dev" method="ssh":
    @./scripts/sops-rotate.sh {{ role }} {{ method }}

[doc('Remove the old age key of dev or ci after an exchange')]
finalize-rotation role="dev":
    @./scripts/sops-finalize-rotation.sh {{ role }}

[doc("List the secrets that GitHub's workflows need")]
requirements:
    @./scripts/sops-check-requirements.sh

# At sciexp/ironstar CACHIX_AUTH_TOKEN, FLAKE_UPDATER_APP_ID and
# FLAKE_UPDATER_PRIVATE_KEY were deleted at GitHub on purpose. Running this
# there uploads the first again.
[doc('Upload the secrets and variables to GitHub, without the age key')]
setup-github repo="":
    @./scripts/sops-setup-github.sh {{ repo }}

[doc('Upload the age key to GitHub')]
upload-github-key repo="":
    @./scripts/sops-upload-github-key.sh {{ repo }}
