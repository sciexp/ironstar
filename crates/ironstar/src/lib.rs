//! Ironstar library - reactive, event-sourced web application framework.
//!
//! # Module Organization
//!
//! - `common`: Shared types across all layers (error codes)
//! - `config`: Application configuration from environment variables
//! - `domain`: Algebraic types (aggregates, events, commands, values, signals)
//! - `application`: Pure business logic (command/query handlers, projections)
//! - `infrastructure`: Effect implementations (SQLite, redb, Lance, broadcast)
//! - `pelts`: The command that makes a table of counted pelts
//! - `presentation`: HTTP handlers and hypertext templates
//! - `state`: Application state container with FromRef implementations

pub mod application;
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
pub mod pelts;
pub mod presentation;
pub mod state;
