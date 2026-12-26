//! Ironstar library - reactive, event-sourced web application framework.
//!
//! # Module Organization
//!
//! - `common`: Shared types across all layers (error codes)
//! - `commands`: What the commands do, and how they ask a server that is running
//! - `config`: Application configuration from environment variables
//! - `domain`: Algebraic types (aggregates, events, commands, values, signals)
//! - `application`: Pure business logic (command/query handlers, projections)
//! - `infrastructure`: Effect implementations (Turso, Lance, Zenoh)
//! - `presentation`: HTTP handlers and hypertext templates
//! - `state`: Application state container with FromRef implementations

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
pub mod common {
    //! Common types shared across all layers.
    pub mod error_code {
        pub use ironstar_core::error_code::ErrorCode;
    }

    pub use error_code::ErrorCode;
}
pub mod config;
pub mod domain;
pub mod infrastructure;
pub mod presentation;
pub mod state;
