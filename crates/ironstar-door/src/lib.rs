//! The door of a program: who is there, by which account he came, and what he may do.
//!
//! [`Door`] holds everything for signing in with a sign-in server. [`guard`] stands before the
//! pages of the program and lets in who may use it; [`open_routes`] and [`guest_routes`] are the
//! door's own pages. What the program gives is its name and how a page [`Look`]s.

mod pages;
mod people;
mod server;

pub use pages::{
    Door, DoorError, ForGuest, Guest, Look, Mine, NoMore, guard, guest_routes, open_routes,
};
pub use people::{Known, People, PeopleError};
pub use server::{ServerError, SignInServer};
