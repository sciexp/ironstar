---
title: Architecture decisions
description: How ironstar's packages, releases, tools and deployment are arranged, and why
---

This page explains how the packages, releases, tools and deployment of ironstar are arranged.
Which libraries ironstar uses, and why, is in [Decisions](https://github.com/sciexp/ironstar/blob/main/docs/decisions.md).
How the Rust code is divided is in [Crates](https://github.com/sciexp/ironstar/blob/main/crates/README.md).

## Repository structure

- `crates/` holds the Rust code
- `web-components/` holds the scripts and styles of ironstar's web pages, with a `pnpm` lock file of its own
- `packages/` holds the packages of the Bun workspace, today only the documentation site

## Release configuration

### Semantic versioning with semantic-release

ironstar uses [semantic-release](https://semantic-release.gitbook.io/) for automated versioning based on conventional commits.

**Key decisions:**

#### Two ways to release
- The GitHub Actions workflow `release.yaml` starts only by hand, by default as a dry run; its other triggers are commented out
- A build server that runs the effects releases on each push to `main`, with the effect `release-docs`

#### Changelog and versions
- Includes `@semantic-release/changelog` plugin - generates CHANGELOG.md, which is not committed back
- Package.json version remains `"0.0.0-development"`
- Semantic-release determines actual version from commits
- No npm publishing (`npmPublish: false`)

**Rationale:**
- Version in package.json stays as development placeholder
- Actual version comes from git tags

#### Monorepo scoping
- Uses `semantic-release-monorepo` plugin
- Automatically scopes analysis to commits affecting each package
- No manual path filtering needed in CI

**Rationale:**
- Plugin handles per-package change detection automatically

#### Branches
- Releases come from `main`; `packages/docs` also names `beta` for pre-releases
- Versions stand in tags alone; `Cargo.toml` says `0.0.0`, and the `package.json` at the root and in `packages/docs` say `0.0.0-development`

## Tag strategy

### Scoped tags for monorepo packages

**Root-level tags:**
- The root package is set up for the tags `v1.0` and `v1` (`semantic-release-major-tag`), but nothing releases it, so they do not exist

**Package-specific tags:**
- `@ironstar/docs-v1.0.0`, and the moving tags `docs-v1.0` and `docs-v1`
- A future package gets `{name in its package.json}-v1.0.0`; the moving tags have to be listed in its `customTags`

Package tags are created by semantic-release.

## Commit message conventions

### Conventional commits

No check looks at the form of a commit message, so look at it yourself, and in the review of a pull request.
The commit hook `prose-gate-message` judges only the prose of a message.

**Required format:**
```
<type>(<scope>): <subject>
```

**Types:** `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `chore`, `ci`, `build`

**Scopes:** The part of the repository that changes (e.g., `ironstar`, `docs`, `openspec`)

**Breaking changes:**
- Include `BREAKING CHANGE:` in footer, or
- Use `!` after type: `feat(api)!: remove deprecated endpoint`

**Examples:**
```bash
feat(docs): add dark mode toggle
fix(docs): handle null values in query results
docs: update installation guide
```

**Rationale:**
- Semantic-release requires proper format for version bumps

## Workspace configuration

### Bun workspaces

The packages in `packages/` form a Bun workspace.

**Configuration:**
```json
{
  "workspaces": ["packages/*"]
}
```

Shared dependencies are hoisted to the root, and `--filter` selects a package.

**Usage:**
```bash
# Run command in specific package
bun run --filter '@ironstar/docs' dev

# Run command in all packages
bun run --filter '@ironstar/*' test
```

## TypeScript configuration

### Shared base tsconfig

Root `tsconfig.json` provides shared base configuration:

```json
{
  "compilerOptions": {
    "strict": true,
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "bundler"
  }
}
```

Package-specific configs extend the base:

```json
{
  "extends": "../../tsconfig.json",
  "include": ["src/**/*", "tests/**/*"]
}
```

**Rationale:**
- Consistent TypeScript settings across packages
- Package-specific overrides when needed
- Single source of truth for shared compiler options

## Nix development environment

### Flake-based development shell

ironstar uses Nix flakes for reproducible development environments.

**Key components:**
- `flake.nix` - Flake configuration and inputs
- `modules/` - Modular Nix configuration
- `.envrc` - direnv integration for automatic shell activation

**Provided tools:**
- Bun (package manager and runtime)
- Node.js (for compatibility)
- Playwright browsers (for E2E testing)
- Development tools, among them just, gh and sops

**Rationale:**
- Reproducible environments across machines
- Declarative dependency management
- Automatic environment activation with direnv
- No manual tool installation needed

## Testing architecture

### Vitest and Playwright

**Unit and component testing:** Vitest
- Fast test execution
- Astro Container API for component testing
- Built-in coverage reporting

**E2E testing:** Playwright
- Chromium in CI; Chromium and Firefox locally
- Type-safe APIs
- Managed by Nix for reproducibility

**Test co-location:**
- Unit tests next to source files: `foo.test.ts` next to `foo.ts`
- Component tests next to components: `Card.test.ts` next to `Card.astro`
- E2E tests in separate `e2e/` directory

**Rationale:**
- Co-location makes tests easy to find and maintain
- Nix ensures consistent Playwright browser versions

See [Testing guide](/guides/testing) for how to write and run tests.

## Secrets management

### SOPS with age encryption

ironstar uses SOPS (Secrets OPerationS) with age encryption for managing secrets.

**Key architecture:**
- Developer keys for local decryption
- CI key stored in GitHub Secrets
- Encrypted `vars/shared.yaml` committed to repository
- `.sops.yaml` contains public keys only

**Design decisions:**

#### Why store CI_AGE_KEY in vars/shared.yaml?
- Allows rotating SOPS_AGE_KEY GitHub secret from dev workstation
- Still requires dev key to decrypt
- Bitwarden serves as offline backup

#### Why separate `just secrets upload-github-key` from `just secrets setup-github`?
- Avoids a circular dependency: SOPS cannot supply the key that SOPS itself needs
- During rotation, new key may not be in vars/shared.yaml yet
- Supports pasting from Bitwarden during initial bootstrap

See [Secrets management guide](/guides/secrets-management) for workflows and setup.

## CI/CD pipeline

### nixbot and GitHub Actions

The checks are Nix builds, and nixbot, a build server, is set up to run them.
The site has no address yet, so a deployment to production stops with a message.
Once there is a Cloudflare account and the server has the secrets, two effects in `modules/effects/herculesCI/` do the rest:
- `deploy-docs` deploys the site to Cloudflare Workers from `main`
- `release-docs` runs semantic-release from `main`

A new directory in `packages/` gets the same two effects under its own name.
They work only once the scripts in `modules/apps/` know the package.

GitHub Actions has the workflow `release.yaml`, which starts by hand, and others for pull requests, lock files, flake inputs, labels and the bootstrap script.

See [CI/CD setup guide](/guides/ci-cd-setup) for detailed configuration.

## Deployment architecture

### Cloudflare Workers

The docs package deploys as a Cloudflare Worker using the Astro Cloudflare adapter.

**Build process:**
1. Astro builds static site and SSR components
2. Cloudflare adapter creates Worker bundle
3. Wrangler deploys to Cloudflare Workers

**Configuration:**
- `wrangler.jsonc` - Worker name, routes, and settings
- `astro.config.ts` - Cloudflare adapter configuration
- Environment variables from SOPS

SSR is possible for content that is computed for each request; this site is prerendered.

## Design principles

### Framework independence

The name of a package does not mention its framework:
- Package name is `@ironstar/docs` not `@ironstar/starlight`
- Rationale: Astro/Starlight are implementation details that may change

### Type safety and functional patterns

The TypeScript code aims at these patterns:
- Type-safe patterns throughout
- Functional programming where feasible
- No `any` types
- Explicit side effects in type signatures

### Bias toward removal

Documentation and code should:
- Serve current needs, not future maybes
- Be removed when no longer valuable
- Preserve historical content in git history only

**Rationale:**
- Reduces maintenance burden
- Keeps codebase focused
- Git history preserves complete audit trail

## References

- [semantic-release](https://semantic-release.gitbook.io/) - Automated versioning
- [Conventional Commits](https://www.conventionalcommits.org/) - Commit message format
- [Bun workspaces](https://bun.sh/docs/install/workspaces) - Monorepo package management
