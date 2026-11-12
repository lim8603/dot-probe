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
//!
//! The lift acts on a command [`RESPONSE_MS`] after it is given
//! ([`VirtualLift::with_response`]), as a real one does on its next cycle, and
//! moves as before until then: right after a command it still reports the motion
//! before it. A command given before the one ahead of it was acted on replaces it.
//! See ADR-108.
//!
//! A fork given a payload ([`VirtualLift::with_payload`]) moves it as a fork
//! does: rising through the load surface of the port the robot faces, it lifts
//! the port's payload off; sinking through it, it sets its own down. The port is
//! looked up through the peer at the moment the fork crosses, as the virtual
//! conveyor does, and a payload that has nowhere to come from or go to stays.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use probe_attachment::{
    AttachmentError, AttachmentPort, AttachmentState, AttachmentType, ControlMode, LiftCapability,
    LiftMotion, LiftPort,
};
use probe_device::{DeviceInfo, SensorHealth, SensorStatus};

/// Position tolerance (m) for treating the lift as having reached an end-stop.
const END_STOP_EPS: f64 = 1e-4;

/// How long the lift takes to act on a command, in ms, unless told otherwise: one
/// cycle of a device at 50 Hz.
pub const RESPONSE_MS: u64 = 20;

/// A commanded motion, from when the lift acts on it.
#[derive(Debug, Clone, Copy)]
struct Segment {
    motion: LiftMotion,
    /// Where a motion toward a target height stops, in m.
    target: Option<f64>,
    /// Where the lift stood when it began, in m.
    from_m: f64,
    from: Instant,
}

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

/// The port a fork works at, if the robot faces one: its material flag, and its
/// load surface in m above the lift's down end-stop, when the port has one.
pub type Peer = Box<dyn Fn() -> Option<(Arc<AtomicBool>, Option<f64>)> + Send + Sync>;

/// What a fork carries and where it moves it. See the module documentation.
struct Payload {
    /// The fork carries a payload.
    loaded: Arc<AtomicBool>,
    peer: Peer,
    /// Where the fork stood when last looked at, in m.
    seen_at: Mutex<f64>,
}

/// Behavioural virtual lift / fork.
pub struct VirtualLift {
    id: String,
    capabilities: LiftCapability,
    rate_m_s: f64,
    down_limit_m: f64,
    up_limit_m: f64,
    response: Duration,
    /// The motion acted on.
    acting: Segment,
    /// The command given and not yet acted on.
    next: Option<Segment>,
    payload: Option<Payload>,
    /// Where it notes when the motion it acts on ends, for whoever draws power
    /// for it (a simulated battery).
    work_until: Option<Arc<Mutex<Instant>>>,
}

impl std::fmt::Debug for VirtualLift {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let now = self.segment_at(Instant::now());
        f.debug_struct("VirtualLift")
            .field("id", &self.id)
            .field("motion", &now.motion)
            .field("target", &now.target)
            .field("position", &self.position())
            .finish_non_exhaustive()
    }
}

impl VirtualLift {
    /// New virtual lift travelling `rate_m_s` between `0.0` (down) and
    /// `up_limit_m`, resting at the down end-stop. Reports
    /// [`LiftCapability::HEIGHT_FEEDBACK`] | [`INTERMEDIATE_STOP`](LiftCapability::INTERMEDIATE_STOP).
    #[must_use]
    pub fn new(id: impl Into<String>, rate_m_s: f64, up_limit_m: f64) -> Self {
        Self {
            id: id.into(),
            capabilities: LiftCapability::TARGETS,
            rate_m_s,
            down_limit_m: 0.0,
            up_limit_m,
            response: Duration::from_millis(RESPONSE_MS),
            acting: Segment {
                motion: LiftMotion::Stop,
                target: None,
                from_m: 0.0,
                from: Instant::now(),
            },
            next: None,
            payload: None,
            work_until: None,
        }
    }

    /// Notes in `until`, as it acts on each command, when the motion ends: at the
    /// target or the end-stop it travels to, at once for a stop.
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

    /// Makes it a fork that carries a payload, `loaded` or not, to and from the
    /// port `peer` names, and senses it
    /// ([`LOAD_DETECTION`](LiftCapability::LOAD_DETECTION)). See the module
    /// documentation.
    #[must_use]
    pub fn with_payload(mut self, loaded: Arc<AtomicBool>, peer: Peer) -> Self {
        self.capabilities = self.capabilities | LiftCapability::LOAD_DETECTION;
        self.payload = Some(Payload {
            loaded,
            peer,
            seen_at: Mutex::new(self.position()),
        });
        self
    }

    /// The height now, having moved the payload for any crossing of the port's
    /// load surface since it was last looked at.
    fn observe(&self) -> f64 {
        let at = self.position();
        let Some(payload) = &self.payload else {
            return at;
        };
        let mut seen_at = payload
            .seen_at
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let was = std::mem::replace(&mut *seen_at, at);
        if let Some((material, Some(surface))) = (payload.peer)() {
            let rose = was < surface && at >= surface;
            let sank = was > surface && at <= surface;
            if rose
                && !payload.loaded.load(Ordering::Acquire)
                && material.swap(false, Ordering::AcqRel)
            {
                payload.loaded.store(true, Ordering::Release);
            } else if sank
                && payload.loaded.load(Ordering::Acquire)
                && !material.swap(true, Ordering::AcqRel)
            {
                payload.loaded.store(false, Ordering::Release);
            }
        }
        at
    }

    /// Current integrated height (m).
    #[must_use]
    pub fn position(&self) -> f64 {
        self.position_at(Instant::now())
    }

    /// The motion the lift acts on at `at`.
    fn segment_at(&self, at: Instant) -> Segment {
        match self.next {
            Some(next) if next.from <= at => next,
            _ => self.acting,
        }
    }

    /// The height at `at` (m).
    fn position_at(&self, at: Instant) -> f64 {
        let segment = self.segment_at(at);
        let (down, up) = self.travel(segment);
        integrate(
            segment.motion,
            segment.from_m,
            self.rate_m_s,
            at.saturating_duration_since(segment.from).as_secs_f64(),
            down,
            up,
        )
    }

    /// The range `segment` moves in: the end-stops, narrowed to the target on the
    /// side the lift moves toward it.
    fn travel(&self, segment: Segment) -> (f64, f64) {
        match (segment.motion, segment.target) {
            (LiftMotion::Up, Some(target)) => (self.down_limit_m, target),
            (LiftMotion::Down, Some(target)) => (target, self.up_limit_m),
            _ => (self.down_limit_m, self.up_limit_m),
        }
    }

    /// When a command given now is acted on, and where the lift stands then: a
    /// command whose time has come is taken up, and one whose time has not is
    /// dropped, as the lift reads only the latest.
    fn next_turn(&mut self) -> (Instant, f64) {
        self.observe();
        let now = Instant::now();
        if let Some(next) = self.next.take()
            && next.from <= now
        {
            self.acting = next;
        }
        let from = now + self.response;
        (from, self.position_at(from))
    }

    /// Gives a motion, acted on [`with_response`](Self::with_response) from now.
    fn command(&mut self, motion: LiftMotion, target: Option<f64>) {
        let (from, from_m) = self.next_turn();
        let segment = Segment {
            motion,
            target,
            from_m,
            from,
        };
        self.note_work(&segment);
        self.next = Some(segment);
    }

    /// Notes when `segment`'s motion ends, where [`with_work_until`](Self::with_work_until)
    /// asked: the latest command decides it, a stop ending it where it begins.
    fn note_work(&self, segment: &Segment) {
        let Some(until) = &self.work_until else {
            return;
        };
        let distance_m = match (segment.motion, segment.target) {
            (LiftMotion::Stop, _) => 0.0,
            (_, Some(target)) => (target - segment.from_m).abs(),
            (LiftMotion::Up, None) => self.up_limit_m - segment.from_m,
            (LiftMotion::Down, None) => segment.from_m - self.down_limit_m,
        };
        let travel = if self.rate_m_s > 0.0 {
            Duration::try_from_secs_f64(distance_m.max(0.0) / self.rate_m_s).unwrap_or_default()
        } else {
            Duration::ZERO
        };
        *until.lock().unwrap_or_else(PoisonError::into_inner) = segment.from + travel;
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
        let pos = self.observe();
        let now = self.segment_at(Instant::now());
        let at_up = pos >= self.up_limit_m - END_STOP_EPS;
        let at_down = pos <= self.down_limit_m + END_STOP_EPS;
        let at_target = now
            .target
            .is_some_and(|target| (pos - target).abs() <= END_STOP_EPS);
        match now.motion {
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
        if !self.capabilities.contains(LiftCapability::TARGETS) {
            return Err(AttachmentError::Unsupported);
        }
        if !(self.down_limit_m..=self.up_limit_m).contains(&height_m) {
            return Err(AttachmentError::OutOfRange);
        }
        let (from, from_m) = self.next_turn();
        let motion = if height_m > from_m {
            LiftMotion::Up
        } else {
            LiftMotion::Down
        };
        let segment = Segment {
            motion,
            target: Some(height_m),
            from_m,
            from,
        };
        self.note_work(&segment);
        self.next = Some(segment);
        Ok(())
    }

    fn is_up_complete(&self) -> bool {
        self.observe() >= self.up_limit_m - END_STOP_EPS
    }

    fn is_down_complete(&self) -> bool {
        self.observe() <= self.down_limit_m + END_STOP_EPS
    }

    fn height(&self) -> Option<f64> {
        if self.capabilities.contains(LiftCapability::HEIGHT_FEEDBACK) {
            Some(self.observe())
        } else {
            None
        }
    }

    fn is_loaded(&self) -> bool {
        self.observe();
        self.capabilities.contains(LiftCapability::LOAD_DETECTION)
            && self
                .payload
                .as_ref()
                .is_some_and(|payload| payload.loaded.load(Ordering::Acquire))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread::sleep;

    /// A lift that acts on its commands at once, for the tests of its motion.
    fn instant(id: &str, rate_m_s: f64, up_limit_m: f64) -> VirtualLift {
        VirtualLift::new(id, rate_m_s, up_limit_m).with_response(Duration::ZERO)
    }

    /// A lift notes when the motion it acts on ends: the travel to a target or an
    /// end-stop at its rate, and the moment it is told to stop.
    #[test]
    fn it_notes_when_its_motion_ends() {
        let until = Arc::new(Mutex::new(Instant::now()));
        let mut lift = instant("lift", 0.1, 1.0).with_work_until(Some(Arc::clone(&until)));
        let ends_in = |until: &Arc<Mutex<Instant>>| {
            until
                .lock()
                .unwrap()
                .saturating_duration_since(Instant::now())
        };

        lift.set_target(0.5).unwrap();
        let remaining = ends_in(&until);
        assert!(
            remaining > Duration::from_millis(4_900) && remaining <= Duration::from_secs(5),
            "half a metre at 0.1 m/s: {remaining:?}"
        );
        lift.set_motion(LiftMotion::Up).unwrap();
        let remaining = ends_in(&until);
        assert!(
            remaining > Duration::from_millis(9_900) && remaining <= Duration::from_secs(10),
            "to the up end-stop from the floor: {remaining:?}"
        );
        lift.set_motion(LiftMotion::Stop).unwrap();
        assert!(
            ends_in(&until) < Duration::from_millis(100),
            "a stop ends it"
        );
    }

    /// A lift acts on a command a response time after it is given, and moves as
    /// before until then: a motion just asked for has not begun, and a stop just
    /// asked for has not stopped it. See ADR-108.
    #[test]
    fn a_command_is_acted_on_a_response_time_later_and_the_motion_before_shows_until_then() {
        let response = Duration::from_millis(RESPONSE_MS);
        let mut lift = VirtualLift::new("lift-v", 1.0, 1.0);
        lift.set_motion(LiftMotion::Up).unwrap();
        assert_eq!(lift.state(), AttachmentState::Idle, "not yet moving");
        assert_eq!(lift.height(), Some(0.0));
        sleep(response * 3);
        assert_eq!(lift.state(), AttachmentState::Working);
        let moving = lift.height().unwrap();
        assert!(moving > 0.0);

        lift.cancel().unwrap();
        assert_eq!(lift.state(), AttachmentState::Working, "not yet stopped");
        sleep(response * 3);
        let stopped = lift.height().unwrap();
        assert!(stopped > moving, "rose on until the stop was acted on");
        assert_eq!(lift.state(), AttachmentState::Holding);
        sleep(response * 2);
        assert!((lift.height().unwrap() - stopped).abs() < 1e-9);
    }

    /// A command given before the one ahead of it was acted on replaces it: the
    /// lift never acts on the first.
    #[test]
    fn a_command_not_yet_acted_on_is_replaced_by_the_next() {
        let mut lift = VirtualLift::new("lift-v", 10.0, 1.0);
        lift.set_target(0.5).unwrap();
        lift.set_motion(LiftMotion::Stop).unwrap();
        sleep(Duration::from_millis(RESPONSE_MS * 3));
        assert_eq!(lift.height(), Some(0.0));
        assert_eq!(lift.state(), AttachmentState::Idle);
    }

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
        let lift = instant("lift-v", 1.0, 0.5);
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
        let mut lift = instant("lift-v", 10.0, 0.02);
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
        let mut lift = instant("lift-v", 10.0, 10.0);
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
        let mut lift = instant("lift-v", 10.0, 1.0);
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

    /// A fork at a port whose load surface is 0.03 m up, holding `on_port` or not.
    fn fork(loaded: bool, on_port: bool) -> (VirtualLift, Arc<AtomicBool>, Arc<AtomicBool>) {
        let carried = Arc::new(AtomicBool::new(loaded));
        let material = Arc::new(AtomicBool::new(on_port));
        let port = Arc::clone(&material);
        let lift = instant("fork-v", 10.0, 1.0).with_payload(
            Arc::clone(&carried),
            Box::new(move || Some((Arc::clone(&port), Some(0.03)))),
        );
        (lift, carried, material)
    }

    #[test]
    fn a_fork_rising_through_the_load_surface_lifts_the_payload_off_the_port() {
        let (mut lift, carried, material) = fork(false, true);
        lift.set_target(0.02).unwrap();
        sleep(Duration::from_millis(30));
        assert!(!carried.load(Ordering::Acquire), "still under the surface");
        lift.set_target(0.05).unwrap();
        sleep(Duration::from_millis(30));
        assert!(lift.is_loaded(), "its load sensor reads the payload");
        assert!(carried.load(Ordering::Acquire));
        assert!(!material.load(Ordering::Acquire));
    }

    #[test]
    fn a_fork_sinking_through_the_load_surface_sets_its_payload_down() {
        let (mut lift, carried, material) = fork(true, false);
        lift.set_target(0.05).unwrap();
        sleep(Duration::from_millis(30));
        let _ = lift.state();
        assert!(
            carried.load(Ordering::Acquire),
            "rising with nothing on the port"
        );
        lift.set_target(0.02).unwrap();
        sleep(Duration::from_millis(30));
        let _ = lift.state();
        assert!(!carried.load(Ordering::Acquire));
        assert!(material.load(Ordering::Acquire));
    }

    #[test]
    fn a_payload_with_nowhere_to_go_stays() {
        let (mut lift, carried, material) = fork(true, true);
        lift.set_target(0.05).unwrap();
        sleep(Duration::from_millis(30));
        lift.set_target(0.0).unwrap();
        sleep(Duration::from_millis(30));
        let _ = lift.state();
        assert!(carried.load(Ordering::Acquire), "the port is taken");
        assert!(material.load(Ordering::Acquire));
    }

    #[test]
    fn a_target_outside_the_travel_is_refused() {
        let mut lift = instant("lift-v", 1.0, 0.5);
        assert_eq!(lift.set_target(0.6), Err(AttachmentError::OutOfRange));
        assert_eq!(lift.set_target(-0.1), Err(AttachmentError::OutOfRange));
        assert_eq!(lift.state(), AttachmentState::Idle);
    }

    #[test]
    fn height_gated_by_capability() {
        let mut lift = instant("lift-v", 1.0, 0.5);
        lift.capabilities = LiftCapability::empty();
        assert_eq!(lift.height(), None);
    }

    #[test]
    fn accessible_via_dyn_attachment_port() {
        let lift = instant("lift-v", 1.0, 0.5);
        let port: &dyn AttachmentPort = &lift;
        assert_eq!(port.attachment_type(), AttachmentType::Lift);
        assert_eq!(port.device_id(), "lift-v");
    }
}
