//! Catalog Decider module.
//!
//! The Catalog Decider keeps which catalog is chosen, and what is said to be in it. Nothing
//! reads the catalog itself.

mod commands;
mod decider;
pub mod errors;
mod events;
mod state;
pub mod values;

// Re-export all public types
pub use commands::CatalogCommand;
pub use decider::{CatalogDecider, catalog_decider};
pub use errors::{CatalogError, CatalogErrorKind};
pub use events::CatalogEvent;
pub use state::CatalogState;
pub use values::{CATALOG_REF_MAX_LENGTH, CatalogMetadata, CatalogRef, DatasetInfo};
