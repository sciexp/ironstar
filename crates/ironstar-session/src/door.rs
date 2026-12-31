//! What passes between ironstar and the sign-in server when somebody signs in, by OpenID
//! Connect with a code. Follows `spec/Ironstar/Door.lean`.
//!
//! The server is known by its address only, whatever program it is. That its signature is
//! right is checked before anything here is asked.

use chrono::{DateTime, TimeDelta, Utc};

use serde::{Deserialize, Serialize};

use crate::state::SessionState;
use crate::values::{Account, UserId};

/// What for a person is sent to the sign-in server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Purpose {
    Enter,
    /// Another account for somebody who is signed in.
    Link(UserId),
    /// He is signed in already and shall prove anew that it is he, for one command.
    Prove(UserId, String),
}

impl Purpose {
    #[must_use]
    pub fn is_proof(&self) -> bool {
        matches!(self, Self::Prove(..))
    }

    /// Whom the account shall belong to, if he has asked for another one. He is asked for only
    /// after a proof by an account that he has already, and must still be signed in when he
    /// comes back. Otherwise a minute at somebody's open session would be enough to be that
    /// person for ever.
    ///
    /// # Errors
    ///
    /// When he is not signed in any more, or somebody else is.
    pub fn link_to(&self, signed_in: Option<UserId>) -> Result<Option<UserId>, NotTaken> {
        match self {
            Self::Link(person) if signed_in == Some(*person) => Ok(Some(*person)),
            Self::Link(_) => Err(NotTaken::NotAsked),
            _ => Ok(None),
        }
    }

    /// For which command it was proved. The account must belong to the person who was asked:
    /// another one who signs in proves nothing for him.
    #[must_use]
    pub fn proved(&self, owner: Option<UserId>) -> Option<&str> {
        match self {
            Self::Prove(person, command) if owner == Some(*person) => Some(command),
            _ => None,
        }
    }
}

/// What ironstar keeps while somebody is at the sign-in server. The three texts are made at
/// random for this one time. The browser holds the same `state`, so an answer that was begun
/// in another browser is not taken.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asked {
    pub state: String,
    pub nonce: String,
    pub verifier: String,
    pub began: DateTime<Utc>,
    /// Where he wanted to go.
    pub back: String,
    pub purpose: Purpose,
}

impl Asked {
    /// How long somebody may take at the sign-in server.
    pub const LASTS: TimeDelta = TimeDelta::minutes(10);
    /// For a proof, and for the account that is linked after one, it is short: somebody else
    /// could wait until the real person signs in, or finish what he has begun.
    pub const PROOF_LASTS: TimeDelta = TimeDelta::minutes(2);

    #[must_use]
    pub fn is_over(&self, now: DateTime<Utc>) -> bool {
        let lasts = match self.purpose {
            Purpose::Enter => Self::LASTS,
            Purpose::Link(_) | Purpose::Prove(..) => Self::PROOF_LASTS,
        };
        self.began + lasts <= now
    }
}

/// What the server says of somebody, after its signature was checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub issuer: String,
    /// Whom it was made for.
    pub audience: Vec<String>,
    pub subject: String,
    pub nonce: Option<String>,
    pub expires: DateTime<Utc>,
    /// When he last signed in at the server, anywhere.
    pub signed_in_at: Option<DateTime<Utc>>,
    /// How. The value "mfa" stands for a second factor of any kind. At some servers it says only that the account
    /// has one, not that he was asked for it this time.
    pub how: Vec<String>,
    /// The server's own session.
    pub session: Option<String>,
}

/// The server that is trusted, and ironstar's name there. Both are settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trusted {
    pub issuer: String,
    pub client: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NotTaken {
    /// Nobody has asked, he has asked in another browser, or the answer came twice.
    #[error("the answer does not match a sign-in that was started in this browser")]
    NotAsked,
    #[error("signing in took too long")]
    TooLate,
    #[error("the answer comes from another server")]
    OtherIssuer,
    /// It was made for another program, or for others besides.
    #[error("the answer was made for another program")]
    NotForUs,
    #[error("the answer belongs to another sign-in: its nonce differs")]
    OtherNonce,
    #[error("the answer is too old")]
    Over,
    /// For a proof: he last signed in before he was asked, or without a second factor.
    #[error("this was no new sign-in, or it was without a second factor")]
    NoProof,
}

impl Token {
    /// How far the server's clock may be ahead of ours.
    pub const AHEAD: TimeDelta = TimeDelta::minutes(1);

    /// For a proof the server is told to ask him again, whatever session it has, and only an
    /// account with a passkey is taken. One gap remains: whoever sits at an open session of
    /// somebody else, and takes that wish out of the address on the way to the server, passes
    /// if the real person signs in anywhere in the two minutes that a proof may take.
    ///
    /// # Errors
    ///
    /// When it is not what the trusted server said to us, for this one time.
    pub fn check(
        &self,
        trusted: &Trusted,
        asked: &Asked,
        now: DateTime<Utc>,
    ) -> Result<Account, NotTaken> {
        if self.issuer != trusted.issuer {
            return Err(NotTaken::OtherIssuer);
        }
        if self.audience != [trusted.client.as_str()] {
            return Err(NotTaken::NotForUs);
        }
        if self.nonce.as_ref() != Some(&asked.nonce) {
            return Err(NotTaken::OtherNonce);
        }
        if self.expires <= now {
            return Err(NotTaken::Over);
        }
        let anew = self.how.iter().any(|how| how == "mfa")
            && self
                .signed_in_at
                .is_some_and(|at| asked.began <= at && at <= now + Self::AHEAD);
        if asked.purpose.is_proof() && !anew {
            return Err(NotTaken::NoProof);
        }
        Ok(Account::new(&self.issuer, &self.subject))
    }
}

/// The browser comes back with `state`. What was kept is used up by it, whatever comes of it,
/// so the same answer is not taken twice.
///
/// # Errors
///
/// When it was not asked for in this browser, or too long ago.
pub fn take_back(
    kept: &mut Vec<Asked>,
    browser: &str,
    state: &str,
    now: DateTime<Utc>,
) -> Result<Asked, NotTaken> {
    let place = kept
        .iter()
        .position(|asked| asked.state == state)
        .ok_or(NotTaken::NotAsked)?;
    let asked = kept.remove(place);
    kept.retain(|other| other.state != state);
    if browser != state {
        Err(NotTaken::NotAsked)
    } else if asked.is_over(now) {
        Err(NotTaken::TooLate)
    } else {
        Ok(asked)
    }
}

/// Where a person is sent afterwards: to a page of ironstar, never to another site. Browsers
/// read `//name` and `/\name` as the address of another one.
#[must_use]
pub fn own_page(path: &str) -> &str {
    let own = path.starts_with('/')
        && !path.starts_with("//")
        && !path.starts_with("/\\")
        && !path.chars().any(|c| c < ' ');
    if own { path } else { "/" }
}

/// The server says that somebody has signed out there. It names the person, or one of its own
/// sessions, or both. One session is the ordinary case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignedOut {
    pub issuer: String,
    pub audience: Vec<String>,
    pub subject: Option<String>,
    pub session: Option<String>,
    /// Never there. A token for signing in has one, and must not pass for this one.
    pub nonce: Option<String>,
    /// It carries the word for this kind of message.
    pub says_so: bool,
}

impl SignedOut {
    /// Whether a session of ours ends. `there` is what the token named when he signed
    /// in (`Token::session`), kept beside our session and not in the log, which is never
    /// erased: at some servers it is what opens that session. A session whose token named none
    /// is ended by a message that names the person, whatever session it names. A message that names neither is no
    /// message.
    #[must_use]
    pub fn ends(&self, trusted: &Trusted, session: &SessionState, there: Option<&str>) -> bool {
        let SessionState::Active { account, .. } = session else {
            return false;
        };
        self.is_for(trusted)
            && account.issuer == self.issuer
            && self.subject.as_ref().is_none_or(|s| *s == account.subject)
            && self
                .session
                .as_deref()
                .is_none_or(|s| there == Some(s) || there.is_none() && self.subject.is_some())
    }

    /// Whether it is a message of the trusted server to us at all.
    #[must_use]
    pub fn is_for(&self, trusted: &Trusted) -> bool {
        self.says_so
            && self.issuer == trusted.issuer
            && self.audience.contains(&trusted.client)
            && self.nonce.is_none()
            && (self.subject.is_some() || self.session.is_some())
    }
}
