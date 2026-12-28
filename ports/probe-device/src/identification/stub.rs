//! Test stub implementations for [`IdentificationPort`].

use crate::device_info::DeviceInfo;
use crate::types::{SensorHealth, SensorStatus};

use super::port::IdentificationPort;
use super::types::{EntityId, IdentificationCapability, ReadState};

// ── StubIdentification ─────────────────────────────────────

/// Test stub for [`IdentificationPort`].
///
/// Allows injecting entity IDs for unit tests.
#[derive(Debug)]
pub struct StubIdentification {
    id: String,
    capabilities: IdentificationCapability,
    rate_hz: f64,
    health: SensorHealth,
    entity: Option<EntityId>,
    asked: Option<IdentificationCapability>,
    state: ReadState,
}

impl StubIdentification {
    /// Creates a new stub with the given id and capabilities.
    ///
    /// Initial state: no entity identified, health `Ok`.
    #[must_use]
    pub fn new(id: impl Into<String>, capabilities: IdentificationCapability) -> Self {
        Self {
            id: id.into(),
            capabilities,
            rate_hz: 10.0,
            health: SensorHealth {
                status: SensorStatus::Ok,
                last_update_ms: 0,
                error_count: 0,
            },
            entity: None,
            asked: None,
            state: ReadState::Idle,
        }
    }

    /// Ends the read under way, having found `entity` or nothing.
    pub fn finish(&mut self, entity: Option<EntityId>) {
        self.entity = entity;
        self.state = ReadState::Done;
    }

    /// The sources the last read was asked for, of those the stub can read.
    #[must_use]
    pub const fn asked(&self) -> Option<IdentificationCapability> {
        self.asked
    }

    /// Injects an identified entity.
    pub fn set_entity(&mut self, entity: EntityId) {
        self.entity = Some(entity);
    }

    /// Overrides the health status reported by [`DeviceInfo::health`].
    pub fn set_health(&mut self, health: SensorHealth) {
        self.health = health;
    }

    /// Clears the current entity.
    pub fn clear(&mut self) {
        self.entity = None;
    }
}

impl DeviceInfo for StubIdentification {
    fn device_id(&self) -> &str {
        &self.id
    }

    fn update_rate_hz(&self) -> f64 {
        self.rate_hz
    }

    fn health(&self) -> SensorHealth {
        self.health
    }
}

impl IdentificationPort for StubIdentification {
    fn capabilities(&self) -> IdentificationCapability {
        self.capabilities
    }

    fn start_read(&mut self, sources: IdentificationCapability) {
        self.asked = Some(sources & self.capabilities);
        self.entity = None;
        self.state = ReadState::Reading;
    }

    fn read_state(&self) -> ReadState {
        self.state
    }

    fn latest_id(&self) -> Option<&EntityId> {
        self.entity.as_ref()
    }
}

// ── StubIdentificationNone ─────────────────────────────────

/// Stub for robots with no identification hardware installed.
///
/// - `latest_id()` → always `None`
/// - `capabilities()` → empty
#[derive(Debug)]
pub struct StubIdentificationNone {
    id: String,
}

impl StubIdentificationNone {
    /// Creates a no-op identification stub.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self { id: id.into() }
    }
}

impl DeviceInfo for StubIdentificationNone {
    fn device_id(&self) -> &str {
        &self.id
    }

    fn update_rate_hz(&self) -> f64 {
        0.0
    }

    fn health(&self) -> SensorHealth {
        SensorHealth {
            status: SensorStatus::Ok,
            last_update_ms: 0,
            error_count: 0,
        }
    }
}

impl IdentificationPort for StubIdentificationNone {
    fn capabilities(&self) -> IdentificationCapability {
        IdentificationCapability::empty()
    }

    fn start_read(&mut self, _sources: IdentificationCapability) {}

    fn read_state(&self) -> ReadState {
        ReadState::Idle
    }

    fn latest_id(&self) -> Option<&EntityId> {
        None
    }
}
