//! The log.
//!
//! See `EVENTS_MIGRATION_SQL` for the schema: a global `id` that only grows, a chain of
//! `previous_id` in each stream, and triggers that keep every event as it was written.
//!
//! Every event is stored with the number of its form, [`EventType::FORM`], and [`event_from`] reads no
//! other one. When events change their shape, what turns the old form into the new one belongs there.

use crate::error::{EventStoreError, EventStoreErrorKind};
use chrono::{DateTime, NaiveDateTime, Utc};
use ironstar_core::{Decider, DeciderType, EventType, IsFinal};
use ironstar_database::{Database, DatabaseError, Row, Value, Writing, get};
use opentelemetry::metrics::Counter;
use opentelemetry::{KeyValue, global};
use serde::{Serialize, de::DeserializeOwned};
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::{Arc, LazyLock};
use tracing::instrument;
use uuid::Uuid;

static EVENTS: LazyLock<Counter<u64>> = LazyLock::new(|| {
    global::meter("ironstar")
        .u64_counter("ironstar.events")
        .with_description("Events written to the log")
        .build()
});

/// An event as it stands in the log.
#[derive(Debug, Clone)]
pub struct StoredEvent<E> {
    /// Its place in the log, for `Last-Event-ID`.
    pub sequence: i64,
    pub aggregate_id: String,
    pub event_type: String,
    pub event: E,
}

/// An event of a stream, with what the log keeps beside it.
#[derive(Debug, Clone)]
pub struct Noted<E> {
    pub event: E,
    pub id: String,
    /// When it was written, to the second.
    pub at: DateTime<Utc>,
    /// What the program put beside it in [`EventRepository::decide`], as JSON that the database has
    /// written anew: spaces may differ.
    pub beside: Option<String>,
}

/// Why a command did not write any event.
#[derive(Debug, thiserror::Error)]
pub enum GiveError<W> {
    #[error("refused")]
    Refused(W),
    /// Somebody else has begun this stream.
    #[error("the event stream belongs to another user")]
    NotYours,
    /// He came by something that has ended since he was let in.
    #[error("the session or key has ended")]
    NoMore,
    /// Under its idempotency key something else was stored before: another request, or events of
    /// another kind.
    #[error("this idempotency key was used before, for another request")]
    Another,
    #[error(transparent)]
    Store(#[from] EventStoreError),
}

/// By what somebody came, when that can end while his command is under way. It is asked once more in
/// the step that writes, where nobody else can write in between.
pub trait CameBy: std::fmt::Debug + Send + Sync {
    /// Its name in the log.
    fn name(&self) -> &str;

    fn still_holds<'a>(
        &'a self,
        writing: &'a Writing<'_>,
    ) -> Pin<Box<dyn Future<Output = Result<bool, EventStoreError>> + Send + 'a>>;
}

/// For whom the log is read and written, and by what he came. The default is nobody.
#[derive(Clone, Debug, Default)]
pub struct Actor {
    person: Option<Arc<str>>,
    came_by: Option<Arc<dyn CameBy>>,
}

impl Actor {
    #[must_use]
    pub fn person(person: impl Into<Arc<str>>) -> Self {
        Self {
            person: Some(person.into()),
            came_by: None,
        }
    }

    #[must_use]
    pub fn by(self, came_by: Arc<dyn CameBy>) -> Self {
        Self {
            came_by: Some(came_by),
            ..self
        }
    }

    /// The same person, for what goes on when his command is done.
    #[must_use]
    pub fn himself(&self) -> Self {
        Self {
            person: self.person.clone(),
            came_by: None,
        }
    }

    #[must_use]
    pub fn name(&self) -> Option<Arc<str>> {
        self.person.clone()
    }
}

/// The idempotency key of a command, and a checksum of the request that brought it.
///
/// Whoever sends a command makes the key once and sends it again with every repetition. The
/// checksum is taken over the request as it was sent, and not over the command, into which
/// whoever handles it may have put an id of his own making.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    id: String,
    request: String,
}

impl Sent {
    /// A key is at most so many bytes long.
    pub const LONGEST: usize = 200;

    /// The key is kept as it is and only ever compared. `None` when it is empty or longer than
    /// [`Self::LONGEST`].
    #[must_use]
    pub fn new(id: &str, request: impl Into<String>) -> Option<Self> {
        (!id.is_empty() && id.len() <= Self::LONGEST).then(|| Self {
            id: id.to_owned(),
            request: request.into(),
        })
    }
}

impl<W> From<DatabaseError> for GiveError<W> {
    fn from(e: DatabaseError) -> Self {
        Self::Store(e.into())
    }
}

/// The events of one kind in the log, and the commands that write them.
///
/// Whoever gave the first command of a stream owns it, as `Log.begunBy` in
/// `spec/Ironstar/People.lean` says. A repository reads and writes only what its person owns.
/// A new one belongs to nobody: it sees what the program has begun, and what was written
/// while ironstar ran without signing in.
#[derive(Debug, Clone)]
pub struct EventRepository<C, E> {
    database: Database,
    actor: Actor,
    _phantom: PhantomData<(C, E)>,
}

impl<C, E> EventRepository<C, E> {
    /// Create an event repository on this database. It belongs to nobody, see [`Self::of`].
    #[must_use]
    pub fn new(database: Database) -> Self {
        Self {
            database,
            actor: Actor::default(),
            _phantom: PhantomData,
        }
    }

    /// The same log for this person.
    #[must_use]
    pub fn of(&self, actor: Actor) -> Self {
        Self {
            database: self.database.clone(),
            actor,
            _phantom: PhantomData,
        }
    }

    /// Whose repository this is.
    #[must_use]
    pub fn actor(&self) -> &Actor {
        &self.actor
    }

    /// The person's own stream, of a kind of which everybody has one.
    #[must_use]
    pub fn own(&self, stream: &str) -> String {
        match &self.actor.person {
            Some(person) => format!("{stream}/{person}"),
            None => stream.to_owned(),
        }
    }

    /// Everybody who has begun something of this kind, and nobody if there is such.
    ///
    /// # Errors
    ///
    /// When the log cannot be read.
    pub async fn owners(&self, aggregate_type: &str) -> Result<Vec<Actor>, EventStoreError> {
        let sql = "SELECT DISTINCT metadata ->> 'actor' FROM events
             WHERE aggregate_type = ? AND previous_id IS NULL";
        let rows = self.database.rows(sql, [aggregate_type]).await?;
        rows.iter()
            .map(|row| {
                let person: Option<String> = get(row, 0)?;
                Ok(person.map(Actor::person).unwrap_or_default())
            })
            .collect()
    }

    #[must_use]
    pub fn database(&self) -> &Database {
        &self.database
    }
}

impl<C, E> EventRepository<C, E>
where
    E: EventType + DeserializeOwned + Clone,
{
    /// Fetch all events of an aggregate type, from all its instances.
    ///
    /// This is for read models that list many instances, such as a list of all todos.
    ///
    /// Returns events ordered by global sequence (id), with each event
    /// paired with its event_id (version).
    #[instrument(
        name = "event_store.fetch_all_by_type",
        skip_all,
        fields(aggregate_type = %aggregate_type, event_count),
    )]
    pub async fn fetch_all_events_by_type(
        &self,
        aggregate_type: &str,
    ) -> Result<Vec<(E, String)>, EventStoreError> {
        let rows = self
            .database
            .rows(
                HIS_OF_A_KIND,
                (aggregate_type, self.actor.person.as_deref()),
            )
            .await?;

        tracing::Span::current().record("event_count", rows.len());
        rows.iter().map(event_and_id).collect()
    }

    /// Fetch events by aggregate type and ID.
    ///
    /// This works without a command, for query handlers that need to replay events through
    /// a View.
    ///
    /// Returns events ordered by global sequence (id), with each event
    /// paired with its event_id (version).
    #[instrument(
        name = "event_store.fetch_by_aggregate",
        skip_all,
        fields(
            aggregate_type = %aggregate_type,
            event_count,
        ),
    )]
    pub async fn fetch_events_by_aggregate(
        &self,
        aggregate_type: &str,
        aggregate_id: &str,
    ) -> Result<Vec<(E, String)>, EventStoreError> {
        let rows = self
            .database
            .rows(OF_A_STREAM, [aggregate_type, aggregate_id]);
        let (owner, events) = owner_and_events(&rows.await?)?;
        tracing::Span::current().record("event_count", events.len());
        // To him it does not exist.
        let his = owner.is_none_or(|owner| owner.as_deref() == self.actor.person.as_deref());
        Ok(if his { events } else { Vec::new() })
    }

    /// The events of a kind that any person has begun, but not those of nobody. Whoever asks
    /// for them decides what a person gets to see.
    ///
    /// # Errors
    ///
    /// When the log cannot be read.
    pub async fn everybodys(
        &self,
        aggregate_type: &str,
    ) -> Result<Vec<(E, String)>, EventStoreError> {
        let rows = self
            .database
            .rows(EVERYBODYS_OF_A_KIND, [aggregate_type])
            .await?;
        rows.iter().map(event_and_id).collect()
    }

    /// The events of a kind, whoever has begun them, or nobody. Whoever asks for them decides
    /// what a person gets to see.
    ///
    /// # Errors
    ///
    /// When the log cannot be read.
    pub async fn all(&self, aggregate_type: &str) -> Result<Vec<(E, String)>, EventStoreError> {
        let sql = "SELECT event_id, payload, schema_version FROM events
             WHERE aggregate_type = ? ORDER BY id";
        let rows = self.database.rows(sql, [aggregate_type]).await?;
        rows.iter().map(event_and_id).collect()
    }

    /// The events of one stream, whoever has begun it. Whoever asks for them decides what a
    /// person gets to see.
    ///
    /// # Errors
    ///
    /// When the log cannot be read.
    pub async fn everybodys_stream(
        &self,
        aggregate_type: &str,
        stream: &str,
    ) -> Result<Vec<(E, String)>, EventStoreError> {
        let rows = self.database.rows(OF_A_STREAM, [aggregate_type, stream]);
        Ok(owner_and_events(&rows.await?)?.1)
    }

    /// The person's events of one stream, each with when it was written and what stands beside it.
    ///
    /// # Errors
    ///
    /// When the log cannot be read, or a time in it has another form than the database gives it.
    pub async fn noted(
        &self,
        aggregate_type: &str,
        stream: &str,
    ) -> Result<Vec<Noted<E>>, EventStoreError> {
        let sql = "SELECT event_id, payload, schema_version, metadata ->> 'actor', created_at,
             metadata -> 'beside'
             FROM events WHERE aggregate_type = ? AND aggregate_id = ? ORDER BY id";
        let rows = self.database.rows(sql, [aggregate_type, stream]).await?;
        let owner = rows.first().map(|row| get::<Option<String>>(row, 3));
        if owner
            .transpose()?
            .is_some_and(|owner| owner.as_deref() != self.actor.person.as_deref())
        {
            return Ok(Vec::new());
        }
        rows.iter()
            .map(|row| {
                let (event, id) = event_and_id(row)?;
                let at: String = get(row, 4)?;
                let at = NaiveDateTime::parse_from_str(&at, "%Y-%m-%d %H:%M:%S")
                    .map_err(|e| EventStoreError::database(e.to_string()))?;
                Ok(Noted {
                    event,
                    id,
                    at: at.and_utc(),
                    beside: get(row, 5)?,
                })
            })
            .collect()
    }

    /// The events of some kinds after a place in the log, in order. The kinds are read
    /// together: of two readings the second could see an event that is later than one the
    /// first has missed.
    #[instrument(name = "event_store.fetch_since", skip_all, fields(event_count))]
    pub async fn fetch_since(
        &self,
        aggregate_types: &[&str],
        since: i64,
    ) -> Result<Vec<StoredEvent<E>>, EventStoreError> {
        let sql = r#"
            SELECT id, aggregate_id, event_type, payload, schema_version
            FROM events AS e
            WHERE id > ? AND aggregate_type IN (SELECT value FROM json_each(?))
            AND EXISTS (
                SELECT 1 FROM events AS f
                WHERE f.aggregate_type = e.aggregate_type AND f.aggregate_id = e.aggregate_id
                AND f.previous_id IS NULL AND f.metadata ->> 'actor' IS ?
            )
            ORDER BY id
            "#;
        let kinds = serde_json::to_string(aggregate_types)?;
        let with = (since, kinds, self.actor.person.as_deref());
        let rows = self.database.rows(sql, with).await?;

        tracing::Span::current().record("event_count", rows.len());
        rows.iter()
            .map(|row| {
                Ok(StoredEvent {
                    sequence: get(row, 0)?,
                    aggregate_id: get(row, 1)?,
                    event_type: get(row, 2)?,
                    event: event_from(&get::<String>(row, 3)?, get(row, 4)?)?,
                })
            })
            .collect()
    }
}

impl<C, E> EventRepository<C, E>
where
    C: DeciderType + Sync,
    E: EventType + IsFinal + Serialize + DeserializeOwned + Clone + Send + Sync,
{
    /// Decides on a command and writes what follows from it, as one thing: nobody else can
    /// write in between, so a command is always decided on everything that was written before.
    ///
    /// On a stream that somebody else has begun, the command is decided as on an empty stream:
    /// the rules see none of its events. What they refuse there is refused, and what leaves
    /// nothing to write there is answered with no events. Only when they would write is the
    /// answer [`GiveError::NotYours`], and nothing is written.
    #[instrument(
        name = "event_store.give",
        skip_all,
        fields(aggregate_type, event_count)
    )]
    pub async fn give<S, W>(
        &self,
        decider: &Decider<'_, C, S, E, W>,
        stream: &str,
        command: &C,
    ) -> Result<Vec<(E, String)>, GiveError<W>> {
        Ok(self.write(decider, stream, command).await?.save().await?)
    }

    /// As [`Self::give`], but what follows is not saved yet. So something else can be written
    /// with it, and both are saved, or neither.
    ///
    /// # Errors
    ///
    /// When the command is refused, or the log cannot be written.
    pub async fn write<S, W>(
        &self,
        decider: &Decider<'_, C, S, E, W>,
        stream: &str,
        command: &C,
    ) -> Result<Unsaved<'_, E>, GiveError<W>> {
        self.write_once(decider, stream, command, None).await
    }

    /// As [`Self::write`], for a command that was sent under an idempotency key and may come
    /// again: see [`Self::decide_once`]. Without a key it is [`Self::write`].
    ///
    /// # Errors
    ///
    /// When the command is refused, when its key stands for something else, or when the log cannot
    /// be written.
    pub async fn write_once<S, W>(
        &self,
        decider: &Decider<'_, C, S, E, W>,
        stream: &str,
        command: &C,
        sent: Option<&Sent>,
    ) -> Result<Unsaved<'_, E>, GiveError<W>> {
        let aggregate_type = command.decider_type();
        self.decide_once(&aggregate_type, stream, None, sent, |before| {
            let state = before
                .iter()
                .fold((decider.initial_state)(), |state, (event, _)| {
                    (decider.evolve)(&state, event)
                });
            (decider.decide)(command, &state)
        })
        .await
    }
}

impl<C, E> EventRepository<C, E>
where
    E: EventType + IsFinal + Serialize + DeserializeOwned,
{
    /// As [`Self::write`], for rules that are no [`Decider`]: `rules` gets all events of the stream
    /// and says which ones follow, or why none do. `beside` is JSON that is kept with each of them,
    /// for what the rules do not use. The kind is not checked: a program names its own, and none that
    /// `ironstar-door` uses.
    ///
    /// # Errors
    ///
    /// When the rules refuse, or the log cannot be written.
    pub async fn decide<W>(
        &self,
        aggregate_type: &str,
        stream: &str,
        beside: Option<&str>,
        rules: impl FnOnce(&[(E, String)]) -> Result<Vec<E>, W>,
    ) -> Result<Unsaved<'_, E>, GiveError<W>> {
        self.decide_once(aggregate_type, stream, beside, None, rules)
            .await
    }

    /// As [`Self::decide`], for a command that was sent under an idempotency key and may come
    /// again. Without a key it is [`Self::decide`].
    ///
    /// The key is looked for first, among the events that this person has written to streams of
    /// every kind: a command that begins something names a new stream each time it comes. That
    /// is done in the step that writes, where nobody else can write in between, and after it was
    /// asked whether what he came by still holds.
    ///
    /// - Where the key is not found, the command is decided, and its events are stored with the
    ///   key and the checksum of its request.
    /// - Where it is found with the same checksum, on a stream of this kind, the rules are not
    ///   asked and nothing is written. The events that were stored the first time come back, and
    ///   [`Unsaved::before`] names their stream.
    /// - Where it is found with another checksum or on a stream of another kind, that is
    ///   [`GiveError::Another`].
    ///
    /// A command that stores no event leaves no key: refused, or with nothing to do, it is decided
    /// again when it comes again, and its key can then stand for another request.
    ///
    /// # Errors
    ///
    /// When the rules refuse, when the key stands for something else, or when the log cannot be
    /// written.
    pub async fn decide_once<W>(
        &self,
        aggregate_type: &str,
        stream: &str,
        beside: Option<&str>,
        sent: Option<&Sent>,
        rules: impl FnOnce(&[(E, String)]) -> Result<Vec<E>, W>,
    ) -> Result<Unsaved<'_, E>, GiveError<W>> {
        let writing = self.begun::<W>().await?;
        if let Some(sent) = sent
            && let Some((before, events)) = self.known::<W>(&writing, aggregate_type, sent).await?
        {
            return Ok(Unsaved {
                writing,
                events,
                before: Some(before),
                aggregate_type: aggregate_type.to_owned(),
            });
        }
        let rows = writing.rows(OF_A_STREAM, [aggregate_type, stream]).await?;
        let (owner, before) = owner_and_events::<E>(&rows)?;
        let others = owner.is_some_and(|owner| owner.as_deref() != self.actor.person.as_deref());
        let events = rules(if others { &[] } else { &before }).map_err(GiveError::Refused)?;
        if others && !events.is_empty() {
            return Err(GiveError::NotYours);
        }
        let span = tracing::Span::current();
        span.record("aggregate_type", aggregate_type);
        span.record("event_count", events.len());
        let to = Stream {
            aggregate_type,
            stream,
            person: self.actor.person.as_deref(),
            key: self.actor.came_by.as_ref().map(|by| by.name()),
            beside,
            sent,
        };
        let last = before.into_iter().next_back().map(|(_, id)| id);
        let events = append(&writing, &to, last, events).await?;
        Ok(Unsaved {
            writing,
            events,
            before: None,
            aggregate_type: aggregate_type.to_owned(),
        })
    }

    /// What was stored when a command came the first time under this idempotency key: its
    /// stream and its events, as [`Self::decide_once`] finds them, or `None` when the key is not
    /// known. Nothing is decided, and nothing is written.
    ///
    /// It is for whoever looks at something of his own before he gives a command, such as a
    /// setting or another log. That can have changed since the first time, and a command that
    /// was stored is answered with what was stored. Whether what he came by still holds is
    /// asked here too.
    ///
    /// # Errors
    ///
    /// When the key stands for something else, when what he came by has ended, or when the log
    /// cannot be read.
    pub async fn before<W>(
        &self,
        aggregate_type: &str,
        sent: &Sent,
    ) -> Result<Option<Before<E>>, GiveError<W>> {
        let writing = self.begun::<W>().await?;
        self.known(&writing, aggregate_type, sent).await
    }

    /// The step that writes, begun, for somebody whose way in still holds.
    async fn begun<W>(&self) -> Result<Writing<'_>, GiveError<W>> {
        let writing = self.database.write().await?;
        if let Some(came_by) = &self.actor.came_by
            && !came_by.still_holds(&writing).await?
        {
            return Err(GiveError::NoMore);
        }
        Ok(writing)
    }

    async fn known<W>(
        &self,
        writing: &Writing<'_>,
        aggregate_type: &str,
        sent: &Sent,
    ) -> Result<Option<Before<E>>, GiveError<W>> {
        let with = (sent.id.as_str(), self.actor.person.as_deref());
        let rows = writing.rows(SENT_BEFORE, with).await?;
        let Some(first) = rows.first() else {
            return Ok(None);
        };
        let kind: String = get(first, 3)?;
        let request: Option<String> = get(first, 5)?;
        if kind != aggregate_type || request.as_deref() != Some(sent.request.as_str()) {
            return Err(GiveError::Another);
        }
        let events = rows.iter().map(event_and_id).collect::<Result<_, _>>()?;
        Ok(Some((get(first, 4)?, events)))
    }
}

/// Events that are written and not saved. Dropped, they never were.
pub struct Unsaved<'a, E> {
    pub writing: Writing<'a>,
    /// Each with its id.
    pub events: Vec<(E, String)>,
    /// The stream of the events, when the command came before under its idempotency key: they
    /// were stored then, and nothing was written now.
    pub before: Option<String>,
    aggregate_type: String,
}

impl<E> Unsaved<'_, E> {
    /// # Errors
    ///
    /// When it cannot be saved: then nothing is, or, when the disk failed during the commit, it is
    /// not known. See [`Writing::commit`].
    pub async fn save(self) -> Result<Vec<(E, String)>, EventStoreError> {
        self.writing.commit().await?;
        if self.before.is_none() && !self.events.is_empty() {
            let count = u64::try_from(self.events.len()).unwrap_or(u64::MAX);
            let kind = KeyValue::new("ironstar.kind", self.aggregate_type);
            EVENTS.add(count, &[kind]);
        }
        Ok(self.events)
    }
}

const HIS_OF_A_KIND: &str = "
    SELECT event_id, payload, schema_version
    FROM events AS e
    WHERE aggregate_type = ?
    AND EXISTS (
        SELECT 1 FROM events AS f
        WHERE f.aggregate_type = e.aggregate_type AND f.aggregate_id = e.aggregate_id
        AND f.previous_id IS NULL AND f.metadata ->> 'actor' IS ?
    )
    ORDER BY id
";

const EVERYBODYS_OF_A_KIND: &str = "
    SELECT event_id, payload, schema_version
    FROM events AS e
    WHERE aggregate_type = ?
    AND EXISTS (
        SELECT 1 FROM events AS f
        WHERE f.aggregate_type = e.aggregate_type AND f.aggregate_id = e.aggregate_id
        AND f.previous_id IS NULL AND f.metadata ->> 'actor' IS NOT NULL
    )
    ORDER BY id
";

/// The events of a command by its idempotency key, in the streams of every kind: a command that
/// begins something names a new stream each time it comes. A key is one person's, and nobody's
/// where there is none.
const SENT_BEFORE: &str = "
    SELECT event_id, payload, schema_version, aggregate_type, aggregate_id, metadata ->> 'request'
    FROM events
    WHERE command_id = ? AND metadata ->> 'actor' IS ?
    ORDER BY id
";

/// The stream of a command that came before under its idempotency key, and its events.
pub type Before<E> = (String, Vec<(E, String)>);

/// Who has begun a stream, if it has begun; and its events.
type Read<E> = (Option<Option<String>>, Vec<(E, String)>);

const OF_A_STREAM: &str = "
    SELECT event_id, payload, schema_version, metadata ->> 'actor'
    FROM events
    WHERE aggregate_type = ? AND aggregate_id = ?
    ORDER BY id
";

fn owner_and_events<E: EventType + DeserializeOwned>(
    rows: &[Row],
) -> Result<Read<E>, EventStoreError> {
    let owner = rows.first().map(|row| get(row, 3)).transpose()?;
    let events = rows.iter().map(event_and_id).collect::<Result<_, _>>()?;
    Ok((owner, events))
}

/// The first three columns.
fn event_and_id<E: EventType + DeserializeOwned>(
    row: &Row,
) -> Result<(E, String), EventStoreError> {
    let event = event_from(&get::<String>(row, 1)?, get(row, 2)?)?;
    Ok((event, get(row, 0)?))
}

/// An event from what the log holds of it.
///
/// # Errors
///
/// When it has a form that this program does not know, as after a step back to an older release. To
/// guess what it means could change what is decided from it.
pub fn event_from<E: EventType + DeserializeOwned>(
    payload: &str,
    form: i64,
) -> Result<E, EventStoreError> {
    if form != E::FORM {
        let kind = EventStoreErrorKind::UnknownForm {
            form,
            known: E::FORM,
        };
        return Err(EventStoreError::new(kind));
    }
    Ok(serde_json::from_str(payload)?)
}

/// Where events are written, and what is the same for all of them.
struct Stream<'a> {
    aggregate_type: &'a str,
    stream: &'a str,
    person: Option<&'a str>,
    key: Option<&'a str>,
    beside: Option<&'a str>,
    sent: Option<&'a Sent>,
}

/// The kind is that of the command. Were it asked of the event, and the two differed, the next
/// command would not find what this one has written.
async fn append<E>(
    writing: &Writing<'_>,
    to: &Stream<'_>,
    mut last: Option<String>,
    events: Vec<E>,
) -> Result<Vec<(E, String)>, EventStoreError>
where
    E: EventType + IsFinal + Serialize,
{
    let mut written = Vec::with_capacity(events.len());
    for event in events {
        let event_id = Uuid::new_v4().to_string();
        let with: [Value; 13] = [
            event_id.as_str().into(),
            to.aggregate_type.into(),
            to.stream.into(),
            last.into(),
            event.event_type().into(),
            serde_json::to_string(&event)?.into(),
            event.is_final().into(),
            to.person.into(),
            to.beside.into(),
            to.key.into(),
            E::FORM.into(),
            to.sent.map(|sent| sent.id.as_str()).into(),
            to.sent.map(|sent| sent.request.as_str()).into(),
        ];
        writing.change(INSERT, with).await?;
        last = Some(event_id.clone());
        written.push((event, event_id));
    }
    Ok(written)
}

const INSERT: &str = "
    INSERT INTO events (
        event_id, aggregate_type, aggregate_id, previous_id, event_type, payload, final, metadata,
        schema_version, command_id
    )
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, CASE
        WHEN ?13 IS NOT NULL AND ?10 IS NOT NULL AND ?9 IS NOT NULL
            THEN json_object('actor', ?8, 'key', ?10, 'beside', json(?9), 'request', ?13)
        WHEN ?13 IS NOT NULL AND ?10 IS NOT NULL THEN json_object('actor', ?8, 'key', ?10, 'request', ?13)
        WHEN ?13 IS NOT NULL AND ?9 IS NOT NULL THEN json_object('actor', ?8, 'beside', json(?9), 'request', ?13)
        WHEN ?13 IS NOT NULL THEN json_object('actor', ?8, 'request', ?13)
        WHEN ?10 IS NOT NULL AND ?9 IS NOT NULL THEN json_object('actor', ?8, 'key', ?10, 'beside', json(?9))
        WHEN ?10 IS NOT NULL THEN json_object('actor', ?8, 'key', ?10)
        WHEN ?9 IS NOT NULL THEN json_object('actor', ?8, 'beside', json(?9))
        WHEN ?8 IS NOT NULL THEN json_object('actor', ?8)
    END, ?11, ?12)
";

/// The table of the events. A program runs it as one of its scripts, so once it was
/// published, what it does never changes: something new gets a script of its own.
pub const EVENTS_MIGRATION_SQL: &str = include_str!("events_migration.sql");

/// The index by which a command is found that came before under its idempotency key. A program
/// runs it as a script after [`EVENTS_MIGRATION_SQL`].
pub const COMMAND_IDS_MIGRATION_SQL: &str = include_str!("command_ids_migration.sql");

/// The triggers that refuse an event whose id, or whose place in its stream, is taken already. A
/// program runs it as a script after [`EVENTS_MIGRATION_SQL`].
pub const NO_REPLACE_MIGRATION_SQL: &str = include_str!("no_replace_migration.sql");

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
    enum Seat {
        Taken(String),
        Closed,
    }

    impl EventType for Seat {
        fn event_type(&self) -> String {
            "Seat".to_owned()
        }
    }

    impl IsFinal for Seat {
        fn is_final(&self) -> bool {
            *self == Self::Closed
        }
    }

    struct Take(&'static str);

    impl DeciderType for Take {
        fn decider_type(&self) -> String {
            "Seat".to_owned()
        }
    }

    /// A seat is taken once. "close" closes it, whether or not it is taken.
    fn decider() -> Decider<'static, Take, bool, Seat, &'static str> {
        Decider {
            decide: Box::new(|Take(who), taken| match (*who, taken) {
                ("close", _) => Ok(vec![Seat::Closed]),
                ("nobody", _) => Ok(vec![]),
                (_, true) => Err("taken"),
                (who, false) => Ok(vec![Seat::Taken(who.to_owned())]),
            }),
            evolve: Box::new(|_, _| true),
            initial_state: Box::new(|| false),
        }
    }

    /// What a later release writes.
    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
    struct LaterSeat;

    impl EventType for LaterSeat {
        const FORM: i64 = 2;

        fn event_type(&self) -> String {
            "Seat".to_owned()
        }
    }

    impl IsFinal for LaterSeat {
        fn is_final(&self) -> bool {
            false
        }
    }

    /// After a step back to an older release nothing is guessed, and nothing decided on a guess.
    #[tokio::test]
    async fn an_event_of_a_form_that_is_not_known_is_refused() {
        let log = in_memory().await;
        let later: EventRepository<Take, LaterSeat> = EventRepository::new(log.database.clone());
        let taken = later.decide("Seat", "1", None, |_| Ok::<_, ()>(vec![LaterSeat]));
        taken.await.unwrap().save().await.unwrap();
        assert_eq!(later.all("Seat").await.unwrap().len(), 1);

        let refused = |e: &EventStoreError| {
            matches!(
                e.kind(),
                EventStoreErrorKind::UnknownForm { form: 2, known: 1 }
            )
        };
        assert!(refused(&log.all("Seat").await.unwrap_err()));
        assert!(refused(&log.noted("Seat", "1").await.unwrap_err()));
        assert!(refused(&log.fetch_since(&["Seat"], 0).await.unwrap_err()));
        let given = log.give(&decider(), "1", &Take("ada")).await;
        assert!(matches!(given, Err(GiveError::Store(e)) if refused(&e)));
    }

    async fn in_memory() -> EventRepository<Take, Seat> {
        let database = Database::in_memory().await.unwrap();
        let tables = database.bring_up_to_date(&SCRIPTS);
        tables.await.unwrap();
        EventRepository::new(database)
    }

    const SCRIPTS: [&str; 3] = [
        EVENTS_MIGRATION_SQL,
        COMMAND_IDS_MIGRATION_SQL,
        NO_REPLACE_MIGRATION_SQL,
    ];

    /// A file that the test has for itself.
    struct File(std::path::PathBuf);

    impl File {
        fn new(name: &str) -> Self {
            let folder = format!("ironstar-store-{name}-{}", std::process::id());
            let folder = std::env::temp_dir().join(folder);
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        async fn open(&self) -> EventRepository<Take, Seat> {
            let database = Database::open(&self.0.join("log.db")).await.unwrap();
            let tables = database.bring_up_to_date(&SCRIPTS);
            tables.await.unwrap();
            EventRepository::new(database)
        }
    }

    impl Drop for File {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn key(id: &str, request: &str) -> Sent {
        Sent::new(id, request).unwrap()
    }

    /// The stream where the events stand, if the command came before, and the events.
    type Once = Result<(Option<String>, Vec<(Seat, String)>), GiveError<&'static str>>;

    /// Gives a command under a key, and saves what follows.
    async fn once(
        log: &EventRepository<Take, Seat>,
        stream: &str,
        who: &'static str,
        sent: &Sent,
    ) -> Once {
        let (rules, command) = (decider(), Take(who));
        let unsaved = log.write_once(&rules, stream, &command, Some(sent)).await?;
        let before = unsaved.before.clone();
        Ok((before, unsaved.save().await?))
    }

    /// Statements that this program does not contain. Another one could run them on the file.
    #[tokio::test]
    async fn no_statement_changes_an_event() {
        let log = in_memory().await;
        let first = Uuid::new_v4().to_string();
        let second = Uuid::new_v4().to_string();
        let put = async |how: &str, id: &str, event: &str, before: &str, last: &str| {
            let sql = format!(
                "INSERT {how} INTO events
                    (id, event_id, aggregate_type, aggregate_id, previous_id, event_type, payload, final)
                VALUES ({id}, '{event}', 'Seat', 's', {before}, 'x', '{{}}', {last})"
            );
            log.database
                .change(&sql, ())
                .await
                .map_err(|e| e.to_string())
        };
        put("", "5", &first, "NULL", "0").await.unwrap();
        let after_first = format!("'{first}'");
        put("", "NULL", &second, &after_first, "0").await.unwrap();
        let after_second = format!("'{second}'");
        let all = async || {
            let rows = log
                .database
                .rows("SELECT id, event_id FROM events ORDER BY id", ());
            let rows = rows.await.unwrap();
            let row = |row| (get::<i64>(row, 0).unwrap(), get::<String>(row, 1).unwrap());
            rows.iter().map(row).collect::<Vec<_>>()
        };
        let before = all().await;
        assert_eq!(before, [(5, first.clone()), (6, second.clone())]);

        let new = Uuid::new_v4().to_string();
        let immutable = "Events are immutable";
        for (how, id, event, previous, last, why) in [
            ("OR REPLACE", "6", &new, &after_second, "0", immutable),
            ("OR REPLACE", "NULL", &second, &after_second, "0", immutable),
            ("OR REPLACE", "NULL", &new, &after_first, "0", immutable),
            ("", "NULL", &new, &after_first, "0", immutable),
            ("", "3", &new, &after_second, "0", "above all others"),
            (
                "OR REPLACE",
                "3",
                &new,
                &after_second,
                "0",
                "above all others",
            ),
            ("", "0", &new, &after_second, "0", "above all others"),
            ("", "-1", &new, &after_second, "0", "above all others"),
            ("", "NULL", &new, &after_second, "2", "final must be"),
        ] {
            let said = put(how, id, event, previous, last).await;
            assert!(
                said.as_ref().is_err_and(|e| e.contains(why)),
                "{how} {id}: {said:?}"
            );
            assert_eq!(all().await, before);
        }
        for sql in ["UPDATE events SET payload = '[]'", "DELETE FROM events"] {
            let said = log.database.change(sql, ()).await.unwrap_err();
            assert!(said.to_string().contains(immutable), "{said}");
        }
        put("", "NULL", &new, &after_second, "1").await.unwrap();
        assert_eq!(all().await.len(), 3);
    }

    /// The answer was lost and the command comes again. Whoever handles it has made a new stream
    /// for it, as for everything that begins something.
    #[tokio::test]
    async fn a_command_that_comes_again_is_answered_with_what_was_stored() {
        let log = in_memory().await;
        let sent = key("k", "a seat for ada");
        let (before, stored) = once(&log, "1", "ada", &sent).await.unwrap();
        assert_eq!(before, None);

        let again = once(&log, "2", "ada", &sent).await.unwrap();
        assert_eq!(again, (Some("1".to_owned()), stored.clone()));
        assert_eq!(log.all("Seat").await.unwrap(), stored);
        // On its own stream it would be refused by now.
        let again = once(&log, "1", "ada", &sent).await.unwrap();
        assert_eq!(again, (Some("1".to_owned()), stored.clone()));
        // Without the key it is a new command.
        let new = log.give(&decider(), "2", &Take("ada")).await.unwrap();
        assert_ne!(new, stored);
    }

    #[tokio::test]
    async fn something_else_under_a_key_that_was_used_is_refused() {
        let log = in_memory().await;
        let sent = key("k", "a seat for ada");
        once(&log, "1", "ada", &sent).await.unwrap();

        let refused = once(&log, "2", "bob", &key("k", "a seat for bob")).await;
        assert!(matches!(refused, Err(GiveError::Another)));
        // Events of another kind were not asked for by this request, whatever its checksum says.
        let table = |_: &[(Seat, String)]| Ok::<_, ()>(vec![Seat::Closed]);
        let refused = log.decide_once("Table", "1", None, Some(&sent), table);
        assert!(matches!(refused.await.err(), Some(GiveError::Another)));
        assert_eq!(log.all("Seat").await.unwrap().len(), 1);
        assert!(log.all("Table").await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn of_twenty_at_once_under_one_key_one_is_stored() {
        let file = File::new("at-once");
        let log = file.open().await;
        let sent = key("k", "a seat");
        let answers = (0..20).map(|n: usize| {
            let (log, sent) = (&log, &sent);
            async move {
                let stream = n.to_string();
                let (before, events) = once(log, &stream, "somebody", sent).await.unwrap();
                (before.unwrap_or(stream), events)
            }
        });
        let answers = futures::future::join_all(answers).await;
        let stored = log.all("Seat").await.unwrap();
        assert_eq!(stored.len(), 1);
        assert!(answers.iter().all(|answer| *answer == answers[0]));
        assert_eq!(answers[0].1, stored);
    }

    /// Nobody is one of them: without signing in, the key counts among what nobody owns.
    #[tokio::test]
    async fn the_same_key_from_two_people_is_two_commands() {
        let nobody = in_memory().await;
        let ada = nobody.of(Actor::person("ada"));
        let bob = nobody.of(Actor::person("bob"));
        let sent = key("k", "a seat");
        for (log, stream) in [(&ada, "1"), (&nobody, "2"), (&bob, "3")] {
            let (before, _) = once(log, stream, "x", &sent).await.unwrap();
            assert_eq!(before, None);
        }
        for (log, stream) in [(&ada, "1"), (&nobody, "2"), (&bob, "3")] {
            let (before, _) = once(log, "9", "x", &sent).await.unwrap();
            assert_eq!(before.as_deref(), Some(stream));
        }
        assert_eq!(nobody.all("Seat").await.unwrap().len(), 3);
    }

    /// A command that stored nothing left nothing, not even its key.
    #[tokio::test]
    async fn a_key_whose_command_stored_nothing_serves_again() {
        let log = in_memory().await;
        log.give(&decider(), "1", &Take("ada")).await.unwrap();

        let refused = once(&log, "1", "bob", &key("k", "bob")).await;
        assert!(matches!(refused, Err(GiveError::Refused("taken"))));
        let nothing = once(&log, "2", "nobody", &key("k", "nobody")).await;
        assert_eq!(nothing.unwrap(), (None, Vec::new()));
        let (rules, cy) = (decider(), key("k", "cy"));
        let dropped = log.write_once(&rules, "2", &Take("cy"), Some(&cy)).await;
        drop(dropped.unwrap());

        let (_, stored) = once(&log, "2", "dan", &key("k", "dan")).await.unwrap();
        assert_eq!(stored[0].0, Seat::Taken("dan".to_owned()));
        // From now on the key stands for that request.
        let late = once(&log, "3", "bob", &key("k", "bob")).await;
        assert!(matches!(late, Err(GiveError::Another)));
    }

    #[tokio::test]
    async fn a_key_is_known_after_the_file_was_closed_and_opened() {
        let file = File::new("opened-again");
        let sent = key("k", "a seat");
        let (_, stored) = once(&file.open().await, "1", "ada", &sent).await.unwrap();
        let again = once(&file.open().await, "2", "ada", &sent).await.unwrap();
        assert_eq!(again, (Some("1".to_owned()), stored));
    }

    #[tokio::test]
    async fn what_stands_beside_an_event_is_kept_with_a_key_too() {
        let log = in_memory().await.of(Actor::person("ada"));
        let beside = Some(r#"{"name":"Ada"}"#);
        let sent = key("k", "a seat");
        let seat = |_: &[(Seat, String)]| Ok::<_, ()>(vec![Seat::Taken("ada".into())]);
        let first = log.decide_once("Seat", "1", beside, Some(&sent), seat);
        let stored = first.await.unwrap().save().await.unwrap();

        let noted = log.noted("Seat", "1").await.unwrap();
        assert_eq!(noted[0].beside.as_deref(), beside);
        let again = log.decide_once("Seat", "2", beside, Some(&sent), seat);
        let again = again.await.unwrap();
        assert_eq!(
            (again.before.as_deref(), &again.events),
            (Some("1"), &stored)
        );
    }

    /// It is looked for while nobody else can write, so not in the whole log.
    #[tokio::test]
    async fn a_key_is_found_by_its_index() {
        let log = in_memory().await;
        let plan = format!("EXPLAIN QUERY PLAN {SENT_BEFORE}");
        let plan = log.database.rows(&plan, ("k", None::<&str>)).await.unwrap();
        let plan: String = get(&plan[0], 3).unwrap();
        assert!(plan.contains("USING INDEX idx_events_command"), "{plan}");
    }

    #[derive(Debug)]
    struct Ended;

    impl CameBy for Ended {
        fn name(&self) -> &str {
            "ended"
        }

        fn still_holds<'a>(
            &'a self,
            _: &'a Writing<'_>,
        ) -> Pin<Box<dyn Future<Output = Result<bool, EventStoreError>> + Send + 'a>> {
            Box::pin(async { Ok(false) })
        }
    }

    /// He does not learn what was stored either.
    #[tokio::test]
    async fn what_somebody_came_by_is_asked_before_his_key_is_looked_for() {
        let ada = in_memory().await.of(Actor::person("ada"));
        let sent = key("k", "a seat");
        once(&ada, "1", "ada", &sent).await.unwrap();

        let ended = ada.of(Actor::person("ada").by(Arc::new(Ended)));
        let again = once(&ended, "2", "ada", &sent).await;
        assert!(matches!(again, Err(GiveError::NoMore)));
    }

    /// Whoever looks at something of his own first asks this before, and nothing is decided.
    #[tokio::test]
    async fn what_was_stored_under_a_key_is_found_without_deciding() {
        let ada = in_memory().await.of(Actor::person("ada"));
        let sent = key("k", "a seat");
        let unknown = ada.before::<&str>("Seat", &sent).await.unwrap();
        assert!(unknown.is_none());
        let (_, stored) = once(&ada, "1", "ada", &sent).await.unwrap();

        let known = ada.before::<&str>("Seat", &sent).await.unwrap();
        assert_eq!(known, Some(("1".to_owned(), stored)));
        let other = ada.before::<&str>("Seat", &key("k", "another seat")).await;
        assert!(matches!(other, Err(GiveError::Another)));
        let ended = ada.of(Actor::person("ada").by(Arc::new(Ended)));
        let late = ended.before::<&str>("Seat", &sent).await;
        assert!(matches!(late, Err(GiveError::NoMore)));
        let all = ada.fetch_events_by_aggregate("Seat", "1").await.unwrap();
        assert_eq!(all.len(), 1);
    }

    #[test]
    fn a_key_has_a_longest_length_and_is_not_empty() {
        assert!(Sent::new(&"k".repeat(Sent::LONGEST), "").is_some());
        assert!(Sent::new(&"k".repeat(Sent::LONGEST + 1), "").is_none());
        assert!(Sent::new("", "").is_none());
    }

    #[tokio::test]
    async fn a_command_is_decided_on_what_was_written() {
        let log = in_memory().await;
        let ada = log.give(&decider(), "1", &Take("ada")).await.unwrap();
        assert_eq!(ada[0].0, Seat::Taken("ada".to_owned()));
        assert!(matches!(
            log.give(&decider(), "1", &Take("bob")).await,
            Err(GiveError::Refused("taken"))
        ));
        assert!(
            log.give(&decider(), "2", &Take("nobody"))
                .await
                .unwrap()
                .is_empty()
        );
        log.give(&decider(), "2", &Take("bob")).await.unwrap();

        assert_eq!(
            log.fetch_events_by_aggregate("Seat", "1").await.unwrap(),
            ada
        );
        assert_eq!(log.fetch_all_events_by_type("Seat").await.unwrap().len(), 2);
        let later = log.fetch_since(&["Seat"], 1).await.unwrap();
        assert_eq!(
            later
                .iter()
                .map(|e| (e.sequence, e.aggregate_id.as_str()))
                .collect::<Vec<_>>(),
            [(2, "2")]
        );
        assert!(log.fetch_since(&["Other"], 0).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn what_stands_beside_an_event_is_kept_with_it() {
        let nobody = in_memory().await;
        let log = nobody.of(Actor::person("ada"));
        let beside = Some(r#"{"name":"Ada \"L.\""}"#);
        let seat = |before: &[(Seat, String)]| {
            if before.is_empty() {
                Ok(vec![Seat::Taken("ada".into())])
            } else {
                Err("taken")
            }
        };
        let begun = Utc::now();
        let unsaved = log.decide("Seat", "1", beside, seat).await.unwrap();
        unsaved.save().await.unwrap();
        // Dropped before it is saved: it never was.
        drop(log.decide("Seat", "2", beside, seat).await.unwrap());

        let all = log.noted("Seat", "1").await.unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].event, Seat::Taken("ada".into()));
        assert_eq!(all[0].beside.as_deref(), beside);
        let ago = Utc::now() - all[0].at;
        assert!(
            all[0].at <= Utc::now() && ago.num_seconds() <= (Utc::now() - begun).num_seconds() + 1
        );
        assert!(log.noted("Seat", "2").await.unwrap().is_empty());

        // The owner is still known, and nobody else sees it or writes there.
        assert!(nobody.noted("Seat", "1").await.unwrap().is_empty());
        let other = log.of(Actor::person("bob"));
        let refused = other.decide("Seat", "1", None, seat).await;
        assert!(matches!(refused.err(), Some(GiveError::NotYours)));
        assert!(matches!(
            log.decide("Seat", "1", None, seat).await.err(),
            Some(GiveError::Refused("taken"))
        ));
    }

    #[tokio::test]
    async fn nothing_is_written_after_the_last_event() {
        let log = in_memory().await;
        log.give(&decider(), "1", &Take("close")).await.unwrap();
        let again = log.give(&decider(), "1", &Take("close")).await;
        assert!(again.is_err_and(|e| e.to_string().contains("finalized aggregate stream")),);
    }

    /// Forty people want the same ten seats at the same moment.
    #[tokio::test]
    async fn of_many_at_once_one_gets_the_seat() {
        let folder = std::env::temp_dir().join(format!("ironstar-store-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let _ = std::fs::remove_file(folder.join("log.db"));
        let database = Database::open(&folder.join("log.db")).await.unwrap();
        let tables = database.bring_up_to_date(&SCRIPTS);
        tables.await.unwrap();
        let log: EventRepository<Take, Seat> = EventRepository::new(database);

        let answers = (0..40).map(|n: usize| {
            let log = &log;
            async move {
                let seat = (n % 10).to_string();
                match log.give(&decider(), &seat, &Take("somebody")).await {
                    Ok(_) => "got it".to_owned(),
                    Err(GiveError::Refused(why)) => why.to_owned(),
                    Err(why @ (GiveError::NotYours | GiveError::NoMore | GiveError::Another)) => {
                        why.to_string()
                    }
                    Err(GiveError::Store(e)) => e.to_string(),
                }
            }
        });
        let mut answers = futures::future::join_all(answers).await;
        let _ = std::fs::remove_dir_all(&folder);
        answers.sort();
        assert_eq!(answers, [vec!["got it"; 10], vec!["taken"; 30]].concat());
    }
}
