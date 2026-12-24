//! Giving a command to its area.

use crate::application::error::CommandPipelineError;
use crate::domain::catalog::{
    CatalogCommand, CatalogError, CatalogEvent, CatalogState, catalog_decider,
};
use crate::domain::dashboard::{
    DashboardCommand, DashboardError, DashboardEvent, DashboardState, dashboard_decider,
};
use crate::domain::query_session::{
    QuerySessionCommand, QuerySessionError, QuerySessionEvent, QuerySessionState,
    query_session_decider,
};
use crate::domain::saved_query::{
    SavedQueryCommand, SavedQueryError, SavedQueryEvent, SavedQueryState, saved_query_decider,
};
use crate::domain::todo::{TodoCommand, TodoError, TodoEvent, TodoState, todo_decider};
use crate::domain::user_preferences::{
    UserPreferencesCommand, UserPreferencesError, UserPreferencesEvent, UserPreferencesState,
    user_preferences_decider,
};
use crate::domain::workspace::{
    WorkspaceCommand, WorkspaceError, WorkspaceEvent, WorkspaceState, workspace_decider,
};
use crate::domain::workspace_preferences::{
    WorkspacePreferencesCommand, WorkspacePreferencesError, WorkspacePreferencesEvent,
    WorkspacePreferencesState, workspace_preferences_decider,
};
use crate::infrastructure::event_bus::{ZenohEventBus, publish_events_fire_and_forget};
use crate::infrastructure::event_store::{GiveError, SqliteEventRepository};
use ironstar_core::{Decider, DeciderType, EventType, Identifier, IsFinal};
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

    fn decider() -> Decider<'static, Self, Self::State, Self::Event, Self::Refusal>;
}

macro_rules! commands {
    ($($command:ty: $state:ty, $event:ty, $refusal:ty, $decider:path;)*) => {$(
        impl Command for $command {
            type State = $state;
            type Event = $event;
            type Refusal = $refusal;

            fn decider() -> Decider<'static, Self, $state, $event, $refusal> {
                $decider()
            }
        }
    )*};
}

commands! {
    TodoCommand: Option<TodoState>, TodoEvent, TodoError, todo_decider;
    CatalogCommand: CatalogState, CatalogEvent, CatalogError, catalog_decider;
    QuerySessionCommand: QuerySessionState, QuerySessionEvent, QuerySessionError, query_session_decider;
    WorkspaceCommand: WorkspaceState, WorkspaceEvent, WorkspaceError, workspace_decider;
    WorkspacePreferencesCommand: WorkspacePreferencesState, WorkspacePreferencesEvent, WorkspacePreferencesError, workspace_preferences_decider;
    DashboardCommand: DashboardState, DashboardEvent, DashboardError, dashboard_decider;
    SavedQueryCommand: SavedQueryState, SavedQueryEvent, SavedQueryError, saved_query_decider;
    UserPreferencesCommand: UserPreferencesState, UserPreferencesEvent, UserPreferencesError, user_preferences_decider;
}

/// Decides on a command, saves what follows from it, and tells the open pages. That they are
/// told can fail without harm: the log says what is true, and a page looks by itself too.
///
/// # Errors
///
/// When the command is refused, or the log cannot be read or written.
pub async fn give<C: Command>(
    log: &SqliteEventRepository<C, C::Event>,
    bus: Option<&ZenohEventBus>,
    command: C,
) -> Result<Vec<(C::Event, String)>, CommandPipelineError> {
    let events = log
        .give(&C::decider(), &command.identifier(), &command)
        .await
        .map_err(|e| match e {
            GiveError::Refused(why) => why.into(),
            GiveError::Store(e) => e.into(),
        })?;
    if let Some(bus) = bus {
        publish_events_fire_and_forget(bus, &events).await;
    }
    Ok(events)
}
