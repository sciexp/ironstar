//! Core domain abstractions for ironstar.
//!
//! This crate contains what the domain crates of ironstar build on: domain traits, error
//! types, validated value objects, error codes, deciders and views.
//!
//! `Decider` and `View` are specified in `spec/Ironstar/Decider.lean`.

mod decider;
pub mod error;
pub mod error_code;
pub mod traits;
pub mod values;

// Re-export core domain traits
pub use error::{DomainError, DomainErrorKind, ValidationError, ValidationErrorKind};
pub use error_code::ErrorCode;
pub use traits::{DeciderType, EventType, IsFinal};
pub use values::BoundedString;

pub use decider::{Decider, DeciderTestSpecification, Identifier, View};
