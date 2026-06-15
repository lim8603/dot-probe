use probe_fleet_interface::types::{Capabilities, TaskSpec};
use uuid::Uuid;

use crate::envelope::MotionEnvelope;
use crate::error::RobotError;
use crate::kinematics;
use crate::motion::VelocityShaper;
use crate::motor::{MotorController, SteeringServo};
use crate::odometry::OdometryEngine;
use crate::path_follower::PathFollower;
use crate::safety::SafetyMonitor;
use crate::snapshot::{BatteryStatus, ContactorBankStatus};
use crate::state::RobotInternalState;
use crate::types::{
    AlarmGrade, DriveMethod, KinematicsModel, VelocityCommand, Waypoint, WheelVelocities,
};

/// Configuration for creating a [`RobotRuntime`].
///
/// Localization *strategy* selection (reflector / SLAM / fusion / ...) is now
/// the responsibility of `LocalizationPort` implementations chosen at the
/// runtime/bundle layer (ADR-013, ADR-014). This config only carries the
/// kinematics and wheel-odometry initial state needed by [`OdometryEngine`].
#[derive(Debug, Clone)]
pub struct RobotRuntimeConfig {
    pub robot_id: Uuid,
    pub capabilities: Capabilities,
    pub kinematics: KinematicsModel,
    pub wheelbase: f64,
    pub max_linear: f64,
    pub max_angular: f64,
    /// `SingleSteer` eccentric offset in meters. 0.0 for ideal bicycle model.
    pub eccentric_offset: f64,
    pub initial_x: f64,
    pub initial_y: f64,
    pub initial_theta: f64,
}

impl RobotRuntimeConfig {
    #[must_use]
    pub fn new(robot_id: Uuid, capabilities: Capabilities) -> Self {
        Self {
            robot_id,
            capabilities,
            kinematics: KinematicsModel::Differential,
            wheelbase: 0.5,
            max_linear: 1.5,
            max_angular: 1.0,
            eccentric_offset: 0.0,
            initial_x: 0.0,
            initial_y: 0.0,
            initial_theta: 0.0,
        }
    }

    #[must_use]
    pub fn with_kinematics(mut self, model: KinematicsModel, wheelbase: f64) -> Self {
        self.kinematics = model;
        self.wheelbase = wheelbase;
        self
    }

    #[must_use]
    pub fn with_position(mut self, x: f64, y: f64, theta: f64) -> Self {
        self.initial_x = x;
        self.initial_y = y;
        self.initial_theta = theta;
        self
    }

    #[must_use]
    pub fn with_velocity_limits(mut self, max_linear: f64, max_angular: f64) -> Self {
        self.max_linear = max_linear;
        self.max_angular = max_angular;
        self
    }

    /// Set `SingleSteer` eccentric offset (meters).
    #[must_use]
    pub fn with_eccentric_offset(mut self, offset: f64) -> Self {
        self.eccentric_offset = offset;
        self
    }
}

/// Events produced by [`RobotRuntime::tick`].
#[derive(Debug, Clone)]
pub enum RuntimeEvent {
    /// State machine transition occurred.
    StateChanged {
        from: RobotInternalState,
        to: RobotInternalState,
    },
    /// Safety alarm raised.
    SafetyAlarm { grade: AlarmGrade },
    /// Current navigation task completed (all waypoints reached).
    NavigationCompleted { task_id: Uuid },
    /// Position/velocity update.
    PositionUpdated {
        x: f64,
        y: f64,
        theta: f64,
        velocity: f64,
    },
}

/// Robot runtime — Aggregate Root (`domain_model` §3.5).
///
/// Shared by both simulation and real robots (BR-003).
/// Advances via [`tick`](Self::tick), producing [`RuntimeEvent`]s.
///
/// Fields are `pub(crate)` for test access. Production code should use
/// accessor methods; direct field mutation may break invariants
/// (e.g. `state` must go through `transition()`).
pub struct RobotRuntime {
    pub(crate) robot_id: Uuid,
    pub(crate) capabilities: Capabilities,
    pub(crate) state: RobotInternalState,
    pub(crate) odometry: OdometryEngine,
    pub(crate) path_follower: PathFollower,
    pub(crate) motor: MotorController,
    pub(crate) shaper: VelocityShaper,
    pub(crate) steering_servo: Option<SteeringServo>,
    pub(crate) safety: SafetyMonitor,
    pub(crate) battery: f64,
    pub(crate) current_velocity: VelocityCommand,
    pub(crate) current_task_id: Option<Uuid>,
    pub(crate) pending_events: Vec<RuntimeEvent>,
}

impl std::fmt::Debug for RobotRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RobotRuntime")
            .field("robot_id", &self.robot_id)
            .field("state", &self.state)
            .field("battery", &self.battery)
            .finish_non_exhaustive()
    }
}

impl RobotRuntime {
    /// Create a new runtime from config. Starts in `Initializing` state.
    #[must_use]
    pub fn new(config: RobotRuntimeConfig) -> Self {
        // Build FK instance — shared by OdometryEngine (integration + saturation).
        let fk: Box<dyn kinematics::ForwardKinematics + Send + Sync> = if config.kinematics
            == KinematicsModel::SingleSteer
            && config.eccentric_offset.abs() > 1e-9
        {
            Box::new(kinematics::SingleSteerFK::with_offset(
                config.wheelbase,
                config.eccentric_offset,
            ))
        } else {
            kinematics::create_forward_kinematics(config.kinematics, config.wheelbase)
        };

        let odometry =
            OdometryEngine::with_fk(fk, config.initial_x, config.initial_y, config.initial_theta);
        let mut motor = MotorController::new(config.kinematics, config.wheelbase);
        motor.max_linear = config.max_linear;
        motor.max_angular = config.max_angular;
        motor.eccentric_offset = config.eccentric_offset;
        let path_follower =
            PathFollower::new(config.kinematics, config.max_linear, config.max_angular);

        let steering_servo = if config.kinematics == KinematicsModel::SingleSteer {
            Some(SteeringServo::new())
        } else {
            None
        };

        Self {
            robot_id: config.robot_id,
            capabilities: config.capabilities,
            state: RobotInternalState::Initializing,
            odometry,
            path_follower,
            motor,
            shaper: VelocityShaper::new(DriveMethod::Straight),
            steering_servo,
            safety: SafetyMonitor::new(),
            battery: 1.0,
            current_velocity: VelocityCommand::ZERO,
            current_task_id: None,
            pending_events: Vec::new(),
        }
    }

    // ── Accessors ───────────────────────────────────────────────────

    #[must_use]
    pub fn robot_id(&self) -> Uuid {
        self.robot_id
    }

    #[must_use]
    pub fn state(&self) -> RobotInternalState {
        self.state
    }

    #[must_use]
    pub fn x(&self) -> f64 {
        self.odometry.x()
    }

    #[must_use]
    pub fn y(&self) -> f64 {
        self.odometry.y()
    }

    #[must_use]
    pub fn theta(&self) -> f64 {
        self.odometry.theta()
    }

    #[must_use]
    pub fn battery(&self) -> f64 {
        self.battery
    }

    /// Synthesise a [`BatteryStatus`] for the safety monitor from the
    /// runtime's scalar `battery` field. Used until TASK-103 Step 7
    /// wires a real BMS snapshot into the runtime.
    ///
    /// The synthesised status preserves `BatteryStatus::UNKNOWN`'s
    /// permissive defaults for every field except `SoC`, so the only
    /// signal the safety monitor will act on is the battery level.
    fn battery_status(&self) -> BatteryStatus {
        // Cast is safe: `self.battery` is a normalized level in
        // `[0, 1]` and `f32` carries it without meaningful loss; NaN /
        // Inf propagate unchanged and trigger the SoC fail-safe path.
        #[allow(clippy::cast_possible_truncation)]
        let preferred_soc = self.battery as f32;
        BatteryStatus {
            preferred_soc,
            ..BatteryStatus::UNKNOWN
        }
    }

    #[must_use]
    pub fn current_velocity(&self) -> &VelocityCommand {
        &self.current_velocity
    }

    #[must_use]
    pub fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    // ── Commands ────────────────────────────────────────────────────

    /// Initialize the runtime (Initializing → Idle).
    ///
    /// # Errors
    ///
    /// Returns error if not in `Initializing` state.
    pub fn initialize(&mut self) -> Result<(), RobotError> {
        self.transition(RobotInternalState::Idle)
    }

    /// Start a navigation task with pre-computed waypoints.
    ///
    /// # Errors
    ///
    /// Returns error if not `Idle`.
    pub fn start_navigation(
        &mut self,
        task: &TaskSpec,
        waypoints: Vec<Waypoint>,
    ) -> Result<(), RobotError> {
        if !self.state.can_dispatch() {
            return Err(RobotError::NotIdle(self.state));
        }
        if waypoints.is_empty() {
            return Err(RobotError::NoWaypoints);
        }
        // Reset shaper to avoid stale velocity/accel from a prior navigation.
        self.shaper.stop();
        self.path_follower.set_waypoints(waypoints);
        self.current_task_id = Some(task.task_id);
        self.transition(RobotInternalState::Navigating)
    }

    /// Trigger emergency stop from any state.
    pub fn emergency_stop(&mut self) {
        self.safety.activate_estop();
        self.current_velocity = VelocityCommand::ZERO;
        self.shaper.stop();
        self.path_follower.clear();
        let _task_id = self.current_task_id.take();
        // Guard: skip redundant transition + event when already in EmergencyStop.
        if self.state != RobotInternalState::EmergencyStop {
            let _ = self.transition(RobotInternalState::EmergencyStop);
        }
    }

    /// Clear emergency stop and return to Idle.
    ///
    /// Verifies that no other alarm condition (battery, critical fault) still
    /// requires Emergency/Critical before clearing. If conditions are still
    /// unsafe, the E-Stop is not cleared and an error is returned.
    ///
    /// # Errors
    ///
    /// Returns error if not in `EmergencyStop` state, or if residual alarm
    /// conditions prevent safe resumption.
    pub fn clear_emergency_stop(&mut self) -> Result<(), RobotError> {
        // Check residual alarm conditions (excluding E-Stop itself).
        self.safety.clear_estop();
        let residual =
            self.safety
                .check(&self.battery_status(), &ContactorBankStatus::UNKNOWN, false);
        if let Some(grade @ (AlarmGrade::Emergency | AlarmGrade::Critical)) = residual {
            // Unsafe to resume — re-activate E-Stop.
            self.safety.activate_estop();
            return Err(RobotError::SafetyAlarm(grade));
        }
        self.transition(RobotInternalState::Idle)
    }

    /// Cancel current task and return to Idle.
    pub fn cancel_task(&mut self) {
        self.path_follower.clear();
        self.current_velocity = VelocityCommand::ZERO;
        self.shaper.stop();
        self.current_task_id = None;
        if self.state.is_active() {
            let _ = self.transition(RobotInternalState::Idle);
        }
    }

    // ── Tick ────────────────────────────────────────────────────────

    /// Advance the runtime by `delta_ms` milliseconds.
    ///
    /// Returns events produced during this tick.
    ///
    /// Equivalent to [`tick_with_envelope`](Self::tick_with_envelope) with
    /// [`MotionEnvelope::UNRESTRICTED`]. Runtime hosts wired to the safety
    /// thread's [`SharedHealthState`](../../probe_runtime/thread/struct.SharedHealthState.html)
    /// should prefer `tick_with_envelope` so that the power-envelope
    /// derate reaches the motion shaper (TASK-103 Phase G).
    pub fn tick(&mut self, delta_ms: u64) -> Vec<RuntimeEvent> {
        self.tick_with_envelope(delta_ms, MotionEnvelope::UNRESTRICTED)
    }

    /// Advance the runtime by `delta_ms` milliseconds under the supplied
    /// dynamic [`MotionEnvelope`] cap.
    ///
    /// The envelope is consulted exactly once — at the
    /// [`VelocityShaper`] stage — so the `SafetyMonitor` alarm decision
    /// and `SafetySpeedLimit` clamp remain independent of the battery-
    /// derived envelope. Emergency / Critical alarms still short-circuit
    /// into the emergency-stop path without consulting the envelope, so
    /// a tighter envelope can never delay a hard stop.
    pub fn tick_with_envelope(
        &mut self,
        delta_ms: u64,
        envelope: MotionEnvelope,
    ) -> Vec<RuntimeEvent> {
        self.pending_events.clear();

        if delta_ms == 0 {
            return Vec::new();
        }

        // 1. Safety check
        //
        // The standalone runtime is driven by a scalar SoC until a
        // full snapshot publisher is wired in (MS-010); the safety
        // thread variant feeds the real BatteryStatus / ContactorBank.
        let alarm = self
            .safety
            .check(&self.battery_status(), &ContactorBankStatus::UNKNOWN, false);
        if let Some(grade) = alarm {
            self.pending_events
                .push(RuntimeEvent::SafetyAlarm { grade });
            if matches!(grade, AlarmGrade::Emergency | AlarmGrade::Critical)
                && self.state != RobotInternalState::EmergencyStop
            {
                self.current_velocity = VelocityCommand::ZERO;
                let _ = self.transition(RobotInternalState::EmergencyStop);
                // Emit position even on early return so consumers see every tick.
                self.pending_events.push(RuntimeEvent::PositionUpdated {
                    x: self.odometry.x(),
                    y: self.odometry.y(),
                    theta: self.odometry.theta(),
                    velocity: 0.0,
                });
                return self.pending_events.drain(..).collect();
            }
        }

        let safety_limit = SafetyMonitor::speed_limit(alarm);
        // SAFETY: `delta_ms` is a control-loop tick interval (typically ≤ 10^4
        // ms); `f64` mantissa (2^52 ≈ 4.5×10^15) loses no precision.
        #[allow(clippy::cast_precision_loss)]
        let dt = delta_ms as f64 / 1000.0;

        // 2. State-specific logic
        match self.state {
            RobotInternalState::Navigating => {
                // Advance waypoint tracking
                self.path_follower.advance_if_arrived(
                    self.odometry.x(),
                    self.odometry.y(),
                    self.odometry.theta(),
                );

                if self.path_follower.is_complete() {
                    // Navigation done
                    self.current_velocity = VelocityCommand::ZERO;
                    if let Some(task_id) = self.current_task_id.take() {
                        self.pending_events
                            .push(RuntimeEvent::NavigationCompleted { task_id });
                    }
                    let _ = self.transition(RobotInternalState::Idle);
                } else {
                    // Compute velocity towards next waypoint
                    let cmd = self.path_follower.compute_velocity(
                        self.odometry.x(),
                        self.odometry.y(),
                        self.odometry.theta(),
                    );
                    // ISO 3691-4: apply proportional factor + absolute cap
                    let target = safety_limit.apply(&cmd);
                    self.current_velocity = self.shaper.shape_with_envelope(&target, envelope, dt);
                }
            }
            _ => {
                // Non-navigating active states (Working, Avoiding, ManualControl)
                // are not yet implemented — safe-stop to prevent stale velocity.
                // Non-active states (Idle, EmergencyStop, Fault, etc.) also stop.
                self.current_velocity = VelocityCommand::ZERO;
            }
        }

        // 3. Inverse kinematics → steering servo → saturation → exact odometry
        let mut wheel_vel = self.motor.compute(&self.current_velocity);

        // Apply steering servo PID + readiness deceleration (SingleSteer only).
        // Readiness is evaluated BEFORE servo.update(): this uses the previous
        // tick's servo position, matching real hardware feedback latency (1-tick).
        if let Some(servo) = &mut self.steering_servo
            && let WheelVelocities::SingleSteer {
                steering_angle,
                ref mut drive_speed,
            } = wheel_vel
        {
            let readiness = servo.readiness_factor(steering_angle);
            servo.update(steering_angle, dt);
            *drive_speed *= readiness;
        }

        let wheel_vel = self
            .odometry
            .compensate_saturation(&wheel_vel, self.motor.max_linear);
        self.odometry.update_from_wheels(&wheel_vel, delta_ms);

        // 4. Battery drain — base idle drain + load-proportional drain.
        // SAFETY: delta_ms is a per-tick millisecond budget (realistically
        //         ≤ 10^4 ms); well within f64 mantissa precision.
        #[allow(clippy::cast_precision_loss)]
        let delta_ms_f = delta_ms as f64;
        let base_drain = 0.000_000_5 * delta_ms_f;
        let load_drain = 0.000_002 * self.current_velocity.ground_speed() * delta_ms_f;
        self.battery = (self.battery - base_drain - load_drain).max(0.0);

        // 5. Position event
        self.pending_events.push(RuntimeEvent::PositionUpdated {
            x: self.odometry.x(),
            y: self.odometry.y(),
            theta: self.odometry.theta(),
            velocity: self.current_velocity.speed(),
        });

        self.pending_events.drain(..).collect()
    }

    /// Drain pending events (alternative to collecting tick return value).
    pub fn drain_events(&mut self) -> Vec<RuntimeEvent> {
        self.pending_events.drain(..).collect()
    }

    // ── Private ─────────────────────────────────────────────────────

    fn transition(&mut self, target: RobotInternalState) -> Result<(), RobotError> {
        let new_state = self.state.transition_to(target)?;
        let from = self.state;
        self.state = new_state;
        self.pending_events.push(RuntimeEvent::StateChanged {
            from,
            to: new_state,
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_fleet_interface::types::capability;

    fn make_config() -> RobotRuntimeConfig {
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION).add(capability::DOCKING);
        RobotRuntimeConfig::new(Uuid::new_v4(), caps)
    }

    fn make_runtime() -> RobotRuntime {
        let mut rt = RobotRuntime::new(make_config());
        rt.initialize().unwrap();
        rt
    }

    #[test]
    fn new_starts_initializing() {
        let rt = RobotRuntime::new(make_config());
        assert_eq!(rt.state(), RobotInternalState::Initializing);
    }

    #[test]
    fn initialize_transitions_to_idle() {
        let rt = make_runtime();
        assert_eq!(rt.state(), RobotInternalState::Idle);
    }

    #[test]
    fn start_navigation() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        let wps = vec![Waypoint::new(5.0, 0.0)];
        rt.start_navigation(&task, wps).unwrap();
        assert_eq!(rt.state(), RobotInternalState::Navigating);
    }

    #[test]
    fn navigation_rejects_empty_waypoints() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        let result = rt.start_navigation(&task, vec![]);
        assert!(result.is_err());
    }

    #[test]
    fn cannot_dispatch_when_busy() {
        let mut rt = make_runtime();
        let task1 = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task1, vec![Waypoint::new(10.0, 0.0)])
            .unwrap();
        let task2 = TaskSpec::new(Uuid::new_v4(), "navigate");
        let result = rt.start_navigation(&task2, vec![Waypoint::new(20.0, 0.0)]);
        assert!(result.is_err());
    }

    #[test]
    fn tick_moves_towards_waypoint() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(10.0, 0.0)])
            .unwrap();

        // Tick a few times
        for _ in 0..5 {
            rt.tick(100);
        }
        assert!(rt.x() > 0.0, "robot should have moved in +x direction");
        assert_eq!(rt.state(), RobotInternalState::Navigating);
    }

    #[test]
    fn navigation_completes() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        let task_id = task.task_id;
        rt.start_navigation(&task, vec![Waypoint::new(0.5, 0.0)])
            .unwrap();

        // Tick until completion (0.5m at max 1.5m/s → ~333ms)
        let mut completed = false;
        for _ in 0..50 {
            let events = rt.tick(100);
            for e in &events {
                if matches!(e, RuntimeEvent::NavigationCompleted { task_id: tid } if *tid == task_id)
                {
                    completed = true;
                }
            }
            if completed {
                break;
            }
        }
        assert!(completed, "navigation should complete");
        assert_eq!(rt.state(), RobotInternalState::Idle);
    }

    #[test]
    fn emergency_stop_from_navigating() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(10.0, 0.0)])
            .unwrap();
        rt.tick(100);

        rt.emergency_stop();
        assert_eq!(rt.state(), RobotInternalState::EmergencyStop);
        assert!(rt.current_velocity().is_stopped());
    }

    #[test]
    fn clear_estop_returns_to_idle() {
        let mut rt = make_runtime();
        rt.emergency_stop();
        rt.clear_emergency_stop().unwrap();
        assert_eq!(rt.state(), RobotInternalState::Idle);
    }

    #[test]
    fn clear_estop_rejected_when_battery_critical() {
        let mut rt = make_runtime();
        rt.emergency_stop();
        rt.battery = 0.01; // below emergency threshold (0.03)
        let result = rt.clear_emergency_stop();
        assert!(result.is_err(), "should reject: battery still critical");
        assert_eq!(rt.state(), RobotInternalState::EmergencyStop);
    }

    #[test]
    fn cancel_task_returns_to_idle() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(10.0, 0.0)])
            .unwrap();
        rt.tick(100);

        rt.cancel_task();
        assert_eq!(rt.state(), RobotInternalState::Idle);
        assert!(rt.current_velocity().is_stopped());
    }

    #[test]
    fn battery_drains_over_time() {
        let mut rt = make_runtime();
        let initial = rt.battery();
        for _ in 0..100 {
            rt.tick(1000);
        }
        assert!(rt.battery() < initial);
    }

    #[test]
    fn critical_battery_triggers_estop() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(10.0, 0.0)])
            .unwrap();

        // Force battery to critical
        rt.battery = 0.01;
        let events = rt.tick(100);

        let has_alarm = events.iter().any(|e| {
            matches!(
                e,
                RuntimeEvent::SafetyAlarm {
                    grade: AlarmGrade::Emergency
                }
            )
        });
        assert!(has_alarm);
        assert_eq!(rt.state(), RobotInternalState::EmergencyStop);
    }

    #[test]
    fn warning_battery_decelerates() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(10.0, 0.0)])
            .unwrap();

        // Set battery to warning level (between warning 0.15 and danger 0.08)
        rt.battery = 0.12;
        rt.tick(100);

        let events = rt.tick(100);
        let has_warning = events.iter().any(|e| {
            matches!(
                e,
                RuntimeEvent::SafetyAlarm {
                    grade: AlarmGrade::Warning
                }
            )
        });
        assert!(has_warning);
        // Should still be navigating (not stopped)
        assert_eq!(rt.state(), RobotInternalState::Navigating);
    }

    #[test]
    fn caution_battery_reduces_speed() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(10.0, 0.0)])
            .unwrap();

        // Set battery to caution level (between caution 0.20 and warning 0.15)
        rt.battery = 0.18;
        let events = rt.tick(100);
        let has_caution = events.iter().any(|e| {
            matches!(
                e,
                RuntimeEvent::SafetyAlarm {
                    grade: AlarmGrade::Caution
                }
            )
        });
        assert!(has_caution);
        assert_eq!(rt.state(), RobotInternalState::Navigating);
    }

    // RATIONALE: `with_position` stores x/y bit-exact — getters must
    //            return the stored literal sentinels.
    #[allow(clippy::float_cmp)]
    #[test]
    fn config_builder() {
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION);
        let config = RobotRuntimeConfig::new(Uuid::new_v4(), caps)
            .with_kinematics(KinematicsModel::Differential, 0.6)
            .with_position(1.0, 2.0, 0.5)
            .with_velocity_limits(2.0, 1.5);
        let rt = RobotRuntime::new(config);
        assert_eq!(rt.x(), 1.0);
        assert_eq!(rt.y(), 2.0);
    }

    #[test]
    fn tick_zero_is_noop() {
        let mut rt = make_runtime();
        let events = rt.tick(0);
        assert!(events.is_empty());
    }

    // ── MotionEnvelope plumbing tests (TASK-103 Step 8) ─────────────

    #[test]
    fn tick_and_tick_with_envelope_unrestricted_match() {
        // Parity: tick() must be bit-identical to
        // tick_with_envelope(UNRESTRICTED). Guards the delegate so
        // pre-TASK-103 callers keep their exact trajectories.
        let run = |use_envelope: bool| -> Vec<(f64, f64, f64)> {
            let config = RobotRuntimeConfig::new(Uuid::nil(), Capabilities::new())
                .with_position(0.0, 0.0, 0.0);
            let mut rt = RobotRuntime::new(config);
            rt.initialize().unwrap();
            let task = TaskSpec::new(Uuid::nil(), "navigate");
            rt.start_navigation(&task, vec![Waypoint::new(3.0, 0.0)])
                .unwrap();
            let mut trail = Vec::new();
            for _ in 0..40 {
                if use_envelope {
                    let _ = rt.tick_with_envelope(100, MotionEnvelope::UNRESTRICTED);
                } else {
                    let _ = rt.tick(100);
                }
                trail.push((rt.x(), rt.y(), rt.current_velocity().linear));
            }
            trail
        };
        let a = run(false);
        let b = run(true);
        assert_eq!(
            a, b,
            "tick() and tick_with_envelope(UNRESTRICTED) must agree"
        );
    }

    #[test]
    fn envelope_velocity_factor_limits_cruise_speed() {
        // factor = 0.3 must throttle the cruise speed even when the
        // planner issues its usual full-speed target. Sampled after
        // enough ticks for the ramp to settle.
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(50.0, 0.0)])
            .unwrap();

        let env = MotionEnvelope::new(f64::INFINITY, f64::INFINITY, 0.3);
        for _ in 0..60 {
            let _ = rt.tick_with_envelope(100, env);
        }
        let v = rt.current_velocity().linear;
        // max_linear = 1.5 × 0.3 = 0.45 m/s.
        assert!(
            v <= 0.45 + 1e-6,
            "cruise must respect envelope factor (0.45 m/s ceiling), got {v}",
        );
        assert!(v > 0.1, "must still make forward progress, got {v}");
    }

    #[test]
    fn envelope_accel_cap_slows_ramp_up() {
        // A tight accel cap must reduce how fast the runtime ramps from
        // rest compared to an unrestricted tick. Uses the first tick
        // after `start_navigation` so the ramp starts at 0.
        let accel_under = |env: MotionEnvelope| -> f64 {
            let mut rt = make_runtime();
            let task = TaskSpec::new(Uuid::new_v4(), "navigate");
            rt.start_navigation(&task, vec![Waypoint::new(50.0, 0.0)])
                .unwrap();
            rt.tick_with_envelope(100, env);
            rt.current_velocity().linear
        };
        let wide = accel_under(MotionEnvelope::UNRESTRICTED);
        let tight = accel_under(MotionEnvelope::new(0.1, f64::INFINITY, 1.0));
        assert!(
            tight < wide,
            "tight accel envelope must slow ramp-up (tight={tight}, wide={wide})",
        );
    }

    #[test]
    fn envelope_full_stop_freezes_navigation() {
        // FULL_STOP envelope must keep velocity at 0 even while the
        // planner asks for forward motion. Exercises the `shape_with_envelope`
        // integration path end-to-end.
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(10.0, 0.0)])
            .unwrap();

        for _ in 0..50 {
            let _ = rt.tick_with_envelope(100, MotionEnvelope::FULL_STOP);
        }
        assert!(
            rt.current_velocity().linear.abs() < 1e-6,
            "FULL_STOP envelope must hold velocity at 0, got {}",
            rt.current_velocity().linear,
        );
        assert!(
            rt.x().abs() < 0.05,
            "FULL_STOP envelope must stop progress, x={}",
            rt.x(),
        );
    }

    #[test]
    fn envelope_does_not_delay_emergency_stop() {
        // Even under an UNRESTRICTED envelope, a Critical BMS fault
        // must snap the runtime into EmergencyStop without waiting on
        // any ramp. Regression guard for the envelope path: the alarm
        // short-circuit must not consult the envelope.
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(10.0, 0.0)])
            .unwrap();
        rt.tick_with_envelope(100, MotionEnvelope::UNRESTRICTED);

        // Drop battery below emergency threshold.
        rt.battery = 0.01;
        let events = rt.tick_with_envelope(100, MotionEnvelope::UNRESTRICTED);
        assert_eq!(rt.state(), RobotInternalState::EmergencyStop);
        assert!(rt.current_velocity().is_stopped());
        let has_alarm = events.iter().any(|e| {
            matches!(
                e,
                RuntimeEvent::SafetyAlarm {
                    grade: AlarmGrade::Emergency
                }
            )
        });
        assert!(has_alarm);
    }

    #[test]
    fn deterministic_runs() {
        let run = || {
            let config = RobotRuntimeConfig::new(Uuid::nil(), Capabilities::new())
                .with_position(0.0, 0.0, 0.0);
            let mut rt = RobotRuntime::new(config);
            rt.initialize().unwrap();
            let task = TaskSpec::new(Uuid::nil(), "navigate");
            rt.start_navigation(&task, vec![Waypoint::new(3.0, 4.0)])
                .unwrap();
            let mut positions = Vec::new();
            for _ in 0..30 {
                rt.tick(100);
                positions.push((rt.x(), rt.y()));
            }
            positions
        };

        let a = run();
        let b = run();
        assert_eq!(a, b, "same input must produce identical trajectories");
    }
}
