//! People, and what they may do. Follows `spec/Ironstar/People.lean`.
//!
//! ironstar knows a person by a number of its own. He signs in by an account at a sign-in
//! server, and can have several, each linked by himself. A new person may do nothing until
//! somebody gives him a right.

use chrono::{DateTime, Utc};
use ironstar_core::{Decider, DeciderType, EventType, Identifier, IsFinal};
use serde::{Deserialize, Serialize};

use crate::state::SessionState;
use crate::values::{Account, UserId};

/// Whose an account is. One stream for each account, so two sign-ins at the same moment
/// cannot make two people of one: the second finds what the first has written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkCommand {
    /// The sign-in server has said that this person came by this account.
    Link { account: Account, person: UserId },
    /// He gives it up. That he keeps one to come in by is not known here: the others stand
    /// in other streams.
    Unlink { account: Account, person: UserId },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
pub enum LinkEvent {
    Linked { account: Account, person: UserId },
    Unlinked { account: Account },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LinkRefusal {
    /// The account does not belong to this person: it belongs to another, or, when it is to be taken off,
    /// possibly to nobody.
    #[error("this account belongs to someone else")]
    SomeoneElses,
}

pub type LinkDecider<'a> = Decider<'a, LinkCommand, Option<UserId>, LinkEvent, LinkRefusal>;

#[must_use]
pub fn link_decider<'a>() -> LinkDecider<'a> {
    Decider {
        decide: Box::new(|command, owner| match (command, owner) {
            (LinkCommand::Link { account, person }, None) => Ok(vec![LinkEvent::Linked {
                account: account.clone(),
                person: *person,
            }]),
            (LinkCommand::Link { person, .. }, Some(owner)) if person == owner => Ok(vec![]),
            (LinkCommand::Link { .. }, Some(_)) => Err(LinkRefusal::SomeoneElses),
            (LinkCommand::Unlink { account, person }, Some(owner)) if person == owner => {
                Ok(vec![LinkEvent::Unlinked {
                    account: account.clone(),
                }])
            }
            (LinkCommand::Unlink { .. }, _) => Err(LinkRefusal::SomeoneElses),
        }),
        evolve: Box::new(|_, event| match event {
            LinkEvent::Linked { person, .. } => Some(*person),
            LinkEvent::Unlinked { .. } => None,
        }),
        initial_state: Box::new(|| None),
    }
}

/// Who has signed in. An account that belongs to nobody makes a new person. Somebody who is
/// signed in can ask to have another account linked to him; only then does it become his.
///
/// # Errors
///
/// When the account belongs to one person, and shall be linked to another.
pub fn who_came(
    owner: Option<UserId>,
    link_to: Option<UserId>,
    fresh: UserId,
) -> Result<UserId, LinkRefusal> {
    match (owner, link_to) {
        (Some(owner), Some(person)) if owner != person => Err(LinkRefusal::SomeoneElses),
        (Some(person), _) | (None, Some(person)) => Ok(person),
        (None, None) => Ok(fresh),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Right {
    /// To use ironstar: everything that is one's own, and what others have made public.
    Use,
    /// To give rights to others and take them back.
    GiveRights,
}

/// Somebody who may change rights. Without the right to it nobody can be one, so no command
/// can be written that comes from anybody else. What he holds stands in another stream and can be
/// taken from him before the command is stored, so whoever stores it asks for it
/// again, and does not count what the command itself has written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Giver(UserId);

impl Giver {
    #[must_use]
    pub fn of(person: UserId, rights: &[Right]) -> Option<Self> {
        rights.contains(&Right::GiveRights).then_some(Self(person))
    }

    #[must_use]
    pub fn person(&self) -> UserId {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RightCommand {
    Give {
        person: UserId,
        right: Right,
        giver: Giver,
    },
    Take {
        person: UserId,
        right: Right,
        giver: Giver,
    },
}

impl RightCommand {
    #[must_use]
    pub fn giver(&self) -> Giver {
        let (Self::Give { giver, .. } | Self::Take { giver, .. }) = self;
        *giver
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
pub enum RightEvent {
    Given {
        person: UserId,
        right: Right,
        giver: UserId,
    },
    Taken {
        person: UserId,
        right: Right,
        giver: UserId,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RightRefusal {
    /// So somebody always has it.
    #[error("nobody takes from himself the right to give rights")]
    Yourself,
}

pub type RightDecider<'a> = Decider<'a, RightCommand, Vec<Right>, RightEvent, RightRefusal>;

/// One stream for each person, with the rights he was given.
#[must_use]
pub fn right_decider<'a>() -> RightDecider<'a> {
    Decider {
        decide: Box::new(|command, held| {
            Ok(match *command {
                RightCommand::Give {
                    person,
                    right,
                    giver,
                } if !held.contains(&right) => {
                    let giver = giver.person();
                    vec![RightEvent::Given {
                        person,
                        right,
                        giver,
                    }]
                }
                RightCommand::Take {
                    person,
                    right: Right::GiveRights,
                    giver,
                } if giver.person() == person => return Err(RightRefusal::Yourself),
                RightCommand::Take {
                    person,
                    right,
                    giver,
                } if held.contains(&right) => {
                    let giver = giver.person();
                    vec![RightEvent::Taken {
                        person,
                        right,
                        giver,
                    }]
                }
                _ => vec![],
            })
        }),
        evolve: Box::new(|held, event| {
            let mut held = held.clone();
            match *event {
                RightEvent::Given { right, .. } if !held.contains(&right) => held.push(right),
                RightEvent::Given { .. } => {}
                RightEvent::Taken { right, .. } => held.retain(|r| *r != right),
            }
            held
        }),
        initial_state: Box::new(Vec::new),
    }
}

/// What a person may do. The settings name one account whose owner has every right. That is
/// written nowhere in the log, so nobody can take it. Nobody gets a right for coming first.
#[must_use]
pub fn held(named: Option<&Account>, accounts: &[Account], written: Vec<Right>) -> Vec<Right> {
    if named.is_some_and(|named| accounts.contains(named)) {
        vec![Right::Use, Right::GiveRights]
    } else {
        written
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    /// Nobody is signed in: he sees the page for signing in, and nothing else.
    SignIn,
    /// Known, and without the right to use ironstar.
    NoRight(UserId),
    In(UserId, Vec<Right>),
}

/// Asked before every request: a right that was taken is gone with the next one.
pub fn entry(
    session: &SessionState,
    now: DateTime<Utc>,
    rights_of: impl FnOnce(UserId) -> Vec<Right>,
) -> Entry {
    let Some(person) = session.user_at(now) else {
        return Entry::SignIn;
    };
    let rights = rights_of(person);
    if rights.contains(&Right::Use) {
        Entry::In(person, rights)
    } else {
        Entry::NoRight(person)
    }
}

impl Identifier for LinkCommand {
    fn identifier(&self) -> String {
        let (Self::Link { account, .. } | Self::Unlink { account, .. }) = self;
        account.stream()
    }
}

impl Identifier for LinkEvent {
    fn identifier(&self) -> String {
        let (Self::Linked { account, .. } | Self::Unlinked { account }) = self;
        account.stream()
    }
}

impl Identifier for RightCommand {
    fn identifier(&self) -> String {
        let (Self::Give { person, .. } | Self::Take { person, .. }) = self;
        person.to_string()
    }
}

impl Identifier for RightEvent {
    fn identifier(&self) -> String {
        let (Self::Given { person, .. } | Self::Taken { person, .. }) = self;
        person.to_string()
    }
}

impl EventType for LinkEvent {
    fn event_type(&self) -> String {
        match self {
            Self::Linked { .. } => "Linked",
            Self::Unlinked { .. } => "Unlinked",
        }
        .to_owned()
    }
}

impl EventType for RightEvent {
    fn event_type(&self) -> String {
        match self {
            Self::Given { .. } => "Given",
            Self::Taken { .. } => "Taken",
        }
        .to_owned()
    }
}

macro_rules! kind {
    ($kind:literal: $($type:ty),*) => {$(
        impl DeciderType for $type {
            fn decider_type(&self) -> String {
                $kind.to_owned()
            }
        }
    )*};
}
kind!("Account": LinkCommand, LinkEvent);
kind!("Rights": RightCommand, RightEvent);

impl IsFinal for LinkEvent {
    fn is_final(&self) -> bool {
        false
    }
}

impl IsFinal for RightEvent {
    fn is_final(&self) -> bool {
        false
    }
}
