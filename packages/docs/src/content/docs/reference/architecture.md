---
title: Architecture decisions
description: Key architectural decisions and rationale for ironstar
---

This document explains the key architectural decisions made in this template and the rationale behind them.

## Monorepo structure

### Why packages/ not apps/ + packages/

This template uses a single `packages/` directory rather than separating `apps/` and `packages/`.

**Rationale:**
- Simpler structure appropriate for current scope
- Follows python-nix-template pattern for consistency
- Clear package naming indicates purpose without directory-level categorization
- Can refactor later if needed without breaking the pattern

**When to use apps/ + packages/:**
- Large monorepos with clear app vs library distinction
- When you have 5+ packages needing organizational hierarchy
- When apps consume packages as dependencies

## Release configuration

### Semantic versioning with semantic-release

This template uses [semantic-release](https://semantic-release.gitbook.io/) for automated versioning based on conventional commits.

**Key decisions:**

#### Two ways to release
- The GitHub Actions workflow `release.yaml` starts only by hand, by default as a dry run; its other triggers are commented out
- A build server that runs the effects releases on each push to `main`, with the effect `release-docs`

**Rationale:** The workflow is off by default because template users need time to customize before public releases.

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
- Scales to multiple packages without workflow complexity

#### Branches
- Releases come from `main`; `packages/docs` also names `beta` for pre-releases
- Versions stand in tags alone; `Cargo.toml` says `0.0.0`, and the `package.json` at the root and in `packages/docs` say `0.0.0-development`

**Rationale:**
- Simpler for template users starting out
- Can add other branches later if needed

## Tag strategy

### Scoped tags for monorepo packages

Following python-nix-template pattern with scoped tags:

**Root-level tags:**
- The root package is set up for the tags `v1.0` and `v1` (`semantic-release-major-tag`), but nothing releases it, so they do not exist

**Package-specific tags:**
- `@ironstar/docs-v1.0.0`, and the moving tags `docs-v1.0` and `docs-v1`
- A future package gets `{name in its package.json}-v1.0.0`; the moving tags have to be listed in its `customTags`

**Rationale:**
- Root tags are meant for the version of the whole template
- Package tags track individual package versions
- Clear separation in multi-package repositories
- Package tags are created by semantic-release

## Commit message conventions

### Conventional commits enforced via PR review

This template relies on PR review process rather than pre-commit hooks for commit message validation.

**Required format:**
```
<type>(<scope>): <subject>
```

**Types:** `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `chore`, `ci`, `build`

**Scopes:** Package names (e.g., `docs`, `sqlrooms-hf-ducklake`)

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
- PR review catches malformed commits before merge
- No pre-commit friction during local development
- Semantic-release requires proper format for version bumps

## Workspace configuration

### Bun workspaces

This template uses Bun workspaces for monorepo package management.

**Configuration:**
```json
{
  "workspaces": ["packages/*"]
}
```

**Benefits:**
- Fast package installation and linking
- Shared dependencies hoisted to root
- Simple workspace filtering with `--filter`
- Native TypeScript support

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

This template uses Nix flakes for reproducible development environments.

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
- Vitest is fast and has excellent TypeScript support
- Playwright provides reliable cross-browser testing
- Nix ensures consistent Playwright browser versions

See [Testing guide](/guides/testing) for how to write and run tests.

## Secrets management

### SOPS with age encryption

This template uses SOPS (Secrets OPerationS) with age encryption for managing secrets.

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
The address in `wrangler.jsonc` does not answer yet.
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

**Rationale:**
- Cloudflare Workers provide global edge deployment
- SSR is possible for content that is computed for each request; this site is prerendered
- Cost-effective for documentation sites
- Wrangler provides excellent deployment experience

## Design principles

### Framework independence

The template avoids framework-specific naming:
- Package name is `@ironstar/docs` not `@ironstar/starlight`
- Rationale: Astro/Starlight are implementation details that may change

### Template duality

This repository serves two purposes:
1. Source of ironstar's own documentation site, which is not yet online at the address in `wrangler.jsonc`
2. Forkable template for TypeScript monorepo projects

**Design approach:**
- Use generic, purpose-based naming
- Package structure works for both uses
- Documentation explains both template usage and customization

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
