use std::borrow::Borrow;
use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ── CapabilityId ────────────────────────────────────────────────────────

/// Identifier for a robot capability (Well-Known constant or custom).
///
/// Well-Known IDs are defined in the [`capability`] module.
/// Device providers may define custom IDs using the `custom:<vendor>` namespace.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CapabilityId(pub String);

impl CapabilityId {
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Borrow<str> for CapabilityId {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for CapabilityId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Well-Known capability ID constants (ADR-002).
pub mod capability {
    /// Autonomous navigation.
    pub const NAVIGATION: &str = "navigation";
    /// Docking station access.
    pub const DOCKING: &str = "docking";
    /// Object manipulation (robotic arm).
    pub const MANIPULATION: &str = "manipulation";
    /// Work instruction execution.
    pub const WORK_INSTRUCTION_EXECUTION: &str = "work_instruction_execution";
    /// Bipedal locomotion (humanoid).
    pub const BIPEDAL_LOCOMOTION: &str = "bipedal_locomotion";
    /// Quadrupedal locomotion (quadruped).
    pub const QUADRUPEDAL_LOCOMOTION: &str = "quadrupedal_locomotion";
    /// Unstructured terrain adaptation.
    pub const TERRAIN_ADAPTATION: &str = "terrain_adaptation";
    /// Environmental sensing (camera/LiDAR).
    pub const PERCEPTION: &str = "perception";
    /// Digital I/O control.
    pub const IO_CONTROL: &str = "io_control";
    /// Safety scanner.
    pub const SAFETY: &str = "safety";
}

// ── Capabilities ────────────────────────────────────────────────────────

/// Dynamic capability set (ADR-002).
///
/// `entries` declares which capabilities the robot has.
/// `parameters` attaches supplementary info per capability (e.g. max payload).
///
/// `#[non_exhaustive]`: semver-stable ports API (ADR-019 §4) — construct via
/// [`new`](Self::new) + [`add`](Self::add).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Capabilities {
    pub entries: HashSet<CapabilityId>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub parameters: HashMap<CapabilityId, serde_json::Value>,
}

impl Capabilities {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a capability by Well-Known constant or custom string.
    pub fn add(&mut self, id: impl Into<String>) -> &mut Self {
        self.entries.insert(CapabilityId::new(id));
        self
    }

    /// Add a capability with a parameter value.
    pub fn add_with_param(&mut self, id: impl Into<String>, param: serde_json::Value) -> &mut Self {
        let cap_id = CapabilityId::new(id);
        self.entries.insert(cap_id.clone());
        self.parameters.insert(cap_id, param);
        self
    }

    /// Check if this set contains a capability.
    #[must_use]
    pub fn has(&self, id: &str) -> bool {
        self.entries.contains(id)
    }

    /// Get the parameter for a capability, if any.
    #[must_use]
    pub fn param(&self, id: &str) -> Option<&serde_json::Value> {
        self.parameters.get(id)
    }
}

// ── TaskSpec ────────────────────────────────────────────────────────────

/// Reserved [`TaskSpec::parameters`] key holding the upstream system's opaque
/// extra data — a lift height, a recipe id, a lot number (ADR-036).
///
/// The value is whatever the upstream sent, verbatim; the Fleet reads none of
/// it. It rides under one reserved key rather than merged flat because
/// `parameters` also holds keys **we** authored (`target_x`, `target_y`,
/// `route_points`), and an upstream that happened to send one of those would
/// silently overwrite it. The upstream has no obligation to know our key list,
/// so the collision has to be impossible rather than unlikely.
///
/// This lives beside [`TaskSpec`] rather than in the fleet server because both
/// the planner that writes it and the adapters that read it must agree, and
/// adapters cannot depend on the server crate (ADR-016).
pub const HOST_EXTRA_KEY: &str = "host_extra";

/// Task execution specification dispatched to a robot adapter.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskSpec {
    pub task_id: Uuid,
    /// Task type identifier (e.g. "navigate", "dock", "`execute_wi`").
    pub task_type: String,
    /// Target node or location identifier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// Required capabilities for this task.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required_capabilities: Vec<CapabilityId>,
    /// Task-specific parameters.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub parameters: HashMap<String, serde_json::Value>,
}

impl TaskSpec {
    #[must_use]
    pub fn new(task_id: Uuid, task_type: impl Into<String>) -> Self {
        Self {
            task_id,
            task_type: task_type.into(),
            target: None,
            required_capabilities: Vec::new(),
            parameters: HashMap::new(),
        }
    }

    #[must_use]
    pub fn with_target(mut self, target: impl Into<String>) -> Self {
        self.target = Some(target.into());
        self
    }

    #[must_use]
    pub fn with_param(mut self, key: impl Into<String>, value: serde_json::Value) -> Self {
        self.parameters.insert(key.into(), value);
        self
    }
}

// ── AdapterAck ──────────────────────────────────────────────────────────

/// Acknowledgment from an adapter — receipt confirmation, not execution result.
///
/// Execution results are delivered via the event stream (BR-002).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum AdapterAck {
    Accepted,
    Rejected { reason: String },
}

impl AdapterAck {
    #[must_use]
    pub fn is_accepted(&self) -> bool {
        matches!(self, Self::Accepted)
    }
}

// ── Interrupt ───────────────────────────────────────────────────────────

/// Reverse-direction intervention from Core to Robot (ADR-001).
///
/// New intervention types are added as enum variants — no Trait change needed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Interrupt {
    CancelTask { task_id: Uuid },
    EmergencyStop,
    Pause,
    Resume,
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── CapabilityId ────────────────────────────────────────────────

    #[test]
    fn capability_id_equality() {
        let a = CapabilityId::new(capability::NAVIGATION);
        let b = CapabilityId::new("navigation");
        assert_eq!(a, b);
    }

    #[test]
    fn capability_id_display() {
        let id = CapabilityId::new(capability::DOCKING);
        assert_eq!(id.to_string(), "docking");
    }

    #[test]
    fn capability_id_serde_roundtrip() {
        let id = CapabilityId::new("custom:vendor_xyz");
        let json = serde_json::to_string(&id).unwrap();
        let parsed: CapabilityId = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, id);
    }

    // ── Capabilities ────────────────────────────────────────────────

    #[test]
    fn capabilities_add_and_has() {
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION).add(capability::DOCKING);
        assert!(caps.has(capability::NAVIGATION));
        assert!(caps.has(capability::DOCKING));
        assert!(!caps.has(capability::MANIPULATION));
    }

    #[test]
    fn capabilities_with_param() {
        let mut caps = Capabilities::new();
        caps.add_with_param(
            capability::MANIPULATION,
            serde_json::json!({"max_payload_kg": 10}),
        );
        assert!(caps.has(capability::MANIPULATION));
        let param = caps.param(capability::MANIPULATION).unwrap();
        assert_eq!(param["max_payload_kg"], 10);
    }

    #[test]
    fn capabilities_custom_namespace() {
        let mut caps = Capabilities::new();
        caps.add("custom:acme_turbo_lift");
        assert!(caps.has("custom:acme_turbo_lift"));
    }

    #[test]
    fn capabilities_serde_roundtrip() {
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION).add_with_param(
            capability::SAFETY,
            serde_json::json!({"scanner_range_m": 3.0}),
        );
        let json = serde_json::to_string(&caps).unwrap();
        let parsed: Capabilities = serde_json::from_str(&json).unwrap();
        assert!(parsed.has(capability::NAVIGATION));
        assert!(parsed.has(capability::SAFETY));
        assert_eq!(
            parsed.param(capability::SAFETY).unwrap()["scanner_range_m"],
            3.0
        );
    }

    #[test]
    fn capabilities_empty_default() {
        let caps = Capabilities::new();
        assert!(!caps.has(capability::NAVIGATION));
        assert!(caps.entries.is_empty());
        assert!(caps.parameters.is_empty());
    }

    // ── TaskSpec ────────────────────────────────────────────────────

    #[test]
    fn task_spec_builder() {
        let id = Uuid::new_v4();
        let spec = TaskSpec::new(id, "navigate")
            .with_target("NODE-A")
            .with_param("speed", serde_json::json!(1.5));
        assert_eq!(spec.task_id, id);
        assert_eq!(spec.task_type, "navigate");
        assert_eq!(spec.target.as_deref(), Some("NODE-A"));
        assert_eq!(spec.parameters["speed"], 1.5);
    }

    #[test]
    fn task_spec_serde_roundtrip() {
        let spec = TaskSpec::new(Uuid::new_v4(), "dock").with_target("DOCK-01");
        let json = serde_json::to_string(&spec).unwrap();
        let parsed: TaskSpec = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.task_type, "dock");
        assert_eq!(parsed.target.as_deref(), Some("DOCK-01"));
    }

    // ── AdapterAck ──────────────────────────────────────────────────

    #[test]
    fn adapter_ack_accepted() {
        let ack = AdapterAck::Accepted;
        assert!(ack.is_accepted());
    }

    #[test]
    fn adapter_ack_rejected() {
        let ack = AdapterAck::Rejected {
            reason: "busy".into(),
        };
        assert!(!ack.is_accepted());
    }

    #[test]
    fn adapter_ack_serde_roundtrip() {
        let ack = AdapterAck::Rejected {
            reason: "no capability".into(),
        };
        let json = serde_json::to_string(&ack).unwrap();
        let parsed: AdapterAck = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, ack);
    }

    // ── Interrupt ───────────────────────────────────────────────────

    #[test]
    fn interrupt_cancel_task() {
        let id = Uuid::new_v4();
        let int = Interrupt::CancelTask { task_id: id };
        assert!(matches!(int, Interrupt::CancelTask { task_id } if task_id == id));
    }

    #[test]
    fn interrupt_serde_roundtrip() {
        let variants: Vec<Interrupt> = vec![
            Interrupt::CancelTask {
                task_id: Uuid::new_v4(),
            },
            Interrupt::EmergencyStop,
            Interrupt::Pause,
            Interrupt::Resume,
        ];
        for int in &variants {
            let json = serde_json::to_string(int).unwrap();
            let parsed: Interrupt = serde_json::from_str(&json).unwrap();
            assert_eq!(&parsed, int);
        }
    }
}
