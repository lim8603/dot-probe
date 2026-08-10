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
use crate::state::{RobotFaultState, RobotModeState, RobotRunState};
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
    /// 실행 축이 옮겨 갔다.
    ///
    /// **모드와 이상은 이 이벤트를 안 낸다** — 축이 다르고, 각각
    /// [`RuntimeEvent::ModeChanged`] · [`RuntimeEvent::FaultChanged`] 가 있다.
    StateChanged {
        from: RobotRunState,
        to: RobotRunState,
    },
    /// 운영 모드가 바뀌었다. **소프트웨어가 정한 것이 아니라 관측한 것**이다.
    ModeChanged {
        from: RobotModeState,
        to: RobotModeState,
    },
    /// 이상 축이 바뀌었다.
    FaultChanged {
        from: RobotFaultState,
        to: RobotFaultState,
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
    /// 실행 축 — 지금 하고 있는 것.
    pub(crate) run: RobotRunState,
    /// 모드 축 — **사람이 정한다.** 이 층은 원천이라 기본이 `Automatic` 이고,
    /// teleop 이 잡으면 `Manual` 로 덮인다 ([`Self::set_teleop_engaged`]).
    pub(crate) mode: RobotModeState,
    /// teleop 이 잡기 **직전**의 모드. 놓으면 여기로 돌아간다 — 무턱대고 `Automatic`
    /// 으로 되돌리면 나중에 정비 열쇠가 붙었을 때 그 값을 지운다 (#148 `prev_*` 관용구).
    pub(crate) mode_before_teleop: Option<RobotModeState>,
    /// 이상 축 — 로봇이 보고한다.
    pub(crate) fault: RobotFaultState,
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
            .field("run", &self.run)
            .field("mode", &self.mode)
            .field("fault", &self.fault)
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
            run: RobotRunState::Initializing,
            mode: RobotModeState::default(),
            mode_before_teleop: None,
            fault: RobotFaultState::default(),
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

    /// 실행 축 — 지금 하고 있는 것.
    #[must_use]
    pub fn run_state(&self) -> RobotRunState {
        self.run
    }

    /// 운영 모드 — 사람이 정한 것을 읽기만 한다.
    #[must_use]
    pub fn mode(&self) -> RobotModeState {
        self.mode
    }

    /// 이상 축.
    #[must_use]
    pub fn fault(&self) -> RobotFaultState {
        self.fault
    }

    /// 작업을 받을 수 있는가 — **허용 한 줄이고 판정자는 여기 하나다.**
    ///
    /// 거부 목록이 아니라 허용 조건이라, `#[non_exhaustive]` 축에 값이 붙어도 새 값은
    /// **안전한 쪽**에 선다. 옛 판은 `RobotInternalState::can_dispatch()`(=`state == Idle`)
    /// 였는데, 그것은 모드도 이상도 안 보는 판정이었다 — 그래서 **사람이 조이스틱으로
    /// 몰고 있는 로봇이 「일 받을 수 있음」으로 답했다** (TASK-168 §3-1).
    ///
    /// Fleet 의 같은 규칙(`mode.is_automatic() && fault.is_clear() && current_task.is_none()`)
    /// 과 **같은 모양**이고, 마지막 항만 이 층의 어휘로 쓰인다.
    #[must_use]
    pub fn can_dispatch(&self) -> bool {
        self.mode.is_automatic() && self.fault.is_clear() && self.run.is_idle()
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
        self.transition(RobotRunState::Idle)
    }

    /// 수동 조작 장치가 **잡았다/놓았다**를 알린다 (TASK-168 ③).
    ///
    /// # 이것이 이 Task 가 고친 결함이다
    ///
    /// 수동 조작 경로는 원래부터 돌고 있었다 — `probe-runtime::teleop` 이 ADR-018 의
    /// 2모드 배타 hold-to-run 을 구현하고, 조이스틱 스레드가 deadman 이 눌린 동안
    /// `active` 를 낸다. 그런데 **그 경로가 이 런타임의 상태를 안 건드렸다.** 그래서
    /// 사람이 로봇을 몰고 있는 동안에도 로봇은 자기가 한가하다고 답했고,
    /// `can_dispatch()` 가 참이었다.
    ///
    /// # 놓으면 **직전 모드**로 돌아간다
    ///
    /// `Automatic` 으로 되돌리지 않는다. 지금은 그것이 같은 값이지만, 열쇠 판독기가
    /// 붙어 `Maintenance` 가 서 있는 로봇에서 조이스틱을 한 번 잡았다 놓으면
    /// **정비 중인 기계가 자동으로 바뀐다** — 규격이 금지하는 바로 그 동작이다
    /// (IEC 60204-1 §9.2.3.5: 선택기는 잠기고 SW 는 읽기만).
    pub fn set_teleop_engaged(&mut self, engaged: bool) {
        match (engaged, self.mode_before_teleop) {
            // 처음 잡았다 — 직전 모드를 적어 두고 수동으로.
            (true, None) => {
                self.mode_before_teleop = Some(self.mode);
                self.set_mode(RobotModeState::Manual);
            }
            // 놓았다 — 적어 둔 자리로 되돌린다.
            (false, Some(previous)) => {
                self.mode_before_teleop = None;
                self.set_mode(previous);
            }
            // 잡은 채 유지 / 안 잡은 채 유지 — 할 일 없다.
            (true, Some(_)) | (false, None) => {}
        }
    }

    /// 관측된 운영 모드를 적는다. **소프트웨어가 고르는 것이 아니다** — 열쇠 판독기나
    /// teleop 게이팅처럼 **사람의 손이 만든 사실**을 옮겨 적는 자리다.
    ///
    /// 거절하지 않는다. 거절할 수 있으면 그것은 *"사람이 돌린 열쇠를 SW 가 무른다"* 는
    /// 뜻이 되고, 그 문법이 있었던 것이 옛 판의 결함이었다.
    pub fn set_mode(&mut self, mode: RobotModeState) {
        if self.mode == mode {
            return;
        }
        let from = self.mode;
        self.mode = mode;
        self.pending_events
            .push(RuntimeEvent::ModeChanged { from, to: mode });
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
        if !self.can_dispatch() {
            return Err(RobotError::NotDispatchable {
                mode: self.mode,
                fault: self.fault,
                run: self.run,
            });
        }
        if waypoints.is_empty() {
            return Err(RobotError::NoWaypoints);
        }
        // Reset shaper to avoid stale velocity/accel from a prior navigation.
        self.shaper.stop();
        self.path_follower.set_waypoints(waypoints);
        self.current_task_id = Some(task.task_id);
        self.transition(RobotRunState::Navigating)
    }

    /// Trigger emergency stop from any state.
    pub fn emergency_stop(&mut self) {
        self.safety.activate_estop();
        self.current_velocity = VelocityCommand::ZERO;
        self.shaper.stop();
        self.path_follower.clear();
        let _task_id = self.current_task_id.take();
        // **비상정지는 실행 축의 값이 아니다.** 이상 축이 그것을 들고, 실행 축은
        // "아무것도 안 하고 있다"로 내려온다 — 두 사실이 서로를 덮지 않는다.
        self.set_fault(RobotFaultState::EmergencyStop);
        if self.run.is_active() {
            let _ = self.transition(RobotRunState::Idle);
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
        // 푸는 것은 **이상 축**이다. 실행 축은 이미 `Idle` 이므로 건드릴 것이 없다 —
        // 옛 판이 `EmergencyStop → Idle` 을 전이로 적었던 것은 두 축이 한 칸에
        // 접혀 있었기 때문이다.
        self.set_fault(RobotFaultState::None);
        Ok(())
    }

    /// Cancel current task and return to Idle.
    pub fn cancel_task(&mut self) {
        self.path_follower.clear();
        self.current_velocity = VelocityCommand::ZERO;
        self.shaper.stop();
        self.current_task_id = None;
        if self.run.is_active() {
            let _ = self.transition(RobotRunState::Idle);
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
                && self.fault != RobotFaultState::EmergencyStop
            {
                self.current_velocity = VelocityCommand::ZERO;
                self.set_fault(RobotFaultState::EmergencyStop);
                if self.run.is_active() {
                    let _ = self.transition(RobotRunState::Idle);
                }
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
        match self.run {
            RobotRunState::Navigating => {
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
                    let _ = self.transition(RobotRunState::Idle);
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

    fn transition(&mut self, target: RobotRunState) -> Result<(), RobotError> {
        let new_state = self.run.transition_to(target)?;
        let from = self.run;
        self.run = new_state;
        self.pending_events.push(RuntimeEvent::StateChanged {
            from,
            to: new_state,
        });
        Ok(())
    }

    /// 이상 축을 옮긴다. 실행 축과 달리 **전이표가 없다** — 이상은 어디서든 생기고
    /// 어디서든 풀린다(그 「어디서든」이 애초에 이 축을 가른 근거다).
    fn set_fault(&mut self, fault: RobotFaultState) {
        if self.fault == fault {
            return;
        }
        let from = self.fault;
        self.fault = fault;
        self.pending_events
            .push(RuntimeEvent::FaultChanged { from, to: fault });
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
        assert_eq!(rt.run_state(), RobotRunState::Initializing);
    }

    #[test]
    fn initialize_transitions_to_idle() {
        let rt = make_runtime();
        assert_eq!(rt.run_state(), RobotRunState::Idle);
    }

    #[test]
    fn start_navigation() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        let wps = vec![Waypoint::new(5.0, 0.0)];
        rt.start_navigation(&task, wps).unwrap();
        assert_eq!(rt.run_state(), RobotRunState::Navigating);
    }

    // ── TASK-168 ③ — 수동 조작이 판정에 도달한다 ────────────────────

    /// ⚠ **재현 테스트.** 고치기 전에는 이것이 실패한다 — 조이스틱이 잡고 있어도
    /// 로봇은 자기가 한가하다고 답했고, 관제가 그 로봇에 일을 줄 수 있었다.
    #[test]
    fn a_robot_under_manual_control_does_not_accept_work() {
        let mut rt = make_runtime();
        assert!(rt.can_dispatch(), "자동·정상·한가 — 받을 수 있어야 한다");

        rt.set_teleop_engaged(true);

        assert_eq!(rt.mode(), RobotModeState::Manual);
        assert!(
            !rt.can_dispatch(),
            "사람이 몰고 있는 로봇은 일을 받으면 안 된다"
        );

        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        let err = rt
            .start_navigation(&task, vec![Waypoint::new(5.0, 0.0)])
            .expect_err("수동 로봇에 주행이 붙으면 안 된다");
        assert!(
            err.to_string().contains("operating mode (Manual)"),
            "사유가 축을 말해야 한다: {err}"
        );
    }

    /// 놓으면 **직전 모드**로 돌아간다 — 실행 축은 그대로다(모드는 다른 축이다).
    #[test]
    fn releasing_the_deadman_restores_the_previous_mode() {
        let mut rt = make_runtime();
        rt.set_teleop_engaged(true);
        rt.set_teleop_engaged(false);
        assert_eq!(rt.mode(), RobotModeState::Automatic);
        assert!(rt.can_dispatch());
        assert_eq!(rt.run_state(), RobotRunState::Idle, "실행 축은 안 흔들린다");
    }

    /// ⚠ **음성 대조** — 정비 중인 로봇에서 조이스틱을 잡았다 놓으면 **자동으로
    /// 바뀌면 안 된다.** 놓을 때 `Automatic` 으로 되돌리는 구현이면 여기서 걸린다
    /// (IEC 60204-1 §9.2.3.5 — 소프트웨어가 모드를 고르지 않는다).
    #[test]
    fn a_teleop_grab_does_not_wipe_a_maintenance_key() {
        let mut rt = make_runtime();
        rt.set_mode(RobotModeState::Maintenance);

        rt.set_teleop_engaged(true);
        assert_eq!(rt.mode(), RobotModeState::Manual);

        rt.set_teleop_engaged(false);
        assert_eq!(
            rt.mode(),
            RobotModeState::Maintenance,
            "정비 중인 기계가 조이스틱 한 번에 자동이 되면 안 된다"
        );
        assert!(!rt.can_dispatch());
    }

    /// 같은 값을 다시 쓰면 이벤트를 안 낸다 — 잡은 채로 도는 매 틱마다
    /// `ModeChanged` 가 나오면 그 채널이 의미를 잃는다.
    #[test]
    fn holding_the_deadman_does_not_emit_an_event_every_tick() {
        let mut rt = make_runtime();
        rt.drain_events();

        rt.set_teleop_engaged(true);
        let first = rt.drain_events();
        assert_eq!(
            first
                .iter()
                .filter(|e| matches!(e, RuntimeEvent::ModeChanged { .. }))
                .count(),
            1
        );

        for _ in 0..5 {
            rt.set_teleop_engaged(true);
        }
        assert!(
            rt.drain_events()
                .iter()
                .all(|e| !matches!(e, RuntimeEvent::ModeChanged { .. })),
            "잡은 채 유지하는 것은 변화가 아니다"
        );
    }

    /// 비상정지는 **이상 축**이 든다. 실행 축은 "아무것도 안 한다"로 내려오고,
    /// 두 사실이 서로를 덮지 않는다.
    #[test]
    fn an_estop_lands_on_the_fault_axis_not_the_run_axis() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(5.0, 0.0)])
            .unwrap();

        rt.emergency_stop();

        assert_eq!(rt.fault(), RobotFaultState::EmergencyStop);
        assert_eq!(rt.run_state(), RobotRunState::Idle);
        assert_eq!(rt.mode(), RobotModeState::Automatic, "모드는 안 흔들린다");
        assert!(!rt.can_dispatch(), "이상이 있으면 일을 안 받는다");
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
        assert_eq!(rt.run_state(), RobotRunState::Navigating);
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
        assert_eq!(rt.run_state(), RobotRunState::Idle);
    }

    #[test]
    fn emergency_stop_from_navigating() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(10.0, 0.0)])
            .unwrap();
        rt.tick(100);

        rt.emergency_stop();
        assert_eq!(rt.fault(), RobotFaultState::EmergencyStop);
        assert!(rt.current_velocity().is_stopped());
    }

    #[test]
    fn clear_estop_returns_to_idle() {
        let mut rt = make_runtime();
        rt.emergency_stop();
        rt.clear_emergency_stop().unwrap();
        assert_eq!(rt.run_state(), RobotRunState::Idle);
    }

    #[test]
    fn clear_estop_rejected_when_battery_critical() {
        let mut rt = make_runtime();
        rt.emergency_stop();
        rt.battery = 0.01; // below emergency threshold (0.03)
        let result = rt.clear_emergency_stop();
        assert!(result.is_err(), "should reject: battery still critical");
        assert_eq!(rt.fault(), RobotFaultState::EmergencyStop);
    }

    #[test]
    fn cancel_task_returns_to_idle() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(10.0, 0.0)])
            .unwrap();
        rt.tick(100);

        rt.cancel_task();
        assert_eq!(rt.run_state(), RobotRunState::Idle);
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
        assert_eq!(rt.fault(), RobotFaultState::EmergencyStop);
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
        assert_eq!(rt.run_state(), RobotRunState::Navigating);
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
        assert_eq!(rt.run_state(), RobotRunState::Navigating);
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
        assert_eq!(rt.fault(), RobotFaultState::EmergencyStop);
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
