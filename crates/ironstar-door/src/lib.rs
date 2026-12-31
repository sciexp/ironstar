//! The door of a program: who is there, by which account he came, and what he may do.
//!
//! [`Door`] holds everything for signing in with a sign-in server. What the program answers stands
//! in one [`List`], from which its routes are made, each behind the entrance. [`open_routes`] and
//! [`principal_routes`] are the door's own pages. What the program gives is its [`Name`] and how a page [`Look`]s.
//!
//! [`own_pages_only`] belongs around the whole program: it refuses what a page of another site
//! asks for in the name of whoever looks at it.
//!
//! A program without signing in has to show that it listens on its own machine only: see
//! [`Local`].

// Whether a request can move between threads is asked through all layers of the database.
#![recursion_limit = "256"]

mod key_pages;
mod keys;
mod list;
mod own_pages;
mod pages;
mod people;
mod server;
mod settings;

pub use key_pages::KeyRight;
pub use keys::{HisKey, KeyText, NewKey};
pub use list::{Command, List, Verb};
pub use own_pages::own_pages_only;
pub use pages::{
    Door, DoorError, Entrance, ForPrincipal, KeyNeeds, Local, Look, Mine, Name, NoMore, NotLocal,
    Principal, open_routes, principal_routes,
};
pub use people::{Known, People, PeopleError};
pub use server::{ServerError, SignInServer};
pub use settings::SignIn;

pub use ironstar_session::{Account, Giver, Right, RightCommand, Scope, Tick, UserId, Way};

/// The tables of the door, for signing in and for keys, in this order. The log has its own.
pub const TABLES: [&str; 2] = [
    ironstar_session_store::SESSIONS_MIGRATION_SQL,
    ironstar_session_store::KEYS_MIGRATION_SQL,
];
