---
title: Secrets management
description: Managing encrypted secrets with SOPS and age encryption
---

This guide documents the complete workflow for managing SOPS keys and secrets for the ironstar, supporting both initial bootstrap and key rotation.

## Security architecture

### Key roles

1. **Dev key** (`dev` in `.sops.yaml`): Developer workstation key
   - Stored in `~/.config/sops/age/keys.txt`
   - Can be shared among small team (or individual per developer)
   - Can decrypt all secrets in vars/

2. **CI key** (`ci` in `.sops.yaml`): Key for GitHub Actions
   - Stored in GitHub Secrets as `SOPS_AGE_KEY`
   - Backup stored in Bitwarden
   - Can decrypt all secrets in vars/
   - No workflow decrypts with it at present

### Secret categories

1. **Bootstrap secrets** (must exist before SOPS works):
   - `SOPS_AGE_KEY` - GitHub secret containing CI private age key
   - Uploaded directly via `gh secret set`

2. **SOPS-managed secrets** (in `vars/shared.yaml`):
   - `CLOUDFLARE_API_TOKEN` - Cloudflare Workers, which nothing uses at present
   - `CLOUDFLARE_ACCOUNT_ID` - Cloudflare account, which nothing uses at present
   - `CI_AGE_KEY` - Backup of CI private key (for re-uploading)
   - `FLAKE_UPDATER_APP_ID`, `FLAKE_UPDATER_PRIVATE_KEY` - GitHub App that updates the flake inputs
   - `CACHIX_AUTH_TOKEN`, `GITGUARDIAN_API_KEY` - Nix binary cache and secret scanning, which no workflow uses at present

3. **GitHub variables** (non-secret):
   - `CACHIX_CACHE_NAME` - Name of cachix cache
   - `FAST_FORWARD_ACTOR` - Used by `pr-merge.yaml`

### Design decisions

**Why store `CI_AGE_KEY` in vars/shared.yaml?**
- Allows rotating SOPS_AGE_KEY GitHub secret from dev workstation
- Still requires dev key to decrypt
- Bitwarden serves as offline backup

**Why separate `just secrets upload-github-key` from `just secrets setup-github`?**
- Avoids a circular dependency: SOPS cannot supply the key that SOPS itself needs
- During rotation, new key may not be in vars/shared.yaml yet
- Supports pasting from Bitwarden during initial bootstrap

**Why support both SSH and age key generation?**
- If CI needs SSH access (deploy, git push as bot), can derive age key from SSH key
- Single source of truth in Bitwarden
- Age-only is simpler if SSH not needed

## Workflows

### Initial bootstrap (new project)

The `vars/shared.yaml` and `.sops.yaml` in the repository belong to the keys of this project.
In a copy, delete `vars/shared.yaml`, and replace the two public keys in `.sops.yaml` with the placeholders `PLACEHOLDER_DEV` and `PLACEHOLDER_CI` from `scripts/sops-bootstrap.sh`.
If the script finds any other key, it assumes that the key is in use, and adds a second key beside it.

:::caution[The old keys have to go]
An old key that still stands in `.sops.yaml` opens the secrets of your new project to whoever holds it.
If you have already run `just secrets bootstrap` without this preparation, restore the original `.sops.yaml` from git and start with the preparation.
Then replace every secret that you had stored, at the service it belongs to.
:::

```bash
# 1. Generate dev key
just secrets bootstrap dev

# Output shows private key - copy to password manager
# Then install locally:
just secrets add-key
# Paste the age private key when prompted, the line that begins with AGE-SECRET-KEY-
# On a Mac, tell sops where the key file is, here and in each later shell:
export SOPS_AGE_KEY_FILE=~/.config/sops/age/keys.txt

# 2. Generate CI key
just secrets bootstrap ci

# Output shows private key - save to Bitwarden

# 3. Edit secrets with actual values
just secrets edit
# Replace the REPLACE_ME values with actual secrets,
# CI_AGE_KEY with the age private key of step 2, the line that begins with AGE-SECRET-KEY-
# The Cachix and GitGuardian values can stay as they are; nothing uses them at present

# 4. Check requirements
just secrets requirements
# Verify all required secrets are present

# 5. Upload SOPS_AGE_KEY to GitHub
just secrets upload-github-key
# Choose option 2 to extract from vars/shared.yaml

# 6. Upload other secrets to GitHub
# No workflow needs these at present, so you can leave this step out
just secrets setup-github
# Uploads the variable CACHIX_CACHE_NAME, and the Cachix, GitGuardian and Cloudflare secrets

# 7. Verify
gh secret list
gh variable list
just secrets show
```

### Key rotation (dev key)

```bash
# Option A: Quick rotation (guided)
just secrets rotate-key dev
# Before you let it remove the old key, compare the keys as in step 3 below

# Option B: Manual steps
# 1. Bootstrap new dev key
just secrets bootstrap dev
# Adds as dev-next, saves private key

# 2. Install new key locally
just secrets add-key
# Paste the new age private key (AGE-SECRET-KEY-...)

# 3. Check that you saved the new key: its public key has to be in both outputs
# (`just secrets show` also works with the old key, so it does not show this)
age-keygen -y ~/.config/sops/age/keys.txt
grep '&dev-next ' .sops.yaml

# 4. Finalize rotation (remove old key)
just secrets finalize-rotation dev

# 5. Update Bitwarden - mark old key as revoked
```

### Key rotation (CI key)

```bash
# 1. Bootstrap new CI key
just secrets bootstrap ci
# Adds as ci-next, saves private key to Bitwarden

# 2. Add new key to vars/shared.yaml
just secrets edit
# Update CI_AGE_KEY field with the new age private key (AGE-SECRET-KEY-...)

# 3. Check that it is the new key: both show the same public key
just secrets get CI_AGE_KEY | age-keygen -y
grep '&ci-next ' .sops.yaml

# 4. Upload new key to GitHub
just secrets upload-github-key
# Choose option 1, paste from Bitwarden

# 5. The date shows that the secret is new
gh secret list | grep SOPS_AGE_KEY

# 6. Finalize rotation (remove old key)
just secrets finalize-rotation ci
```

A successful run of a workflow does not show that the new key works, because no workflow decrypts with it.

### Adding new secrets

```bash
# 1. Edit encrypted file
just secrets edit

# 2. Add new secret
# NEW_SECRET_NAME: new_secret_value

# 3. If needed in CI, upload to GitHub
sops exec-env vars/shared.yaml \
  'printf %s "$NEW_SECRET_NAME" | gh secret set NEW_SECRET_NAME'

# Or add it to scripts/sops-setup-github.sh
```

### Onboarding new developer

```bash
# Option 1: Share existing dev key (small team)
# Send developer the dev private key via secure channel
just secrets add-key
# Paste the shared dev key

# Option 2: Generate individual dev key (recommended)
# 1. In .sops.yaml, add the developer's public key under `keys`:
#      - &dev-alice age1abc...xyz
#    and `- *dev-alice` below each `- *dev` in creation_rules

# 2. Re-encrypt all files with new key
just secrets update-keys

# 3. Commit and push .sops.yaml

# 4. Developer adds their private key
just secrets add-key
```

### Emergency key recovery

```bash
# If dev key lost but CI key backed up:
# 1. Get CI private key from Bitwarden

# 2. Install as temporary dev key
mkdir -p ~/.config/sops/age
cat >> ~/.config/sops/age/keys.txt << EOF
# Temporary CI key
# public key: age1...
AGE-SECRET-KEY-...
EOF

# 3. Now can decrypt secrets
just secrets show

# 4. Rotate dev key
just secrets bootstrap dev

# 5. Remove temporary CI key from ~/.config/sops/age/keys.txt
```

## Recipe reference

### Bootstrap and rotation
- `just secrets bootstrap <role> [method]` - Generate new key (role: dev|ci, method: age|ssh)
- `just secrets rotate-key <role>` - Quick rotation workflow with guided steps
- `just secrets finalize-rotation <role>` - Remove old key after verifying new one

### Secret management
- `just secrets edit` - Edit vars/shared.yaml (decrypts, opens editor, re-encrypts)
- `just secrets show` - Display decrypted secrets
- `just secrets set <name> <value>` - Set specific secret value
- `just secrets rotate <name>` - Rotate specific secret value
- `just secrets validate` - Verify all encrypted files can be decrypted

### GitHub integration
- `just secrets requirements` - Analyze workflows and show required secrets
- `just secrets upload-github-key [repo]` - Upload SOPS_AGE_KEY to GitHub
- `just secrets setup-github [repo]` - Upload the Cloudflare, Cachix and GitGuardian secrets and `CACHIX_CACHE_NAME`

### Key management
- `age-keygen -o ~/.config/sops/age/keys.txt` - Generate the first age key of the current user
- `just secrets add-key` - Add existing age key to local config
- `just secrets update-keys` - Update all encrypted files with current keys from .sops.yaml

## File structure

```
.
├── .sops.yaml                    # SOPS config with public keys (committed)
├── vars/
│   ├── shared.yaml              # Encrypted secrets (committed)
│   └── README.md                # Documentation
├── scripts/                     # Scripts that the recipes call
└── justfiles/
    └── secrets.just             # Recipes for secret management
```

## Security checklist

- [ ] Dev private keys stored in `~/.config/sops/age/keys.txt` with `600` permissions
- [ ] CI private key backed up in Bitwarden
- [ ] `SOPS_AGE_KEY` GitHub secret set
- [ ] No unencrypted secrets committed to git
- [ ] `.sops.yaml` only contains public keys
- [ ] All secrets in `vars/shared.yaml` have non-REPLACE_ME values
- [ ] GitHub Actions logs do not expose `SOPS_AGE_KEY` or decrypted secrets
- [ ] Key rotation procedure documented and tested
- [ ] Recovery procedure documented (CI key in Bitwarden)

## Troubleshooting

### Cannot decrypt vars/shared.yaml

```bash
# Check if you have a valid key
grep "public key:" ~/.config/sops/age/keys.txt

# Check if your public key is in .sops.yaml
cat .sops.yaml

# Verify file is encrypted
head vars/shared.yaml  # Should show SOPS metadata

# Try decrypting with explicit key
SOPS_AGE_KEY_FILE=~/.config/sops/age/keys.txt sops -d vars/shared.yaml
```

### Check the CI key

```bash
# Verify SOPS_AGE_KEY is set in GitHub
gh secret list | grep SOPS_AGE_KEY

# Verify CI public key in .sops.yaml matches private key
# Get public key from private key:
age-keygen -y <<< "AGE-SECRET-KEY-..."

# Re-upload key
just secrets upload-github-key
```

### Rotation left system in inconsistent state

```bash
# Restore from backup
cp .sops.yaml.backup .sops.yaml

# Or manually fix .sops.yaml
# - Remove -next suffix from new key
# - Remove old key line
# - Update all files
just secrets update-keys
```

## Advanced usage

### SSH-derived keys for CI bot

If CI needs SSH access (e.g., to push commits as bot user):

```bash
# Generate SSH key
ssh-keygen -t ed25519 -f /tmp/ci-bot -N "" -C "ci-bot@ironstar"

# Derive age key
ssh-to-age < /tmp/ci-bot.pub
# Output: age1abc...xyz

# Add to .sops.yaml as ci key

# Save SSH private key to Bitwarden as "ironstar CI SSH key"

# For SOPS, derive age private key
ssh-to-age -private-key -i /tmp/ci-bot
# Output: AGE-SECRET-KEY-...

# Upload to GitHub
echo "AGE-SECRET-KEY-..." | gh secret set SOPS_AGE_KEY

# For SSH access, also upload SSH key
gh secret set CI_SSH_KEY < /tmp/ci-bot

# Clean up
rm /tmp/ci-bot /tmp/ci-bot.pub
```

### Environment-specific secrets (dev/staging/prod)

```yaml
# .sops.yaml
keys:
  - &dev age1dn8...
  - &ci age1m9m...
  - &prod-admin age1xyz...

creation_rules:
  - path_regex: vars/dev\.yaml$
    key_groups:
      - age: [*dev, *ci]

  - path_regex: vars/prod\.yaml$
    key_groups:
      - age: [*prod-admin, *ci]
```

```bash
# Edit environment-specific secrets
sops vars/dev.yaml
sops vars/prod.yaml
```

### Multi-repository shared secrets

For secrets shared across multiple repos (e.g., CACHIX_AUTH_TOKEN):

```bash
# Create shared secrets repo
mkdir ~/.sops-shared
cd ~/.sops-shared

# Copy .sops.yaml and create shared.yaml
cp ~/projects/ironstar/.sops.yaml .
sops shared.yaml

# Upload to multiple repos
for repo in org/repo1 org/repo2; do
  sops exec-env shared.yaml "printf %s \"\$CACHIX_AUTH_TOKEN\" | gh secret set CACHIX_AUTH_TOKEN --repo=$repo"
done
```

## Quick reference

### Common operations

#### First-time setup

```bash
# In a copy, first prepare .sops.yaml and vars/shared.yaml as under "Initial bootstrap"

# 1. Generate and install dev key
just secrets bootstrap dev
just secrets add-key  # Paste private key

# 2. Generate CI key
just secrets bootstrap ci
# Save private key to Bitwarden

# 3. Edit secrets
just secrets edit
# Replace the REPLACE_ME values, CI_AGE_KEY with the age private key of step 2

# 4. Upload to GitHub
just secrets upload-github-key  # Option 2: from vars/shared.yaml
just secrets setup-github       # Cloudflare, Cachix and GitGuardian

# 5. Verify
just secrets requirements
gh secret list
```

#### Daily usage

```bash
# View secrets
just secrets show

# Edit secrets
just secrets edit

# Set specific secret
just secrets set CLOUDFLARE_API_TOKEN "new-value"

# Run command with secrets
just secrets run 'echo $CLOUDFLARE_API_TOKEN'

# Validate all secrets decrypt
just secrets validate
```

#### Key rotation

```bash
# Quick rotation (guided)
just secrets rotate-key dev    # or 'ci'

# Manual rotation
just secrets bootstrap dev
just secrets add-key
age-keygen -y ~/.config/sops/age/keys.txt  # Has to list the dev-next key of .sops.yaml
just secrets finalize-rotation dev
```

#### GitHub sync

```bash
# Check what secrets are needed
just secrets requirements

# Upload SOPS_AGE_KEY
just secrets upload-github-key

# Upload the Cloudflare, Cachix and GitGuardian secrets and CACHIX_CACHE_NAME
just secrets setup-github
```

#### Troubleshooting

```bash
# Can't decrypt?
grep "public key:" ~/.config/sops/age/keys.txt
cat .sops.yaml  # Is your key listed?

# Update keys after changing .sops.yaml
just secrets update-keys

# Is the CI key in GitHub?
gh secret list | grep SOPS_AGE_KEY
```

### Recipe quick reference

| Recipe | Purpose |
|--------|---------|
| `just secrets bootstrap <role>` | Generate new dev/ci key |
| `just secrets rotate-key <role>` | Quick rotation workflow |
| `just secrets finalize-rotation <role>` | Remove old key after rotation |
| `just secrets add-key` | Install key locally |
| `age-keygen -o ~/.config/sops/age/keys.txt` | Generate the first age key |
| `just secrets edit` | Edit vars/shared.yaml |
| `just secrets show` | View decrypted secrets |
| `just secrets set <name> <value>` | Set specific secret |
| `just secrets rotate <name>` | Rotate specific secret value |
| `just secrets validate` | Verify all files decrypt |
| `just secrets update-keys` | Update encrypted files after key changes |
| `just secrets requirements` | Show required secrets from workflows |
| `just secrets upload-github-key` | Upload SOPS_AGE_KEY to GitHub |
| `just secrets setup-github` | Upload the Cloudflare, Cachix and GitGuardian secrets and `CACHIX_CACHE_NAME` |

### File locations

| File | Purpose |
|------|---------|
| `.sops.yaml` | SOPS config (public keys only) |
| `vars/shared.yaml` | Encrypted secrets (committed) |
| `~/.config/sops/age/keys.txt` | Your private keys (NOT committed) |
| GitHub Secrets: `SOPS_AGE_KEY` | CI private key |

### Secrets and where they are used

| Secret | Location | Purpose |
|--------|----------|---------|
| `SOPS_AGE_KEY` | GitHub Secret | CI age private key; no workflow decrypts with it at present |
| `CLOUDFLARE_API_TOKEN` | vars/shared.yaml → GitHub Secret | Cloudflare Workers; nothing uses it at present |
| `CLOUDFLARE_ACCOUNT_ID` | vars/shared.yaml → GitHub Secret | Cloudflare account; nothing uses it at present |
| `CI_AGE_KEY` | vars/shared.yaml | Backup of SOPS_AGE_KEY |
| `FAST_FORWARD_PAT` | GitHub Secret | `pr-merge.yaml` |
| `FLAKE_UPDATER_APP_ID`, `FLAKE_UPDATER_PRIVATE_KEY` | vars/shared.yaml; GitHub Secret where the workflow runs | `update-flake-inputs.yaml` |
| `CACHIX_AUTH_TOKEN` | vars/shared.yaml → GitHub Secret | Not used at present |
| `CACHIX_CACHE_NAME` | vars/shared.yaml → GitHub Variable | Not used at present |
| `GITGUARDIAN_API_KEY` | vars/shared.yaml → GitHub Secret | Not used at present |

`just secrets setup-github` uploads the rows with an arrow (→).
The other GitHub secrets are set with `gh secret set <name>`, and `SOPS_AGE_KEY` with `just secrets upload-github-key`.

In `sciexp/ironstar` itself only `SOPS_AGE_KEY` is set, and GitHub Actions is switched off there.
`CACHIX_AUTH_TOKEN` and the two of the flake updater were deleted there on purpose, and `just secrets setup-github` would upload the first again.

### For recovery

- Bitwarden: CI key backup
- `.sops.yaml.backup`: `.sops.yaml` before the last `just secrets bootstrap`
- `.sops.yaml.pre-finalize`: `.sops.yaml` before the last `just secrets finalize-rotation`

The two backups do not contain `vars/shared.yaml`; restore it from the git commit of the same time.

## References

- [SOPS documentation](https://github.com/getsops/sops)
- [age encryption tool](https://age-encryption.org/)
- [GitHub CLI](https://cli.github.com/)
- [ssh-to-age](https://github.com/Mic92/ssh-to-age)
