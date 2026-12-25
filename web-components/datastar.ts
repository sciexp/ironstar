// web-components/datastar.ts
// Datastar entry point for separate bundling with content-hashing.
// This creates datastar.js as its own entry in the manifest,
// allowing proper cache invalidation independent of other bundles.
//
// The file is vendored. datastar.json pins its release, and
// `just bun datastar` writes it.
//
// Includes full engine with all plugins (GET, POST, Bind, On, Show, etc.)
// and auto-initialization via load() and apply().

import "./vendor/datastar.js";
