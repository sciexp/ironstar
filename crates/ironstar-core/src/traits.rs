//! What the event store and the event bus have to know of a command or an event.
//!
//! - `Identifier`: Which stream a command or an event belongs to
//! - `EventType`: How the log names an event, and in which form it stores it
//! - `DeciderType`: Aggregate type name, for the log and the event bus
//! - `IsFinal`: Terminal state marker for aggregate lifecycle

pub use crate::decider::Identifier;

/// How the log names an event, and in which form it stores it.
///
/// The name is that of the variant, as in the serde tag.
pub trait EventType {
    /// The number of the form that such events are stored in. It is raised when a program that
    /// knows only the form before could misread one.
    const FORM: i64 = 1;

    fn event_type(&self) -> String;
}

/// Aggregate type name: a stream in the log and a key expression of the event bus have it.
///
/// Returns the aggregate type identifier (e.g., "Todo", "QuerySession").
pub trait DeciderType {
    fn decider_type(&self) -> String;
}

/// Terminal state marker: no event follows this one in its stream.
///
/// When true, the aggregate has reached a final state (e.g., deleted), and the log refuses to
/// append to its stream.
pub trait IsFinal {
    fn is_final(&self) -> bool;
}
