//! Keys that act as their person. Follows `spec/Ironstar/Keys.lean`.
//!
//! A person makes a key on the page and gives it to a program. Whoever holds it acts as he, as
//! far as its rights go. The rights are the program's own, by the names it gives them.

use chrono::{DateTime, Utc};
use ironstar_core::{Decider, DeciderType, EventType, Identifier, IsFinal};
use serde::{Deserialize, Serialize};

use crate::values::UserId;

/// What a key may do.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Scope {
    /// Every right of the program, also one that it gets later. What takes its own tick is not in it:
    /// see [`what_it_has`].
    All,
    /// Only the rights with these names. A name that the program no longer knows has no effect.
    Only(Vec<String>),
}

impl Scope {
    #[must_use]
    pub fn has(&self, right: &str) -> bool {
        match self {
            Self::All => true,
            Self::Only(rights) => rights.iter().any(|his| his == right),
        }
    }
}

/// How a right of the program gets into a key, on the page where a person makes one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    /// It is ticked in the form for a new key, so the key has it unless he takes the tick off.
    Set,
    /// It is not ticked there. He ticks it, or "everything", which contains it.
    Unset,
    /// It is not ticked there, and only his own tick on it gives it. "Everything" does not contain
    /// it, for no key, also not when the right is added later.
    OwnOnly,
}

/// What a key has of the rights that the program declares now. By this it is judged, so that nobody
/// takes "everything" for more than it is: it has no right that takes its own tick, and none that is
/// not declared. A right that is declared twice, once with its own tick, takes it.
#[must_use]
pub fn what_it_has<'a>(
    declared: impl Iterator<Item = (&'a str, Tick)> + Clone,
    scope: &Scope,
) -> Scope {
    match scope {
        Scope::All => {
            let own = |right| declared.clone().any(|one| one == (right, Tick::OwnOnly));
            let has = declared.clone().filter(|(right, _)| !own(right));
            Scope::Only(has.map(|(right, _)| right.to_owned()).collect())
        }
        Scope::Only(_) => scope.clone(),
    }
}

/// The hash of a key's text. By it the key is found; the text is kept nowhere.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct KeyHash(pub String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyCommand {
    /// Nothing of it can be changed later; he makes another key.
    Make {
        key: KeyHash,
        person: UserId,
        name: String,
        scope: Scope,
        /// One run uses it at a time, so a new one may speak for an earlier one.
        alone: bool,
        ends: Option<DateTime<Utc>>,
        now: DateTime<Utc>,
    },
    End {
        key: KeyHash,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
// An older program that dropped a field could let a key do more than it may.
#[serde(tag = "type", deny_unknown_fields)]
pub enum KeyEvent {
    Made {
        key: KeyHash,
        person: UserId,
        name: String,
        scope: Scope,
        alone: bool,
        ends: Option<DateTime<Utc>>,
    },
    Ended {
        key: KeyHash,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum KeyRefusal {
    #[error("a key needs a name")]
    NoName,
    #[error("the key has no rights")]
    MayNothing,
    #[error("the key would already have expired")]
    EndedBefore,
    #[error("there is such a key already")]
    Exists,
    #[error("there is no such key")]
    NoKey,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    None,
    Made {
        person: UserId,
        name: String,
        scope: Scope,
        alone: bool,
        ends: Option<DateTime<Utc>>,
    },
    Ended(UserId),
}

/// What is known of the right of a key's person to use the program himself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MayEnter {
    /// He has it now.
    pub now: bool,
    /// It was taken from him at some time after the key was made.
    pub lost: bool,
}

/// What a key brings along for whoever comes in by it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ByKey {
    pub key: KeyHash,
    pub name: String,
    pub scope: Scope,
    pub alone: bool,
}

impl Key {
    /// Whom the key lets in. Whoever loses the right to come in loses his keys too, and does not
    /// get them back with the right.
    #[must_use]
    pub fn principal(
        &self,
        hash: &KeyHash,
        now: DateTime<Utc>,
        may_enter: MayEnter,
    ) -> Option<(UserId, ByKey)> {
        match self {
            Self::Made {
                person,
                name,
                scope,
                alone,
                ends,
            } if ends.is_none_or(|ends| now < ends) && may_enter.now && !may_enter.lost => {
                let by = ByKey {
                    key: hash.clone(),
                    name: name.clone(),
                    scope: scope.clone(),
                    alone: *alone,
                };
                Some((*person, by))
            }
            _ => None,
        }
    }
}

/// How somebody came.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Way {
    /// He is signed in. `proved` is the command for which he has just now proved anew that it is he.
    Page {
        proved: Option<String>,
    },
    Key(ByKey),
}

/// What a command needs. Every command says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Needs<'a> {
    /// One of the program's rights. On the page a person has them all.
    Right(&'a str),
    /// To be done on the page only, by the person himself.
    Page,
    /// And only after he has proved anew that it is he.
    Proof,
    /// Ending a key of this person. He does it himself, on the page.
    EndKey(UserId),
}

/// Whether somebody may give this command.
#[must_use]
pub fn may(person: UserId, way: &Way, command: &str, needs: Needs<'_>) -> bool {
    match (needs, way) {
        (Needs::Right(_) | Needs::Page, Way::Page { .. }) => true,
        (Needs::Right(right), Way::Key(by)) => by.scope.has(right),
        (Needs::Proof, Way::Page { proved }) => proved.as_deref() == Some(command),
        (Needs::EndKey(owner), Way::Page { .. }) => person == owner,
        (Needs::Page | Needs::Proof | Needs::EndKey(_), Way::Key(_)) => false,
    }
}

impl KeyCommand {
    /// Making a key asks for a proof: a minute at somebody's open session would otherwise be
    /// enough for access that lasts. Ending must be quick, and asks for none.
    #[must_use]
    pub fn needs(&self, owner: UserId) -> Needs<'static> {
        match self {
            Self::Make { .. } => Needs::Proof,
            Self::End { .. } => Needs::EndKey(owner),
        }
    }
}

pub type KeyDecider<'a> = Decider<'a, KeyCommand, Key, KeyEvent, KeyRefusal>;

/// One stream for each key.
#[must_use]
pub fn key_decider<'a>() -> KeyDecider<'a> {
    Decider {
        decide: Box::new(|command, key| match (command, key) {
            (
                KeyCommand::Make {
                    key,
                    person,
                    name,
                    scope,
                    alone,
                    ends,
                    now,
                },
                Key::None,
            ) => {
                if name.trim().is_empty() {
                    Err(KeyRefusal::NoName)
                } else if *scope == Scope::Only(vec![]) {
                    Err(KeyRefusal::MayNothing)
                } else if ends.is_some_and(|ends| ends <= *now) {
                    Err(KeyRefusal::EndedBefore)
                } else {
                    Ok(vec![KeyEvent::Made {
                        key: key.clone(),
                        person: *person,
                        name: name.clone(),
                        scope: scope.clone(),
                        alone: *alone,
                        ends: *ends,
                    }])
                }
            }
            (KeyCommand::Make { .. }, _) => Err(KeyRefusal::Exists),
            (KeyCommand::End { key }, Key::Made { .. }) => {
                Ok(vec![KeyEvent::Ended { key: key.clone() }])
            }
            (KeyCommand::End { .. }, Key::Ended(_)) => Ok(vec![]),
            (KeyCommand::End { .. }, Key::None) => Err(KeyRefusal::NoKey),
        }),
        evolve: Box::new(|key, event| match (key, event) {
            (
                Key::None,
                KeyEvent::Made {
                    person,
                    name,
                    scope,
                    alone,
                    ends,
                    ..
                },
            ) => Key::Made {
                person: *person,
                name: name.clone(),
                scope: scope.clone(),
                alone: *alone,
                ends: *ends,
            },
            (Key::Made { person, .. }, KeyEvent::Ended { .. }) => Key::Ended(*person),
            _ => key.clone(),
        }),
        initial_state: Box::new(|| Key::None),
    }
}

impl Identifier for KeyCommand {
    fn identifier(&self) -> String {
        let (Self::Make { key, .. } | Self::End { key }) = self;
        key.0.clone()
    }
}

impl Identifier for KeyEvent {
    fn identifier(&self) -> String {
        let (Self::Made { key, .. } | Self::Ended { key }) = self;
        key.0.clone()
    }
}

impl EventType for KeyEvent {
    fn event_type(&self) -> String {
        match self {
            Self::Made { .. } => "Made",
            Self::Ended { .. } => "Ended",
        }
        .to_owned()
    }
}

impl DeciderType for KeyCommand {
    fn decider_type(&self) -> String {
        "Key".to_owned()
    }
}

impl DeciderType for KeyEvent {
    fn decider_type(&self) -> String {
        "Key".to_owned()
    }
}

impl IsFinal for KeyEvent {
    fn is_final(&self) -> bool {
        matches!(self, Self::Ended { .. })
    }
}
