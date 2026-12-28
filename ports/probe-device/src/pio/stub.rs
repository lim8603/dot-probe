//! Test stub for [`PioPort`].

use crate::device_info::DeviceInfo;
use crate::types::{SensorHealth, SensorStatus};

use super::port::{PioCommandError, PioCommands, PioPort};
use super::types::{PioCapability, PioPeer, PioSample};

/// Test stub for [`PioPort`].
///
/// Keeps the commands to the port's contract and reports whatever sample the test
/// sets. An address the test marks as refused is rejected as one a module cannot
/// use.
#[derive(Debug)]
pub struct StubPio {
    id: String,
    capabilities: PioCapability,
    commands: PioCommands,
    sample: Option<PioSample>,
    refused: Option<PioPeer>,
}

impl StubPio {
    /// A stub speaking `capabilities`, with no peer and no sample yet.
    #[must_use]
    pub fn new(id: impl Into<String>, capabilities: PioCapability) -> Self {
        Self {
            id: id.into(),
            capabilities,
            commands: PioCommands::new(),
            sample: None,
            refused: None,
        }
    }

    /// Sets what [`PioPort::latest_sample`] reports.
    pub fn set_sample(&mut self, sample: Option<PioSample>) {
        self.sample = sample;
    }

    /// Makes [`PioPort::select_peer`] refuse `peer`'s address.
    pub fn refuse(&mut self, peer: Option<PioPeer>) {
        self.refused = peer;
    }
}

impl DeviceInfo for StubPio {
    fn device_id(&self) -> &str {
        &self.id
    }

    fn update_rate_hz(&self) -> f64 {
        50.0
    }

    fn health(&self) -> SensorHealth {
        SensorHealth {
            status: SensorStatus::Ok,
            last_update_ms: 0,
            error_count: 0,
        }
    }
}

impl PioPort for StubPio {
    fn capabilities(&self) -> PioCapability {
        self.capabilities
    }

    fn select_peer(&mut self, peer: Option<PioPeer>) -> Result<(), PioCommandError> {
        let refused = self.refused;
        self.commands.select(self.capabilities, peer, |next| {
            if refused == Some(*next) {
                Err(PioCommandError::InvalidAddress {
                    reason: "refused by the test",
                })
            } else {
                Ok(())
            }
        })
    }

    fn peer(&self) -> Option<PioPeer> {
        self.commands.peer()
    }

    fn set_outputs(&mut self, lines: u8) {
        self.commands.set_outputs(lines);
    }

    fn outputs(&self) -> u8 {
        self.commands.outputs()
    }

    fn latest_sample(&self) -> Option<PioSample> {
        self.sample
    }
}
