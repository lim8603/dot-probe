//! `VirtualConveyor` — behavioural virtual [`ConveyorPort`].
//!
//! Models a conveyor that runs until its load sensor reads what the run is for and
//! then stops itself: loaded after running forward, empty after running in reverse.
//! A run takes `transfer_ms`, and the payload crosses between the robot and the
//! equipment halfway through. A run whose sensor already reads its goal stops at
//! once. A payload that has nowhere to come from, or nowhere to go, does not move,
//! and the conveyor runs on until it is stopped, as a real one would.
//!
//! The other side of a transfer is the equipment's material flag, looked up at the
//! moment the payload crosses through the `peer` given at construction, so the
//! conveyor moves the payload to whichever equipment the robot faces then. A
//! payload run off the back with nothing faced leaves the robot all the same.
//!
//! Like the virtual lift, progress is computed from the last command and elapsed
//! wall-clock time, so the attachment runtime's periodic queries move it on and no
//! ticker is needed.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use probe_attachment::{
    AttachmentError, AttachmentPort, AttachmentState, AttachmentType, ControlMode,
    ConveyorCapability, ConveyorMotion, ConveyorPort,
};
use probe_device::{DeviceInfo, SensorHealth, SensorStatus};

/// The equipment's material flag the payload moves to or from, if the robot faces
/// any.
pub type Peer = Box<dyn Fn() -> Option<Arc<AtomicBool>> + Send + Sync>;

/// Behavioural virtual conveyor.
pub struct VirtualConveyor {
    id: String,
    transfer: Duration,
    peer: Peer,
    /// The robot's own load sensor.
    loaded: Arc<AtomicBool>,
    motion: ConveyorMotion,
    started: Instant,
    /// The payload has crossed in the current run.
    crossed: AtomicBool,
    /// The current run began with the sensor at its goal, so it stops at once.
    at_goal_from_start: bool,
}

impl VirtualConveyor {
    /// New stopped conveyor whose runs take `transfer_ms`, moving the payload to and
    /// from `peer`; `loaded` is its load sensor, shared with whatever needs to know
    /// the robot carries a payload.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        transfer_ms: u64,
        loaded: Arc<AtomicBool>,
        peer: Peer,
    ) -> Self {
        Self {
            id: id.into(),
            transfer: Duration::from_millis(transfer_ms),
            peer,
            loaded,
            motion: ConveyorMotion::Stop,
            started: Instant::now(),
            crossed: AtomicBool::new(false),
            at_goal_from_start: false,
        }
    }

    /// Moves the run on to now; returns whether the conveyor still runs.
    fn settle(&self) -> bool {
        let forward = match self.motion {
            ConveyorMotion::Stop => return false,
            ConveyorMotion::Forward => true,
            ConveyorMotion::Reverse => false,
        };
        let elapsed = self.started.elapsed();
        if elapsed >= self.transfer / 2 && !self.crossed.load(Ordering::Acquire) {
            self.cross(forward);
        }
        let at_goal = self.loaded.load(Ordering::Acquire) == forward;
        !(at_goal && (self.at_goal_from_start || elapsed >= self.transfer))
    }

    /// Moves the payload across, if it can go.
    fn cross(&self, forward: bool) {
        let loaded = self.loaded.load(Ordering::Acquire);
        let peer = (self.peer)();
        let moved = if forward {
            !loaded
                && peer.is_some_and(|material| {
                    material
                        .compare_exchange(true, false, Ordering::AcqRel, Ordering::Acquire)
                        .is_ok()
                })
        } else {
            loaded
                && peer.is_none_or(|material| {
                    material
                        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                        .is_ok()
                })
        };
        if moved {
            self.loaded.store(forward, Ordering::Release);
            self.crossed.store(true, Ordering::Release);
        }
    }

    fn command(&mut self, motion: ConveyorMotion) {
        self.motion = motion;
        self.started = Instant::now();
        self.at_goal_from_start = motion != ConveyorMotion::Stop
            && self.loaded.load(Ordering::Acquire) == (motion == ConveyorMotion::Forward);
        // A run whose sensor already reads its goal has nothing to move.
        self.crossed
            .store(self.at_goal_from_start, Ordering::Release);
    }
}

impl std::fmt::Debug for VirtualConveyor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VirtualConveyor")
            .field("id", &self.id)
            .field("motion", &self.motion)
            .field("loaded", &self.loaded)
            .finish_non_exhaustive()
    }
}

impl DeviceInfo for VirtualConveyor {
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

impl AttachmentPort for VirtualConveyor {
    fn attachment_type(&self) -> AttachmentType {
        AttachmentType::Conveyor
    }

    fn state(&self) -> AttachmentState {
        if self.settle() {
            AttachmentState::Working
        } else {
            AttachmentState::Idle
        }
    }

    fn control_mode(&self) -> ControlMode {
        ControlMode::Direct
    }

    fn cancel(&mut self) -> Result<(), AttachmentError> {
        self.settle();
        self.command(ConveyorMotion::Stop);
        Ok(())
    }
}

impl ConveyorPort for VirtualConveyor {
    fn capabilities(&self) -> ConveyorCapability {
        ConveyorCapability::LOAD_DETECTION
    }

    fn set_motion(&mut self, motion: ConveyorMotion) -> Result<(), AttachmentError> {
        self.settle();
        self.command(motion);
        Ok(())
    }

    fn is_loaded(&self) -> bool {
        self.settle();
        self.loaded.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests;
