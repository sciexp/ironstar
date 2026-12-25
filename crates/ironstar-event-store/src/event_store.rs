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

/// Why a command wrote nothing.
#[derive(Debug, thiserror::Error)]
pub enum GiveError<W> {
    #[error("refused")]
    Refused(W),
    /// Somebody else has begun this stream.
    #[error("this is somebody else's")]
    NotYours,
    /// He came by something that has ended since he was let in.
    #[error("what he came by has ended")]
    NoMore,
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

impl<W> From<DatabaseError> for GiveError<W> {
    fn from(e: DatabaseError) -> Self {
        Self::Store(e.into())
    }
}

/// The events of one kind in the log, and the commands that write them.
///
/// Whoever gave the first command of a stream owns it, as `Log.begunBy` in
/// `spec/Ironstar/People.lean` says. A repository reads and writes only what its person owns.
/// A new one is nobody's: it sees what the program has begun, and what was written while
/// nobody signed in.
#[derive(Debug, Clone)]
pub struct EventRepository<C, E> {
    database: Database,
    actor: Actor,
    _phantom: PhantomData<(C, E)>,
}

impl<C, E> EventRepository<C, E> {
    /// Create a new event repository with the given database.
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
    /// Fetch all events for a given aggregate type.
    ///
    /// This method retrieves events across all aggregate instances of the specified type,
    /// useful for building list-oriented read models that aggregate data from multiple
    /// aggregate instances (e.g., listing all todos from all TodoId aggregates).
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
    /// This method provides direct access to events without requiring a command,
    /// useful for query handlers that need to replay events through a View.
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
    /// On a stream of somebody else it gets the answer that it would get on an empty one.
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
        let aggregate_type = command.decider_type();
        self.decide(&aggregate_type, stream, None, |before| {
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
    /// for what the rules do not use. The kind is not checked: a program names its own, and none of
    /// the door's.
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
        let writing = self.database.write().await?;
        if let Some(came_by) = &self.actor.came_by
            && !came_by.still_holds(&writing).await?
        {
            return Err(GiveError::NoMore);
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
        };
        let last = before.into_iter().next_back().map(|(_, id)| id);
        let events = append(&writing, &to, last, events).await?;
        Ok(Unsaved {
            writing,
            events,
            aggregate_type: aggregate_type.to_owned(),
        })
    }
}

/// Events that are written and not saved. Dropped, they never were.
pub struct Unsaved<'a, E> {
    pub writing: Writing<'a>,
    /// Each with its id.
    pub events: Vec<(E, String)>,
    aggregate_type: String,
}

impl<E> Unsaved<'_, E> {
    /// # Errors
    ///
    /// When it cannot be saved. Then nothing is.
    pub async fn save(self) -> Result<Vec<(E, String)>, EventStoreError> {
        self.writing.commit().await?;
        if !self.events.is_empty() {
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
        let with: [Value; 11] = [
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
        schema_version
    )
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, CASE
        WHEN ?10 IS NOT NULL AND ?9 IS NOT NULL THEN json_object('actor', ?8, 'key', ?10, 'beside', json(?9))
        WHEN ?10 IS NOT NULL THEN json_object('actor', ?8, 'key', ?10)
        WHEN ?9 IS NOT NULL THEN json_object('actor', ?8, 'beside', json(?9))
        WHEN ?8 IS NOT NULL THEN json_object('actor', ?8)
    END, ?11)
";

/// SQL migration for the events table.
///
/// Embedded directly so tests can create the schema without depending on
/// the monolith's migrations directory.
pub const EVENTS_MIGRATION_SQL: &str = include_str!("events_migration.sql");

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
        let tables = database.bring_up_to_date(&[EVENTS_MIGRATION_SQL]);
        tables.await.unwrap();
        EventRepository::new(database)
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
        let tables = database.bring_up_to_date(&[EVENTS_MIGRATION_SQL]);
        tables.await.unwrap();
        let log: EventRepository<Take, Seat> = EventRepository::new(database);

        let answers = (0..40).map(|n: usize| {
            let log = &log;
            async move {
                let seat = (n % 10).to_string();
                match log.give(&decider(), &seat, &Take("somebody")).await {
                    Ok(_) => "got it".to_owned(),
                    Err(GiveError::Refused(why)) => why.to_owned(),
                    Err(why @ (GiveError::NotYours | GiveError::NoMore)) => why.to_string(),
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
