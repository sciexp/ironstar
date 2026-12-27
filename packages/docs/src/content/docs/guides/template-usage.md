---
title: Using as a template
description: How to fork and customize ironstar for your projects
---

This guide explains how to use ironstar as a starting point for your TypeScript monorepo projects.

## Quick start

### Option 1: Clone it

```bash
git clone https://github.com/sciexp/ironstar.git my-project
cd my-project
rm -rf .git
git init
git add .
git commit -m "chore: initial commit from ironstar"
```

Then follow the customization steps below.

### Option 2: Nix flake (coming soon)

```bash
nix flake init --template github:sciexp/ironstar
```

## Package names

This template uses framework-agnostic, purpose-based naming that works for both the template itself and your forked projects.

### Package naming strategy

**Template package:** `@ironstar/docs`

**Why this naming works:**

1. **Framework independence:** No mention of Astro/Starlight - these are implementation details
2. **Template perspective:** Most projects need documentation - immediately useful
3. **Brevity:** Shortest name that still says what the package is for
4. **Pattern clarity:** `@{scope}/{purpose}` scales to multiple packages
5. **Template duality:** Works as both a working deployment and a forkable template

### For your project

When you fork this template, rename the packages to match your organization and project:

**Single-package projects:**
```
@myorg/docs        # If docs are your main/only package
@myorg/api         # If building an API service
@myorg/web         # If building a web application
```

**Multi-package projects:**
```
@mycompany/docs    # Documentation site
@mycompany/api     # API backend
@mycompany/web     # Web frontend
@mycompany/shared  # Shared utilities
```

**Pattern:** Use the package's purpose, not its implementation framework.

## Deployment subdomain patterns

Structure your deployment URLs so that you can add projects and components later.

### Subdomain hierarchy

#### Top-level (reserved, precious namespace)

Reserve these for organization-wide services:

```
example.com              # Main org site
www.example.com          # Main org site
docs.example.com         # Org-wide documentation
api.example.com          # Org-wide API gateway
blog.example.com         # Org blog
```

#### Project-level (one subdomain for each project, its components below it)

Use project subdomains for individual applications:

```
{project}.example.com                      # Project main site
{component}.{project}.example.com          # Project components
```

### Deployment examples

#### Single-package projects

If your project has only one public-facing site:

**Configuration:**
- Package: `@myorg/docs`
- Worker: `myproject`
- Route: `myproject.example.com`

**When to use:**
- Documentation sites
- Simple web applications
- Single-purpose services

#### Multi-package projects

If your project has multiple public-facing components:

**Configuration:**
- Package: `@myorg/docs` → Worker: `myproject-docs` → `docs.myproject.example.com`
- Package: `@myorg/api` → Worker: `myproject-api` → `api.myproject.example.com`
- Package: `@myorg/web` → Worker: `myproject-web` → `www.myproject.example.com`

**When to use:**
- Multi-component architectures
- Clear separation of concerns needed
- Professional multi-service setup

### Template deployment example

**For ironstar:**
- Package: `@ironstar/docs`
- Worker: `ironstar-docs`
- Route: `docs.ironstar.scientistexperience.net`, set in `wrangler.jsonc`; no site stands there yet

**Rationale:**
- Preserves `docs.*` for actual org documentation
- `ironstar` is the identifier of the template project
- Shows project-level subdomain pattern

## Customization checklist

When forking this template, update these files:

### 1. Root package.json

```json
{
  "name": "my-project",
  "description": "Your project description",
  "repository": {
    "type": "git",
    "url": "https://github.com/yourorg/my-project.git"
  },
  "workspaces": ["packages/*"]
}
```

### 2. Package directories

Rename `packages/docs/` to match your package purpose:

```bash
mv packages/docs packages/my-package-name
```

### 3. Package package.json

Update `packages/my-package-name/package.json`:

```json
{
  "name": "@yourorg/my-package-name",
  "description": "Your package description",
  "repository": {
    "type": "git",
    "url": "https://github.com/yourorg/my-project.git"
  },
  "release": {
    "plugins": [
      // ... existing plugins ...
      [
        "semantic-release-major-tag",
        {
          "customTags": [
            "my-package-name-v${major}",
            "my-package-name-v${major}.${minor}"
          ]
        }
      ]
    ]
  }
}
```

### 4. Wrangler configuration

Update `packages/my-package-name/wrangler.jsonc`:

```jsonc
{
  "name": "my-project-package-name",
  "routes": [
    {
      "pattern": "my-project.example.com",
      "custom_domain": true
    }
  ]
}
```

### 5. Workflow, Nix files and recipes

Update the matrix in `.github/workflows/release.yaml`:

```yaml
matrix:
  package:
    - name: my-package-name
      path: packages/my-package-name
```

The directory and the names of the package also appear in recipes, scripts and Nix files.
Find them and replace them with yours:

```bash
git grep -nE 'packages/docs|ironstar-docs|@ironstar/docs|IRONSTAR_DOCS|pkg_dirname='
```

Do not edit `bun.lock` and `bun.nix`, which the search also finds: run `bun install` and `just nix bun-nix`.

Rename the directories `pkgs/by-name/ironstar-docs` and `pkgs/by-name/ironstar-docs-deps` too.

The effects in `modules/effects/herculesCI/` take the names of the packages from the directories in `packages/`.
They pass `ironstar-<directory>` to the scripts, so use that name there, or change `pkgArg` in both effects.
The release effect clones `https://github.com/sciexp/ironstar.git`, so put the address of your repository there.

### 6. Documentation

Update:
- `README.md` - Project name and description
- `packages/my-package-name/README.md` - Package-specific docs

### 7. Flake description

Update `flake.nix`:

```nix
{
  description = "my-project: Your project description";
  # ... rest of flake
}
```

## Verification steps

After customization:

### 1. Install dependencies

```bash
nix develop
bun install
```

### 2. Build and test

```bash
# Build
just docs build

# Run tests
just docs test

# Run in development
just docs dev
```

### 3. Verify Nix flake

```bash
nix flake check --impure
```

### 4. Test semantic-release

```bash
# Dry run to verify configuration
just release dry-run
```

### 5. Update secrets

If using SOPS for secrets management:

Follow [Initial bootstrap](/guides/secrets-management#initial-bootstrap-new-project) in the secrets management guide.
Do not run `just secrets bootstrap` before the preparation described there: the script would break off and delete the new key without having shown it.

## Adding more packages

As your project grows, add additional packages:

### 1. Create package directory

```bash
mkdir -p packages/new-package/src
cd packages/new-package
```

### 2. Create package.json

```json
{
  "name": "@yourorg/new-package",
  "version": "0.0.0-development",
  "private": true,
  "description": "Package description",
  "type": "module",
  "repository": {
    "type": "git",
    "url": "https://github.com/yourorg/my-project.git"
  },
  "license": "MIT",
  "scripts": {
    "build": "...",
    "test": "..."
  },
  "release": {
    "extends": "semantic-release-monorepo",
    "branches": [{ "name": "main" }],
    "npmPublish": false,
    "plugins": [
      // Copy from existing package
    ]
  }
}
```

### 3. Add the package to the release and the deployment

Add to `.github/workflows/release.yaml`:

```yaml
matrix:
  package:
    - name: existing-package
      path: packages/existing-package
    - name: new-package
      path: packages/new-package
```

The effects in `modules/effects/herculesCI/` deploy and release every directory in `packages/`, and call it `ironstar-<directory>`.
The scripts in `modules/apps/deploy-sites/`, `modules/apps/preview-version/` and `modules/apps/release-packages/` know only `ironstar-docs`.
For a new package you need:

- a case in each script
- its paths in the `.nix` file beside each script
- packages like `ironstar-docs` and `ironstar-docs-deps` in `pkgs/by-name/`
- a check with the name of each of these packages, or an entry in `excluded` in `modules/checks/package-set-invariant.nix`, as `ironstar-docs-deps` has
- a new `bun.nix`, which names each package: `just nix bun-nix` makes it from the `bun.lock` that `bun install` writes

Until then its effects fail, and `.github/mergify.yml` requires `nixbot/effects` for a merge.
If the package is not a site, leave it out of `packageNames` in `modules/effects/herculesCI/deploy-sites.nix`.

### 4. Create package-specific config

- `tsconfig.json` extending root config
- Test configuration if needed
- Build configuration

### 5. Install and test

```bash
cd ../..
bun install
bun run --filter '*/new-package' test
```

## Removing template-specific content

After forking, you may want to remove template-specific documentation:

### Optional removals

- `docs/notes/` - Template development notes (safe to remove)
- Template-specific guides (if creating your own)
- Example content in `packages/docs/src/content/docs/`

### Keep these

- `.github/workflows/` - CI/CD automation
- `justfile` - Task automation (customize commands)
- Nix configuration - Development environment

## Enabling releases

When ready for public releases:

### 1. Verify conventional commits

Ensure your team understands and uses [conventional commit format](/reference/architecture#commit-message-conventions).

### 2. Test releases

```bash
just release dry-run
```

### 3. Enable the release

Where a build server runs the effects, `release-<package>` already releases on each push to `main`.
To release from GitHub Actions instead, uncomment the triggers in `.github/workflows/release.yaml`:

```yaml
# Change from:
on:
  workflow_dispatch:
    inputs:
      dry-run:
        default: true

# To:
on:
  push:
    branches:
      - main
  workflow_dispatch:
    inputs:
      dry-run:
        default: false
```

### 4. Verify first release

Push a conventional commit:

```bash
git commit -m "feat(my-package): add initial functionality"
git push
```

If GitHub Actions releases, watch it with `gh run watch`.
On a build server, look at the effect `release-<package>`.

See [Architecture decisions](/reference/architecture#release-configuration) for release strategy details.

## Getting help

### Template issues

If you encounter issues with the template itself:
- Check [GitHub Issues](https://github.com/sciexp/ironstar/issues)
- Open a new issue with reproduction steps

### Project-specific issues

For your forked project:
- Consult the guides in this documentation
- Check the [Nix documentation](https://nixos.org/manual/nix/stable/)
- Review [Bun workspace docs](https://bun.sh/docs/install/workspaces)
- See [semantic-release docs](https://semantic-release.gitbook.io/)

## Next steps

After customization:

1. **Set up CI/CD** - Follow [CI/CD setup guide](/guides/ci-cd-setup)
2. **Configure secrets** - Follow [Secrets management guide](/guides/secrets-management)
3. **Add tests** - Follow [Testing guide](/guides/testing)
4. **Deploy** - Configure Cloudflare Workers or your deployment target
5. **Start building** - Create your application code

Welcome to your new TypeScript monorepo!
