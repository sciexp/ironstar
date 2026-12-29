//! Signing in, and what a person or his key may do, as pure functions.
//!
//! - [`decider`]: the session, from the sign-in to its end (`spec/Ironstar/Session.lean`)
//! - [`people`]: whose an account is, and which rights a person has (`People.lean`)
//! - [`keys`]: the API keys that act as their person (`Keys.lean`)
//! - [`door`]: what is checked of the sign-in server's ID tokens and logout tokens
//!   (`Door.lean`)
//!
//! # Boundary responsibilities
//!
//! All side effects occur at boundaries:
//! - Talking to the sign-in server, and checking its signatures
//! - SessionId/UserId generation (UUID creation)
//! - Timestamp injection (clock reads)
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
    ByKey, Key, KeyCommand, KeyDecider, KeyEvent, KeyHash, KeyRefusal, MayEnter, Needs, Scope,
    Tick, Way, key_decider, may, what_it_has,
};
pub use people::{
    Entry, Giver, LinkCommand, LinkEvent, LinkRefusal, Right, RightCommand, RightEvent,
    RightRefusal, entry, held, link_decider, right_decider, who_came,
};
pub use state::{SessionState, SessionStatus};
pub use values::{Account, SessionId, UserId};
