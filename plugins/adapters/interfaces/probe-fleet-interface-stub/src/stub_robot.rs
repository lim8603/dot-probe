use std::collections::VecDeque;

use probe_clock::SeededRng;
use probe_fleet_interface::state::{RobotFaultState, RobotRunState};
use probe_fleet_interface::types::{Capabilities, Interrupt, TaskSpec};
use uuid::Uuid;

/// Configuration for creating a [`StubRobot`].
#[derive(Debug, Clone)]
pub(crate) struct StubRobotConfig {
    pub robot_id: Uuid,
    pub capabilities: Capabilities,
    pub x: f64,
    pub y: f64,
    pub theta: f64,
    pub max_velocity: f64,
    pub battery_drain_per_ms: f64,
    /// Battery gain per millisecond while executing a `"charge"` task.
    pub charge_rate_per_ms: f64,
    /// Initial battery level (0.0 – 1.0).
    pub initial_battery: f64,
    pub seed: u64,
}

/// Internal virtual robot state machine and movement simulation.
///
/// Advances deterministically via [`tick`](Self::tick). The caller
/// (typically [`StubAdapter`](crate::StubAdapter)) reads produced events
/// after each tick and pushes them through the mpsc channels.
#[derive(Debug)]
pub struct StubRobot {
    pub(crate) robot_id: Uuid,
    pub(crate) capabilities: Capabilities,
    pub(crate) rng: SeededRng,

    // Position
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) theta: f64,
    pub(crate) velocity: f64,

    // Configuration
    pub(crate) max_velocity: f64,
    pub(crate) battery_drain_per_ms: f64,
    pub(crate) charge_rate_per_ms: f64,

    // Runtime
    pub(crate) battery: f64,
    /// What this robot is doing. **Not its operating mode** — a simulated robot
    /// has no physical key, so it is always automatic.
    pub(crate) run_state: RobotRunState,
    /// Whether the robot is held by an interrupt. A separate axis — the run state
    /// survives the hold, so resuming needs no guess.
    pub(crate) paused: bool,
    /// Reported abnormality — set by an emergency stop and sticky afterwards.
    pub(crate) fault: RobotFaultState,
    pub(crate) current_task: Option<ActiveTask>,
    pub(crate) pending_events: Vec<SimEvent>,
}

/// A task currently being executed by the virtual robot.
#[derive(Debug, Clone)]
pub(crate) struct ActiveTask {
    pub task_id: Uuid,
    pub task_type: String,
    pub target_x: f64,
    pub target_y: f64,
    /// Remaining route waypoints (world coords, final point included) when the
    /// dispatcher attached a `route_points` parameter. Empty = straight-line drive
    /// to `target_x`/`target_y`. Following the chain makes the sim's *travelled*
    /// trail bend through the corridors the fleet planned — a straight-line sim
    /// under a bent plan would paint the console trail through walls the route was
    /// computed to avoid.
    pub waypoints: VecDeque<(f64, f64)>,
    /// How many waypoints the route started with (progress denominator).
    pub waypoints_total: usize,
    pub elapsed_ms: u64,
}

/// Events produced during a tick, consumed by `StubAdapter`.
#[derive(Debug, Clone)]
pub(crate) enum SimEvent {
    StateUpdated,
    TaskStarted { task_id: Uuid },
    TaskProgress { task_id: Uuid, progress: f64 },
    TaskCompleted { task_id: Uuid },
    TaskFailed { task_id: Uuid, error: String },
}

impl StubRobot {
    #[must_use]
    pub(crate) fn new(config: StubRobotConfig) -> Self {
        Self {
            robot_id: config.robot_id,
            capabilities: config.capabilities,
            rng: SeededRng::new(config.seed),
            x: config.x,
            y: config.y,
            theta: config.theta,
            velocity: 0.0,
            max_velocity: config.max_velocity,
            battery_drain_per_ms: config.battery_drain_per_ms,
            charge_rate_per_ms: config.charge_rate_per_ms,
            battery: config.initial_battery.clamp(0.0, 1.0),
            run_state: RobotRunState::Idle,
            paused: false,
            fault: RobotFaultState::None,
            current_task: None,
            pending_events: Vec::new(),
        }
    }

    /// Accept a dispatched task. Returns `false` when the robot already has a task
    /// or reports a fault.
    pub fn accept_task(&mut self, task: &TaskSpec) -> bool {
        // Refuse unless the robot is normal — a task in hand or any reported fault
        // closes the door. Stated positively so a new fault variant does not need to
        // be remembered here.
        if self.current_task.is_some() || !self.fault.is_clear() {
            return false;
        }

        let waypoints = Self::parse_route_points(task);
        // A routed task's destination is the route's last point; without a route
        // the `target_x`/`target_y` parameters give a straight-line path.
        let (target_x, target_y) = waypoints
            .back()
            .copied()
            .unwrap_or_else(|| self.parse_target(task));

        self.current_task = Some(ActiveTask {
            task_id: task.task_id,
            task_type: task.task_type.clone(),
            target_x,
            target_y,
            waypoints_total: waypoints.len(),
            waypoints,
            elapsed_ms: 0,
        });
        self.run_state = if task.task_type == "navigate" {
            RobotRunState::Navigating
        } else {
            RobotRunState::Working
        };
        self.pending_events.push(SimEvent::TaskStarted {
            task_id: task.task_id,
        });
        true
    }

    /// Lets go of an emergency stop and stands held until a resume.
    pub fn release_stop(&mut self) {
        self.fault = RobotFaultState::None;
        self.paused = true;
    }

    /// Handle an interrupt command.
    pub fn handle_interrupt(&mut self, interrupt: &Interrupt) {
        match interrupt {
            Interrupt::Pause => {
                if self.run_state == RobotRunState::Navigating
                    || self.run_state == RobotRunState::Working
                {
                    self.velocity = 0.0;
                    // The run state is **kept** and the hold is a flag, so resuming needs no
                    // guess about what it was doing.
                    self.paused = true;
                }
            }
            Interrupt::Resume => {
                // No task-type lookup: the run state was never overwritten.
                self.paused = false;
            }
            Interrupt::EmergencyStop => {
                self.velocity = 0.0;
                // An emergency stop is a fault, not a mode and not a run state. The robot
                // stops doing anything and says why.
                self.fault = RobotFaultState::EmergencyStop;
                self.run_state = RobotRunState::Idle;
                if let Some(task) = self.current_task.take() {
                    self.pending_events.push(SimEvent::TaskFailed {
                        task_id: task.task_id,
                        error: probe_fleet_interface::EMERGENCY_STOP.into(),
                    });
                }
            }
            Interrupt::CancelTask { task_id } => {
                if let Some(task) = &self.current_task
                    && task.task_id == *task_id
                {
                    let tid = task.task_id;
                    self.current_task = None;
                    self.velocity = 0.0;
                    self.run_state = RobotRunState::Idle;
                    self.pending_events.push(SimEvent::TaskFailed {
                        task_id: tid,
                        error: probe_fleet_interface::CANCELLED.into(),
                    });
                }
            }
            // `Interrupt` is `#[non_exhaustive]` (ADR-019 semver): a sim
            // robot that ignores an unknown interrupt keeps moving — stop
            // instead (fail-safe, same posture as Pause).
            _ => {
                self.velocity = 0.0;
                self.paused = true;
            }
        }
    }

    /// Advance the simulation by `delta_ms` milliseconds.
    ///
    /// Produces events in `pending_events` that the caller should drain.
    // `delta_ms` is a simulation tick interval (typically <= 10^4 ms), far below
    // the 2^52 an `f64` mantissa holds exactly.
    #[allow(clippy::cast_precision_loss)]
    pub fn tick(&mut self, delta_ms: u64) {
        if delta_ms == 0 {
            return;
        }

        // While charging, the battery gains charge; otherwise it drains.
        let charging = self
            .current_task
            .as_ref()
            .is_some_and(|t| t.task_type == "charge");
        if charging {
            self.battery = (self.battery + self.charge_rate_per_ms * delta_ms as f64).min(1.0);
        } else {
            self.battery = (self.battery - self.battery_drain_per_ms * delta_ms as f64).max(0.0);
        }

        // A held robot keeps its run state but does not advance — the hold is a
        // separate axis, so this is one check rather than a state to fall out of.
        if self.paused {
            self.velocity = 0.0;
        } else {
            match self.run_state {
                RobotRunState::Navigating => self.tick_navigate(delta_ms),
                // A `"charge"` task stays parked at the dock and never
                // self-completes: the fleet energy policy stops it (CancelTask)
                // once `SoC` hits target.
                RobotRunState::Working if charging => self.tick_charge(delta_ms),
                RobotRunState::Working => self.tick_work(delta_ms),
                _ => {
                    self.velocity = 0.0;
                }
            }
        }

        self.pending_events.push(SimEvent::StateUpdated);
    }

    /// Drain all pending events produced since the last drain.
    pub(crate) fn drain_events(&mut self) -> Vec<SimEvent> {
        std::mem::take(&mut self.pending_events)
    }

    // ── Private ─────────────────────────────────────────────────────

    // `delta_ms` is a simulation tick interval (typically <= 10^4 ms), far below
    // the 2^52 an `f64` mantissa holds exactly.
    #[allow(clippy::cast_precision_loss)]
    fn tick_navigate(&mut self, delta_ms: u64) {
        let Some(task) = self.current_task.as_mut() else {
            return;
        };

        // Next leg: the front waypoint while a route remains, else the target.
        let (leg_x, leg_y) = task
            .waypoints
            .front()
            .copied()
            .unwrap_or((task.target_x, task.target_y));
        let dx = leg_x - self.x;
        let dy = leg_y - self.y;
        let distance = (dx * dx + dy * dy).sqrt();

        let delta_secs = delta_ms as f64 / 1000.0;
        let step = self.max_velocity * delta_secs;

        if distance <= step {
            self.x = leg_x;
            self.y = leg_y;
            if distance > f64::EPSILON {
                self.theta = dy.atan2(dx);
            }

            // An intermediate waypoint: turn onto the next leg, keep driving.
            if task.waypoints.pop_front().is_some() && !task.waypoints.is_empty() {
                self.velocity = self.max_velocity;
                task.elapsed_ms += delta_ms;
                let done = task.waypoints_total - task.waypoints.len();
                #[allow(clippy::cast_precision_loss)] // waypoint counts are tiny
                let progress = done as f64 / task.waypoints_total as f64;
                self.pending_events.push(SimEvent::TaskProgress {
                    task_id: task.task_id,
                    progress: progress.clamp(0.0, 1.0),
                });
                return;
            }

            // Arrived at the final destination.
            self.velocity = 0.0;
            let task_id = task.task_id;
            self.current_task = None;
            self.run_state = RobotRunState::Idle;
            self.pending_events
                .push(SimEvent::TaskCompleted { task_id });
        } else {
            // Move towards the current leg's end.
            let ratio = step / distance;
            self.x += dx * ratio;
            self.y += dy * ratio;
            self.theta = dy.atan2(dx);
            self.velocity = self.max_velocity;
            task.elapsed_ms += delta_ms;

            // Report progress
            let initial_distance = distance + step;
            let progress = 1.0 - (distance - step) / initial_distance;
            self.pending_events.push(SimEvent::TaskProgress {
                task_id: task.task_id,
                progress: progress.clamp(0.0, 1.0),
            });
        }
    }

    fn tick_work(&mut self, delta_ms: u64) {
        let Some(task) = self.current_task.as_mut() else {
            return;
        };

        task.elapsed_ms += delta_ms;
        self.velocity = 0.0;

        // A work task completes after 3000 ms plus a jitter below 1000 ms. The jitter
        // is drawn again on every tick, so completion lands somewhere between 3000 and
        // 4000 ms of elapsed time.
        let work_duration_ms = 3000 + u64::from(self.rng.next_u32_below(1000));

        if task.elapsed_ms >= work_duration_ms {
            let task_id = task.task_id;
            self.current_task = None;
            self.run_state = RobotRunState::Idle;
            self.pending_events
                .push(SimEvent::TaskCompleted { task_id });
        } else {
            // `elapsed_ms` and `work_duration_ms` stay below the 4000 ms work bound, far
            // below the 2^52 an `f64` mantissa holds exactly.
            #[allow(clippy::cast_precision_loss)]
            let progress = task.elapsed_ms as f64 / work_duration_ms as f64;
            self.pending_events.push(SimEvent::TaskProgress {
                task_id: task.task_id,
                progress: progress.clamp(0.0, 1.0),
            });
        }
    }

    /// A parked charge task: hold position while the battery (raised in
    /// [`tick`](Self::tick)) climbs, reporting `SoC` as progress. It never
    /// self-completes — the fleet ends the cycle with a `CancelTask` interrupt
    /// once it observes the target `SoC` (fleet-driven termination).
    fn tick_charge(&mut self, delta_ms: u64) {
        let battery = self.battery;
        let Some(task) = self.current_task.as_mut() else {
            return;
        };
        task.elapsed_ms += delta_ms;
        self.velocity = 0.0;
        self.pending_events.push(SimEvent::TaskProgress {
            task_id: task.task_id,
            progress: battery.clamp(0.0, 1.0),
        });
    }

    /// The dispatcher-attached route as world coordinates (`route_points`).
    /// Malformed or absent → empty (straight-line behaviour).
    fn parse_route_points(task: &TaskSpec) -> VecDeque<(f64, f64)> {
        let Some(serde_json::Value::Array(points)) = task.parameters.get("route_points") else {
            return VecDeque::new();
        };
        points
            .iter()
            .filter_map(|p| {
                let xy = p.as_array()?;
                Some((xy.first()?.as_f64()?, xy.get(1)?.as_f64()?))
            })
            .collect()
    }

    fn parse_target(&self, task: &TaskSpec) -> (f64, f64) {
        let target_x = task
            .parameters
            .get("target_x")
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(self.x);
        let target_y = task
            .parameters
            .get("target_y")
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(self.y);
        (target_x, target_y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_fleet_interface::types::capability;

    fn make_robot() -> StubRobot {
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION).add(capability::DOCKING);
        StubRobot::new(StubRobotConfig {
            robot_id: Uuid::new_v4(),
            capabilities: caps,
            x: 0.0,
            y: 0.0,
            theta: 0.0,
            max_velocity: 1.0,
            battery_drain_per_ms: 0.000_001,
            charge_rate_per_ms: 0.000_2,
            initial_battery: 1.0,
            seed: 42,
        })
    }

    fn navigate_task(x: f64, y: f64) -> TaskSpec {
        TaskSpec::new(Uuid::new_v4(), "navigate")
            .with_param("target_x", serde_json::json!(x))
            .with_param("target_y", serde_json::json!(y))
    }

    // RATIONALE: bit-exact sentinel — default-init constant (`battery = 1.0`)
    // set by `StubRobot::new` with no arithmetic. Strict equality verifies
    // the default-constant contract.
    #[allow(clippy::float_cmp)]
    #[test]
    fn initial_state() {
        let robot = make_robot();
        assert_eq!(robot.run_state, RobotRunState::Idle);
        assert_eq!(robot.battery, 1.0);
        assert!(robot.current_task.is_none());
    }

    #[test]
    fn accept_task_starts_navigation() {
        let mut robot = make_robot();
        let task = navigate_task(10.0, 0.0);
        assert!(robot.accept_task(&task));
        assert_eq!(robot.run_state, RobotRunState::Navigating);
        assert!(robot.current_task.is_some());
    }

    #[test]
    fn reject_task_when_busy() {
        let mut robot = make_robot();
        let t1 = navigate_task(10.0, 0.0);
        let t2 = navigate_task(20.0, 0.0);
        assert!(robot.accept_task(&t1));
        assert!(!robot.accept_task(&t2));
    }

    #[test]
    fn navigate_to_completion() {
        let mut robot = make_robot();
        let task = navigate_task(1.0, 0.0);
        robot.accept_task(&task);
        robot.drain_events();

        // At 1 m/s, 1 meter takes 1000ms
        for _ in 0..9 {
            robot.tick(100);
        }
        robot.drain_events();
        assert!(robot.current_task.is_some());

        // Final tick to arrive
        robot.tick(200);
        let events = robot.drain_events();
        let has_completed = events
            .iter()
            .any(|e| matches!(e, SimEvent::TaskCompleted { .. }));
        assert!(has_completed);
        assert_eq!(robot.run_state, RobotRunState::Idle);
        assert!(robot.current_task.is_none());
    }

    #[test]
    fn battery_drains_over_time() {
        let mut robot = make_robot();
        robot.tick(1_000_000);
        assert!(robot.battery < 1.0);
    }

    #[test]
    fn charge_task_raises_battery_and_does_not_self_complete() {
        let mut robot = StubRobot::new(StubRobotConfig {
            robot_id: Uuid::new_v4(),
            capabilities: Capabilities::new(),
            x: 0.0,
            y: 0.0,
            theta: 0.0,
            max_velocity: 1.0,
            battery_drain_per_ms: 0.000_001,
            charge_rate_per_ms: 0.001,
            initial_battery: 0.2,
            seed: 1,
        });
        let charge = TaskSpec::new(Uuid::new_v4(), "charge");
        assert!(robot.accept_task(&charge));
        assert_eq!(robot.run_state, RobotRunState::Working);
        let before = robot.battery;

        // Many ticks: battery climbs (toward the 1.0 cap) but the task never
        // self-completes — the fleet ends it with CancelTask.
        for _ in 0..50 {
            robot.tick(100);
        }
        assert!(robot.battery > before, "charging should raise the battery");
        assert!(robot.battery <= 1.0);
        assert!(
            robot.current_task.is_some(),
            "charge task must not self-complete"
        );
        assert_eq!(robot.run_state, RobotRunState::Working);
    }

    // RATIONALE: bit-exact sentinel — paused-state snapshot comparison
    // (`robot.x == x_before` after Pause interrupt). Pause contract freezes
    // position byte-for-byte; strict equality is the precise invariant.
    #[allow(clippy::float_cmp)]
    #[test]
    fn pause_and_resume() {
        let mut robot = make_robot();
        let task = navigate_task(100.0, 0.0);
        robot.accept_task(&task);
        robot.tick(500);
        let x_before = robot.x;

        robot.handle_interrupt(&Interrupt::Pause);
        // The hold is its own axis, so the run state survives it. That is what lets
        // Resume put the robot back without guessing, and it keeps "held mid-drive"
        // distinguishable from "held mid-work".
        assert!(robot.paused);
        assert_eq!(robot.run_state, RobotRunState::Navigating);
        assert!(
            robot.current_task.is_some(),
            "the task is held, not dropped"
        );

        robot.tick(500);
        assert_eq!(robot.x, x_before, "should not move while paused");

        robot.handle_interrupt(&Interrupt::Resume);
        assert_eq!(robot.run_state, RobotRunState::Navigating);
        robot.tick(500);
        assert!(robot.x > x_before, "should move after resume");
    }

    #[test]
    fn emergency_stop_cancels_task() {
        let mut robot = make_robot();
        let task = navigate_task(10.0, 0.0);
        robot.accept_task(&task);
        robot.drain_events();

        robot.handle_interrupt(&Interrupt::EmergencyStop);
        // An emergency stop is a fault, and the robot stops doing anything. Two axes,
        // two assertions.
        assert_eq!(robot.fault, RobotFaultState::EmergencyStop);
        assert_eq!(robot.run_state, RobotRunState::Idle);
        assert!(robot.current_task.is_none());

        let events = robot.drain_events();
        let has_failed = events
            .iter()
            .any(|e| matches!(e, SimEvent::TaskFailed { error, .. } if error == "emergency_stop"));
        assert!(has_failed);
    }

    #[test]
    fn cancel_specific_task() {
        let mut robot = make_robot();
        let task = navigate_task(10.0, 0.0);
        let task_id = task.task_id;
        robot.accept_task(&task);
        robot.drain_events();

        robot.handle_interrupt(&Interrupt::CancelTask { task_id });
        assert_eq!(robot.run_state, RobotRunState::Idle);
        assert!(robot.current_task.is_none());

        let events = robot.drain_events();
        let has_cancelled = events
            .iter()
            .any(|e| matches!(e, SimEvent::TaskFailed { error, .. } if error == "cancelled"));
        assert!(has_cancelled);
    }

    #[test]
    fn cancel_wrong_task_id_is_noop() {
        let mut robot = make_robot();
        let task = navigate_task(10.0, 0.0);
        robot.accept_task(&task);

        robot.handle_interrupt(&Interrupt::CancelTask {
            task_id: Uuid::new_v4(),
        });
        assert!(robot.current_task.is_some(), "should not cancel wrong task");
    }

    #[test]
    fn work_task_completes_after_duration() {
        let mut robot = make_robot();
        let task = TaskSpec::new(Uuid::new_v4(), "dock");
        robot.accept_task(&task);
        assert_eq!(robot.run_state, RobotRunState::Working);
        robot.drain_events();

        for _ in 0..50 {
            robot.tick(100);
        }
        let all_events: Vec<SimEvent> = robot.drain_events();
        let has_completed = all_events
            .iter()
            .any(|e| matches!(e, SimEvent::TaskCompleted { .. }));
        assert!(has_completed);
        assert_eq!(robot.run_state, RobotRunState::Idle);
    }

    #[test]
    fn deterministic_same_seed() {
        let run = |seed: u64| -> Vec<(f64, f64)> {
            let mut caps = Capabilities::new();
            caps.add(capability::NAVIGATION);
            let mut robot = StubRobot::new(StubRobotConfig {
                robot_id: Uuid::nil(),
                capabilities: caps,
                x: 0.0,
                y: 0.0,
                theta: 0.0,
                max_velocity: 1.0,
                battery_drain_per_ms: 0.000_001,
                charge_rate_per_ms: 0.000_2,
                initial_battery: 1.0,
                seed,
            });
            let task = navigate_task(3.0, 4.0);
            robot.accept_task(&task);
            robot.drain_events();
            let mut positions = Vec::new();
            for _ in 0..50 {
                robot.tick(100);
                positions.push((robot.x, robot.y));
                robot.drain_events();
            }
            positions
        };

        let a = run(42);
        let b = run(42);
        assert_eq!(a, b, "same seed must produce identical positions");
    }

    #[test]
    fn theta_points_towards_target() {
        let mut robot = make_robot();
        let task = navigate_task(10.0, 10.0);
        robot.accept_task(&task);
        robot.tick(100);

        let expected_theta = (10.0_f64).atan2(10.0);
        assert!(
            (robot.theta - expected_theta).abs() < 1e-10,
            "theta should point towards target"
        );
    }
}
