//! Who is signed in, whose an account is, and who may do what: the rules of
//! `ironstar-session`, asked of the log.

use chrono::{DateTime, Utc};
use ironstar_core::{Decider, DeciderType, EventType, Identifier, IsFinal};
use ironstar_database::Database;
use ironstar_event_store::{EventRepository, EventStoreError, GiveError};
use ironstar_session::{
    self as session, Account, Asked, Entry, Giver, KeyCommand, KeyEvent, KeyRefusal, LinkCommand,
    LinkEvent, LinkRefusal, NotTaken, Purpose, Right, RightCommand, RightEvent, RightRefusal,
    SessionCommand, SessionEvent, SessionId, SessionState, SignedOut, Trusted, UserId,
    link_decider, right_decider, session_decider,
};
use ironstar_session_store::{Kept, SessionStore, SessionStoreError, random_text};
use serde::{Serialize, de::DeserializeOwned};

use crate::keys::Reads;

#[derive(Debug, thiserror::Error)]
pub enum PeopleError {
    #[error(transparent)]
    NotTaken(#[from] NotTaken),
    #[error(transparent)]
    Link(#[from] LinkRefusal),
    #[error(transparent)]
    Right(#[from] RightRefusal),
    #[error(transparent)]
    Key(#[from] KeyRefusal),
    #[error("the user may not do this, or not with an API key or without a new sign-in")]
    NotAllowed,
    #[error("this is the only account by which he can come in")]
    OnlyAccount,
    #[error("nobody has this account")]
    Nobody,
    #[error(transparent)]
    Log(#[from] EventStoreError),
    #[error(transparent)]
    Kept(#[from] SessionStoreError),
    /// Accounts, rights and sessions are begun by the program.
    #[error("an event stream that belongs to the program was created by a user")]
    NotOurs,
    #[error("stored data cannot be read: {0}")]
    Unreadable(String),
}

/// Somebody who has signed in at least once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    pub person: UserId,
    pub rights: Vec<Right>,
    /// He is named in the settings, so his rights cannot be taken.
    pub named: bool,
}

pub struct People {
    links: EventRepository<LinkCommand, LinkEvent>,
    rights: EventRepository<RightCommand, RightEvent>,
    sessions: EventRepository<SessionCommand, SessionEvent>,
    pub(crate) keys: EventRepository<KeyCommand, KeyEvent>,
    kept: SessionStore,
    pub(crate) database: Database,
    /// The account whose owner has every right.
    pub(crate) named: Option<Account>,
}

impl People {
    #[must_use]
    pub fn new(database: &Database, named: Option<Account>) -> Self {
        Self {
            links: EventRepository::new(database.clone()),
            rights: EventRepository::new(database.clone()),
            sessions: EventRepository::new(database.clone()),
            keys: EventRepository::new(database.clone()),
            kept: SessionStore::new(database.clone()),
            database: database.clone(),
            named,
        }
    }

    /// Asked before every request.
    ///
    /// # Errors
    ///
    /// When the log cannot be read.
    pub async fn entry(
        &self,
        token: Option<&str>,
        now: DateTime<Utc>,
    ) -> Result<Entry, PeopleError> {
        let session = match token {
            Some(token) => self.kept.find(token).await?,
            None => None,
        };
        let Some(session) = session else {
            return Ok(Entry::SignIn);
        };
        let session = self.session(&session).await?;
        let Some(person) = session.user_at(now) else {
            return Ok(Entry::SignIn);
        };
        let rights = self.rights_of(person).await?;
        Ok(session::entry(&session, now, |_| rights))
    }

    /// # Errors
    ///
    /// When the log cannot be read.
    pub async fn owner(&self, account: &Account) -> Result<Option<UserId>, PeopleError> {
        Ok(state(&self.links, &link_decider(), "Account", &account.stream()).await?)
    }

    /// # Errors
    ///
    /// When the log cannot be read.
    pub async fn rights_of(&self, person: UserId) -> Result<Vec<Right>, PeopleError> {
        let reads = Reads::Database(&self.database);
        Ok(reads.rights_before(0, self.named.as_ref(), person).await?)
    }

    /// Without those that he has by the settings.
    async fn given_to(&self, person: UserId) -> Result<Vec<Right>, PeopleError> {
        let reads = Reads::Database(&self.database);
        Ok(reads.rights_before(0, None, person).await?)
    }

    /// Everybody who has signed in, in the order in which they came.
    ///
    /// # Errors
    ///
    /// When the log cannot be read.
    pub async fn everybody(&self) -> Result<Vec<Known>, PeopleError> {
        let mut persons = Vec::new();
        for (event, _) in self.links.fetch_all_events_by_type("Account").await? {
            if let LinkEvent::Linked { person, .. } = event
                && !persons.contains(&person)
            {
                persons.push(person);
            }
        }
        let first = match &self.named {
            Some(named) => self.owner(named).await?,
            None => None,
        };
        let mut everybody = Vec::with_capacity(persons.len());
        for person in persons {
            everybody.push(Known {
                person,
                rights: self.rights_of(person).await?,
                named: first == Some(person),
            });
        }
        Ok(everybody)
    }

    /// Changes a right.
    ///
    /// # Errors
    ///
    /// When the giver may not give rights any more, or the log cannot be written.
    pub async fn change(&self, command: &RightCommand) -> Result<(), PeopleError> {
        let unsaved = self
            .rights
            .write(&right_decider(), &command.identifier(), command)
            .await
            .map_err(|e| match e {
                GiveError::Store(e) => PeopleError::from(e),
                GiveError::Refused(why) => why.into(),
                GiveError::NotYours | GiveError::NoMore | GiveError::Another => {
                    PeopleError::NotOurs
                }
            })?;
        // Asked in the step that writes: two who take it from each other would both lose it. That
        // holds because one writer waits for the other, and not where each has its own snapshot. What
        // this command has written does not count, or he could give himself what was taken from him.
        let giver = command.giver().person();
        let new = match command {
            RightCommand::Give { person, .. } | RightCommand::Take { person, .. }
                if *person == giver =>
            {
                unsaved.events.len()
            }
            _ => 0,
        };
        let reads = Reads::Writing(&unsaved.writing);
        let rights = reads.rights_before(new, self.named.as_ref(), giver).await?;
        if Giver::of(giver, &rights).is_none() {
            return Err(PeopleError::NotAllowed);
        }
        unsaved.save().await?;
        Ok(())
    }

    /// Somebody has shown at the sign-in server that an account is his. A new account makes a
    /// new person, or belongs to `link_to` from now on.
    ///
    /// # Errors
    ///
    /// When it belongs to somebody else than `link_to`.
    pub async fn came(
        &self,
        account: &Account,
        link_to: Option<UserId>,
    ) -> Result<UserId, PeopleError> {
        loop {
            let owner = self.owner(account).await?;
            let person = session::who_came(owner, link_to, UserId::new())?;
            let link = LinkCommand::Link {
                account: account.clone(),
                person,
            };
            match self
                .links
                .give(&link_decider(), &link.identifier(), &link)
                .await
            {
                Ok(_) => return Ok(person),
                // He came twice at the same moment, and the other time was first.
                Err(GiveError::Refused(LinkRefusal::SomeoneElses)) if owner.is_none() => {}
                Err(GiveError::Refused(why)) => return Err(why.into()),
                Err(GiveError::Store(e)) => return Err(e.into()),
                Err(GiveError::NotYours | GiveError::NoMore | GiveError::Another) => {
                    return Err(PeopleError::NotOurs);
                }
            }
        }
    }

    /// The accounts by which he can come in.
    ///
    /// # Errors
    ///
    /// When the log cannot be read.
    pub async fn accounts_of(&self, person: UserId) -> Result<Vec<Account>, PeopleError> {
        Ok(Reads::Database(&self.database).accounts_of(person).await?)
    }

    /// Takes an account off a person, and ends the sessions that it has begun.
    ///
    /// # Errors
    ///
    /// When it is not his, or his only one.
    pub async fn unlink(
        &self,
        account: &Account,
        person: UserId,
        now: DateTime<Utc>,
    ) -> Result<(), PeopleError> {
        self.take_off(account, person, Leaves::Another, now).await
    }

    /// The sign-in server calls somebody `new` who was `old`, because it has lost its own data. He
    /// comes in as `new` from now on, and nobody as `old`. If he has come as `new` already, that
    /// made another person of him, who gives the account up as long as he has nothing.
    ///
    /// If `old` is the account that the settings name, they have to name `new`: before this or after it.
    /// Until both are done he comes in as a stranger with every right, or as himself without those
    /// that he has by the settings alone.
    ///
    /// The caller has to know that this other person, [`Self::owner`] of `new`, has nothing in the
    /// program either. Interrupted, it can be done again.
    ///
    /// # Errors
    ///
    /// When nobody has `old`, or `new` belongs to somebody with a right that somebody gave him,
    /// a key or another account. Both are found out before anything is changed.
    pub async fn renamed(
        &self,
        old: &Account,
        new: &Account,
        now: DateTime<Utc>,
    ) -> Result<UserId, PeopleError> {
        let person = self.owner(old).await?.ok_or(PeopleError::Nobody)?;
        if old == new {
            return Ok(person);
        }
        if let Some(other) = self.owner(new).await?.filter(|other| *other != person) {
            let has_nothing = self.given_to(other).await?.is_empty()
                && self.keys_of(other, now).await?.is_empty()
                && self.accounts_of(other).await? == [new.clone()];
            if !has_nothing {
                return Err(LinkRefusal::SomeoneElses.into());
            }
            self.take_off(new, other, Leaves::MaybeNone, now).await?;
        }
        self.came(new, Some(person)).await?;
        self.take_off(old, person, Leaves::Another, now).await?;
        Ok(person)
    }

    async fn take_off(
        &self,
        account: &Account,
        person: UserId,
        leaves: Leaves,
        now: DateTime<Utc>,
    ) -> Result<(), PeopleError> {
        let unlink = LinkCommand::Unlink {
            account: account.clone(),
            person,
        };
        let unsaved = self
            .links
            .write(&link_decider(), &unlink.identifier(), &unlink)
            .await
            .map_err(|e| match e {
                GiveError::Store(e) => PeopleError::from(e),
                GiveError::Refused(why) => why.into(),
                GiveError::NotYours | GiveError::NoMore | GiveError::Another => {
                    PeopleError::NotOurs
                }
            })?;
        // Asked in the step that writes: his other account can be taken off at the same moment.
        if leaves == Leaves::Another {
            let left = Reads::Writing(&unsaved.writing).accounts_of(person).await?;
            if left.is_empty() {
                return Err(PeopleError::OnlyAccount);
            }
        }
        unsaved.save().await?;
        for kept in self.kept.all().await? {
            let session = self.session(&kept.session).await?;
            if matches!(&session, SessionState::Active { account: a, .. } if a == account) {
                self.end(&kept.session, now).await?;
            }
        }
        Ok(())
    }

    /// Begins a session, and gives the text for the browser.
    ///
    /// # Errors
    ///
    /// When the account is not his any more, or the log cannot be written.
    pub async fn begin_session(
        &self,
        person: UserId,
        account: Account,
        there: Option<String>,
        now: DateTime<Utc>,
    ) -> Result<String, PeopleError> {
        let session_id = SessionId::new();
        let ends = now + session::LASTS;
        let create = SessionCommand::Create {
            session_id,
            user_id: person,
            account: account.clone(),
            created_at: now,
            expires_at: ends,
        };
        let unsaved = self
            .sessions
            .write(&session_decider(), &create.identifier(), &create)
            .await
            .map_err(|e| match e {
                GiveError::Store(e) => PeopleError::from(e),
                GiveError::Refused(why) => PeopleError::Unreadable(why.to_string()),
                GiveError::NotYours | GiveError::NoMore | GiveError::Another => {
                    PeopleError::NotOurs
                }
            })?;
        // It can have been taken off him since he came by it.
        if Reads::Writing(&unsaved.writing).owner(&account).await? != Some(person) {
            return Err(PeopleError::NotAllowed);
        }
        let kept = Kept {
            session: session_id.to_string(),
            there,
        };
        let token = self.kept.open(&unsaved.writing, &kept, now, ends).await?;
        unsaved.save().await?;
        Ok(token)
    }

    /// Ends the session of a browser, if it has one.
    ///
    /// # Errors
    ///
    /// When the log cannot be written.
    pub async fn end_session(&self, token: &str, now: DateTime<Utc>) -> Result<(), PeopleError> {
        match self.kept.find(token).await? {
            Some(session) => self.end(&session, now).await,
            None => Ok(()),
        }
    }

    /// Ends every session that the server's message is about, and says how many.
    ///
    /// # Errors
    ///
    /// When the log cannot be written.
    pub async fn signed_out_there(
        &self,
        said: &SignedOut,
        trusted: &Trusted,
        now: DateTime<Utc>,
    ) -> Result<usize, PeopleError> {
        let mut ended = 0;
        for kept in self.kept.all().await? {
            let session = self.session(&kept.session).await?;
            if said.ends(trusted, &session, kept.there.as_deref()) {
                self.end(&kept.session, now).await?;
                ended += 1;
            }
        }
        Ok(ended)
    }

    /// Makes the question for the sign-in server, and keeps it until the answer comes.
    ///
    /// # Errors
    ///
    /// When it cannot be kept.
    pub async fn ask(
        &self,
        purpose: Purpose,
        back: &str,
        now: DateTime<Utc>,
    ) -> Result<Asked, PeopleError> {
        let asked = Asked {
            state: random_text(),
            nonce: random_text(),
            verifier: random_text(),
            // The server counts in whole seconds.
            began: DateTime::from_timestamp(now.timestamp(), 0).unwrap_or(now),
            back: session::own_page(back).to_owned(),
            purpose,
        };
        let written = serde_json::to_string(&asked).map_err(unreadable)?;
        self.kept
            .ask(&asked.state, &written, now, now + Asked::LASTS)
            .await?;
        Ok(asked)
    }

    /// The browser is back with an answer to this question.
    ///
    /// # Errors
    ///
    /// When it was not asked for in this browser, or too long ago.
    pub async fn take_back(
        &self,
        browser: &str,
        state: &str,
        now: DateTime<Utc>,
    ) -> Result<Asked, PeopleError> {
        let mut kept = Vec::new();
        if let Some(asked) = self.kept.take(state).await? {
            kept.push(serde_json::from_str(&asked).map_err(unreadable)?);
        }
        Ok(session::take_back(&mut kept, browser, state, now)?)
    }

    async fn session(&self, id: &str) -> Result<SessionState, EventStoreError> {
        state(&self.sessions, &session_decider(), "Session", id).await
    }

    /// Ends every session and every key, and says how many there were. After an older copy was put
    /// back, one that was ended since would open again.
    ///
    /// # Errors
    ///
    /// When the log cannot be written.
    pub async fn end_all(&self, now: DateTime<Utc>) -> Result<usize, PeopleError> {
        let all = self.kept.all().await?;
        for kept in &all {
            self.end(&kept.session, now).await?;
        }
        Ok(all.len() + self.end_all_keys().await?)
    }

    async fn end(&self, id: &str, now: DateTime<Utc>) -> Result<(), PeopleError> {
        if let Some(session_id) = self.session(id).await?.session_id() {
            let end = SessionCommand::Invalidate {
                session_id,
                invalidated_at: now,
            };
            let ended = self
                .sessions
                .give(&session_decider(), &end.identifier(), &end)
                .await;
            match ended {
                // One that has ended already may be ended again.
                Ok(_) | Err(GiveError::Refused(_)) => {}
                Err(GiveError::Store(e)) => return Err(e.into()),
                Err(GiveError::NotYours | GiveError::NoMore | GiveError::Another) => {
                    return Err(PeopleError::NotOurs);
                }
            }
        }
        Ok(self.kept.close(id).await?)
    }
}

/// What a person has to keep when an account is taken off him.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Leaves {
    Another,
    MaybeNone,
}

#[expect(clippy::needless_pass_by_value, reason = "for map_err")]
fn unreadable(e: serde_json::Error) -> PeopleError {
    PeopleError::Unreadable(e.to_string())
}

async fn state<C, S, E, W>(
    log: &EventRepository<C, E>,
    decider: &Decider<'_, C, S, E, W>,
    kind: &str,
    stream: &str,
) -> Result<S, EventStoreError>
where
    C: DeciderType + Sync,
    E: EventType + IsFinal + Serialize + DeserializeOwned + Clone + Send + Sync,
{
    let events = log.fetch_events_by_aggregate(kind, stream).await?;
    Ok(events
        .iter()
        .fold((decider.initial_state)(), |state, (event, _)| {
            (decider.evolve)(&state, event)
        }))
}
