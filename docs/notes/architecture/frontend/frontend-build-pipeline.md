# Frontend build pipeline

> A note from December 2025. What holds today is in [decisions](../../../decisions.md).

Ironstar uses Rolldown for JavaScript/CSS bundling, with Open Props design tokens and Open Props UI component library for styling.
This document covers the build configuration, development workflow, and comparison with northstar's Go-based approach.
For CSS cascade layers and Open Props architecture, see `css-architecture.md`.

## Overview

```
web-components/
├── index.ts              # Main entry point
├── styles/
│   ├── main.css          # Entry point: imports Open Props + theme + components
│   ├── theme.css         # Theme layer: app-specific variables from Open Props tokens
│   └── components/       # Copied Open Props UI component CSS (owned by project)
│       ├── button.css
│       ├── card.css
│       ├── dialog.css
│       └── ...
├── components/           # Vanilla web components (TypeScript/JavaScript)
├── types/                # Generated TypeScript (from ts-rs)
├── rolldown.config.ts    # Bundler configuration
├── postcss.config.js     # PostCSS configuration (simpler than Tailwind)
└── package.json

static/dist/              # Build output
├── bundle.[hash].css     # Compiled CSS
├── bundle.[hash].js      # Compiled JS
└── components.[hash].js  # Web component bundle
```

### Local repository references

- **Open Props**: [`argyleink/open-props`](https://github.com/argyleink/open-props) - CSS design tokens and custom properties
- **Open Props UI**: [Open Props UI](https://open-props-ui.netlify.app) - Pure CSS component library (copy-paste ownership model)

## Build architecture diagram

The asset pipeline flows from TypeScript sources through Rolldown bundling to embedded binary distribution:

```
┌─────────────────────────────────────────────────────────────────┐
│                        Source Files                              │
├─────────────────────────────────────────────────────────────────┤
│  web-components/                                                 │
│    ├── index.ts                   (Entry point)                  │
│    ├── styles/main.css            (Open Props imports)           │
│    ├── components/*.ts            (Web components)               │
│    └── types/*.ts                 (Generated from Rust via ts-rs)│
└─────────────────────────────────────────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────────┐
│                      Rolldown Bundler                            │
├─────────────────────────────────────────────────────────────────┤
│  - TypeScript compilation                                        │
│  - PostCSS processing (Open Props imports)                       │
│  - Content-based hashing ([hash] in filenames)                   │
│  - Tree shaking and minification                                 │
│  - Manifest generation (entry → hashed filename mapping)         │
└─────────────────────────────────────────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────────┐
│                      Build Output                                │
├─────────────────────────────────────────────────────────────────┤
│  static/dist/                                                    │
│    ├── bundle.[hash].js          (Compiled JavaScript)           │
│    ├── bundle.[hash].css         (Compiled CSS)                  │
│    ├── components.[hash].js      (Web components bundle)         │
│    └── manifest.json              (Asset lookup table)           │
└─────────────────────────────────────────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────────┐
│                    rust-embed Integration                        │
├─────────────────────────────────────────────────────────────────┤
│  #[derive(RustEmbed)]                                            │
│  #[folder = "static/dist/"]                                      │
│  struct Assets;                                                  │
│                                                                  │
│  - Embeds static/dist/ at compile time                           │
│  - Serves with immutable cache headers in production             │
│  - Lookup via manifest.json for hashed filenames                 │
└─────────────────────────────────────────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────────┐
│                     Binary Distribution                          │
├─────────────────────────────────────────────────────────────────┤
│  target/release/ironstar                                         │
│    - Single binary with embedded assets                          │
│    - No external file dependencies                               │
│    - Cache-Control: max-age=31536000, immutable                  │
└─────────────────────────────────────────────────────────────────┘
```

**Development mode alternative**: In development, `ServeDir` serves files directly from `static/dist/` with `Cache-Control: no-store` headers, bypassing rust-embed for faster iteration.

---

## Rolldown configuration

Rolldown is a Rust-native bundler with Rollup-compatible API.
It provides deterministic builds with content-based hashing.

### Basic configuration

```typescript
// web-components/rolldown.config.ts
import { defineConfig } from 'rolldown';
import postcss from 'rolldown-plugin-postcss';

export default defineConfig({
  input: {
    bundle: 'index.ts',
    components: 'components/index.ts',
  },
  output: {
    dir: '../static/dist',
    format: 'esm',
    // Content-based hashing for cache busting
    entryFileNames: '[name].[hash].js',
    chunkFileNames: '[name].[hash].js',
    assetFileNames: '[name].[hash][extname]',
  },
  plugins: [
    postcss({
      config: './postcss.config.js',
      extract: 'bundle.css',
      minimize: true,
    }),
  ],
});
```

### CSS entry point

See `css-architecture.md` "CSS entry point structure" section for the complete `main.css` organization with Open Props imports and cascade layers.

### TypeScript entry

```typescript
// web-components/index.ts

// Import CSS (processed by PostCSS plugin)
import './styles/main.css';

// Web components auto-register on import
import './components/vega-chart';
import './components/sortable-list';

// Signal type exports for type checking
export type * from './types/TodoSignals';
```

---

## PostCSS configuration

See `css-architecture.md` "PostCSS configuration" section for the complete `postcss.config.js` with Open Props processing, including required plugins for modern CSS features (OKLch colors, light-dark() function, custom media queries).

---

## Development vs production

### Development mode

```bash
# Watch mode with hot reload
cd web-components && pnpm dev
```

Development features:
- Source maps enabled
- No minification
- Fast incremental rebuilds
- Watch mode for file changes

### Production mode

```bash
# Optimized production build
cd web-components && pnpm build
```

Production features:
- Minification enabled
- Tree shaking (unused code removed)
- Content-based hashing for cache busting
- Brotli-compatible output (serve with compression)

---

## Asset serving patterns

### Development (direct file serving)

```rust
// In development, serve files directly with no-cache headers
use tower_http::services::ServeDir;

let static_service = ServeDir::new("static/dist")
    .append_index_html_on_directories(false);

let app = Router::new()
    .nest_service("/static", static_service)
    .layer(SetResponseHeaderLayer::if_not_present(
        CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    ));
```

### Production (hash-based versioning)

In production, use content-based hashing for long-lived caching:

```rust
// Asset manifest for hash lookups
use std::collections::HashMap;

pub struct AssetManifest {
    entries: HashMap<String, String>,  // "bundle.js" -> "bundle.a1b2c3.js"
}

impl AssetManifest {
    pub fn load() -> Self {
        // Load from rolldown's manifest.json
        let manifest = include_str!("../../static/dist/manifest.json");
        // Parse and build lookup table
        // ...
    }

    pub fn path(&self, name: &str) -> &str {
        self.entries.get(name).map(|s| s.as_str()).unwrap_or(name)
    }
}

// In templates
fn page(manifest: &AssetManifest) -> impl Renderable {
    maud! {
        link rel="stylesheet" href=(format!("/static/{}", manifest.path("bundle.css")));
        script type="module" src=(format!("/static/{}", manifest.path("bundle.js")));
    }
}
```

With hash-based versioning, serve with long-lived cache headers:

```rust
let app = Router::new()
    .nest_service("/static", ServeDir::new("static/dist"))
    .layer(SetResponseHeaderLayer::overriding(
        CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=31536000, immutable"),
    ));
```

---

## Comparison with northstar

Northstar uses a Go-native toolchain (gotailwind + esbuild) with Tailwind CSS v4 and DaisyUI.
Ironstar uses Rust-native bundling with Open Props and Open Props UI, representing a different philosophical approach.

| Aspect | Northstar | Ironstar |
|--------|-----------|----------|
| CSS approach | Utility-first (Tailwind) | Design tokens (Open Props) |
| CSS tool | gotailwind (Go CLI) | PostCSS (Node) |
| Component library | DaisyUI (generated classes) | Open Props UI (copy-paste CSS) |
| JS bundler | esbuild (Go) | Rolldown (Rust) |
| JIT compilation | Yes (scans for classes) | No (static tokens) |
| Config style | CSS `@plugin` directives | CSS custom properties |
| Dev workflow | Multi-process (air, gotailwind, esbuild) | Single `rolldown --watch` |
| Asset versioning | hashfs (Go library) | Rolldown built-in `[hash]` |
| Hot reload | HTTP ping from esbuild | Rolldown watch + browser reload |
| Component ownership | Generated by framework | Copy-paste into project |
| Browser requirements | Modern (CSS custom props) | Very modern (OKLch, light-dark()) |

### Philosophical differences

**Utility-first vs Design tokens**: Northstar uses Tailwind's utility-first approach where classes are applied directly in templates.
Ironstar uses design token architecture where CSS custom properties define a system and semantic component classes are built on top.

**Generated vs Owned components**: Northstar's DaisyUI generates component classes via plugin system.
Ironstar copies Open Props UI component CSS directly into the project for full ownership and customization.

**Build complexity**: Northstar requires JIT compilation and class scanning across Rust templates.
Ironstar's Open Props tokens are static constants requiring no compilation step beyond standard PostCSS processing.

**Modern CSS adoption**: Both use modern CSS features, but ironstar pushes further with OKLch color space, `light-dark()` function, and container queries, accepting narrower browser support in exchange for simpler architecture and better developer experience.

---

## Build integration

### Justfile tasks

```justfile
# Frontend development
dev-frontend:
    cd web-components && pnpm dev

# Frontend production build
build-frontend:
    cd web-components && pnpm build

# Generate TypeScript types from Rust
gen-types:
    TS_RS_EXPORT_DIR=web-components/types cargo test --lib

# Full development workflow
dev: gen-types
    process-compose up

# Full production build
build: gen-types build-frontend
    cargo build --release
```

### Package.json scripts

```json
{
  "name": "ironstar-web",
  "type": "module",
  "scripts": {
    "dev": "rolldown --watch",
    "build": "rolldown",
    "typecheck": "tsc --noEmit"
  },
  "dependencies": {
    "open-props": "^2.0.0-beta.5"
  },
  "devDependencies": {
    "rolldown": "^0.x",
    "rolldown-plugin-postcss": "^0.x",
    "postcss": "^8.x",
    "postcss-import": "^16.x",
    "postcss-custom-media": "^10.x",
    "autoprefixer": "^10.x",
    "cssnano": "^6.x",
    "typescript": "^5.x"
  }
}
```

**Note**: `open-props-ui` is NOT an npm dependency.
Component CSS is copied directly into your project from [Open Props UI](https://open-props-ui.netlify.app).
This follows the copy-paste ownership model where you own and customize the component styles.

### Process-compose integration

```yaml
# process-compose.yaml
version: "0.6"

processes:
  frontend:
    command: pnpm dev
    working_dir: ./web-components
    availability:
      restart: on_failure

  backend:
    command: cargo watch -x run
    depends_on:
      frontend:
        condition: process_healthy
    environment:
      RUST_LOG: debug

  types:
    command: cargo watch -s "cargo test --lib"
    availability:
      restart: on_failure
```

---

## Lucide icons integration

Lucide icons are inlined at build time, not loaded at runtime.

### Icon extraction script

```typescript
// web-components/scripts/extract-icons.ts
import { writeFileSync } from 'fs';
import * as icons from 'lucide-static';

const usedIcons = ['Camera', 'Settings', 'User', 'Trash2', 'Edit'];

const output = usedIcons.map(name => {
  const svg = icons[name as keyof typeof icons];
  return `pub const ${name.toUpperCase()}: &str = r#"${svg}"#;`;
}).join('\n');

writeFileSync('../src/presentation/icons.rs', `// Auto-generated\n${output}`);
```

### Usage in Rust templates

```rust
// src/presentation/icons.rs (generated)
pub const CAMERA: &str = r#"<svg>...</svg>"#;
pub const SETTINGS: &str = r#"<svg>...</svg>"#;

// In templates
use crate::presentation::icons;

fn button_with_icon() -> impl Renderable {
    maud! {
        button class="button" {
            (Raw::dangerously_create(icons::CAMERA))
            "Upload"
        }
    }
}
```

---

## Key differences from Tailwind pipeline

Understanding the architectural shift from Tailwind v4 + DaisyUI to Open Props + Open Props UI.

| Aspect | Tailwind v4 + DaisyUI | Open Props + Open Props UI |
|--------|----------------------|---------------------------|
| **Class scanning** | Required via `@source` directives | Not needed - tokens are static |
| **JIT compilation** | Yes - generates CSS on-demand | No - imports pre-defined tokens |
| **CSS generation** | Dynamic based on usage | Static imports only |
| **Theme configuration** | `@plugin` directives in CSS | CSS custom properties in `:root` |
| **Component CSS** | Generated by DaisyUI plugin | Copied into project (owned) |
| **PostCSS plugins** | `@tailwindcss/postcss` (complex) | `postcss-import`, `postcss-custom-media` (simple) |
| **npm dependencies** | `tailwindcss`, `@tailwindcss/postcss`, `daisyui` | `open-props`, standard PostCSS plugins |
| **Component updates** | npm package update | Manual copy from reference repo |
| **Customization** | Override via config or CSS layers | Direct CSS editing (full ownership) |
| **Build speed** | Slower (class scanning + JIT) | Faster (no scanning, static imports) |
| **Bundle size** | Smaller (tree-shaken) | Larger (all imported tokens) |
| **Learning curve** | Learn utility classes | Learn CSS custom properties |
| **Browser support** | Modern browsers | Very modern browsers (OKLch, light-dark()) |

### When to use each approach

**Choose Tailwind + DaisyUI if you need**:
- Rapid prototyping with utility classes
- Extensive pre-built component library
- Automatic tree-shaking for minimal bundle size
- Wide ecosystem of plugins and integrations
- Broader browser support

**Choose Open Props + Open Props UI if you need**:
- Full control over component CSS
- Simpler build pipeline without class scanning
- Modern CSS features (OKLch, light-dark(), container queries)
- Design token architecture
- No framework lock-in

Ironstar chooses Open Props because the project values CSS ownership, modern features, and build simplicity over framework convenience and wide browser support.

---

## Troubleshooting

Common frontend build and development issues with diagnostic steps.

### Rolldown build failures

**Missing dependencies**:
- Run `pnpm install` in `web-components/` directory
- Verify `package.json` integrity and lock file consistency
- Check `node_modules/` exists and is not corrupted

**TypeScript errors**:
- Run `pnpm typecheck` to see detailed type errors
- Check `web-components/tsconfig.json` configuration
- Verify generated types in `web-components/types/` are up-to-date (run `cargo test --lib`)

**Invalid PostCSS syntax**:
- Check `postcss.config.js` for correct plugin configuration
- Verify all `@import` statements reference valid paths
- Ensure `postcss-preset-env` is installed for modern CSS features

### Open Props token issues

**Tokens not resolving**:
- Verify `@import "open-props/style"` is present in `web-components/styles/main.css`
- Check `open-props` is installed via `pnpm install`
- Ensure PostCSS processes imports correctly (check build output)

**PostCSS not processing**:
- Verify `postcss-preset-env` plugin is configured in `postcss.config.js`
- Check that `features` option includes `oklab-function`, `light-dark-function`, and `custom-media-queries`
- Run build with `--verbose` flag to see PostCSS processing steps

**OKLch colors not working**:
- Browser version requirements: Chrome 111+, Firefox 119+, Safari 17+ (all from 2023)
- Check browser DevTools console for CSS parsing errors
- Verify `postcss-preset-env` includes `oklab-function: true` feature

### Hot reload not working

**Backend not running**:
- Check `process-compose logs backend` for errors
- Verify backend is listening on expected port
- Ensure `cargo watch` is installed and working

**SSE connection issues**:
- Verify `/hotreload` endpoint responds (check with `curl http://localhost:PORT/hotreload`)
- Check browser DevTools Network tab for SSE connection status
- Ensure no firewall or proxy blocking SSE connections

**Static assets stale**:
- Check that `static/dist/` directory is being watched by Rolldown
- Verify `pnpm dev` is running and outputting rebuild messages
- Clear browser cache or hard refresh (Cmd+Shift+R / Ctrl+Shift+F5)

### TypeScript type generation issues

**Types not updating**:
- Run `cargo test --lib` manually to trigger ts-rs generation
- Check that tests pass (type generation only happens on successful test runs)
- Verify `TS_RS_EXPORT_DIR=web-components/types` environment variable is set

**Path issues**:
- Check `TS_RS_EXPORT_DIR` environment variable in shell or process-compose config
- Verify path is relative to workspace root or absolute path
- Ensure path separators match OS conventions

**Types directory not created**:
- Ensure `web-components/types/` directory exists before running type generation
- Create manually if needed: `mkdir -p web-components/types`
- Check file permissions on `web-components/` directory

---

## Related documentation

- Lit component bundling: `lit-component-bundling.md` (Rolldown vs esbuild, TypeScript decorators, tree-shaking ECharts)
- CSS architecture: `css-architecture.md` (Open Props design tokens, cascade layers, browser compatibility, Light DOM requirement)
- Signal type contracts: `signal-contracts.md` (TypeScript type generation with ts-rs, datastar signal patterns)
- Open Props tokens: see the Open Props section in `../core/architecture-decisions.md`
- Open Props UI components: see the Open Props UI section in `../core/architecture-decisions.md`
- Rolldown bundler: see the Rolldown section in `../core/architecture-decisions.md`
- Lucide icons: see the Lucide section in `../core/architecture-decisions.md`
- Northstar reference (Tailwind approach): [`zangster300/northstar`](https://github.com/zangster300/northstar)
- Open Props repository: [`argyleink/open-props`](https://github.com/argyleink/open-props)
- Open Props UI repository: [Open Props UI](https://open-props-ui.netlify.app)
