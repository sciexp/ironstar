---
title: Getting started
description: Set up the development environment of ironstar and its documentation site
---

This guide is for people who work on ironstar.
It sets up the development tools and starts the development server of the documentation site.
How to start ironstar itself is in the [README](https://github.com/sciexp/ironstar#quick-start).

## Prerequisites

Before you begin, ensure you have:

- [Nix](https://nixos.org) with flakes enabled; where there is no Nix, `bash scripts/bootstrap.sh`, run in the clone, installs it
- [direnv](https://direnv.net/) (recommended for automatic shell activation); the same script offers it, and `bash scripts/bootstrap.sh --with-direnv` adds it to a Nix that is there
- [Git](https://git-scm.com/) for version control
- A [GitHub](https://github.com) account (for CI/CD features)

### Enabling Nix flakes

In a Nix that was there before, flakes may be switched off. To enable them, add this to `~/.config/nix/nix.conf`:

```
experimental-features = nix-command flakes
```

Or for NixOS, add to `/etc/nixos/configuration.nix`:

```nix
nix.settings.experimental-features = [ "nix-command" "flakes" ];
```

## Quick setup

### 1. Get the repository

```bash
git clone https://github.com/sciexp/ironstar.git
cd ironstar
```

### 2. Enter the development environment

```bash
# Allow direnv (recommended)
direnv allow

# Or enter manually
nix develop
```

The first time may take a few minutes as Nix downloads dependencies.

### 3. Install the packages of the site

```bash
bun install
```

### 4. Start development server

```bash
just docs dev
```

Visit `http://localhost:4321` in your browser to see the site.

## Repository layout

These are the parts you meet most often:

```
ironstar/
├── crates/                   # The Rust code
│   └── ironstar/web/         # Scripts and styles of the web pages
├── spec/                     # The specification in Lean
├── e2e/                      # Browser tests of ironstar
├── packages/
│   └── docs/                 # This documentation site
│       ├── src/              # Pages and components
│       ├── e2e/              # Browser tests of the site
│       ├── tests/            # Fixtures and types for the tests
│       └── package.json      # Package configuration
├── modules/                  # Nix modules: checks, development shell, deployment
├── justfiles/                # The recipes behind `just`
├── package.json              # Root of the Bun workspace
├── flake.nix                 # Inputs of the Nix flake
└── justfile                  # Lists the areas of the recipes
```

See [Architecture decisions](/reference/architecture) for design rationale.

## Commands for the site

### Development

```bash
# Start dev server
just docs dev

# Build for production
just docs build

# Preview production build
just docs preview
```

### Testing

```bash
# Run all tests
just docs test

# Run unit tests only
just docs test-unit

# Run E2E tests only
just docs test-e2e

# Watch mode
just docs test-watch
```

See [Testing guide](/guides/testing) for how to write and run tests.

### Code quality

```bash
# Format code
just docs fix

# Lint code
just docs lint

# Check and fix
just docs fix
```

### Nix environment

```bash
# Rebuild flake
nix flake check --impure

# Show flake info
nix flake show

# Update dependencies
nix flake update
```

## Before you propose a change

1. **Architecture** - Read [Architecture decisions](/reference/architecture)
2. **Commit messages** - Use [conventional commits](/reference/architecture#commit-message-conventions), from which semantic-release takes the version
3. **Tests** - Run the full test suite before committing

## Common tasks

### Adding a new page

Create a new markdown file in `packages/docs/src/content/docs/`:

```bash
# Create a guide
touch packages/docs/src/content/docs/guides/my-guide.md

# Add frontmatter
cat > packages/docs/src/content/docs/guides/my-guide.md << 'EOF'
---
title: My guide
description: Description of my guide
---

Content here...
EOF
```

The page will be automatically available at `/guides/my-guide/`.

### Adding a package

The directory `packages/` holds the packages of the Bun workspace.
Create `packages/my-package/package.json`, with the `release` section of `packages/docs/package.json` as an example, and a `tsconfig.json` that extends the one at the root.

Every directory in `packages/` also gets the effects `deploy-<directory>` and `release-<directory>`, which nixbot runs.
They call the package `ironstar-<directory>`, but the scripts behind them know only `ironstar-docs`.
So a new package also needs:

- a case in the scripts in `modules/apps/deploy-sites/`, `modules/apps/preview-version/` and `modules/apps/release-packages/`, and its paths in the `.nix` file beside each script
- packages like `ironstar-docs` and `ironstar-docs-deps` in `pkgs/by-name/`
- a check with the name of each of these packages, or an entry in `excluded` in `modules/checks/package-set-invariant.nix`, as `ironstar-docs-deps` has
- an entry in the matrix of `.github/workflows/release.yaml`
- a new `bun.nix`, which names each package: `just nix bun-nix` makes it from the `bun.lock` that `bun install` writes

Without the scripts and the Nix packages, its effects fail.
If the package is not a site, leave it out of `packageNames` in `modules/effects/herculesCI/deploy-sites.nix`.

### Running commands in specific packages

```bash
# Using just (recommended)
just docs dev              # Run dev in docs package

# Using bun directly
bun run --filter '@ironstar/docs' dev
```

### Deploying to Cloudflare Workers

`bun run deploy` uploads the site at once, under the name in `packages/docs/wrangler.jsonc`.
Nobody can open it before that file names an address under `routes`.
`just docs deploy-production` stops until `deploy-sites.sh` names the address too.
First do steps 1 to 3 of the [CI/CD setup guide](/guides/ci-cd-setup).

```bash
# Build and deploy
cd packages/docs
bun run deploy

# Or use justfile
just docs deploy-production
```

See [CI/CD setup guide](/guides/ci-cd-setup) for automated deployment.

## Troubleshooting

### Nix issues

**Problem:** "experimental features not enabled"

**Solution:** Enable flakes in nix configuration (see Prerequisites above)

---

**Problem:** Direnv not activating automatically

**Solution:**
```bash
# Add to ~/.bashrc or ~/.zshrc
eval "$(direnv hook bash)"  # or zsh
```

---

**Problem:** "error: getting status of '/nix/store/...': No such file or directory"

**Solution:** Leave the shell and enter it again. With direnv, run `direnv reload`.
```bash
exit
nix develop
```

### Bun issues

**Problem:** "command not found: bun"

**Solution:** Ensure that you are in the Nix development shell:
```bash
nix develop
```

---

**Problem:** Workspace dependencies not resolving

**Solution:** Reinstall dependencies:
```bash
rm -rf node_modules packages/*/node_modules
bun install
```

### Build issues

**Problem:** "Module not found" during build

**Solution:** Check TypeScript paths and ensure all imports are correct:
```bash
just docs fix  # Run biome check
```

---

**Problem:** Playwright browsers not found

**Solution:** The browsers are managed by Nix. Leave the development shell and enter it again:
```bash
exit  # Exit current shell
nix develop
```

### Test issues

**Problem:** Tests timing out

**Solution:** Increase timeout in test configuration or check for hanging async operations

---

**Problem:** E2E tests failing with "page not found"

**Solution:** Ensure dev server is running or build is complete:
```bash
just docs build  # Build before E2E tests
just docs test-e2e
```

## Getting help

### Documentation

- [CI/CD setup guide](/guides/ci-cd-setup) - Automated deployment
- [Testing guide](/guides/testing) - Unit, component and E2E tests
- [Secrets management guide](/guides/secrets-management) - SOPS workflow
- [Architecture decisions](/reference/architecture) - Design rationale

### External resources

- [Nix manual](https://nixos.org/manual/nix/stable/) - Nix package manager
- [Bun documentation](https://bun.sh/docs) - Bun runtime and package manager
- [Astro documentation](https://docs.astro.build/) - Astro framework
- [Starlight documentation](https://starlight.astro.build/) - Starlight docs framework
- [Vitest documentation](https://vitest.dev/) - Unit testing
- [Playwright documentation](https://playwright.dev/) - E2E testing

### Community

- [GitHub Issues](https://github.com/sciexp/ironstar/issues) - Ask questions, report bugs or request features
