//! Session domain implementation using fmodel-rust Decider pattern.
//!
//! The Session decider is a pure function that embodies the state machine
//! for managing authentication session lifecycles. It implements the patterns
//! from `spec/Ironstar/Session.lean`.
//!
//! # State Machine
//!
//! ```text
//!                    ┌───────────────┐
//!     Create ───────►│    Active     │◄────────┐
//!                    └───────┬───────┘         │
//!                            │                 │
//!            ┌───────────────┼───────────────┐ │
//!            │               │               │ │
//!        Expire          Invalidate      Refresh
//!            │               │               │ │
//!            ▼               ▼               │ │
//!     ┌──────────┐    ┌─────────────┐        │ │
//!     │ Expired  │    │ Invalidated │────────┘ │
//!     └──────────┘    └─────────────┘          │
//!         (terminal)      (terminal)           │
//!                                              │
//!                     (Refresh extends TTL)────┘
//! ```
//!
//! - `NoSession`: Initial state, no session exists
//! - `Active`: Session is valid and usable
//! - `Expired`: Session TTL exceeded (terminal)
//! - `Invalidated`: Session explicitly terminated (terminal)
//!
//! # Boundary responsibilities
//!
//! The decider is pure; all side effects occur at boundaries:
//! - Talking to the sign-in server
//! - SessionId/UserId generation (UUID creation)
//! - Timestamp injection (clock reads)
//! - TTL enforcement (expiration checks)
//!
//! # Shared Kernel
//!
//! `UserId` is a Shared Kernel type used by both Session and Workspace
//! bounded contexts. It is defined in `ironstar-shared-kernel` and
//! re-exported through this crate's `values` module.

pub mod commands;
pub mod decider;
pub mod door;
pub mod errors;
pub mod events;
pub mod keys;
pub mod people;
pub mod state;
pub mod values;

/// How long a session lasts. After that the person is sent to the sign-in server, which may
/// know him still and send him back at once.
pub const LASTS: chrono::TimeDelta = chrono::TimeDelta::hours(12);

// Re-export public types for ergonomic imports
pub use commands::SessionCommand;
pub use decider::{SessionDecider, session_decider};
pub use door::{Asked, NotTaken, Purpose, SignedOut, Token, Trusted, own_page, take_back};
pub use errors::{SessionError, SessionErrorKind};
pub use events::SessionEvent;
pub use keys::{
    ByKey, Key, KeyCommand, KeyDecider, KeyEvent, KeyHash, KeyRefusal, MayEnter, Needs, Scope, Way,
    key_decider, may,
};
pub use people::{
    Entry, Giver, LinkCommand, LinkEvent, LinkRefusal, Right, RightCommand, RightEvent,
    RightRefusal, entry, held, link_decider, right_decider, who_came,
};
pub use state::{SessionState, SessionStatus};
pub use values::{Account, SessionId, UserId};
