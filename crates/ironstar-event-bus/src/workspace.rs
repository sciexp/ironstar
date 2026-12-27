//! Workspace bounded context event publishing and subscription.
//!
//! The key expressions and the Zenoh subscribers here cover four aggregate types within the
//! Workspace bounded context:
//!
//! - **Workspace**: Core workspace lifecycle (create, rename, visibility)
//! - **Dashboard**: Chart placements, tabs, and layout within a workspace
//! - **SavedQuery**: User-saved SQL queries scoped to workspaces
//! - **UserPreferences**: Per-user theme, locale, and UI state
//!
//! # Key expression routing
//!
//! Each aggregate type publishes to its own key expression namespace using the
//! standard `events/{aggregate_type}/{aggregate_id}` schema from [`key_expr`](super::super::key_expr).
//! Subscribers use type-level patterns to receive relevant events:
//!
//! | Pattern | Matches |
//! |---------|---------|
//! | `events/Workspace/**` | All workspace lifecycle events |
//! | `events/Dashboard/**` | All dashboard layout events |
//! | `events/SavedQuery/**` | All saved query events |
//! | `events/UserPreferences/**` | All user preferences events |
//!
//! # Subscriber factory
//!
//! [`WorkspaceSubscriberFactory`] creates typed Zenoh subscribers for each aggregate
//! type, following the subscribe-before-replay invariant required for SSE feeds.

use crate::error::EventBusError;
use crate::key_expr::aggregate_type_pattern;
use std::sync::Arc;
use zenoh::Session;

/// Aggregate type identifier for Workspace events.
pub const WORKSPACE_TYPE: &str = "Workspace";

/// Aggregate type identifier for Dashboard events.
pub const DASHBOARD_TYPE: &str = "Dashboard";

/// Aggregate type identifier for SavedQuery events.
pub const SAVED_QUERY_TYPE: &str = "SavedQuery";

/// Aggregate type identifier for UserPreferences events.
pub const USER_PREFERENCES_TYPE: &str = "UserPreferences";

/// The aggregate types of the Workspace bounded context that have a subscriber here.
/// `WorkspacePreferences` has none.
pub const ALL_WORKSPACE_AGGREGATE_TYPES: [&str; 4] = [
    WORKSPACE_TYPE,
    DASHBOARD_TYPE,
    SAVED_QUERY_TYPE,
    USER_PREFERENCES_TYPE,
];

/// Key expression pattern for all Workspace lifecycle events.
pub fn workspace_events_pattern() -> String {
    aggregate_type_pattern(WORKSPACE_TYPE)
}

/// Key expression pattern for all Dashboard layout events.
pub fn dashboard_events_pattern() -> String {
    aggregate_type_pattern(DASHBOARD_TYPE)
}

/// Key expression pattern for all SavedQuery events.
pub fn saved_query_events_pattern() -> String {
    aggregate_type_pattern(SAVED_QUERY_TYPE)
}

/// Key expression pattern for all UserPreferences events.
pub fn user_preferences_events_pattern() -> String {
    aggregate_type_pattern(USER_PREFERENCES_TYPE)
}

/// A Zenoh subscriber that receives samples through a FIFO channel.
pub type ZenohSubscriber =
    zenoh::pubsub::Subscriber<zenoh::handlers::FifoChannelHandler<zenoh::sample::Sample>>;

/// Factory for creating typed Zenoh subscribers for Workspace bounded context aggregates.
///
/// Holds a reference to the Zenoh session and provides methods to create subscribers
/// for each aggregate type. Subscribers should be created before loading historical
/// events to satisfy the subscribe-before-replay invariant.
///
/// # Example
///
/// ```rust,ignore
/// let factory = WorkspaceSubscriberFactory::new(Arc::clone(&zenoh_session));
///
/// // Subscribe to workspace events for SSE feed
/// let subscriber = factory.subscribe_workspace().await?;
///
/// // Load historical events...
/// // Pass it to `ironstar_live::follow` as a stream of notices, which reads the log after each one
/// ```
#[derive(Clone)]
pub struct WorkspaceSubscriberFactory {
    session: Arc<Session>,
}

impl WorkspaceSubscriberFactory {
    /// Create a factory whose subscribers listen on this Zenoh session.
    #[must_use]
    pub fn new(session: Arc<Session>) -> Self {
        Self { session }
    }

    /// The Zenoh session on which the subscribers listen.
    #[must_use]
    pub fn session(&self) -> &Arc<Session> {
        &self.session
    }

    /// Subscribe to all Workspace lifecycle events.
    ///
    /// Pattern: `events/Workspace/**`
    pub async fn subscribe_workspace(&self) -> Result<ZenohSubscriber, EventBusError> {
        self.subscribe_aggregate(WORKSPACE_TYPE).await
    }

    /// Subscribe to all Dashboard layout events.
    ///
    /// Pattern: `events/Dashboard/**`
    pub async fn subscribe_dashboard(&self) -> Result<ZenohSubscriber, EventBusError> {
        self.subscribe_aggregate(DASHBOARD_TYPE).await
    }

    /// Subscribe to all SavedQuery events.
    ///
    /// Pattern: `events/SavedQuery/**`
    pub async fn subscribe_saved_query(&self) -> Result<ZenohSubscriber, EventBusError> {
        self.subscribe_aggregate(SAVED_QUERY_TYPE).await
    }

    /// Subscribe to all UserPreferences events.
    ///
    /// Pattern: `events/UserPreferences/**`
    pub async fn subscribe_user_preferences(&self) -> Result<ZenohSubscriber, EventBusError> {
        self.subscribe_aggregate(USER_PREFERENCES_TYPE).await
    }

    /// Subscribe to events for all of [`ALL_WORKSPACE_AGGREGATE_TYPES`].
    ///
    /// Returns one subscriber per aggregate type. Useful for creating a unified
    /// workspace SSE feed that streams the events of these types.
    pub async fn subscribe_all(
        &self,
    ) -> Result<Vec<(&'static str, ZenohSubscriber)>, EventBusError> {
        let mut subscribers = Vec::with_capacity(ALL_WORKSPACE_AGGREGATE_TYPES.len());
        for &aggregate_type in &ALL_WORKSPACE_AGGREGATE_TYPES {
            let subscriber = self.subscribe_aggregate(aggregate_type).await?;
            subscribers.push((aggregate_type, subscriber));
        }
        Ok(subscribers)
    }

    /// Subscribe to events for a specific aggregate type.
    async fn subscribe_aggregate(
        &self,
        aggregate_type: &str,
    ) -> Result<ZenohSubscriber, EventBusError> {
        let pattern = aggregate_type_pattern(aggregate_type);
        self.session
            .declare_subscriber(&pattern)
            .await
            .map_err(|e| {
                EventBusError::event_bus(format!(
                    "failed to create subscriber for {aggregate_type}: {e}"
                ))
            })
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::event_bus::{EventBus, ZenohEventBus, open_embedded_session};
    use ironstar_core::{DeciderType, Identifier};
    use std::time::Duration;

    // Minimal test event for verifying pub/sub routing
    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
    struct MockWorkspaceEvent {
        id: String,
        aggregate: String,
    }

    impl Identifier for MockWorkspaceEvent {
        fn identifier(&self) -> String {
            self.id.clone()
        }
    }

    impl DeciderType for MockWorkspaceEvent {
        fn decider_type(&self) -> String {
            self.aggregate.clone()
        }
    }

    #[test]
    fn aggregate_type_constants_match_domain_decider_types() {
        assert_eq!(WORKSPACE_TYPE, "Workspace");
        assert_eq!(DASHBOARD_TYPE, "Dashboard");
        assert_eq!(SAVED_QUERY_TYPE, "SavedQuery");
        assert_eq!(USER_PREFERENCES_TYPE, "UserPreferences");
    }

    #[test]
    fn all_workspace_aggregate_types_contains_four_types() {
        assert_eq!(ALL_WORKSPACE_AGGREGATE_TYPES.len(), 4);
        assert!(ALL_WORKSPACE_AGGREGATE_TYPES.contains(&"Workspace"));
        assert!(ALL_WORKSPACE_AGGREGATE_TYPES.contains(&"Dashboard"));
        assert!(ALL_WORKSPACE_AGGREGATE_TYPES.contains(&"SavedQuery"));
        assert!(ALL_WORKSPACE_AGGREGATE_TYPES.contains(&"UserPreferences"));
    }

    #[test]
    fn key_expression_patterns_follow_schema() {
        assert_eq!(workspace_events_pattern(), "events/Workspace/**");
        assert_eq!(dashboard_events_pattern(), "events/Dashboard/**");
        assert_eq!(saved_query_events_pattern(), "events/SavedQuery/**");
        assert_eq!(
            user_preferences_events_pattern(),
            "events/UserPreferences/**"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn subscriber_factory_creates_workspace_subscriber() {
        let session = Arc::new(open_embedded_session().await.expect("session should open"));
        let factory = WorkspaceSubscriberFactory::new(Arc::clone(&session));

        let subscriber = factory
            .subscribe_workspace()
            .await
            .expect("subscriber should be created");

        // Publish a workspace event via the event bus
        let event_bus = ZenohEventBus::new(Arc::clone(&session));
        let event = MockWorkspaceEvent {
            id: "ws-1".to_string(),
            aggregate: "Workspace".to_string(),
        };

        EventBus::publish(&event_bus, &event)
            .await
            .expect("publish should succeed");

        let sample = tokio::time::timeout(Duration::from_secs(10), subscriber.recv_async())
            .await
            .expect("should receive within timeout")
            .expect("recv should succeed");

        assert_eq!(sample.key_expr().as_str(), "events/Workspace/ws-1");

        let received: MockWorkspaceEvent =
            serde_json::from_slice(&sample.payload().to_bytes()).expect("should deserialize");
        assert_eq!(received, event);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn subscriber_factory_filters_by_aggregate_type() {
        let session = Arc::new(open_embedded_session().await.expect("session should open"));
        let factory = WorkspaceSubscriberFactory::new(Arc::clone(&session));

        // Subscribe only to Dashboard events
        let subscriber = factory
            .subscribe_dashboard()
            .await
            .expect("subscriber should be created");

        let event_bus = ZenohEventBus::new(Arc::clone(&session));

        // Publish a Workspace event (should NOT be received)
        let ws_event = MockWorkspaceEvent {
            id: "ws-1".to_string(),
            aggregate: "Workspace".to_string(),
        };
        EventBus::publish(&event_bus, &ws_event)
            .await
            .expect("publish should succeed");

        // Publish a Dashboard event (should be received)
        let db_event = MockWorkspaceEvent {
            id: "dashboard_db-1".to_string(),
            aggregate: "Dashboard".to_string(),
        };
        EventBus::publish(&event_bus, &db_event)
            .await
            .expect("publish should succeed");

        let sample = tokio::time::timeout(Duration::from_secs(10), subscriber.recv_async())
            .await
            .expect("should receive within timeout")
            .expect("recv should succeed");

        // Should receive the Dashboard event, not the Workspace event
        let received: MockWorkspaceEvent =
            serde_json::from_slice(&sample.payload().to_bytes()).expect("should deserialize");
        assert_eq!(received.aggregate, "Dashboard");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn subscribe_all_creates_subscribers_for_all_types() {
        let session = Arc::new(open_embedded_session().await.expect("session should open"));
        let factory = WorkspaceSubscriberFactory::new(Arc::clone(&session));

        let subscribers = factory
            .subscribe_all()
            .await
            .expect("all subscribers should be created");

        assert_eq!(subscribers.len(), 4);

        let types: Vec<&str> = subscribers.iter().map(|(t, _)| *t).collect();
        assert!(types.contains(&"Workspace"));
        assert!(types.contains(&"Dashboard"));
        assert!(types.contains(&"SavedQuery"));
        assert!(types.contains(&"UserPreferences"));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn subscriber_factory_session_accessor() {
        let session = Arc::new(open_embedded_session().await.expect("session should open"));
        let factory = WorkspaceSubscriberFactory::new(Arc::clone(&session));

        // Direct session access for custom subscriptions
        let custom_sub = factory
            .session()
            .declare_subscriber(aggregate_type_pattern("Workspace"))
            .await
            .expect("custom subscriber should be created");

        drop(custom_sub);
    }
}
