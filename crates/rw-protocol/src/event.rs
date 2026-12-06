//! Server events: what the local server tells a page that is open, over the
//! WebSocket at [`EVENTS_PATH`] (D-08).
//!
//! An event is a JSON-RPC 2.0 notification: a request with no `id`, which
//! takes no answer. It says what kind of state changed and nothing of what
//! the state holds. The page asks again with the method it would have used
//! anyway, so everything shown comes through one checked path.
//!
//! See `docs/bible.md`: Specifications → Local protocol.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Where the server's WebSocket is.
pub const EVENTS_PATH: &str = "/events";

/// What changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum EventName {
    /// A map was stored: a change has a new map, or a new revision of one.
    #[serde(rename = "map.updated")]
    MapUpdated,
    /// A reviewer accepted lines, or took an acceptance back.
    #[serde(rename = "brain.updated")]
    BrainUpdated,
    /// A comment was written, answered, edited, resolved or reopened.
    #[serde(rename = "comments.updated")]
    CommentsUpdated,
}

impl EventName {
    /// Every event RW sends in this version.
    pub const ALL: [Self; 3] = [Self::MapUpdated, Self::BrainUpdated, Self::CommentsUpdated];

    /// The name as it is sent, such as `map.updated`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MapUpdated => "map.updated",
            Self::BrainUpdated => "brain.updated",
            Self::CommentsUpdated => "comments.updated",
        }
    }
}

/// One event, as it is sent: `{"jsonrpc":"2.0","method":"map.updated"}`.
///
/// It has no params yet. A later version may add some, so a reader ignores
/// members it does not know.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Event {
    /// Always `2.0`.
    pub jsonrpc: String,
    pub method: EventName,
}

impl Event {
    pub fn new(method: EventName) -> Self {
        Self { jsonrpc: crate::rpc::JSONRPC_VERSION.to_owned(), method }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_is_a_json_rpc_notification() {
        for name in EventName::ALL {
            let sent = serde_json::to_value(Event::new(name)).expect("serializable");
            assert_eq!(sent, serde_json::json!({ "jsonrpc": "2.0", "method": name.as_str() }));
            // No `id`: it takes no answer.
            assert!(sent.get("id").is_none());
        }
        // A reader ignores members a later version adds.
        let later = r#"{"jsonrpc":"2.0","method":"map.updated","params":{"change":"x"}}"#;
        let event: Event = serde_json::from_str(later).expect("readable");
        assert_eq!(event.method, EventName::MapUpdated);
    }
}
