//! The web application ironstar, as a library for its program and its tests.
//!
//! # Module Organization
//!
//! - `commands`: What the commands do, and how they ask a server that is running
//! - `config`: Application configuration from environment variables
//! - `application`: What commands and queries do with the log, the tables and the rules
//! - `infrastructure`: Static files, telemetry, and the scripts for the tables
//! - `presentation`: HTTP handlers and hypertext templates
//! - `state`: Application state container with FromRef implementations
//!
//! The rules of each area are in crates of their own: `ironstar-todo`, `ironstar-workspace`,
//! `ironstar-analytics`, `ironstar-session` and `ironstar-run`.

// Whether a request can move between threads is asked through all layers of the database.
#![recursion_limit = "256"]

/// What this program calls itself. A release is built with its tag's version in
/// `IRONSTAR_VERSION`; any other build has none.
pub const VERSION: &str = match option_env!("IRONSTAR_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

pub mod application;
pub mod commands;
pub mod config;
pub mod infrastructure;
pub mod presentation;
pub mod state;
