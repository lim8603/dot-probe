//! What a task works on, typed: a route node or a port.
//!
//! A place id alone does not say whether it names a node or a port, and every
//! consumer that needs to know would otherwise guess on its own. See ADR-060.

use serde::{Deserialize, Serialize};

/// The place a task works on.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TaskBinding {
    /// A route node: drive there and wait.
    Node { node_id: String },
    /// A port, where the payload changes hands.
    Port {
        /// The equipment placement the port belongs to. `None` for a port that
        /// is a physical place only, such as a floor spot, where no handshake
        /// runs.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        equipment_id: Option<String>,
        port: String,
    },
}

impl TaskBinding {
    /// A route node binding.
    #[must_use]
    pub fn node(node_id: impl Into<String>) -> Self {
        Self::Node {
            node_id: node_id.into(),
        }
    }

    /// The id of the place bound: the node's or the port's.
    #[must_use]
    pub fn place(&self) -> &str {
        match self {
            Self::Node { node_id } => node_id,
            Self::Port { port, .. } => port,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_binding_says_what_kind_of_place_it_names() {
        let node = TaskBinding::node("N-1");
        assert_eq!(
            serde_json::to_value(&node).unwrap(),
            serde_json::json!({"kind": "node", "node_id": "N-1"})
        );
        let port = TaskBinding::Port {
            equipment_id: Some("EQ-1".to_owned()),
            port: "P-1".to_owned(),
        };
        let json = serde_json::to_value(&port).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"kind": "port", "equipment_id": "EQ-1", "port": "P-1"})
        );
        assert_eq!(serde_json::from_value::<TaskBinding>(json).unwrap(), port);
        assert_eq!(port.place(), "P-1");
        assert_eq!(node.place(), "N-1");

        let floor: TaskBinding =
            serde_json::from_value(serde_json::json!({"kind": "port", "port": "F-1"})).unwrap();
        assert_eq!(
            floor,
            TaskBinding::Port {
                equipment_id: None,
                port: "F-1".to_owned()
            }
        );
    }
}
