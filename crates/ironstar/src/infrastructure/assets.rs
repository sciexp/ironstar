//! Asset manifest and static file serving.
//!
//! Dual-mode asset serving:
//! - Debug builds: `ServeDir` on `web/dist` of the working tree, if that folder exists
//! - Otherwise: the embedded files, with immutable cache headers for hashed names

use axum::routing::get;
use axum::{
    Router,
    body::Body,
    extract::Path as UrlPath,
    response::{IntoResponse, Response},
};
use http::{StatusCode, header};
use mime_guess::from_path;
use rust_embed::RustEmbed;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;
use tower_http::services::ServeDir;

/// The built files of the web pages, from web/dist.
///
/// In release builds, files are embedded at compile time.
/// Use `StaticAssets::get(path)` to retrieve file contents.
#[derive(RustEmbed)]
#[folder = "web/dist"]
#[include = "*.js"]
#[include = "*.css"]
#[include = "*.json"]
#[include = "*.svg"]
#[include = "*.ico"]
#[include = "*.png"]
#[include = "*.woff2"]
#[exclude = "*.map"]
pub struct StaticAssets;

/// Asset manifest mapping entry names to hashed filenames.
///
/// Written by web/rolldown.config.ts during the frontend build.
/// The manifest format is a flat object: `{"bundle.js": "bundle.a1b2c3d4.js"}`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct AssetManifest(HashMap<String, String>);

impl AssetManifest {
    /// Load the manifest that belongs to the files served: manifest.json in the
    /// folder they are served from, or the embedded one.
    ///
    /// Returns an empty manifest if the file does not exist, as before the frontend is built.
    pub fn load() -> Self {
        if let Some(folder) = working_tree() {
            return std::fs::read_to_string(folder.join("manifest.json"))
                .ok()
                .and_then(|json| Self::from_json(&json).ok())
                .unwrap_or_default();
        }
        match StaticAssets::get("manifest.json") {
            Some(file) => {
                let json = std::str::from_utf8(&file.data).unwrap_or("{}");
                Self::from_json(json).unwrap_or_default()
            }
            None => Self::default(),
        }
    }

    /// The manifest for one page. The files of a working tree may have been built
    /// again since the start, and then they have other names.
    pub fn current(&self) -> Self {
        if working_tree().is_some() && !self.is_empty() {
            Self::load()
        } else {
            self.clone()
        }
    }

    /// Parse manifest from JSON string.
    ///
    /// # Errors
    /// Returns error if JSON is malformed.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }

    /// Resolve a logical entry name to its hashed filename.
    ///
    /// Returns the hashed filename if found, or the original name as fallback.
    /// This fallback behavior allows development mode to work without a manifest.
    ///
    /// # Example
    /// ```ignore
    /// let manifest = AssetManifest::from_json(r#"{"bundle.js": "bundle.a1b2c3d4.js"}"#)?;
    /// assert_eq!(manifest.resolve("bundle.js"), "bundle.a1b2c3d4.js");
    /// assert_eq!(manifest.resolve("unknown.js"), "unknown.js"); // fallback
    /// ```
    pub fn resolve<'a>(&'a self, entry: &'a str) -> &'a str {
        self.0.get(entry).map(|s| s.as_str()).unwrap_or(entry)
    }

    /// Check if the manifest contains an entry.
    pub fn contains(&self, entry: &str) -> bool {
        self.0.contains_key(entry)
    }

    /// Returns true if manifest is empty (no entries loaded).
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// In a debug build, the built files in the tree that the program was compiled
/// from, if they are there. A program built by Nix finds none.
fn working_tree() -> Option<&'static Path> {
    let folder = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/web/dist"));
    (cfg!(debug_assertions) && folder.exists()).then_some(folder)
}

/// Handler for serving embedded static files.
///
/// Returns file with appropriate Content-Type and Cache-Control headers.
/// Hashed filenames get immutable caching; others get short TTL.
pub async fn static_file_handler(UrlPath(path): UrlPath<String>) -> impl IntoResponse {
    match StaticAssets::get(&path) {
        Some(file) => {
            let mime = from_path(&path).first_or_octet_stream();

            // Hashed files (contain content hash) get immutable caching
            let cache_control = if is_hashed_filename(&path) {
                "public, max-age=31536000, immutable"
            } else {
                "public, max-age=3600"
            };

            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, mime.as_ref())
                .header(header::CACHE_CONTROL, cache_control)
                .body(Body::from(file.data.into_owned()))
                .unwrap_or_else(|_| {
                    (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "Failed to build response",
                    )
                        .into_response()
                })
        }
        None => (StatusCode::NOT_FOUND, "Not Found").into_response(),
    }
}

/// Check if filename appears to be content-hashed.
///
/// Hashed filenames match pattern: name.[hash].ext (e.g., bundle.a1b2c3d4.js)
fn is_hashed_filename(path: &str) -> bool {
    let parts: Vec<&str> = path.split('.').collect();
    // At least 3 parts: name, hash, extension
    // Hash is typically 8+ hex/base64 characters
    parts.len() >= 3
        && parts
            .get(parts.len().saturating_sub(2))
            .is_some_and(|s| s.len() >= 8)
}

/// Create router for static asset serving.
///
/// In debug builds, serves from the folder that the program was compiled from (hot reload),
/// wherever it was started, falling back to embedded assets when absent (nix dev binary).
/// In release builds, always serves embedded assets.
pub fn create_static_router() -> Router {
    if let Some(folder) = working_tree() {
        return Router::new().nest_service(
            "/static",
            ServeDir::new(folder).append_index_html_on_directories(false),
        );
    }

    Router::new().route("/static/{*path}", get(static_file_handler))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(clippy::expect_used)]
    fn test_parse_manifest() {
        let json = r#"{"bundle.js": "bundle-abc123.js", "bundle.css": "bundle-def456.css"}"#;
        let manifest = AssetManifest::from_json(json).expect("valid JSON");

        assert_eq!(manifest.resolve("bundle.js"), "bundle-abc123.js");
        assert_eq!(manifest.resolve("bundle.css"), "bundle-def456.css");
    }

    #[test]
    fn test_fallback_on_missing() {
        let manifest = AssetManifest::default();
        assert_eq!(manifest.resolve("unknown.js"), "unknown.js");
    }

    #[test]
    fn test_empty_manifest() {
        let manifest = AssetManifest::default();
        assert!(manifest.is_empty());
        assert!(!manifest.contains("bundle.js"));
    }

    #[test]
    fn test_is_hashed_filename() {
        assert!(is_hashed_filename("bundle.a1b2c3d4.js"));
        assert!(is_hashed_filename("styles.abc12345.css"));
        assert!(!is_hashed_filename("manifest.json"));
        assert!(!is_hashed_filename("index.html"));
        assert!(!is_hashed_filename("short.ab.js")); // hash too short
    }
}
