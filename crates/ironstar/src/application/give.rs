//! Giving a command to its area.

use crate::application::error::CommandPipelineError;
use crate::infrastructure::error::{InfrastructureError, InfrastructureErrorKind};
use ironstar_analytics::catalog::{
    CatalogCommand, CatalogError, CatalogEvent, CatalogState, catalog_decider,
};
use ironstar_analytics::query_session::{
    QuerySessionCommand, QuerySessionError, QuerySessionEvent, QuerySessionState,
    query_session_decider,
};
use ironstar_core::{Decider, DeciderType, EventType, Identifier, IsFinal};
use ironstar_event_bus::{ZenohEventBus, publish_events_fire_and_forget};
use ironstar_event_store::{EventRepository, GiveError, Sent};
use ironstar_telemetry::tell;
use ironstar_todo::{TodoCommand, TodoError, TodoEvent, TodoState, todo_decider};
use ironstar_workspace::{
    DashboardCommand, DashboardError, DashboardEvent, DashboardState, SavedQueryCommand,
    SavedQueryError, SavedQueryEvent, SavedQueryState, UserPreferencesCommand,
    UserPreferencesError, UserPreferencesEvent, UserPreferencesState, WorkspaceCommand,
    WorkspaceError, WorkspaceEvent, WorkspacePreferencesCommand, WorkspacePreferencesError,
    WorkspacePreferencesEvent, WorkspacePreferencesState, WorkspaceState, dashboard_decider,
    saved_query_decider, user_preferences_decider, workspace_decider,
    workspace_preferences_decider,
};
use serde::{Serialize, de::DeserializeOwned};

/// A kind of command, with what decides on it.
pub trait Command: Identifier + DeciderType + Send + Sync + Sized + 'static {
    type State: Send + 'static;
    type Event: Identifier
        + EventType
        + DeciderType
        + IsFinal
        + Serialize
        + DeserializeOwned
        + Clone
        + Send
        + Sync
        + 'static;
    type Refusal: Into<CommandPipelineError> + Send + 'static;
    /// Everybody has one stream of this kind, and the command names it for all alike.
    const ONE_EACH: bool;

    fn decider() -> Decider<'static, Self, Self::State, Self::Event, Self::Refusal>;
}

macro_rules! commands {
    ($($command:ty: $state:ty, $event:ty, $refusal:ty, $decider:path, $one_each:literal;)*) => {$(
        impl Command for $command {
            type State = $state;
            type Event = $event;
            type Refusal = $refusal;
            const ONE_EACH: bool = $one_each;

            fn decider() -> Decider<'static, Self, $state, $event, $refusal> {
                $decider()
            }
        }
    )*};
}

commands! {
    TodoCommand: Option<TodoState>, TodoEvent, TodoError, todo_decider, false;
    CatalogCommand: CatalogState, CatalogEvent, CatalogError, catalog_decider, true;
    QuerySessionCommand: QuerySessionState, QuerySessionEvent, QuerySessionError, query_session_decider, true;
    WorkspaceCommand: WorkspaceState, WorkspaceEvent, WorkspaceError, workspace_decider, false;
    WorkspacePreferencesCommand: WorkspacePreferencesState, WorkspacePreferencesEvent, WorkspacePreferencesError, workspace_preferences_decider, false;
    DashboardCommand: DashboardState, DashboardEvent, DashboardError, dashboard_decider, false;
    SavedQueryCommand: SavedQueryState, SavedQueryEvent, SavedQueryError, saved_query_decider, false;
    UserPreferencesCommand: UserPreferencesState, UserPreferencesEvent, UserPreferencesError, user_preferences_decider, false;
}

/// What came of a command.
pub struct Given<E> {
    /// The events that follow from it, each with its id.
    pub events: Vec<(E, String)>,
    /// Whether the command came before under its idempotency key. Then the events are those that
    /// were stored the first time, and nothing was decided or written now.
    pub before: bool,
}

/// Decides on a command, saves what follows from it, and tells the open pages. That they are
/// told can fail without harm: the log says what is true, and a page looks by itself too.
///
/// # Errors
///
/// When the command is refused, or the log cannot be read or written.
pub async fn give<C: Command>(
    log: &EventRepository<C, C::Event>,
    bus: Option<&ZenohEventBus>,
    command: C,
) -> Result<Vec<(C::Event, String)>, CommandPipelineError> {
    Ok(given(log, bus, command, None).await?.events)
}

/// As [`give`], for a command that was sent under an idempotency key and may come again. It is
/// stored once, however often it comes, and answered each time with the events of the first
/// time; [`Given::before`] says whether this was the first. Without a key it is [`give`].
///
/// # Errors
///
/// When the command is refused, or the log cannot be read or written.
pub async fn given<C: Command>(
    log: &EventRepository<C, C::Event>,
    bus: Option<&ZenohEventBus>,
    command: C,
    sent: Option<&Sent>,
) -> Result<Given<C::Event>, CommandPipelineError> {
    let stream = command.identifier();
    let stream = if C::ONE_EACH {
        log.own(&stream)
    } else {
        stream
    };
    let unsaved = log
        .write_once(&C::decider(), &stream, &command, sent)
        .await
        .map_err(|e| not_given(e, &command.decider_type(), &command.identifier()))?;
    let before = unsaved.before.is_some();
    let events = unsaved.save().await?;
    if before {
        tell::repeated();
    } else {
        tell::wrote(events.len());
    }
    // Of a repetition the pages were told the first time.
    if let (false, Some(bus)) = (before, bus) {
        publish_events_fire_and_forget(bus, &events).await;
    }
    Ok(Given { events, before })
}

/// The events that were stored when this command came the first time under its idempotency
/// key, or `None`: it has no key, or the key is not known. A handler asks this before it looks
/// at anything that can have changed since the first time, so that a command that was stored
/// is answered with what was stored. `kind` is the aggregate type of the command.
///
/// # Errors
///
/// When the key was used for another request, or the log cannot be read.
pub async fn came_before<C: Command>(
    log: &EventRepository<C, C::Event>,
    kind: &str,
    sent: Option<&Sent>,
) -> Result<Option<Vec<(C::Event, String)>>, CommandPipelineError> {
    let Some(sent) = sent else {
        return Ok(None);
    };
    let before = log.before::<C::Refusal>(kind, sent).await;
    let before = before.map_err(|e| not_given(e, kind, ""))?;
    if before.is_some() {
        tell::repeated();
    }
    Ok(before.map(|(_, events)| events))
}

fn not_given<W: Into<CommandPipelineError>>(
    e: GiveError<W>,
    kind: &str,
    stream: &str,
) -> CommandPipelineError {
    match e {
        GiveError::Refused(why) => why.into(),
        GiveError::NotYours => InfrastructureError::not_found(kind, stream).into(),
        GiveError::NoMore => InfrastructureError::new(InfrastructureErrorKind::NoMore).into(),
        GiveError::Another => InfrastructureError::new(InfrastructureErrorKind::KeyReused).into(),
        GiveError::Store(e) => e.into(),
    }
}
