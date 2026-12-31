//! Keys that act as their person, asked of the log.

use std::fmt::Write as _;
use std::pin::Pin;

use chrono::{DateTime, Utc};
use ironstar_core::{Decider, EventType, Identifier};
use ironstar_database::{Database, DatabaseError, Row, Writing, get};
use ironstar_event_store::{CameBy, EventStoreError, GiveError, event_from};
use ironstar_session::{
    Account, ByKey, Key, KeyCommand, KeyEvent, KeyHash, LinkEvent, MayEnter, Right, RightEvent,
    Scope, UserId, Way, held, key_decider, link_decider, may, right_decider,
};
use ironstar_session_store::random_text;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};

use crate::pages::Name;
use crate::people::{People, PeopleError};

/// The text of a key. Whoever has it is its person, so it has no form for printing.
pub struct KeyText(String);

impl KeyText {
    /// It begins with the name of the program, and is made from 256 random bits.
    #[must_use]
    pub fn new(program: Name) -> Self {
        Self(format!("{}_key_{}", program.0, sha256(&random_text())))
    }

    /// Whoever comes shows it. What is no key's text is told apart before the log is asked.
    #[must_use]
    pub fn shown(program: Name, text: &str) -> Option<Self> {
        let rest = text.strip_prefix(program.0)?.strip_prefix("_key_")?;
        let is_one = rest.len() == 64 && rest.bytes().all(|b| b.is_ascii_alphanumeric());
        is_one.then(|| Self(text.to_owned()))
    }

    #[must_use]
    pub fn hash(&self) -> KeyHash {
        KeyHash(sha256(&self.0))
    }

    /// The text itself. Only the one page that shows it to him writes it out.
    #[must_use]
    pub fn once(&self) -> &str {
        &self.0
    }
}

pub(crate) fn sha256(text: &str) -> String {
    Sha256::digest(text)
        .iter()
        .fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

/// What a person asks for when he makes a key.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NewKey {
    pub name: String,
    pub scope: Scope,
    /// One run uses it at a time.
    pub alone: bool,
    pub ends: Option<DateTime<Utc>>,
}

/// A key that nobody has ended, as its person sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HisKey {
    pub key: KeyHash,
    pub is: NewKey,
    pub used: Option<DateTime<Utc>>,
    /// Whether it lets anybody in now. Its time can be over, or he has lost his access since.
    pub opens: bool,
}

/// Where the log is read: by itself, or within the step that writes.
pub(crate) enum Reads<'a> {
    Database(&'a Database),
    Writing(&'a Writing<'a>),
}

/// The door's streams are begun by the program, for nobody.
const OF_THE_DOOR: &str = "
    SELECT id, payload, schema_version FROM events
    WHERE aggregate_type = ? AND aggregate_id = ? AND metadata ->> 'actor' IS NULL
    ORDER BY id
";

const OF_THE_DOOR_OF_A_KIND: &str = "
    SELECT payload, schema_version FROM events
    WHERE aggregate_type = ? AND metadata ->> 'actor' IS NULL
    ORDER BY id
";

impl Reads<'_> {
    /// Whose this account is.
    pub(crate) async fn owner(&self, account: &Account) -> Result<Option<UserId>, EventStoreError> {
        let links: Vec<(i64, LinkEvent)> = self.events("Account", &account.stream()).await?;
        Ok(replay(&link_decider(), &links))
    }

    /// What this person might do before the last `new` events of his rights, by the log and by the
    /// settings, which name an account.
    pub(crate) async fn rights_before(
        &self,
        new: usize,
        named: Option<&Account>,
        person: UserId,
    ) -> Result<Vec<Right>, EventStoreError> {
        let mut written: Vec<(i64, RightEvent)> =
            self.events("Rights", &person.to_string()).await?;
        written.truncate(written.len().saturating_sub(new));
        let mut his = Vec::new();
        if let Some(named) = named
            && self.owner(named).await? == Some(person)
        {
            his.push(named.clone());
        }
        let written = replay(&right_decider(), &written);
        Ok(held(named, &his, written))
    }

    /// The accounts by which this person can come in.
    pub(crate) async fn accounts_of(
        &self,
        person: UserId,
    ) -> Result<Vec<Account>, EventStoreError> {
        let rows = match self {
            Self::Database(database) => database.rows(OF_THE_DOOR_OF_A_KIND, ["Account"]).await?,
            Self::Writing(writing) => writing.rows(OF_THE_DOOR_OF_A_KIND, ["Account"]).await?,
        };
        let mut his = Vec::new();
        for row in &rows {
            match event_from(&get::<String>(row, 0)?, get(row, 1)?)? {
                LinkEvent::Linked { account, person: p } if p == person => his.push(account),
                LinkEvent::Linked { .. } => {}
                LinkEvent::Unlinked { account } => his.retain(|a| *a != account),
            }
        }
        Ok(his)
    }

    async fn rows(&self, kind: &str, stream: &str) -> Result<Vec<Row>, DatabaseError> {
        match self {
            Self::Database(database) => database.rows(OF_THE_DOOR, [kind, stream]).await,
            Self::Writing(writing) => writing.rows(OF_THE_DOOR, [kind, stream]).await,
        }
    }

    /// Each event with its place in the log.
    async fn events<E: EventType + DeserializeOwned>(
        &self,
        kind: &str,
        stream: &str,
    ) -> Result<Vec<(i64, E)>, EventStoreError> {
        let rows = self.rows(kind, stream).await?;
        let read = |row: &Row| {
            let event = event_from(&get::<String>(row, 1)?, get(row, 2)?)?;
            Ok((get(row, 0)?, event))
        };
        rows.iter().map(read).collect()
    }

    /// Whom this key lets in now. What came first is told by the place in the log: its times are
    /// exact to the second only.
    async fn principal(
        &self,
        named: Option<&Account>,
        hash: &KeyHash,
        now: DateTime<Utc>,
    ) -> Result<Option<(UserId, ByKey)>, EventStoreError> {
        let events: Vec<(i64, KeyEvent)> = self.events("Key", &hash.0).await?;
        let key = replay(&key_decider(), &events);
        let (Some((made, _)), Key::Made { person, .. }) = (events.first(), &key) else {
            return Ok(None);
        };
        if let Some(named) = named
            && self.owner(named).await? == Some(*person)
        {
            let always = MayEnter {
                now: true,
                lost: false,
            };
            return Ok(key.principal(hash, now, always));
        }
        let rights: Vec<(i64, RightEvent)> = self.events("Rights", &person.to_string()).await?;
        let taken = |(place, event): &(i64, RightEvent)| {
            let use_ = matches!(event, RightEvent::Taken { right, .. } if *right == Right::Use);
            use_ && place > made
        };
        let may_enter = MayEnter {
            now: replay(&right_decider(), &rights).contains(&Right::Use),
            lost: rights.iter().any(taken),
        };
        Ok(key.principal(hash, now, may_enter))
    }
}

fn replay<C, S, E, W>(decider: &Decider<'_, C, S, E, W>, events: &[(i64, E)]) -> S {
    events
        .iter()
        .fold((decider.initial_state)(), |state, (_, event)| {
            (decider.evolve)(&state, event)
        })
}

/// A key that somebody came by. It is read again in the step that writes his command.
#[derive(Debug)]
pub(crate) struct StillOpen {
    pub key: KeyHash,
    pub named: Option<Account>,
}

impl CameBy for StillOpen {
    fn name(&self) -> &str {
        &self.key.0
    }

    fn still_holds<'a>(
        &'a self,
        writing: &'a Writing<'_>,
    ) -> Pin<Box<dyn Future<Output = Result<bool, EventStoreError>> + Send + 'a>> {
        Box::pin(async move {
            let reads = Reads::Writing(writing);
            let principal = reads.principal(self.named.as_ref(), &self.key, Utc::now());
            Ok(principal.await?.is_some())
        })
    }
}

impl People {
    /// Whom a key lets in now.
    ///
    /// # Errors
    ///
    /// When the log cannot be read.
    pub async fn by_key(
        &self,
        key: &KeyHash,
        now: DateTime<Utc>,
    ) -> Result<Option<(UserId, ByKey)>, PeopleError> {
        let reads = Reads::Database(&self.database);
        Ok(reads.principal(self.named.as_ref(), key, now).await?)
    }

    /// Notes that a key was used, at most once a minute.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub async fn used(&self, key: &KeyHash, now: DateTime<Utc>) -> Result<(), PeopleError> {
        let at = now.timestamp();
        let before = self.used_at(key).await?;
        if before.is_none_or(|before| at - before.timestamp() >= 60) {
            let sql = "INSERT INTO keys_used (hash, at) VALUES (?1, ?2)
                 ON CONFLICT (hash) DO UPDATE SET at = ?2";
            let change = self.database.change(sql, (key.0.as_str(), at));
            change.await.map_err(EventStoreError::from)?;
        }
        Ok(())
    }

    async fn used_at(&self, key: &KeyHash) -> Result<Option<DateTime<Utc>>, EventStoreError> {
        let sql = "SELECT at FROM keys_used WHERE hash = ?";
        let rows = self.database.rows(sql, [key.0.as_str()]).await?;
        let at = rows.first().map(|row| get(row, 0)).transpose()?;
        Ok(at.and_then(|at| DateTime::from_timestamp(at, 0)))
    }

    /// Makes a key for a person who has just proved `wish`, and gives its text. It cannot be got
    /// again.
    ///
    /// # Errors
    ///
    /// When he has not proved it, or the key would be good for nothing.
    pub async fn make_key(
        &self,
        program: Name,
        person: UserId,
        way: &Way,
        wish: &str,
        new: NewKey,
        now: DateTime<Utc>,
    ) -> Result<KeyText, PeopleError> {
        let text = KeyText::new(program);
        let make = KeyCommand::Make {
            key: text.hash(),
            person,
            name: new.name,
            scope: new.scope,
            alone: new.alone,
            ends: new.ends,
            now,
        };
        if !may(person, way, wish, make.needs(person)) {
            return Err(PeopleError::NotAllowed);
        }
        self.give_key(&make).await?;
        Ok(text)
    }

    /// Ends a key.
    ///
    /// # Errors
    ///
    /// When it is not his, or he does not ask for it on the page.
    pub async fn end_key(
        &self,
        person: UserId,
        way: &Way,
        key: &KeyHash,
    ) -> Result<(), PeopleError> {
        let reads = Reads::Database(&self.database);
        let events: Vec<(i64, KeyEvent)> = reads.events("Key", &key.0).await?;
        let (Key::Made { person: owner, .. } | Key::Ended(owner)) = replay(&key_decider(), &events)
        else {
            return Err(PeopleError::NotAllowed);
        };
        let end = KeyCommand::End { key: key.clone() };
        if !may(person, way, "", end.needs(owner)) {
            return Err(PeopleError::NotAllowed);
        }
        self.give_key(&end).await
    }

    async fn give_key(&self, command: &KeyCommand) -> Result<(), PeopleError> {
        let stream = command.identifier();
        match self.keys.give(&key_decider(), &stream, command).await {
            Ok(_) => Ok(()),
            Err(GiveError::Store(e)) => Err(e.into()),
            Err(GiveError::Refused(why)) => Err(why.into()),
            Err(GiveError::NotYours | GiveError::NoMore | GiveError::Another) => {
                Err(PeopleError::NotOurs)
            }
        }
    }

    /// All keys that have not ended, in the order in which they were made. The time of one may
    /// be over.
    async fn open_keys(&self) -> Result<Vec<(UserId, KeyHash, NewKey)>, PeopleError> {
        let mut open = Vec::new();
        for (event, _) in self.keys.fetch_all_events_by_type("Key").await? {
            match event {
                KeyEvent::Made {
                    key,
                    person,
                    name,
                    scope,
                    alone,
                    ends,
                } => {
                    let is = NewKey {
                        name,
                        scope,
                        alone,
                        ends,
                    };
                    open.push((person, key, is));
                }
                KeyEvent::Ended { key } => open.retain(|(_, other, _)| *other != key),
            }
        }
        Ok(open)
    }

    /// The keys of this person that nobody has ended, also those that let nobody in now.
    ///
    /// # Errors
    ///
    /// When the log cannot be read.
    pub async fn keys_of(
        &self,
        person: UserId,
        now: DateTime<Utc>,
    ) -> Result<Vec<HisKey>, PeopleError> {
        let mut his = Vec::new();
        for (owner, key, is) in self.open_keys().await? {
            if owner == person {
                let used = self.used_at(&key).await?;
                let opens = self.by_key(&key, now).await?.is_some();
                his.push(HisKey {
                    key,
                    is,
                    used,
                    opens,
                });
            }
        }
        Ok(his)
    }

    pub(crate) async fn end_all_keys(&self) -> Result<usize, PeopleError> {
        let open = self.open_keys().await?;
        for (_, key, _) in &open {
            self.give_key(&KeyCommand::End { key: key.clone() }).await?;
        }
        Ok(open.len())
    }
}
