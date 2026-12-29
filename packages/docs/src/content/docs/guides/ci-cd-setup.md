---
title: CI/CD setup
description: What checks and releases ironstar, and what a copy of it has to set up
---

The checks of ironstar are Nix builds.
[nixbot](https://github.com/Mic92/nixbot), a build server, is set up to run them.
Nothing is deployed or released after a push.
GitHub Actions does only a few smaller tasks.

## What runs where

Where nixbot serves the repository, it runs all checks in `checks.x86_64-linux` of the flake before a merge.
`nixbot.toml` says which checks run, and `.github/mergify.yml` requires them.

GitHub Actions runs these workflows from `.github/workflows/`:

| Workflow | What it does | When |
|----------|--------------|------|
| `release.yaml` | Runs semantic-release, by default as a dry run | By hand |
| `pr-check.yaml` | Checks that a pull request can be merged fast-forward | On each pull request |
| `pr-merge.yaml` | Merges a pull request fast-forward | On a comment with `/fast-forward` |
| `update-flake-inputs.yaml` | Proposes new versions of the flake inputs | Each Monday, and by hand |
| `labeler.yml` | Sets the labels of the repository | On each push to `main` |

The workflows do not run the checks.
If you have no build server, run `just nix check` before you merge, and change `required_checks` in `.github/mergify.yml`, which names the checks of nixbot.

## Prerequisites

1. GitHub repository with Actions enabled
2. The development shell of ironstar (`nix develop`), which has SOPS, age and gh

## Step 1: Encrypt your secrets

The `vars/shared.yaml` in the repository is encrypted for the keys of this project, so a copy has to make its own.
The [secrets management guide](/guides/secrets-management#initial-bootstrap-new-project) says how.
Then enter your values with `just secrets edit`.
The fields for Cloudflare, GitGuardian and Cachix can stay empty, because no workflow reads them.

Commit the encrypted file:

```bash
git add .sops.yaml vars/shared.yaml
git commit -m "build: add encrypted secrets"
```

## Step 2: Set up the GitHub workflows

These workflows need secrets or variables of the repository:

| Workflow | Secrets | Variables |
|----------|---------|-----------|
| `pr-merge.yaml` | `FAST_FORWARD_PAT` | `FAST_FORWARD_ACTOR` |
| `update-flake-inputs.yaml` | `FLAKE_UPDATER_APP_ID`, `FLAKE_UPDATER_PRIVATE_KEY` | |

Set them with `gh secret set <name>` and `gh variable set <name>`.
What each of the secrets has to be is described in `vars/README.md`.
`FAST_FORWARD_ACTOR` is the GitHub name of the account that `FAST_FORWARD_PAT` belongs to.
`release.yaml` also passes on `SOPS_AGE_KEY`, but nothing uses it, so you do not have to set it.

semantic-release pushes the tags to `repository.url` in `packages/docs/package.json`.
Put the address of your repository there, and into the `package.json` at the root to match.
Then try the release as a dry run:

```bash
gh workflow run release.yaml
gh run watch
```

## Troubleshooting

### Build fails with "Module not found"

Check:
- `bun install` succeeded
- All dependencies in `package.json` are correct
- Nix flake is up to date

Run locally:
```bash
nix develop
bun install
just docs build
```

### SOPS cannot decrypt with the CI key

The public key that belongs to `CI_AGE_KEY` has to be the `ci` key in `.sops.yaml`:

```bash
just secrets get CI_AGE_KEY | age-keygen -y
grep '&ci ' .sops.yaml
```

`just secrets validate` says whether you can read each encrypted file yourself.

## Security Notes

1. Never commit unencrypted secrets to the repository
2. Rotate API tokens regularly
3. Use minimal required permissions for tokens
4. Enable branch protection on main branch
5. Review workflow logs for exposed secrets

## Next Steps

After successful setup:

1. Set up monitoring and alerts
2. Add status badges to README

## Useful Commands

```bash
# List workflows
gh workflow list

# View workflow runs
gh run list --workflow=release.yaml

# Start a dry run of the release
gh workflow run release.yaml

# View latest run
gh run view

# Re-run failed workflow
gh run rerun <run-id>
```

## References

- SOPS: https://github.com/getsops/sops
- GitHub Actions: https://docs.github.com/actions
