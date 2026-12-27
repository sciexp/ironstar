# @ironstar/docs

[![Built with Starlight](https://astro.badg.es/v2/built-with-starlight/tiny.svg)](https://starlight.astro.build)

Whoever changes ironstar needs its tools, its tests and its secrets.
This package has the guides for that, written in Markdown, and builds a website from them. You need it when you change a guide or the site.
If you want to use ironstar, read the [README of the project](../../README.md).

## Tools

- [Astro](https://astro.build) and [Starlight](https://starlight.astro.build) build the site
- [Vitest](https://vitest.dev) runs the unit tests
- [Playwright](https://playwright.dev) runs the browser tests
- [Biome](https://biomejs.dev) formats and lints the code
- [Cloudflare Workers](https://workers.cloudflare.com) is the service to which the site can be deployed

## Project structure

```
packages/docs/
├── src/
│   ├── content/
│   │   └── docs/            # Markdown documentation files
│   ├── components/          # Astro components
│   ├── grammars/            # Highlighting for justfiles
│   └── utils/               # Utility functions
├── public/                  # Static assets (favicon, etc.)
├── e2e/                     # End-to-end tests
├── tests/                   # Unit tests and fixtures
├── astro.config.ts          # Astro configuration
├── wrangler.jsonc           # Cloudflare Workers configuration
├── tsconfig.json            # TypeScript configuration
├── vitest.config.ts         # Vitest configuration
├── playwright.config.ts     # Playwright configuration
└── package.json             # Package dependencies and scripts
```

## Development

### From workspace root

```bash
# Start dev server
just docs dev
# or
bun run --filter '@ironstar/docs' dev

# Build
just docs build
# or
bun run --filter '@ironstar/docs' build
```

### From package directory

```bash
cd packages/docs

# Start dev server
bun run dev

# Build
bun run build

# Preview
bun run preview
```

## Testing

```bash
# Run all tests
bun run test

# Run unit tests
bun run test:unit

# Run E2E tests
bun run test:e2e

# Run in watch mode
bun run test:watch

# Run Playwright UI
bun run test:ui

# Generate coverage
bun run test:coverage
```

## Code quality

```bash
# Format code
bun run format

# Lint code
bun run lint

# Check and fix
bun run check:fix
```

## Deployment

### Cloudflare Workers

```bash
# Preview locally
bun run preview

# Deploy
bun run deploy

# Put the site of this commit into production, from the root
just docs deploy-production
```

## Adding content

Starlight looks for `.md` or `.mdx` files in the `src/content/docs/` directory.
Each file is exposed as a route based on its file name.

### Example

Create `src/content/docs/guides/my-guide.md`:

```markdown
---
title: My Guide
description: A guide for using this feature
---

Content goes here...
```

This will be available at `/guides/my-guide`. The menu lists the guides by name, so add yours to `sidebar` in `astro.config.ts`.

## Adding components

Create Astro components in `src/components/`. Pages that end in `.mdx` can use them:

```astro
---
// src/components/MyComponent.astro
const { title } = Astro.props;
---

<div class="my-component">
  <h2>{title}</h2>
  <slot />
</div>
```

Import it in the page:

```mdx
---
title: Page with Component
---

import MyComponent from '../../components/MyComponent.astro';

<MyComponent title="Hello">
  Content here
</MyComponent>
```

## Learn more

- [Starlight documentation](https://starlight.astro.build/)
- [Astro documentation](https://docs.astro.build)
- [Cloudflare Workers docs](https://developers.cloudflare.com/workers/)
