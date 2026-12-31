//! What a program adds to the span of the request that it is answering.
//!
//! Each function takes a word that stands in the program's own code, or a number. A text that was
//! made while the program runs, such as one that somebody sent, has not the type for it. Outside a
//! request they do nothing.

use std::cell::RefCell;

use uuid::Uuid;

#[derive(Default)]
pub(crate) struct Told {
    pub(crate) id: Option<Uuid>,
    pub(crate) kind: Option<&'static str>,
    pub(crate) refused: Option<&'static str>,
    pub(crate) failed: Option<&'static str>,
    pub(crate) repeated: bool,
    pub(crate) wrote: i64,
    pub(crate) nothing: bool,
}

tokio::task_local! {
    pub(crate) static TOLD: RefCell<Told>;
}

fn tell(what: impl FnOnce(&mut Told)) {
    let _ = TOLD.try_with(|told| what(&mut told.borrow_mut()));
}

/// The name of the request that is being answered. It stands on its span, on each line that the log
/// has of it and in the answer's header, so whoever shows it to a person shows where to look.
#[must_use]
pub fn request_id() -> Option<Uuid> {
    TOLD.try_with(|told| told.borrow().id).ok().flatten()
}

/// Which command the body held, for a route that takes several. The route's own name is there
/// already, from the program's list of commands.
pub fn kind(command: &'static str) {
    tell(|told| told.kind = Some(command));
}

/// A rule refused what was asked. The first word stays, because whoever is nearest to the rule
/// tells it first.
pub fn refused(rule: &'static str) {
    tell(|told| {
        told.refused.get_or_insert(rule);
    });
}

/// The program could not do what was asked. Here too the first word stays.
pub fn failed(kind: &'static str) {
    tell(|told| {
        told.failed.get_or_insert(kind);
    });
}

/// The command came before under its idempotency key, and nothing was done now.
pub fn repeated() {
    tell(|told| told.repeated = true);
}

/// So many events went into the log.
pub fn wrote(events: usize) {
    let events = i64::try_from(events).unwrap_or(i64::MAX);
    tell(|told| told.wrote = told.wrote.saturating_add(events));
}

/// Somebody has waited, and nothing came. Such a request is asked again at once, so there are many,
/// and a collector can leave them out by this outcome. If the request was refused, failed or wrote
/// something, this counts for nothing.
pub fn nothing_came() {
    tell(|told| told.nothing = true);
}
