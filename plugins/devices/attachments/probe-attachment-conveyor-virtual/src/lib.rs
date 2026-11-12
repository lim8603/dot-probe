//! `VirtualConveyor` — behavioural virtual [`ConveyorPort`].
//!
//! Models a conveyor that runs until its load sensor reads what the run is for and
//! then stops itself: loaded after running forward, empty after running in reverse.
//! A run takes `transfer_ms`, and the payload crosses between the robot and the
//! equipment halfway through. A run whose sensor already reads its goal stops at
//! once. A payload that has nowhere to come from, or nowhere to go, does not move,
//! and the conveyor runs on until it is stopped, as a real one would.
//!
//! The conveyor acts on a command [`RESPONSE_MS`] after it is given
//! ([`VirtualConveyor::with_response`]), as a real one does on its next cycle, and
//! reports the run before until then: right after a command it still shows what
//! it did before it. A command given before the one ahead of it was acted on
//! replaces it. See ADR-108.
//!
//! The other side of a transfer is the equipment's material flag, looked up at the
//! moment the payload crosses through the `peer` given at construction, so the
//! conveyor moves the payload to whichever equipment the robot faces then. A
//! payload run off the back with nothing faced leaves the robot all the same.
//!
//! Like the virtual lift, progress is computed from the last command and elapsed
//! wall-clock time, so the attachment runtime's periodic queries move it on and no
//! ticker is needed.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use probe_attachment::{
    AttachmentError, AttachmentPort, AttachmentState, AttachmentType, ControlMode,
    ConveyorCapability, ConveyorMotion, ConveyorPort,
};
use probe_device::{DeviceInfo, SensorHealth, SensorStatus};

/// How long the conveyor takes to act on a command, in ms, unless told otherwise:
/// one cycle of a device at 50 Hz.
pub const RESPONSE_MS: u64 = 20;

/// The equipment's material flag the payload moves to or from, if the robot faces
/// any.
pub type Peer = Box<dyn Fn() -> Option<Arc<AtomicBool>> + Send + Sync>;

/// The run the conveyor acts on.
#[derive(Debug, Clone, Copy)]
struct Run {
    motion: ConveyorMotion,
    started: Instant,
    /// The payload has crossed in this run.
    crossed: bool,
    /// The run began with the sensor at its goal, so it stops at once.
    at_goal_from_start: bool,
}

impl Run {
    /// A run of `motion` from `started`, the load sensor reading `loaded` then.
    fn begin(motion: ConveyorMotion, started: Instant, loaded: bool) -> Self {
        let at_goal_from_start =
            motion != ConveyorMotion::Stop && loaded == (motion == ConveyorMotion::Forward);
        Self {
            motion,
            started,
            // A run whose sensor already reads its goal has nothing to move.
            crossed: at_goal_from_start,
            at_goal_from_start,
        }
    }
}

/// The run acted on and the command not yet acted on, with when it will be.
#[derive(Debug)]
struct Runs {
    run: Run,
    next: Option<(ConveyorMotion, Instant)>,
}

/// Behavioural virtual conveyor.
pub struct VirtualConveyor {
    id: String,
    transfer: Duration,
    response: Duration,
    peer: Peer,
    /// The robot's own load sensor.
    loaded: Arc<AtomicBool>,
    runs: Mutex<Runs>,
    /// Where it notes when the motion it acts on ends, for whoever draws power
    /// for it (a simulated battery).
    work_until: Option<Arc<Mutex<Instant>>>,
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
            response: Duration::from_millis(RESPONSE_MS),
            peer,
            loaded,
            runs: Mutex::new(Runs {
                run: Run::begin(ConveyorMotion::Stop, Instant::now(), false),
                next: None,
            }),
            work_until: None,
        }
    }

    /// Notes in `until`, as it acts on each command, when the run ends: a
    /// transfer's time after it starts, at once for a stop.
    #[must_use]
    pub fn with_work_until(mut self, until: Option<Arc<Mutex<Instant>>>) -> Self {
        self.work_until = until;
        self
    }

    /// Acts on each command `response` after it is given, in place of
    /// [`RESPONSE_MS`]; zero acts on it at once.
    #[must_use]
    pub const fn with_response(mut self, response: Duration) -> Self {
        self.response = response;
        self
    }

    fn runs(&self) -> std::sync::MutexGuard<'_, Runs> {
        self.runs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Moves the run on to now, first taking up a command whose time has come;
    /// returns whether the conveyor still runs.
    ///
    /// The run before a command goes on until the command is acted on and no
    /// further, so it is moved on to that moment before the new run starts from the
    /// load it left. Moving it on to now instead would make up a crossing past the
    /// command, and starting the new run without it would drop one before.
    fn settle(&self) -> bool {
        let now = Instant::now();
        let mut runs = self.runs();
        if let Some((motion, at)) = runs.next
            && at <= now
        {
            runs.next = None;
            self.advance(&mut runs.run, at);
            runs.run = Run::begin(motion, at, self.loaded.load(Ordering::Acquire));
        }
        self.advance(&mut runs.run, now)
    }

    /// Moves `run` on to `until`, crossing the payload if the run has reached
    /// halfway by then; returns whether it still runs at `until`.
    fn advance(&self, run: &mut Run, until: Instant) -> bool {
        let forward = match run.motion {
            ConveyorMotion::Stop => return false,
            ConveyorMotion::Forward => true,
            ConveyorMotion::Reverse => false,
        };
        let elapsed = until.saturating_duration_since(run.started);
        if elapsed >= self.transfer / 2 && !run.crossed {
            run.crossed = self.cross(forward);
        }
        let at_goal = self.loaded.load(Ordering::Acquire) == forward;
        !(at_goal && (run.at_goal_from_start || elapsed >= self.transfer))
    }

    /// Moves the payload across, if it can go; returns whether it went.
    fn cross(&self, forward: bool) -> bool {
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
        }
        moved
    }

    /// Gives `motion`, acted on [`with_response`](Self::with_response) from now.
    fn command(&mut self, motion: ConveyorMotion) {
        self.settle();
        let at = Instant::now() + self.response;
        if let Some(until) = &self.work_until {
            *until.lock().unwrap_or_else(PoisonError::into_inner) = match motion {
                ConveyorMotion::Stop => at,
                _ => at + self.transfer,
            };
        }
        self.runs().next = Some((motion, at));
        if self.response.is_zero() {
            self.settle();
        }
    }
}

impl std::fmt::Debug for VirtualConveyor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VirtualConveyor")
            .field("id", &self.id)
            .field("runs", &*self.runs())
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
        self.command(ConveyorMotion::Stop);
        Ok(())
    }
}

impl ConveyorPort for VirtualConveyor {
    fn capabilities(&self) -> ConveyorCapability {
        ConveyorCapability::LOAD_DETECTION
    }

    fn set_motion(&mut self, motion: ConveyorMotion) -> Result<(), AttachmentError> {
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
