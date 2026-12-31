//! The stream of an open page.
//!
//! [`feed`] is what a page asks for: it looks into the log at once and after each notice, and before
//! anything is sent it asks whether the principal may still see it. [`follow`] is the same without a
//! principal. [`patch`] makes of a piece of the page what Datastar puts in its place.

// Whether a request can move between threads is asked through all layers of the database.
#![recursion_limit = "256"]

pub mod asked;
pub mod follow;

use std::fmt::Display;
use std::future::Future;
use std::io;

use axum::response::sse::{Event, Sse};
use datastar::prelude::PatchElements;
use futures::stream::Stream;
use hypertext::Renderable;
use ironstar_door::{NoMore, Principal};

pub use asked::DatastarRequest;
pub use follow::follow;

/// Before the first event of any log, so that a page is sent an empty list too.
pub const NOTHING_SENT: i64 = -1;

/// The stream of a page that this principal has open, for as long as he may stay. `look` is given the
/// place in the log up to which the page knows it, and says the new place and what to send.
///
/// It must only read: it has run before the principal is asked about.
///
/// # Errors
///
/// When he may not stay, or the first look fails.
pub async fn feed<N, L, F, E>(
    principal: Principal,
    notices: N,
    known: i64,
    look: L,
) -> Result<Sse<impl Stream<Item = Result<Event, io::Error>> + Send + use<N, L, F, E>>, NoMore<E>>
where
    N: Stream<Item = ()> + Send + Unpin + 'static,
    L: Fn(i64) -> F + Send + 'static,
    F: Future<Output = Result<(i64, Vec<Event>), E>> + Send + 'static,
    E: std::error::Error + Send + 'static,
    NoMore<E>: Display,
{
    follow(notices, known, move |known| {
        let (principal, next) = (principal.clone(), look(known));
        async move { principal.still(next).await }
    })
    .await
}

/// Puts a piece of the page in the place of the one that has its id.
pub fn patch(piece: impl Renderable) -> Event {
    PatchElements::new(piece.render().into_inner()).into()
}

/// The same, with the place in the log up to which the page knows it then. Nothing is known before
/// the first event.
pub fn patch_at(piece: impl Renderable, place: i64) -> Event {
    let patch = PatchElements::new(piece.render().into_inner());
    if place > 0 {
        patch.id(place.to_string()).into()
    } else {
        patch.into()
    }
}
