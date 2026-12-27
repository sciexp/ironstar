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
use ironstar_event_store::{EventRepository, GiveError};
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
    let stream = command.identifier();
    let stream = if C::ONE_EACH {
        log.own(&stream)
    } else {
        stream
    };
    let events = log
        .give(&C::decider(), &stream, &command)
        .await
        .map_err(|e| match e {
            GiveError::Refused(why) => why.into(),
            GiveError::NotYours => {
                InfrastructureError::not_found(command.decider_type(), command.identifier()).into()
            }
            GiveError::NoMore => InfrastructureError::new(InfrastructureErrorKind::NoMore).into(),
            GiveError::Store(e) => e.into(),
        })?;
    if let Some(bus) = bus {
        publish_events_fire_and_forget(bus, &events).await;
    }
    Ok(events)
}
