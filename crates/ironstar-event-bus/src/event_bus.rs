//! Event bus abstraction and Zenoh implementation for post-persist event publishing.
//!
//! The EventBus trait provides a publish-only interface for broadcasting events after
//! they have been successfully persisted to the event store. This follows the CQRS
//! pattern where the event store is the source of truth and the event bus is used
//! only for notification.
//!
//! # Key design decisions
//!
//! - **Fire-and-forget**: Publish errors are logged but do not fail the command.
//!   The event store is the source of truth. The bus does not send again what was lost: an
//!   open page finds it in the log at its next notice, or when it is loaded again.
//!
//! - **Post-persist only**: Events are published AFTER successful persistence,
//!   never before. This ensures subscribers never receive events that were
//!   not durably stored.
//!
//! - **Key expressions**: Zenoh uses hierarchical key expressions for routing:
//!   `events/{aggregate_type}/{aggregate_id}`. Subscribers use wildcards like
//!   `events/Todo/**` to receive all Todo events.
//!
//! # Usage pattern
//!
//! ```rust,ignore
//! // After the events were saved
//! for (event, _id) in &saved_events {
//!     if let Err(e) = event_bus.publish(event).await {
//!         tracing::warn!(error = %e, "Failed to publish event to bus");
//!     }
//! }
//! ```

use crate::error::EventBusError;
use crate::key_expr::{aggregate_type_pattern, event_key_without_sequence};
use futures::stream::{self, Stream};
use ironstar_core::{DeciderType, Identifier};
use serde::Serialize;
use std::future::Future;
use std::sync::Arc;
use tracing::warn;
use zenoh::Session;
use zenoh::handlers::RingChannel;

/// Event bus trait for publishing domain events after persistence.
///
/// Implementations are expected to be fire-and-forget: callers should log
/// failures but not propagate them as command errors.
///
/// # Type constraints
///
/// Events must implement:
/// - `Identifier`: Provides the aggregate ID for key expression routing
/// - `DeciderType`: Provides the aggregate type for key expression routing
/// - `Serialize`: Enables JSON payload serialization
///
/// # Design: publish-only interface
///
/// This trait intentionally omits a `subscribe` method. A Zenoh subscription ends when its
/// `Subscriber` is dropped, so the caller has to own that value. A trait method would have
/// to return it as a concrete type or a boxed trait object, which does not fit well.
///
/// Instead, implementations expose their session (e.g., [`ZenohEventBus::session`]), on which
/// a caller subscribes directly. This design:
/// - Preserves Zenoh's zero-copy efficiency and type-safe key expressions
/// - Lets subscribers use features of Zenoh itself, such as wildcards in key expressions
/// - Keeps the trait focused on the common publish interface across implementations
///
/// For subscription patterns, see the [`key_expr`](super::key_expr) module which provides
/// helper functions for constructing subscription patterns.
pub trait EventBus: Send + Sync {
    /// Publish an event to the event bus.
    ///
    /// Returns `Ok(())` on success, or an error that should be logged but
    /// not propagated to fail the command.
    fn publish<E>(&self, event: &E) -> impl Future<Output = Result<(), EventBusError>> + Send
    where
        E: Identifier + DeciderType + Serialize + Sync;
}

/// Zenoh-based event bus using key expression routing.
///
/// Events are published to key expressions of the form:
/// `events/{aggregate_type}/{aggregate_id}`
///
/// Subscribers can use wildcards to filter:
/// - `events/Todo/**` - All Todo events
/// - `events/Todo/abc-123` - Events for specific Todo
/// - `events/**` - All events (global audit log)
#[derive(Clone)]
pub struct ZenohEventBus {
    session: Arc<Session>,
}

impl ZenohEventBus {
    /// Create an event bus that publishes on this Zenoh session.
    ///
    /// Use `zenoh_embedded_config()` to create a session configured for
    /// embedded (in-process) mode with no network communication.
    #[must_use]
    pub fn new(session: Arc<Session>) -> Self {
        Self { session }
    }

    /// What is published of these kinds of events, as notices without content: whoever hears one looks
    /// into the log. They are heard from the moment on when this returns.
    ///
    /// Of notices that nobody takes, only the last one is kept, so publishing never waits for a page.
    /// A queue that keeps them all would make it wait.
    ///
    /// # Errors
    ///
    /// When the bus takes no subscriber.
    pub async fn notices(
        &self,
        kinds: &[&str],
    ) -> Result<impl Stream<Item = ()> + Send + Unpin + use<>, EventBusError> {
        let mut heard = Vec::with_capacity(kinds.len());
        for kind in kinds {
            let subscriber = self
                .session
                .declare_subscriber(aggregate_type_pattern(kind))
                .with(RingChannel::new(1))
                .await
                .map_err(|e| EventBusError::event_bus(e.to_string()))?;
            heard.push(Box::pin(stream::unfold(
                subscriber,
                |subscriber| async move {
                    subscriber.recv_async().await.ok().map(|_| ((), subscriber))
                },
            )));
        }
        Ok(stream::select_all(heard))
    }

    /// The Zenoh session of this bus, for creating subscribers and for other operations of
    /// Zenoh that do not fit the [`EventBus`] trait.
    ///
    /// # Why subscription is via session, not the trait
    ///
    /// A Zenoh subscription ends when its `Subscriber` is dropped, so callers have to hold that
    /// value. This does not fit well into a trait method, which would need to return an
    /// abstract type.
    ///
    /// Direct session access provides:
    /// - Full access to Zenoh's key expression wildcards (`events/Todo/**`)
    /// - Zero-copy message handling via Zenoh's `Sample` type
    /// - Natural Rust ownership semantics for subscription lifecycle
    ///
    /// # Example
    ///
    /// ```rust,ignore
    /// use ironstar_event_bus::{ZenohEventBus, aggregate_type_pattern};
    ///
    /// let event_bus = ZenohEventBus::new(session);
    ///
    /// // Subscribe to all Todo events using key expression pattern.
    /// // The ring drops the oldest when it is full, so publishing never waits for this reader.
    /// let subscriber = event_bus.session()
    ///     .declare_subscriber(aggregate_type_pattern("Todo"))
    ///     .with(zenoh::handlers::RingChannel::new(256))
    ///     .await?;
    ///
    /// // Subscriber lives until dropped
    /// while let Ok(sample) = subscriber.recv_async().await {
    ///     // Process event...
    /// }
    /// ```
    ///
    /// See [`aggregate_type_pattern`](super::key_expr::aggregate_type_pattern) and
    /// [`aggregate_instance_pattern`](super::key_expr::aggregate_instance_pattern)
    /// for subscription pattern helpers.
    #[must_use]
    pub fn session(&self) -> &Arc<Session> {
        &self.session
    }
}

impl EventBus for ZenohEventBus {
    async fn publish<E>(&self, event: &E) -> Result<(), EventBusError>
    where
        E: Identifier + DeciderType + Serialize + Sync,
    {
        let aggregate_type = event.decider_type();
        let aggregate_id = event.identifier();
        let key_expr = event_key_without_sequence(&aggregate_type, &aggregate_id);

        let payload = serde_json::to_vec(event)?;

        self.session
            .put(&key_expr, payload)
            .await
            .map_err(|e| EventBusError::event_bus(e.to_string()))?;

        Ok(())
    }
}

/// Create a Zenoh configuration for embedded (in-process) mode.
///
/// This configuration disables all network communication:
/// - No listening for incoming connections
/// - No connecting to remote endpoints
/// - No multicast or gossip discovery
///
/// Zenoh runs entirely in-process, suitable for single-binary deployments.
/// When multi-node distribution is needed, configure endpoints and scouting
/// via environment variables or configuration files.
///
/// # Panics
///
/// Panics if JSON configuration insertion fails, which indicates a bug
/// in the configuration keys.
#[allow(clippy::expect_used)] // Panic on invalid config keys is documented programming bug
#[must_use]
pub fn zenoh_embedded_config() -> zenoh::Config {
    let mut config = zenoh::Config::default();

    // Disable network communication for embedded mode
    config
        .insert_json5("listen/endpoints", "[]")
        .expect("valid config key: listen/endpoints");
    config
        .insert_json5("connect/endpoints", "[]")
        .expect("valid config key: connect/endpoints");
    config
        .insert_json5("scouting/multicast/enabled", "false")
        .expect("valid config key: scouting/multicast/enabled");
    config
        .insert_json5("scouting/gossip/enabled", "false")
        .expect("valid config key: scouting/gossip/enabled");

    config
}

/// Open a Zenoh session in embedded mode.
///
/// The configuration is that of [`zenoh_embedded_config`]. For production use, consider
/// creating the session once at application startup and sharing it via `Arc<Session>`.
///
/// # Errors
///
/// Returns an error if the Zenoh session fails to open.
pub async fn open_embedded_session() -> Result<Session, EventBusError> {
    let config = zenoh_embedded_config();
    zenoh::open(config)
        .await
        .map_err(|e| EventBusError::event_bus(format!("failed to open zenoh session: {e}")))
}

/// Publish events to the event bus with fire-and-forget semantics.
///
/// Errors are logged but not propagated, so that a failure of the event bus does not fail
/// the command. After an error the remaining events are still tried.
///
/// # Arguments
///
/// * `event_bus` - The event bus to publish to
/// * `events` - Events from the event store, each with its ID
pub async fn publish_events_fire_and_forget<'a, E, B>(
    event_bus: &B,
    events: impl IntoIterator<Item = &'a (E, String)>,
) where
    E: Identifier + DeciderType + Serialize + Sync + 'a,
    B: EventBus,
{
    for (event, _version) in events {
        if let Err(e) = event_bus.publish(event).await {
            warn!(
                error = %e,
                aggregate_type = %event.decider_type(),
                aggregate_id = %event.identifier(),
                "Failed to publish event to bus"
            );
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use std::time::Duration;

    // Test event type
    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
    struct TestEvent {
        id: String,
        data: String,
    }

    impl Identifier for TestEvent {
        fn identifier(&self) -> String {
            self.id.clone()
        }
    }

    impl DeciderType for TestEvent {
        fn decider_type(&self) -> String {
            "Test".to_string()
        }
    }

    // Zenoh requires multi-threaded runtime for its internal task scheduling.
    // Use `flavor = "multi_thread"` with `worker_threads = 1` for minimal overhead.

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn zenoh_embedded_config_creates_valid_config() {
        let config = zenoh_embedded_config();
        // Config should be usable to open a session
        let session = zenoh::open(config).await;
        assert!(
            session.is_ok(),
            "Should create valid session from embedded config"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn publish_and_subscribe_roundtrip() {
        let session = Arc::new(open_embedded_session().await.expect("session should open"));
        let event_bus = ZenohEventBus::new(Arc::clone(&session));

        // Set up subscriber before publishing
        let subscriber = session
            .declare_subscriber("events/Test/**")
            .await
            .expect("subscriber should be created");

        let test_event = TestEvent {
            id: "test-123".to_string(),
            data: "hello world".to_string(),
        };

        // Publish event
        event_bus
            .publish(&test_event)
            .await
            .expect("publish should succeed");

        // Receive with timeout
        let sample = tokio::time::timeout(Duration::from_secs(10), subscriber.recv_async())
            .await
            .expect("should receive within timeout")
            .expect("recv should succeed");

        // Verify key expression
        assert_eq!(sample.key_expr().as_str(), "events/Test/test-123");

        // Verify payload deserializes correctly
        let received: TestEvent =
            serde_json::from_slice(&sample.payload().to_bytes()).expect("should deserialize");
        assert_eq!(received, test_event);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn key_expression_filtering_works() {
        let session = Arc::new(open_embedded_session().await.expect("session should open"));
        let event_bus = ZenohEventBus::new(Arc::clone(&session));

        // Subscribe only to Todo events, not Test events
        let subscriber = session
            .declare_subscriber("events/Todo/**")
            .await
            .expect("subscriber should be created");

        let test_event = TestEvent {
            id: "test-456".to_string(),
            data: "should not receive".to_string(),
        };

        // Publish to Test aggregate (not Todo)
        event_bus
            .publish(&test_event)
            .await
            .expect("publish should succeed");

        // Should timeout because subscriber is filtering for Todo, not Test
        let result = tokio::time::timeout(Duration::from_millis(50), subscriber.recv_async()).await;

        assert!(result.is_err(), "Should timeout - event was filtered out");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn fire_and_forget_logs_errors_but_continues() {
        let session = Arc::new(open_embedded_session().await.expect("session should open"));
        let event_bus = ZenohEventBus::new(session);

        let events = vec![
            (
                TestEvent {
                    id: "a".to_string(),
                    data: "first".to_string(),
                },
                "v1".to_string(),
            ),
            (
                TestEvent {
                    id: "b".to_string(),
                    data: "second".to_string(),
                },
                "v2".to_string(),
            ),
        ];

        // Should complete without panicking
        publish_events_fire_and_forget(&event_bus, &events).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_page_that_does_not_read_holds_up_nobody() {
        use futures::StreamExt;

        let session = Arc::new(open_embedded_session().await.expect("session should open"));
        let bus = ZenohEventBus::new(session);
        let mut notices = bus.notices(&["Test"]).await.expect("notices");

        let publishing = tokio::spawn(async move {
            let event = TestEvent {
                id: "a".to_string(),
                data: String::new(),
            };
            for _ in 0..2000 {
                bus.publish(&event).await.expect("publish");
            }
            bus
        });
        let bus = tokio::time::timeout(Duration::from_secs(20), publishing)
            .await
            .expect("publishing should not wait for the page")
            .expect("publishing should not panic");

        let soon = Duration::from_secs(5);
        assert_eq!(
            tokio::time::timeout(soon, notices.next()).await,
            Ok(Some(()))
        );

        let event = TestEvent {
            id: "b".to_string(),
            data: String::new(),
        };
        bus.publish(&event).await.expect("publish");
        assert_eq!(
            tokio::time::timeout(soon, notices.next()).await,
            Ok(Some(()))
        );
    }
}
