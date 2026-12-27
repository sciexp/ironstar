// web-components/datastar.ts
// Datastar entry point for separate bundling with content-hashing.
// This creates datastar.js as its own entry in the manifest,
// allowing proper cache invalidation independent of other bundles.
//
// The file is vendored. datastar.json pins its release, and
// `just bun datastar` writes it.
//
// It holds the full engine with all plugins, among them GET, POST, Bind, On
// and Show, and initializes itself via load() and apply().

import "./vendor/datastar.js";
