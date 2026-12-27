---
title: CI/CD setup
description: What checks, deploys and releases ironstar, and what a copy of it has to set up
---

The checks of ironstar are Nix builds.
[nixbot](https://github.com/Mic92/nixbot), a build server, is set up to run them, to deploy the documentation site to Cloudflare Workers, and to release the packages.
It can deploy only once there is a Cloudflare account and the server has its secrets.
The site also has no address yet, so a deployment to production stops with a message.
GitHub Actions does only a few smaller tasks.

:::caution[Before you give secrets to a build server]
The effects described below run for the default branch only.
If you set `effects_on_pull_requests = true` in `nixbot.toml`, they also run for pull requests, with the same secrets.
Whoever can open a pull request can then change an effect so that it sends your secrets away.
Set it only if you trust everybody who can open a pull request.
:::

## What runs where

Where nixbot serves the repository, it runs these:

| What | When |
|------|------|
| All checks in `checks.x86_64-linux` of the flake | Before a merge; `.github/mergify.yml` requires them |
| The effect `deploy-docs` | A push to `main` deploys the site |
| The effect `release-docs` | A push to `main` releases with semantic-release |

An effect is a script that the build server runs. The two are in `modules/effects/herculesCI/`.
`nixbot.toml` says which checks run. With `effects_branches` it can also name other branches for which the effects run.
There `deploy-docs` uploads a preview, and `release-docs` computes the next version.

GitHub Actions runs these workflows from `.github/workflows/`:

| Workflow | What it does | When |
|----------|--------------|------|
| `release.yaml` | Runs semantic-release, by default as a dry run | By hand |
| `cd.yaml` | Tests `scripts/bootstrap.sh` on a fresh GitHub runner | By hand |
| `pr-check.yaml` | Checks that a pull request can be merged fast-forward | On each pull request |
| `pr-merge.yaml` | Merges a pull request fast-forward | On a comment with `/fast-forward` |
| `regenerate-lock-files.yaml` | Regenerates lock files | On pull requests of Renovate |
| `update-flake-inputs.yaml` | Proposes new versions of the flake inputs | Each Monday, and by hand |
| `labeler.yml` | Sets the labels of the repository | On each push to `main` |

The workflows do not run the checks.
If you have no build server, run `just nix check` before you merge, and change `required_checks` in `.github/mergify.yml`, which names the checks of nixbot.

## Prerequisites

1. Cloudflare account with Workers enabled
2. GitHub repository with Actions enabled
3. The development shell of ironstar (`nix develop`), which has SOPS, age and gh

## Step 1: Get a Cloudflare token

### 1.1 Create Cloudflare API Token

1. Visit https://dash.cloudflare.com/profile/api-tokens
2. Click "Create Token"
3. Use "Edit Cloudflare Workers" template or create custom token with:
   - Account.Workers Scripts (Edit)
   - Account.Workers Routes (Edit)
4. Copy the generated token

### 1.2 Get Cloudflare Account ID

1. Visit https://dash.cloudflare.com/
2. Select your account
3. Go to Workers & Pages
4. Find Account ID in the right sidebar

## Step 2: Encrypt your secrets

The `vars/shared.yaml` in the repository is encrypted for the keys of this project, so a copy has to make its own.
The [secrets management guide](/guides/secrets-management#initial-bootstrap-new-project) says how.
Then enter your values with `just secrets edit`:

```yaml
CLOUDFLARE_ACCOUNT_ID: your-actual-account-id
CLOUDFLARE_API_TOKEN: your-actual-api-token
```

The file also has fields for GitGuardian and Cachix, which no workflow reads.

Commit the encrypted file:

```bash
git add .sops.yaml vars/shared.yaml
git commit -m "build: add encrypted secrets"
```

## Step 3: Deploy the site

First put your own names in two files:

- `packages/docs/wrangler.jsonc`: the name of the worker, and its address under `routes`, which is missing today
- `modules/apps/deploy-sites/deploy-sites.sh`: the worker again (`preview_host_segment`), the address (`production_url`, empty today), and the subdomain of the Cloudflare account, `sciexp`

The two recipes below work only once the worker exists at Cloudflare.
In a new Cloudflare account, create it first.
This builds the site and puts it into production at once:

```bash
just secrets run 'cd packages/docs && bun run deploy'
```

This first deployment has not been tried on a new account.

After that, deploy by hand with the recipes:

```bash
# Upload a preview under the name of the branch.
# Commit everything first: `git status` has to show no changes.
just docs deploy-preview

# Put the site into production: the preview of this commit if there is one, else a new build
just docs deploy-production
```

:::caution[Make the preview from a clean checkout]
A preview also contains uncommitted changes to tracked files, but it is marked with the last commit.
`just docs deploy-production` takes the preview with that mark, so the uncommitted changes go into production too.
If you have uploaded such a preview, make a new commit before you deploy.
A second preview of the same commit does not replace the first.
New files are left out until you `git add` them.
:::

Both recipes take the Cloudflare secrets from `vars/shared.yaml`.

A build server that runs the effects does the same by itself.
It has to supply `CLOUDFLARE_API_TOKEN`, `CLOUDFLARE_ACCOUNT_ID` and, for the releases, `GITHUB_TOKEN`, because the effects do not read `vars/shared.yaml`.
The release effect clones `https://github.com/sciexp/ironstar.git`, so put the address of your repository into `modules/effects/herculesCI/release-packages.nix`.
Put it into `repository.url` in `packages/docs/package.json` too, because semantic-release pushes the tags there, and into the `package.json` at the root to match.

## Step 4: Set up the GitHub workflows

These workflows need secrets or variables of the repository:

| Workflow | Secrets | Variables |
|----------|---------|-----------|
| `pr-merge.yaml` | `FAST_FORWARD_PAT` | `FAST_FORWARD_ACTOR` |
| `update-flake-inputs.yaml` | `FLAKE_UPDATER_APP_ID`, `FLAKE_UPDATER_PRIVATE_KEY` | |

Set them with `gh secret set <name>` and `gh variable set <name>`.
What each of the secrets has to be is described in `vars/README.md`.
`FAST_FORWARD_ACTOR` is the GitHub name of the account that `FAST_FORWARD_PAT` belongs to.
`release.yaml` also passes on `SOPS_AGE_KEY`, but nothing uses it, so you do not have to set it.

Try the release as a dry run:

```bash
gh workflow run release.yaml
gh run watch
```

## Troubleshooting

### Deployment fails with "Invalid API token"

Check:
- Token has correct permissions (Workers Scripts Edit, Workers Routes Edit)
- Token has not expired
- Account ID matches your Cloudflare account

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

1. Configure custom domain in Cloudflare
2. Set up monitoring and alerts
3. Add status badges to README
4. Configure additional environments (staging, preview)
5. Add deployment notifications, for example to Slack or Discord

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

- Cloudflare Workers: https://developers.cloudflare.com/workers/
- Wrangler CLI: https://developers.cloudflare.com/workers/wrangler/
- SOPS: https://github.com/getsops/sops
- GitHub Actions: https://docs.github.com/actions
