---
title: Secrets management
description: Managing encrypted secrets with SOPS and age encryption
---

This guide documents the complete workflow for managing SOPS keys and secrets for the ironstar, supporting both initial bootstrap and key rotation.

## Security architecture

### Key roles

1. **Dev key** (`age1dn8...ghptu3`): Developer workstation key
   - Stored in `~/.config/sops/age/keys.txt`
   - Can be shared among small team (or individual per developer)
   - Can decrypt all secrets in vars/

2. **CI key** (`age1m9m...22j3p8`): GitHub Actions key
   - Stored in GitHub Secrets as `SOPS_AGE_KEY`
   - Backup stored in Bitwarden
   - Can decrypt all secrets in vars/

### Secret categories

1. **Bootstrap secrets** (must exist before SOPS works):
   - `SOPS_AGE_KEY` - GitHub secret containing CI private age key
   - Uploaded directly via `gh secret set`

2. **SOPS-managed secrets** (in `vars/shared.yaml`):
   - `CACHIX_AUTH_TOKEN` - Nix binary cache auth
   - `GITGUARDIAN_API_KEY` - Secret scanning
   - `CLOUDFLARE_API_TOKEN` - Cloudflare Workers deployment
   - `CLOUDFLARE_ACCOUNT_ID` - Cloudflare account
   - `CI_AGE_KEY` - Backup of CI private key (for re-uploading)

3. **GitHub variables** (non-secret):
   - `CACHIX_CACHE_NAME` - Name of cachix cache

### Design decisions

**Why store `CI_AGE_KEY` in vars/shared.yaml?**
- Allows rotating SOPS_AGE_KEY GitHub secret from dev workstation
- Still requires dev key to decrypt
- Bitwarden serves as offline backup

**Why separate `sops-upload-github-key` from `ghsecrets`?**
- Avoids chicken-and-egg: can't use SOPS to get key needed to use SOPS
- During rotation, new key may not be in vars/shared.yaml yet
- Supports pasting from Bitwarden during initial bootstrap

**Why support both SSH and age key generation?**
- If CI needs SSH access (deploy, git push as bot), can derive age key from SSH key
- Single source of truth in Bitwarden
- Age-only is simpler if SSH not needed

## Workflows

### Initial bootstrap (new project)

```bash
# 1. Generate dev key
just secrets bootstrap dev

# Output shows private key - copy to password manager
# Then install locally:
just secrets add-key
# Paste the private key when prompted

# 2. Generate CI key
just secrets bootstrap ci

# Output shows private key - save to Bitwarden
# The recipe automatically adds it to vars/shared.yaml

# 3. Edit secrets with actual values
just secrets edit
# Replace all REPLACE_ME values with actual secrets

# 4. Check requirements
just secrets requirements
# Verify all required secrets are present

# 5. Upload SOPS_AGE_KEY to GitHub
just secrets upload-github-key
# Choose option 2 to extract from vars/shared.yaml

# 6. Upload other secrets to GitHub
just secrets setup-github
# Uploads CACHIX_AUTH_TOKEN, GITGUARDIAN_API_KEY, etc.

# 7. Verify
gh secret list
gh variable list
just secrets show

# 8. Test CI
gh workflow run release.yaml  # a dry run, which needs the key
```

### Key rotation (dev key)

```bash
# Option A: Quick rotation (guided)
just secrets rotate-key dev

# Option B: Manual steps
# 1. Bootstrap new dev key
just secrets bootstrap dev
# Adds as dev-next, saves private key

# 2. Install new key locally
just secrets add-key
# Paste the new private key

# 3. Verify decryption works with new key
just secrets show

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
# Update CI_AGE_KEY field with new private key

# 3. Upload new key to GitHub
just secrets upload-github-key
# Choose option 1, paste from Bitwarden

# 4. Test CI with new key
gh workflow run release.yaml  # a dry run, which needs the key

# 5. Verify workflow succeeds with new key
gh run list --limit 5

# 6. Finalize rotation (remove old key)
just secrets finalize-rotation ci

# 7. Update vars/shared.yaml to remove old CI_AGE_KEY
just secrets edit
# (The old value is fine to keep or remove)
```

### Adding new secrets

```bash
# 1. Edit encrypted file
just secrets edit

# 2. Add new secret
# NEW_SECRET_NAME: new_secret_value

# 3. If needed in CI, upload to GitHub
sops exec-env vars/shared.yaml \
  'gh secret set NEW_SECRET_NAME --body="$NEW_SECRET_NAME"'

# Or add to ghsecrets recipe
```

### Onboarding new developer

```bash
# Option 1: Share existing dev key (small team)
# Send developer the dev private key via secure channel
just secrets add-key
# Paste the shared dev key

# Option 2: Generate individual dev key (recommended)
# 1. Add developer's public key to .sops.yaml
cat >> .sops.yaml << EOF
  - &dev-alice age1abc...xyz
EOF

# Update creation_rules
sed -i '/- \*dev/a\          - \*dev-alice' .sops.yaml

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
# public key: age1m9m...22j3p8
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
- `just secrets setup-github [repo]` - Upload all secrets and variables (except SOPS_AGE_KEY)

### Key management
- `make setup-user` - Generate new age key for current user
- `just secrets add-key` - Add existing age key to local config
- `just secrets update-keys` - Update all encrypted files with current keys from .sops.yaml

### Testing
- `gh workflow run release.yaml` - Start a dry run of the release on GitHub, which needs the key

## File structure

```
.
├── .sops.yaml                    # SOPS config with public keys (committed)
├── vars/
│   ├── shared.yaml              # Encrypted secrets (committed)
│   └── README.md                # Documentation
├── .github/workflows/
│   └── ci.yaml                  # CI workflow that uses SOPS_AGE_KEY
└── justfile                     # Recipes for secret management
```

## Security checklist

- [ ] Dev private keys stored in `~/.config/sops/age/keys.txt` with `600` permissions
- [ ] CI private key backed up in Bitwarden
- [ ] `SOPS_AGE_KEY` GitHub secret set
- [ ] No unencrypted secrets committed to git
- [ ] `.sops.yaml` only contains public keys
- [ ] All secrets in `vars/shared.yaml` have non-REPLACE_ME values
- [ ] GitHub Actions logs don't expose `SOPS_AGE_KEY` or decrypted secrets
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

### CI fails with "could not decrypt data key"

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
  sops exec-env shared.yaml "gh secret set CACHIX_AUTH_TOKEN --repo=$repo --body=\$CACHIX_AUTH_TOKEN"
done
```

## Quick reference

### Common operations

#### First-time setup

```bash
# 1. Generate and install dev key
just secrets bootstrap dev
just secrets add-key  # Paste private key

# 2. Generate CI key
just secrets bootstrap ci
# Save private key to Bitwarden

# 3. Edit secrets
just secrets edit
# Replace all REPLACE_ME values

# 4. Upload to GitHub
just secrets upload-github-key  # Option 2: from vars/shared.yaml
just secrets setup-github       # Other secrets and variables

# 5. Verify
just secrets requirements
gh secret list
gh workflow run release.yaml  # a dry run, which needs the key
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
just secrets show  # Verify works
just secrets finalize-rotation dev
```

#### GitHub sync

```bash
# Check what secrets are needed
just secrets requirements

# Upload SOPS_AGE_KEY
just secrets upload-github-key

# Upload all other secrets and the variables
just secrets setup-github
```

#### Troubleshooting

```bash
# Can't decrypt?
grep "public key:" ~/.config/sops/age/keys.txt
cat .sops.yaml  # Is your key listed?

# Update keys after changing .sops.yaml
just secrets update-keys

# CI failing?
gh secret list | grep SOPS_AGE_KEY
gh run view --log-failed  # Asks which run
```

### Recipe quick reference

| Recipe | Purpose |
|--------|---------|
| `just secrets bootstrap <role>` | Generate new dev/ci key |
| `just secrets rotate-key <role>` | Quick rotation workflow |
| `just secrets finalize-rotation <role>` | Remove old key after rotation |
| `just secrets add-key` | Install key locally |
| `make setup-user` | Generate new age key |
| `just secrets edit` | Edit vars/shared.yaml |
| `just secrets show` | View decrypted secrets |
| `just secrets set <name> <value>` | Set specific secret |
| `just secrets rotate <name>` | Rotate specific secret value |
| `just secrets validate` | Verify all files decrypt |
| `just secrets update-keys` | Update encrypted files after key changes |
| `just secrets requirements` | Show required secrets from workflows |
| `just secrets upload-github-key` | Upload SOPS_AGE_KEY to GitHub |
| `just secrets setup-github` | Upload all secrets/vars to GitHub |

### File locations

| File | Purpose |
|------|---------|
| `.sops.yaml` | SOPS config (public keys only) |
| `vars/shared.yaml` | Encrypted secrets (committed) |
| `~/.config/sops/age/keys.txt` | Your private keys (NOT committed) |
| GitHub Secrets: `SOPS_AGE_KEY` | CI private key |

### Key public keys (from .sops.yaml)

- **Dev**: `age1dn8w7y4t4h23fmeenr3dghfz5qh53jcjq9qfv26km3mnv8l44g0sghptu3`
- **CI**: `age1m9m8h5vqr7dqlmvnzcwshmm4uk8umcllazum6eaulkdp3qc88ugs22j3p8`

### Required secrets (from ci.yaml)

| Secret | Location | Purpose |
|--------|----------|---------|
| `SOPS_AGE_KEY` | GitHub Secret | CI age private key |
| `CACHIX_AUTH_TOKEN` | vars/shared.yaml → GitHub Secret | Nix cache auth |
| `CACHIX_CACHE_NAME` | vars/shared.yaml → GitHub Variable | Nix cache name |
| `GITGUARDIAN_API_KEY` | vars/shared.yaml → GitHub Secret | Secret scanning |
| `CLOUDFLARE_API_TOKEN` | vars/shared.yaml | Cloudflare deploy |
| `CLOUDFLARE_ACCOUNT_ID` | vars/shared.yaml | Cloudflare account |
| `CI_AGE_KEY` | vars/shared.yaml | Backup of SOPS_AGE_KEY |

### Emergency contacts

- Bitwarden: CI key backup
- `.sops.yaml.backup`: Rollback point
- `vars/shared.yaml.backup`: Rollback point
- SOPS-WORKFLOW-GUIDE.md: Full documentation

## References

- [SOPS documentation](https://github.com/getsops/sops)
- [age encryption tool](https://age-encryption.org/)
- [GitHub CLI](https://cli.github.com/)
- [ssh-to-age](https://github.com/Mic92/ssh-to-age)
