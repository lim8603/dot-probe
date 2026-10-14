//! `VirtualLift` — behavioural virtual [`LiftPort`].
//!
//! Models a lift / fork as a height that integrates toward an end-stop at a
//! fixed rate while a motion is commanded, latching at the limits. Height and
//! state are computed purely from the last command + elapsed wall-clock time,
//! so no external ticker is needed: the periodic `state()` / `snapshot()`
//! queries of `probe_runtime::AttachmentRuntime` observe the motion progressing
//! on their own. Reaching the up limit reports [`AttachmentState::Holding`]
//! (holding the load raised); the down limit reports [`AttachmentState::Idle`].
//! A target height is a motion toward it that stops there.

use std::time::Instant;

use probe_attachment::{
    AttachmentError, AttachmentPort, AttachmentState, AttachmentType, ControlMode, LiftCapability,
    LiftMotion, LiftPort,
};
use probe_device::{DeviceInfo, SensorHealth, SensorStatus};

/// Position tolerance (m) for treating the lift as having reached an end-stop.
const END_STOP_EPS: f64 = 1e-4;

/// Integrates the lift position over `elapsed_s` under `motion`, clamped to
/// `[down, up]`. Pure — the single source of truth for the motion model.
fn integrate(
    motion: LiftMotion,
    pos0: f64,
    rate_m_s: f64,
    elapsed_s: f64,
    down: f64,
    up: f64,
) -> f64 {
    let delta = rate_m_s * elapsed_s.max(0.0);
    match motion {
        LiftMotion::Stop => pos0.clamp(down, up),
        LiftMotion::Up => (pos0 + delta).min(up),
        LiftMotion::Down => (pos0 - delta).max(down),
    }
}

/// Behavioural virtual lift / fork.
#[derive(Debug)]
pub struct VirtualLift {
    id: String,
    capabilities: LiftCapability,
    rate_m_s: f64,
    down_limit_m: f64,
    up_limit_m: f64,
    motion: LiftMotion,
    /// Where a motion toward a target height stops, in m.
    target: Option<f64>,
    /// Position captured at the moment of the last command.
    pos_at_cmd: f64,
    /// When the last command was issued (the integration epoch).
    cmd_at: Instant,
}

impl VirtualLift {
    /// New virtual lift travelling `rate_m_s` between `0.0` (down) and
    /// `up_limit_m`, resting at the down end-stop. Reports
    /// [`LiftCapability::HEIGHT_FEEDBACK`] | [`INTERMEDIATE_STOP`](LiftCapability::INTERMEDIATE_STOP).
    #[must_use]
    pub fn new(id: impl Into<String>, rate_m_s: f64, up_limit_m: f64) -> Self {
        Self {
            id: id.into(),
            capabilities: LiftCapability::all(),
            rate_m_s,
            down_limit_m: 0.0,
            up_limit_m,
            motion: LiftMotion::Stop,
            target: None,
            pos_at_cmd: 0.0,
            cmd_at: Instant::now(),
        }
    }

    /// Current integrated height (m).
    #[must_use]
    pub fn position(&self) -> f64 {
        let (down, up) = self.travel();
        integrate(
            self.motion,
            self.pos_at_cmd,
            self.rate_m_s,
            self.cmd_at.elapsed().as_secs_f64(),
            down,
            up,
        )
    }

    /// The range the current motion moves in: the end-stops, narrowed to the
    /// target on the side the lift moves toward it.
    fn travel(&self) -> (f64, f64) {
        match (self.motion, self.target) {
            (LiftMotion::Up, Some(target)) => (self.down_limit_m, target),
            (LiftMotion::Down, Some(target)) => (target, self.up_limit_m),
            _ => (self.down_limit_m, self.up_limit_m),
        }
    }

    /// Re-anchors the integration epoch to "now" at the current position and
    /// applies a new commanded motion.
    fn command(&mut self, motion: LiftMotion, target: Option<f64>) {
        self.pos_at_cmd = self.position();
        self.cmd_at = Instant::now();
        self.motion = motion;
        self.target = target;
    }
}

impl DeviceInfo for VirtualLift {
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

impl AttachmentPort for VirtualLift {
    fn attachment_type(&self) -> AttachmentType {
        AttachmentType::Lift
    }

    fn state(&self) -> AttachmentState {
        let pos = self.position();
        let at_up = pos >= self.up_limit_m - END_STOP_EPS;
        let at_down = pos <= self.down_limit_m + END_STOP_EPS;
        let at_target = self
            .target
            .is_some_and(|target| (pos - target).abs() <= END_STOP_EPS);
        match self.motion {
            // Raised and settled: holding the load against gravity.
            _ if at_up => AttachmentState::Holding,
            // Resting at the floor.
            LiftMotion::Stop | LiftMotion::Down if at_down => AttachmentState::Idle,
            // Arrived at the target mid-travel: holding there.
            _ if at_target => AttachmentState::Holding,
            // Mid-travel under a command.
            LiftMotion::Up | LiftMotion::Down => AttachmentState::Working,
            // Stopped mid-travel still bears the load.
            LiftMotion::Stop => AttachmentState::Holding,
        }
    }

    fn control_mode(&self) -> ControlMode {
        ControlMode::Direct
    }

    fn cancel(&mut self) -> Result<(), AttachmentError> {
        self.command(LiftMotion::Stop, None);
        Ok(())
    }
}

impl LiftPort for VirtualLift {
    fn capabilities(&self) -> LiftCapability {
        self.capabilities
    }

    fn set_motion(&mut self, motion: LiftMotion) -> Result<(), AttachmentError> {
        self.command(motion, None);
        Ok(())
    }

    fn set_target(&mut self, height_m: f64) -> Result<(), AttachmentError> {
        if !self.capabilities.contains(LiftCapability::all()) {
            return Err(AttachmentError::Unsupported);
        }
        if !(self.down_limit_m..=self.up_limit_m).contains(&height_m) {
            return Err(AttachmentError::OutOfRange);
        }
        let pos = self.position();
        let motion = if height_m > pos {
            LiftMotion::Up
        } else {
            LiftMotion::Down
        };
        self.command(motion, Some(height_m));
        Ok(())
    }

    fn is_up_complete(&self) -> bool {
        self.position() >= self.up_limit_m - END_STOP_EPS
    }

    fn is_down_complete(&self) -> bool {
        self.position() <= self.down_limit_m + END_STOP_EPS
    }

    fn height(&self) -> Option<f64> {
        if self.capabilities.contains(LiftCapability::HEIGHT_FEEDBACK) {
            Some(self.position())
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread::sleep;
    use std::time::Duration;

    #[test]
    fn integrate_clamps_to_limits() {
        // Up saturates at the up limit.
        assert!((integrate(LiftMotion::Up, 0.0, 1.0, 100.0, 0.0, 0.5) - 0.5).abs() < 1e-9);
        // Down saturates at the down limit.
        assert!((integrate(LiftMotion::Down, 0.5, 1.0, 100.0, 0.0, 0.5) - 0.0).abs() < 1e-9);
        // Stop holds position.
        assert!((integrate(LiftMotion::Stop, 0.3, 1.0, 100.0, 0.0, 0.5) - 0.3).abs() < 1e-9);
        // Mid-travel integrates linearly.
        assert!((integrate(LiftMotion::Up, 0.0, 0.1, 1.0, 0.0, 0.5) - 0.1).abs() < 1e-9);
    }

    #[test]
    fn starts_idle_at_down_stop() {
        let lift = VirtualLift::new("lift-v", 1.0, 0.5);
        assert_eq!(lift.state(), AttachmentState::Idle);
        assert!(lift.is_down_complete());
        assert!(!lift.is_up_complete());
        assert_eq!(lift.height(), Some(0.0));
        assert_eq!(lift.attachment_type(), AttachmentType::Lift);
        assert_eq!(lift.control_mode(), ControlMode::Direct);
    }

    #[test]
    fn raises_over_time_then_holds() {
        // Fast lift: 10 m/s over a 0.02 m travel completes in ~2 ms.
        let mut lift = VirtualLift::new("lift-v", 10.0, 0.02);
        lift.set_motion(LiftMotion::Up).unwrap();
        // Immediately after the command it is working, not yet up.
        assert_eq!(lift.state(), AttachmentState::Working);
        assert!(!lift.is_up_complete());

        sleep(Duration::from_millis(30));
        assert!(lift.is_up_complete(), "should reach the up end-stop");
        assert_eq!(lift.state(), AttachmentState::Holding);
        assert!((lift.height().unwrap() - 0.02).abs() < 1e-6);
    }

    #[test]
    fn cancel_stops_and_holds_mid_travel() {
        // Rise off the floor, then cancel before reaching the up end-stop.
        let mut lift = VirtualLift::new("lift-v", 10.0, 10.0);
        lift.set_motion(LiftMotion::Up).unwrap();
        sleep(Duration::from_millis(5)); // ~0.05 m, well clear of both stops
        lift.cancel().unwrap();
        // Stopped above the floor still bears the load → Holding, not Idle.
        assert_eq!(lift.state(), AttachmentState::Holding);
        assert!(!lift.is_up_complete());
        assert!(!lift.is_down_complete());
    }

    #[test]
    fn a_target_is_reached_from_below_and_above_and_held() {
        let mut lift = VirtualLift::new("lift-v", 10.0, 1.0);
        lift.set_target(0.05).unwrap();
        assert_eq!(lift.state(), AttachmentState::Working);
        sleep(Duration::from_millis(30));
        assert!(
            (lift.height().unwrap() - 0.05).abs() < 1e-6,
            "stops at the target"
        );
        assert_eq!(lift.state(), AttachmentState::Holding);

        lift.set_target(0.02).unwrap();
        sleep(Duration::from_millis(30));
        assert!(
            (lift.height().unwrap() - 0.02).abs() < 1e-6,
            "lowered to it"
        );
        assert_eq!(lift.state(), AttachmentState::Holding);

        lift.set_target(0.0).unwrap();
        sleep(Duration::from_millis(30));
        assert_eq!(
            lift.state(),
            AttachmentState::Idle,
            "a target on the floor rests there"
        );
    }

    #[test]
    fn a_target_outside_the_travel_is_refused() {
        let mut lift = VirtualLift::new("lift-v", 1.0, 0.5);
        assert_eq!(lift.set_target(0.6), Err(AttachmentError::OutOfRange));
        assert_eq!(lift.set_target(-0.1), Err(AttachmentError::OutOfRange));
        assert_eq!(lift.state(), AttachmentState::Idle);
    }

    #[test]
    fn height_gated_by_capability() {
        let mut lift = VirtualLift::new("lift-v", 1.0, 0.5);
        lift.capabilities = LiftCapability::empty();
        assert_eq!(lift.height(), None);
    }

    #[test]
    fn accessible_via_dyn_attachment_port() {
        let lift = VirtualLift::new("lift-v", 1.0, 0.5);
        let port: &dyn AttachmentPort = &lift;
        assert_eq!(port.attachment_type(), AttachmentType::Lift);
        assert_eq!(port.device_id(), "lift-v");
    }
}
