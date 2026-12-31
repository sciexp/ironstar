//! The page where a person makes and ends his keys, and whoever comes by one.

#[cfg(test)]
#[expect(clippy::expect_used, reason = "tests")]
mod tests;

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

use axum::extract::{Extension, Form};
use axum::response::{IntoResponse, Redirect, Response};
use axum_extra::extract::CookieJar;
use chrono::{DateTime, TimeDelta, Utc};
use hypertext::prelude::*;
use ironstar_session::{KeyHash, Purpose, Scope, Tick, UserId, Way};

use crate::keys::{HisKey, KeyText, NewKey};
use crate::pages::{Door, DoorError, Principal};

/// A right of the program, for its keys.
#[derive(Clone, Copy, Debug)]
pub struct KeyRight {
    /// Its name in the log, which keeps it permanently.
    pub name: &'static str,
    /// What it allows, on the page.
    pub says: &'static str,
    /// The same in a few words, after "to".
    pub short: &'static str,
    /// Whether it is ticked in the form for a new key, and whether "Everything that you may" contains it.
    pub tick: Tick,
}

/// The rights as the rule about "everything" takes them.
pub(crate) fn declared(
    known: &'static [KeyRight],
) -> impl Iterator<Item = (&'static str, Tick)> + Clone {
    known.iter().map(|right| (right.name, right.tick))
}

/// The rights that only his own tick gives.
fn own(known: &[KeyRight]) -> impl Iterator<Item = &KeyRight> {
    known.iter().filter(|right| right.tick == Tick::OwnOnly)
}

/// What "everything" leaves out, to be said behind it.
fn left_out(known: &[KeyRight]) -> String {
    own(known)
        .map(|right| format!(", but not to {}", right.short))
        .collect()
}

/// What a wish for a key begins with, while he is at the sign-in server.
pub(crate) const KEY: &str = "key ";

/// Stands before the name of a right in the form, so that no right is taken for another field.
const MAY: &str = "may:";

/// Whoever ticks everything sees which of the others are in it.
const ALL: &str = "if (el.checked) el.form.querySelectorAll('[name^=\"may:\"]').forEach((one) => { one.checked = !('own' in one.dataset) })";
/// And whoever takes one off does not want everything.
const NOT_ALL: &str = "if (!el.checked) el.form.querySelector('[name=\"may:*\"]').checked = false";

/// Whoever ticks what takes its own tick wants this key to have rights one by one.
const OWN: &str = "if (el.checked) el.form.querySelector('[name=\"may:*\"]').checked = false";

/// How long a new key lasts unless he says otherwise, in days.
const DAYS: i64 = 90;

/// A time to the minute, as everybody reads it alike.
fn say(time: DateTime<Utc>) -> String {
    time.format("%Y-%m-%d %H:%M UTC").to_string()
}

fn short(key: &KeyHash) -> &str {
    key.0.get(..8).unwrap_or_default()
}

/// What a key may do, a line for each.
fn rights(known: &[KeyRight], scope: &Scope) -> Vec<Cow<'static, str>> {
    let Scope::Only(names) = scope else {
        let all = format!(
            "Everything that you may, also what is added later{}.",
            left_out(known)
        );
        return vec![all.into()];
    };
    let his = known.iter().filter(|r| names.iter().any(|n| n == r.name));
    let says: Vec<_> = his.map(|right| right.says.into()).collect();
    if says.is_empty() {
        return vec!["Nothing any more.".into()];
    }
    says
}

pub(crate) async fn page(
    Extension(door): Extension<Arc<Door>>,
    principal: Principal,
) -> Result<Response, DoorError> {
    let now = Utc::now();
    let keys = door.people.keys_of(principal.person, now).await?;
    let known = door.rights;
    let many = keys.len();
    let unset = known.iter().filter(|right| right.tick == Tick::Unset);
    let also: String = unset
        .map(|right| format!(", also to {}", right.short))
        .collect();
    let content = maud! {
        main class="center stack" {
            h1 { "Your keys" }
            p {
                "Whoever has a key of yours is you here, as far as the key goes. Every event says by which key it came. "
                "Signing out ends no key."
            }
            @for his in &keys { (one(known, his)) }
            @if keys.is_empty() { p { "You have none." } }
            @if many > 1 {
                details {
                    summary { "End all" }
                    p { "All " (many) " keys end at once, and whoever uses one loses his access. This cannot be undone." }
                    form method="post" action="/keys/end" {
                        button class="button outlined" type="submit" { "End all " (many) " keys" }
                    }
                }
            }
            h2 { "A new key" }
            form class="stack" method="post" action="/keys" {
                label { "Its name, so that you know it again " input name="name" maxlength="80" required; }
                fieldset class="stack" {
                    legend { "What it may do" }
                    @for right in known {
                        label {
                            input type="checkbox" name=(format!("{MAY}{}", right.name)) value="yes" checked[right.tick == Tick::Set]
                                data-own[right.tick == Tick::OwnOnly] "data-on:change"=(if right.tick == Tick::OwnOnly { OWN } else { NOT_ALL });
                            " " (right.says)
                            @if right.tick != Tick::Set { " " strong { "Only if you tick it." } }
                        }
                    }
                    label {
                        input type="checkbox" name="may:*" value="yes" "data-on:change"=(ALL);
                        " Everything that you may: all of the above" (also) (left_out(known)) ", and what is added later without a tick of its own. It makes no keys and gives no rights. Whoever is root on the machine where this key lies can use it too."
                    }
                }
                label {
                    input type="checkbox" name="alone" value="yes";
                    " One agent uses it, one run at a time."
                }
                label { "It ends after so many days (empty: never) " input type="number" name="days" min="1" max="3650" value=(DAYS); }
                p {
                    "None of this can be changed later: for something else, make another key. If you lose your access here, "
                    "you lose your keys for good, also when you get it back. Making a key asks for your second factor, such as a passkey."
                }
                button class="button filled" type="submit" { "Make it" }
            }
        }
    };
    Ok(door.page("Your keys", content))
}

fn one(known: &[KeyRight], his: &HisKey) -> impl Renderable {
    let is = &his.is;
    let ends = is.ends.map_or("never".to_owned(), say);
    let used = his.used.map_or("never".to_owned(), say);
    maud! {
        section class="stack" {
            h2 { (&is.name) " " code { (short(&his.key)) } }
            @if !his.opens { p { strong { "It does not open now." } } }
            ul { @for says in rights(known, &is.scope) { li { (says) } } }
            @if is.alone { p { "One run uses it at a time." } }
            p { "Ends: " (ends) ". Last used: " (used) "." }
            form method="post" action="/keys/end" {
                input type="hidden" name="key" value=(&his.key.0);
                button class="button outlined" type="submit" { "End it" }
            }
        }
    }
}

/// He wants everything, and beside it something that is never in it. What "everything" is kept as has no
/// place for that, and to leave his tick out without a word would be worse than to make nothing.
fn wants_both(known: &[KeyRight], form: &BTreeMap<String, String>) -> bool {
    form.contains_key("may:*")
        && own(known).any(|right| form.contains_key(&format!("{MAY}{}", right.name)))
}

/// What he has filled in. A right that the program does not have is not taken over.
fn new_key(door: &Door, form: &BTreeMap<String, String>, now: DateTime<Utc>) -> Option<NewKey> {
    let is_set = |name: &str| form.contains_key(name);
    let scope = if is_set("may:*") {
        Scope::All
    } else {
        let chosen = door
            .rights
            .iter()
            .filter(|right| is_set(&format!("{MAY}{}", right.name)));
        Scope::Only(chosen.map(|right| right.name.to_owned()).collect())
    };
    let days = form.get("days").map_or("", |days| days.trim());
    let ends = if days.is_empty() {
        None
    } else {
        let days = days.parse().ok().filter(|days| (1..=3650).contains(days))?;
        Some(now + TimeDelta::days(days))
    };
    let name = form.get("name")?.trim();
    (!name.is_empty() && name.chars().count() <= 80 && scope != Scope::Only(vec![])).then(|| {
        NewKey {
            name: name.to_owned(),
            scope,
            alone: is_set("alone"),
            ends,
        }
    })
}

pub(crate) async fn make(
    Extension(door): Extension<Arc<Door>>,
    principal: Principal,
    jar: CookieJar,
    Form(form): Form<BTreeMap<String, String>>,
) -> Result<Response, DoorError> {
    if wants_both(door.rights, &form) {
        return Err(DoorError::KeyOfBothKinds);
    }
    let new = new_key(&door, &form, Utc::now()).ok_or(DoorError::KeyUnclear)?;
    let wish = serde_json::to_string(&new).map_err(|_| DoorError::KeyUnclear)?;
    let purpose = Purpose::Prove(principal.person, format!("{KEY}{wish}"));
    door.send_to_server(jar, purpose, "/keys").await
}

/// He is back from the server, and has proved that he wants this key.
pub(crate) async fn made(
    door: &Door,
    person: UserId,
    wish: &str,
    new: &str,
) -> Result<Response, DoorError> {
    let new: NewKey = serde_json::from_str(new).map_err(|_| DoorError::KeyUnclear)?;
    let name = new.name.clone();
    let way = Way::Page {
        proved: Some(wish.to_owned()),
    };
    let made = door
        .people
        .make_key(door.name, person, &way, wish, new, Utc::now());
    let text: KeyText = made.await?;
    let title = &format!("The key {name}");
    let content = maud! {
        main class="center stack" {
            h1 { (title) }
            p { "It is shown this once." }
            p { code { (text.once()) } }
            p {
                "Put it where the program that uses it keeps its secrets, and not into a conversation with an agent: "
                "conversations are recorded."
            }
            p { a href="/keys" { "Your keys" } }
        }
    };
    Ok(door.page(title, content))
}

#[derive(serde::Deserialize)]
pub(crate) struct Ends {
    /// All of his, if none is named.
    key: Option<String>,
}

pub(crate) async fn end(
    Extension(door): Extension<Arc<Door>>,
    principal: Principal,
    Form(Ends { key }): Form<Ends>,
) -> Result<Response, DoorError> {
    let way = Way::Page { proved: None };
    let these = match key {
        Some(key) => vec![KeyHash(key)],
        None => {
            let his = door.people.keys_of(principal.person, Utc::now()).await?;
            his.into_iter().map(|his| his.key).collect()
        }
    };
    for key in &these {
        door.people.end_key(principal.person, &way, key).await?;
    }
    Ok(Redirect::to("/keys").into_response())
}
