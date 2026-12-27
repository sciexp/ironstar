//! Zenoh event bus and key expression routing for ironstar.
//!
//! This crate provides event publishing via `ZenohEventBus` implementing the `EventBus`
//! trait, and key expression utilities for CQRS routing.

// Whether a future can move between threads is asked through all layers of Zenoh.
#![recursion_limit = "256"]

pub mod error;
pub mod event_bus;
pub mod key_expr;

pub use error::{EventBusError, EventBusErrorKind};
pub use event_bus::{
    EventBus, ZenohEventBus, open_embedded_session, publish_events_fire_and_forget,
    zenoh_embedded_config,
};
pub use key_expr::{
    ALL_EVENTS, DOUBLE_WILD, EVENTS_ROOT, EventKeyExpr, ParseError as KeyExprParseError,
    SINGLE_WILD, aggregate_instance_pattern, aggregate_type_pattern, event_key,
    event_key_without_sequence,
};
