use std::sync::{Mutex, mpsc};

use probe_fleet_interface::error::AdapterError;
use probe_fleet_interface::state::{
    RobotFaultState, RobotRunState, RobotStateUpdated, RobotTaskEvent,
};
use probe_fleet_interface::types::{AdapterAck, Capabilities, Interrupt, TaskSpec};
use probe_fleet_interface::{FleetInterfacePort, ReleaseAnswer, ReleaseReceipt};
use uuid::Uuid;

use crate::stub_robot::{SimEvent, StubRobot, StubRobotConfig};

/// Configuration for creating a [`StubAdapter`].
#[derive(Debug, Clone)]
pub struct StubAdapterConfig {
    pub robot_id: Uuid,
    pub capabilities: Capabilities,
    pub initial_x: f64,
    pub initial_y: f64,
    pub initial_theta: f64,
    /// Maximum linear velocity in m/s. Default: 1.5.
    pub max_velocity: f64,
    /// Battery drain per millisecond. Default: 0.000001.
    pub battery_drain_per_ms: f64,
    /// Battery gain per millisecond while executing a `"charge"` task.
    /// Default: 0.0002 (≈0.6 `SoC` in 3 s).
    pub charge_rate_per_ms: f64,
    /// Initial battery level (0.0 – 1.0). Default: 1.0.
    pub initial_battery: f64,
    /// Seed for deterministic RNG.
    pub seed: u64,
    /// Whether the robot tells a finished task only in the completed list of
    /// its state reports, as a robot on the conduit does, instead of with a
    /// `TaskCompleted` event. Default: false.
    pub completions_in_state: bool,
    /// Tasks the robot already lists as completed when it starts: work it
    /// finished while the fleet was down. Reported only with
    /// [`completions_in_state`](Self::completions_in_state).
    pub completed_tasks: Vec<Uuid>,
}

impl StubAdapterConfig {
    #[must_use]
    pub fn new(robot_id: Uuid, capabilities: Capabilities, seed: u64) -> Self {
        Self {
            robot_id,
            capabilities,
            initial_x: 0.0,
            initial_y: 0.0,
            initial_theta: 0.0,
            max_velocity: 1.5,
            battery_drain_per_ms: 0.000_001,
            charge_rate_per_ms: 0.000_2,
            initial_battery: 1.0,
            seed,
            completions_in_state: false,
            completed_tasks: Vec::new(),
        }
    }

    /// Report finished tasks only in the state's completed list, starting from
    /// `already` (work done while the fleet was down), as a robot on the
    /// conduit does.
    #[must_use]
    pub fn with_completions_in_state(mut self, already: Vec<Uuid>) -> Self {
        self.completions_in_state = true;
        self.completed_tasks = already;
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
    pub fn with_max_velocity(mut self, v: f64) -> Self {
        self.max_velocity = v;
        self
    }

    /// Set the initial battery level (0.0 – 1.0) — e.g. to start a robot low
    /// enough to trigger the fleet's charge policy.
    #[must_use]
    pub fn with_initial_battery(mut self, battery: f64) -> Self {
        self.initial_battery = battery;
        self
    }

    /// Set the battery gain per millisecond while charging.
    #[must_use]
    pub fn with_charge_rate(mut self, charge_rate_per_ms: f64) -> Self {
        self.charge_rate_per_ms = charge_rate_per_ms;
        self
    }
}

/// In-process simulation adapter implementing [`FleetInterfacePort`].
///
/// Call [`tick`](Self::tick) to advance the virtual robot's internal clock.
/// State updates and task events are pushed through mpsc channels
/// returned by [`subscribe_state`](FleetInterfacePort::subscribe_state) and
/// [`subscribe_events`](FleetInterfacePort::subscribe_events).
pub struct StubAdapter {
    adapter_id: Uuid,
    robot: StubRobot,
    state_tx: mpsc::Sender<RobotStateUpdated>,
    state_rx: Mutex<Option<mpsc::Receiver<RobotStateUpdated>>>,
    event_tx: mpsc::Sender<RobotTaskEvent>,
    event_rx: Mutex<Option<mpsc::Receiver<RobotTaskEvent>>>,
    /// `Some` with the robot's completed list when it reports finished tasks
    /// in its state rather than by event.
    completed_in_state: Option<Vec<Uuid>>,
}

impl std::fmt::Debug for StubAdapter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StubAdapter")
            .field("adapter_id", &self.adapter_id)
            .field("robot_id", &self.robot.robot_id)
            .field("run_state", &self.robot.run_state)
            .field("fault", &self.robot.fault)
            .finish_non_exhaustive()
    }
}

impl StubAdapter {
    /// Create a new simulation adapter from config.
    #[must_use]
    pub fn new(config: StubAdapterConfig) -> Self {
        let (state_tx, state_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();

        let robot = StubRobot::new(StubRobotConfig {
            robot_id: config.robot_id,
            capabilities: config.capabilities,
            x: config.initial_x,
            y: config.initial_y,
            theta: config.initial_theta,
            max_velocity: config.max_velocity,
            battery_drain_per_ms: config.battery_drain_per_ms,
            charge_rate_per_ms: config.charge_rate_per_ms,
            initial_battery: config.initial_battery,
            seed: config.seed,
        });

        Self {
            adapter_id: Uuid::new_v4(),
            robot,
            state_tx,
            state_rx: Mutex::new(Some(state_rx)),
            event_tx,
            event_rx: Mutex::new(Some(event_rx)),
            completed_in_state: config
                .completions_in_state
                .then_some(config.completed_tasks),
        }
    }

    /// Advance the virtual robot by `delta_ms` milliseconds.
    ///
    /// This drives internal state transitions and pushes state/event
    /// updates through the subscribed channels.
    pub fn tick(&mut self, delta_ms: u64) {
        self.robot.tick(delta_ms);
        self.flush_events();
    }

    /// What the virtual robot is doing right now.
    ///
    /// There is no `mode()` accessor: a simulated robot has no physical key, so
    /// its operating mode is always
    /// [`Automatic`](probe_fleet_interface::RobotModeState::Automatic).
    #[must_use]
    pub fn run_state(&self) -> RobotRunState {
        self.robot.run_state
    }

    /// Abnormality the virtual robot reports, if any.
    #[must_use]
    pub fn fault(&self) -> RobotFaultState {
        self.robot.fault
    }

    /// Current x position.
    #[must_use]
    pub fn x(&self) -> f64 {
        self.robot.x
    }

    /// Current y position.
    #[must_use]
    pub fn y(&self) -> f64 {
        self.robot.y
    }

    /// Current battery level (0.0 – 1.0).
    #[must_use]
    pub fn battery(&self) -> f64 {
        self.robot.battery
    }

    // ── Private ─────────────────────────────────────────────────────

    fn flush_events(&mut self) {
        for event in self.robot.drain_events() {
            match event {
                SimEvent::StateUpdated => {
                    let mut state = RobotStateUpdated::new(
                        self.robot.robot_id,
                        self.robot.x,
                        self.robot.y,
                        self.robot.theta,
                        self.robot.run_state,
                    );
                    // `new()` fills in an automatic robot with no fault, which holds for a
                    // simulated one until it is emergency-stopped; the live fault and hold flag
                    // are copied over it.
                    state.fault = self.robot.fault;
                    state.paused = self.robot.paused;
                    // Report the live battery + velocity so the Fleet's digital
                    // twin (and the energy policy's low-`SoC` detection) sees the
                    // real values rather than the `new()` defaults.
                    state.velocity = self.robot.velocity;
                    state.set_battery(self.robot.battery);
                    if let Some(completed) = &self.completed_in_state {
                        state.completed_tasks.clone_from(completed);
                    }
                    let _ = self.state_tx.send(state);
                }
                SimEvent::TaskStarted { task_id } => {
                    let _ = self.event_tx.send(RobotTaskEvent::TaskStarted {
                        robot_id: self.robot.robot_id,
                        task_id,
                    });
                }
                SimEvent::TaskProgress { task_id, progress } => {
                    let _ = self.event_tx.send(RobotTaskEvent::TaskProgress {
                        robot_id: self.robot.robot_id,
                        task_id,
                        progress,
                        message: None,
                    });
                }
                SimEvent::TaskCompleted { task_id } => {
                    if let Some(completed) = &mut self.completed_in_state {
                        completed.push(task_id);
                    } else {
                        let _ = self.event_tx.send(RobotTaskEvent::TaskCompleted {
                            robot_id: self.robot.robot_id,
                            task_id,
                        });
                    }
                }
                SimEvent::TaskFailed { task_id, error } => {
                    let _ = self.event_tx.send(RobotTaskEvent::TaskFailed {
                        door: None,
                        robot_id: self.robot.robot_id,
                        task_id,
                        error,
                        handshake: None,
                        attempt: 0,
                    });
                }
            }
        }
    }
}

#[expect(
    clippy::expect_used,
    reason = "simulation stub: the receiver handles are taken once and a poisoned lock means a previous taker panicked, which is a test-harness failure, not a runtime condition."
)]
impl FleetInterfacePort for StubAdapter {
    fn adapter_id(&self) -> Uuid {
        self.adapter_id
    }

    fn robot_id(&self) -> Uuid {
        self.robot.robot_id
    }

    fn capabilities(&self) -> &Capabilities {
        &self.robot.capabilities
    }

    fn dispatch(&mut self, task: &TaskSpec) -> Result<AdapterAck, AdapterError> {
        if self.robot.accept_task(task) {
            self.flush_events();
            Ok(AdapterAck::Accepted)
        } else {
            Ok(AdapterAck::Rejected {
                reason: "robot busy or in emergency stop".into(),
            })
        }
    }

    fn interrupt(&mut self, interrupt: &Interrupt) -> Result<AdapterAck, AdapterError> {
        self.robot.handle_interrupt(interrupt);
        self.flush_events();
        Ok(AdapterAck::Accepted)
    }

    fn release_stop(&mut self) -> Result<ReleaseReceipt, AdapterError> {
        self.robot.release_stop();
        self.flush_events();
        Ok(ReleaseReceipt::answered(ReleaseAnswer::Taken))
    }

    fn subscribe_state(&self) -> mpsc::Receiver<RobotStateUpdated> {
        self.state_rx
            .lock()
            .expect("poisoned")
            .take()
            .expect("subscribe_state called twice (exactly-once contract)")
    }

    fn subscribe_events(&self) -> mpsc::Receiver<RobotTaskEvent> {
        self.event_rx
            .lock()
            .expect("poisoned")
            .take()
            .expect("subscribe_events called twice (exactly-once contract)")
    }

    /// Step the in-process virtual robot so the Fleet runtime can drive a
    /// simulated session uniformly with real ones. Delegates to [`tick`](Self::tick).
    fn advance(&mut self, dt_ms: u64) {
        self.tick(dt_ms);
    }
}

#[expect(
    clippy::expect_used,
    reason = "simulation stub: the receiver handles are taken once and a poisoned lock means a previous taker panicked, which is a test-harness failure, not a runtime condition."
)]
impl StubAdapter {
    /// Take the state receiver. Can only be called once.
    ///
    /// # Panics
    ///
    /// Panics if called more than once.
    pub fn take_state_rx(&mut self) -> mpsc::Receiver<RobotStateUpdated> {
        self.state_rx
            .lock()
            .expect("poisoned")
            .take()
            .expect("state receiver already taken")
    }

    /// Take the event receiver. Can only be called once.
    ///
    /// # Panics
    ///
    /// Panics if called more than once.
    pub fn take_event_rx(&mut self) -> mpsc::Receiver<RobotTaskEvent> {
        self.event_rx
            .lock()
            .expect("poisoned")
            .take()
            .expect("event receiver already taken")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_fleet_interface::types::capability;

    fn make_adapter() -> StubAdapter {
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION).add(capability::DOCKING);
        let config = StubAdapterConfig::new(Uuid::new_v4(), caps, 42);
        StubAdapter::new(config)
    }

    fn navigate_task(x: f64, y: f64) -> TaskSpec {
        TaskSpec::new(Uuid::new_v4(), "navigate")
            .with_param("target_x", serde_json::json!(x))
            .with_param("target_y", serde_json::json!(y))
    }

    #[test]
    fn adapter_id_and_robot_id() {
        let adapter = make_adapter();
        assert_ne!(adapter.adapter_id(), adapter.robot_id());
    }

    // These two tests exercise the exactly-once contract's violation check: without
    // them an implementation that hands out a cloned receiver would pass silently.
    #[test]
    #[should_panic(expected = "subscribe_state called twice")]
    fn subscribe_state_twice_panics() {
        let adapter = make_adapter();
        let _first = adapter.subscribe_state();
        let _second = adapter.subscribe_state();
    }

    #[test]
    #[should_panic(expected = "subscribe_events called twice")]
    fn subscribe_events_twice_panics() {
        let adapter = make_adapter();
        let _first = adapter.subscribe_events();
        let _second = adapter.subscribe_events();
    }

    #[test]
    fn capabilities_accessible() {
        let adapter = make_adapter();
        assert!(adapter.capabilities().has(capability::NAVIGATION));
        assert!(adapter.capabilities().has(capability::DOCKING));
        assert!(!adapter.capabilities().has(capability::MANIPULATION));
    }

    #[test]
    fn dispatch_accepted() {
        let mut adapter = make_adapter();
        let task = navigate_task(5.0, 0.0);
        let ack = adapter.dispatch(&task).unwrap();
        assert_eq!(ack, AdapterAck::Accepted);
    }

    #[test]
    fn dispatch_rejected_when_busy() {
        let mut adapter = make_adapter();
        let t1 = navigate_task(5.0, 0.0);
        let t2 = navigate_task(10.0, 0.0);
        adapter.dispatch(&t1).unwrap();
        let ack = adapter.dispatch(&t2).unwrap();
        assert!(!ack.is_accepted());
    }

    #[test]
    fn tick_produces_state_updates() {
        let mut adapter = make_adapter();
        let state_rx = adapter.take_state_rx();

        adapter.tick(100);
        let state = state_rx.try_recv().unwrap();
        assert_eq!(state.robot_id, adapter.robot_id());
    }

    #[test]
    fn dispatch_and_tick_produces_events() {
        let mut adapter = make_adapter();
        let event_rx = adapter.take_event_rx();

        let task = navigate_task(1.5, 0.0);
        adapter.dispatch(&task).unwrap();

        // Dispatch flushes TaskStarted
        let started = event_rx.try_recv().unwrap();
        assert!(matches!(started, RobotTaskEvent::TaskStarted { .. }));

        // Tick until completed (1.5m at 1.5m/s = 1000ms)
        for _ in 0..12 {
            adapter.tick(100);
        }

        // Collect all events
        let mut events = Vec::new();
        while let Ok(e) = event_rx.try_recv() {
            events.push(e);
        }
        let has_completed = events
            .iter()
            .any(|e| matches!(e, RobotTaskEvent::TaskCompleted { .. }));
        assert!(has_completed);
    }

    /// A robot that reports completions in its state lists a finished task
    /// there, after what it already listed, and sends no `TaskCompleted`.
    #[test]
    fn a_robot_reporting_in_state_lists_its_completions_and_sends_no_event() {
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION);
        let earlier = Uuid::new_v4();
        let mut adapter = StubAdapter::new(
            StubAdapterConfig::new(Uuid::new_v4(), caps, 42)
                .with_completions_in_state(vec![earlier]),
        );
        let state_rx = adapter.take_state_rx();
        let event_rx = adapter.take_event_rx();
        let task = navigate_task(1.5, 0.0);
        adapter.dispatch(&task).unwrap();
        for _ in 0..12 {
            adapter.tick(100);
        }
        let last = std::iter::from_fn(|| state_rx.try_recv().ok())
            .last()
            .expect("a state report");
        assert_eq!(last.completed_tasks, [earlier, task.task_id]);
        assert!(
            std::iter::from_fn(|| event_rx.try_recv().ok())
                .all(|e| !matches!(e, RobotTaskEvent::TaskCompleted { .. }))
        );
    }

    // RATIONALE: bit-exact sentinel — paused-state snapshot comparison
    // (`adapter.x() == x_moving` after Pause interrupt). The pause contract
    // guarantees byte-for-byte position freeze; strict equality is the
    // precise invariant under test.
    #[allow(clippy::float_cmp)]
    #[test]
    fn interrupt_pause_resume_via_trait() {
        let mut adapter = make_adapter();
        let task = navigate_task(100.0, 0.0);
        adapter.dispatch(&task).unwrap();
        adapter.tick(200);
        let x_moving = adapter.x();

        let ack = adapter.interrupt(&Interrupt::Pause).unwrap();
        assert!(ack.is_accepted());
        adapter.tick(200);
        assert_eq!(adapter.x(), x_moving, "paused: no movement");

        adapter.interrupt(&Interrupt::Resume).unwrap();
        adapter.tick(200);
        assert!(adapter.x() > x_moving, "resumed: moving again");
    }

    #[test]
    fn interrupt_emergency_stop_via_trait() {
        let mut adapter = make_adapter();
        let event_rx = adapter.take_event_rx();

        let task = navigate_task(100.0, 0.0);
        adapter.dispatch(&task).unwrap();
        adapter.tick(100);

        adapter.interrupt(&Interrupt::EmergencyStop).unwrap();
        assert_eq!(adapter.fault(), RobotFaultState::EmergencyStop);

        // Should have TaskFailed event
        let mut events = Vec::new();
        while let Ok(e) = event_rx.try_recv() {
            events.push(e);
        }
        let has_failed = events.iter().any(
            |e| matches!(e, RobotTaskEvent::TaskFailed { error, .. } if error == "emergency_stop"),
        );
        assert!(has_failed);
    }

    // RATIONALE: bit-exact sentinel — `with_position(5.0, 10.0, 1.57)` literal
    // pass-through into `adapter.x()` / `adapter.y()` with no arithmetic.
    // Strict equality is the builder-assignment invariant.
    #[allow(clippy::float_cmp)]
    #[test]
    fn config_builder() {
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION);
        let config = StubAdapterConfig::new(Uuid::new_v4(), caps, 99)
            .with_position(5.0, 10.0, 1.57)
            .with_max_velocity(2.0);
        let adapter = StubAdapter::new(config);
        assert_eq!(adapter.x(), 5.0);
        assert_eq!(adapter.y(), 10.0);
    }

    #[test]
    fn deterministic_adapter_run() {
        let run = |seed: u64| -> Vec<(f64, f64)> {
            let mut caps = Capabilities::new();
            caps.add(capability::NAVIGATION);
            let config = StubAdapterConfig::new(Uuid::nil(), caps, seed);
            let mut adapter = StubAdapter::new(config);
            let _state_rx = adapter.take_state_rx();
            let _event_rx = adapter.take_event_rx();

            let task = navigate_task(5.0, 5.0);
            adapter.dispatch(&task).unwrap();
            let mut positions = Vec::new();
            for _ in 0..20 {
                adapter.tick(100);
                positions.push((adapter.x(), adapter.y()));
            }
            positions
        };

        let a = run(42);
        let b = run(42);
        assert_eq!(a, b, "same seed must produce identical trajectory");

        let c = run(99);
        // Navigation draws nothing from the RNG, so the path is the same for any
        // seed.
        assert_eq!(a, c, "navigation path is deterministic regardless of seed");
    }
}
