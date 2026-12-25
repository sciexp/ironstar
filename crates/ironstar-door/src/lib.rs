//! The door of a program: who is there, by which account he came, and what he may do.
//!
//! [`Door`] holds everything for signing in with a sign-in server. [`guard`] stands before the
//! pages of the program and lets in who may use it; [`open_routes`] and [`guest_routes`] are the
//! door's own pages. What the program gives is its [`Name`] and how a page [`Look`]s.
//!
//! [`own_pages_only`] belongs around the whole program: it refuses what a page of another site
//! asks for in the name of whoever looks at it.
//!
//! A program without signing in has to show that it listens on its own machine only: see
//! [`Local`].

mod key_pages;
mod keys;
mod own_pages;
mod pages;
mod people;
mod server;

pub use key_pages::KeyRight;
pub use keys::{HisKey, KeyText, NewKey};
pub use own_pages::own_pages_only;
pub use pages::{
    Arrival, Door, DoorError, Entrance, ForGuest, Guest, Local, Look, Mine, Name, NoMore, NotLocal,
    guard, guard_with_keys, guest_routes, open_routes,
};
pub use people::{Known, People, PeopleError};
pub use server::{ServerError, SignInServer};
