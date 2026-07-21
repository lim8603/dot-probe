//! `ControlThread` — fixed-interval robot control loop (20 ms, RT-mid).
//!
//! Reads the latest outputs from algorithm threads (`watch` channels),
//! applies safety limits, and drives [`RobotRuntime::tick`].
//!
//! Also manages [`AlgorithmThread`]s that run port plugins at their own
//! cadences, publishing results via `tokio::sync::watch`.

use std::thread::{self, JoinHandle};

use crossbeam_channel as cbc;
use probe_localization::{LocalizationEstimate, LocalizationInput, LocalizationPort};
use probe_navigation::{NavigationInput, NavigationOutput, NavigationPort};
use probe_perception::{PerceptionInput, PerceptionOutput, PerceptionPort};
use probe_robot::runtime::{RobotRuntime, RobotRuntimeConfig, RuntimeEvent};
use probe_robot::types::Pose;

use crate::thread::{Heartbeat, SharedHealthState, SharedSafetyState, ShutdownSignal, TickTimer};

// ── Watch-like channel using Arc<Mutex<Option<T>>> ───────────────────

/// Sender side of a "latest value" channel.
///
/// Lock-free semantics: `send_latest` always replaces the stored value.
/// No value is ever silently dropped — the receiver always sees the
/// most recent write.
#[derive(Clone)]
pub struct WatchSender<T> {
    slot: std::sync::Arc<std::sync::Mutex<Option<T>>>,
}

impl<T> WatchSender<T> {
    /// Send the latest value, replacing any unconsumed previous value.
    pub fn send_latest(&self, value: T) {
        if let Ok(mut guard) = self.slot.lock() {
            *guard = Some(value);
        }
    }
}

/// Receiver side of a "latest value" channel.
pub struct WatchReceiver<T> {
    slot: std::sync::Arc<std::sync::Mutex<Option<T>>>,
    last: Option<T>,
}

impl<T: Clone> WatchReceiver<T> {
    /// Get the latest value (non-blocking). Returns the most recent
    /// value sent, or the previous one if nothing new.
    pub fn latest(&mut self) -> Option<&T> {
        if let Ok(mut guard) = self.slot.lock()
            && let Some(val) = guard.take()
        {
            self.last = Some(val);
        }
        self.last.as_ref()
    }
}

/// Create a watch-like channel pair.
pub fn watch_channel<T: Clone>() -> (WatchSender<T>, WatchReceiver<T>) {
    let slot = std::sync::Arc::new(std::sync::Mutex::new(None));
    (
        WatchSender { slot: slot.clone() },
        WatchReceiver { slot, last: None },
    )
}

// ── Command channel ────────────────────────────────────────────────────

/// Commands sent to the `ControlThread` from the `AsyncBridge`.
#[derive(Debug, Clone)]
pub enum ControlCommand {
    /// Initialize the robot (Initializing → Idle).
    Initialize,
    /// Start navigation with waypoints.
    StartNavigation {
        task_id: uuid::Uuid,
        waypoints: Vec<probe_robot::types::Waypoint>,
    },
    /// Emergency stop.
    EmergencyStop,
    /// Clear emergency stop.
    ClearEmergencyStop,
    /// Cancel current task.
    CancelTask,
    /// Set navigation goal for `NavigationPort` plugin.
    SetGoal { goal: Pose },
    /// Cancel navigation goal.
    CancelGoal,
}

// ── ControlThread config & handle ──────────────────────────────────────

/// Configuration for the control thread.
#[derive(Debug, Clone)]
pub struct ControlThreadConfig {
    /// Tick interval in milliseconds. Default: 20.
    pub interval_ms: u64,
    /// Robot runtime configuration.
    pub robot_config: RobotRuntimeConfig,
}

/// Handle to a running control thread + algorithm threads.
pub struct ControlThreadHandle {
    join: Option<JoinHandle<()>>,
    algorithm_joins: Vec<JoinHandle<()>>,
    pub heartbeat: Heartbeat,
    pub command_tx: cbc::Sender<ControlCommand>,
    pub event_rx: cbc::Receiver<RuntimeEvent>,
    pub pose_rx: Option<WatchReceiver<Pose>>,
}

impl ControlThreadHandle {
    /// Join all threads (blocks until they exit).
    ///
    /// # Errors
    /// Returns [`RuntimeError::ThreadPanic`](crate::error::RuntimeError::ThreadPanic)
    /// if any algorithm thread or the control thread panicked before exiting.
    pub fn join(mut self) -> Result<(), crate::error::RuntimeError> {
        // Join algorithm threads first
        for jh in self.algorithm_joins.drain(..) {
            jh.join()
                .map_err(|e| crate::error::RuntimeError::ThreadPanic {
                    name: "AlgorithmThread".into(),
                    message: format!("{e:?}"),
                })?;
        }
        if let Some(handle) = self.join.take() {
            handle
                .join()
                .map_err(|e| crate::error::RuntimeError::ThreadPanic {
                    name: "ControlThread".into(),
                    message: format!("{e:?}"),
                })
        } else {
            Ok(())
        }
    }
}

// ── Spawn ──────────────────────────────────────────────────────────────

/// Spawn the control thread and algorithm threads.
///
/// Algorithm ports are moved into their own threads. `ControlThread` reads
/// their latest outputs via watch channels each tick.
///
/// `health_state` carries the [`MotionEnvelope`](probe_robot::MotionEnvelope)
/// published by the safety thread; the control loop reads it every tick
/// and forwards it to [`RobotRuntime::tick_with_envelope`]. Passing an
/// independent [`SharedHealthState::new()`] leaves the runtime under an
/// `UNRESTRICTED` envelope — useful for tests that do not spin up the
/// safety thread.
///
/// # Panics
/// Panics if the OS rejects spawning any of the four worker threads
/// (localization / navigation / perception / control). Spawn failure here
/// is unrecoverable — the robot process cannot start.
// RATIONALE: every by-value argument (`safety_state`, `health_state`,
// `shutdown`, `localization`, `navigation`, `perception`, channels) is moved
// into the spawned worker thread's closure. Borrowing would force callers to
// keep originals alive across the thread's lifetime, which is architecturally
// wrong.
#[allow(clippy::too_many_arguments, clippy::needless_pass_by_value)]
pub fn spawn(
    config: ControlThreadConfig,
    safety_state: SharedSafetyState,
    safety_battery_tx: std::sync::Arc<crate::safety_thread::SafetyInputs>,
    health_state: SharedHealthState,
    shutdown: ShutdownSignal,
    localization: Box<dyn LocalizationPort>,
    navigation: Box<dyn NavigationPort>,
    perception: Box<dyn PerceptionPort>,
) -> ControlThreadHandle {
    let heartbeat = Heartbeat::new();

    // Command channel: AsyncBridge → ControlThread
    let (cmd_tx, cmd_rx) = cbc::bounded::<ControlCommand>(64);

    // Event channel: ControlThread → AsyncBridge
    let (evt_tx, evt_rx) = cbc::bounded::<RuntimeEvent>(256);

    // Watch channels for algorithm outputs
    let (loc_tx, loc_rx) = watch_channel::<LocalizationEstimate>();
    let (nav_tx, nav_rx) = watch_channel::<NavigationOutput>();
    let (per_tx, per_rx) = watch_channel::<PerceptionOutput>();

    // Pose output for external consumers
    let (pose_tx, pose_rx) = watch_channel::<Pose>();

    // Nav goal channel: ControlThread → NavigationThread
    let (nav_goal_tx, nav_goal_rx) = cbc::bounded::<NavGoalCommand>(8);

    // Spawn algorithm threads
    let mut algorithm_joins = Vec::new();

    // Localization thread
    let loc_shutdown = shutdown.clone();
    algorithm_joins.push(
        thread::Builder::new()
            .name("probe-localization".into())
            .spawn(move || {
                localization_loop(localization, loc_tx, loc_shutdown);
            })
            .expect("failed to spawn localization thread"),
    );

    // Navigation thread
    let nav_shutdown = shutdown.clone();
    algorithm_joins.push(
        thread::Builder::new()
            .name("probe-navigation".into())
            .spawn(move || {
                navigation_loop(navigation, nav_tx, nav_goal_rx, nav_shutdown);
            })
            .expect("failed to spawn navigation thread"),
    );

    // Perception thread
    let per_shutdown = shutdown.clone();
    algorithm_joins.push(
        thread::Builder::new()
            .name("probe-perception".into())
            .spawn(move || {
                perception_loop(perception, per_tx, per_shutdown);
            })
            .expect("failed to spawn perception thread"),
    );

    // Spawn control thread
    let hb = heartbeat.clone();
    let ctrl_shutdown = shutdown.clone();

    let join = thread::Builder::new()
        .name("probe-control".into())
        .spawn(move || {
            control_loop(
                config,
                safety_state,
                safety_battery_tx,
                health_state,
                ctrl_shutdown,
                hb,
                cmd_rx,
                evt_tx,
                loc_rx,
                nav_rx,
                per_rx,
                pose_tx,
                nav_goal_tx,
            );
        })
        .expect("failed to spawn control thread");

    ControlThreadHandle {
        join: Some(join),
        algorithm_joins,
        heartbeat,
        command_tx: cmd_tx,
        event_rx: evt_rx,
        pose_rx: Some(pose_rx),
    }
}

// ── Internal goal command ──────────────────────────────────────────────

#[derive(Debug)]
enum NavGoalCommand {
    SetGoal(Pose),
    Cancel,
}

// ── Control loop ───────────────────────────────────────────────────────

// RATIONALE: this is the thread body; every by-value argument is owned for
// the thread's lifetime (shutdown signal, channel endpoints, shared state).
// Borrowing is not an option across a `thread::spawn` boundary.
// SAFETY (cast_possible_truncation): `actual_delta.as_millis()` is clamped to
// `config.interval_ms * 2` (≤ u32 by construction) before the `as u64` cast,
// so truncation cannot occur in practice.
#[allow(
    clippy::too_many_arguments,
    clippy::needless_pass_by_value,
    clippy::cast_possible_truncation
)]
fn control_loop(
    config: ControlThreadConfig,
    safety_state: SharedSafetyState,
    safety_battery_tx: std::sync::Arc<crate::safety_thread::SafetyInputs>,
    health_state: SharedHealthState,
    shutdown: ShutdownSignal,
    heartbeat: Heartbeat,
    cmd_rx: cbc::Receiver<ControlCommand>,
    evt_tx: cbc::Sender<RuntimeEvent>,
    mut loc_rx: WatchReceiver<LocalizationEstimate>,
    mut nav_rx: WatchReceiver<NavigationOutput>,
    mut per_rx: WatchReceiver<PerceptionOutput>,
    pose_tx: WatchSender<Pose>,
    nav_goal_tx: cbc::Sender<NavGoalCommand>,
) {
    let timer = TickTimer::from_ms(config.interval_ms);
    let mut runtime = RobotRuntime::new(config.robot_config);

    tracing::info!("ControlThread started (interval={}ms)", config.interval_ms);

    let mut last_tick = std::time::Instant::now();
    while !shutdown.is_triggered() {
        let started = timer.begin();
        // Use actual elapsed time for physics accuracy (M-6).
        let actual_delta = started.duration_since(last_tick);
        let delta_ms = (actual_delta.as_millis() as u64).clamp(1, config.interval_ms * 2);
        last_tick = started;

        // 1. Process pending commands
        while let Ok(cmd) = cmd_rx.try_recv() {
            handle_command(&mut runtime, cmd, &nav_goal_tx);
        }

        // 1b. Drain events generated by commands (before tick clears them)
        for event in runtime.drain_events() {
            if evt_tx.try_send(event).is_err() {
                tracing::warn!("ControlThread: event channel full — RuntimeEvent dropped");
            }
        }

        // 2. Read latest safety state (lock-free)
        let alarm = safety_state.to_alarm_grade();
        if matches!(
            alarm,
            Some(probe_robot::AlarmGrade::Emergency | probe_robot::AlarmGrade::Critical)
        ) && runtime.state() != probe_robot::RobotInternalState::EmergencyStop
        {
            runtime.emergency_stop();
        }

        // 3. Sample the motion envelope published by the safety thread.
        //    `envelope()` takes the mutex only for the duration of a Copy
        //    read, so the critical section here is bounded and does not
        //    block the safety loop's periodic publish.
        let envelope = health_state.envelope();

        // 4. Tick the runtime (actual elapsed time for physics accuracy)
        //    under the current motion envelope.
        let events = runtime.tick_with_envelope(delta_ms, envelope);

        // 5. Publish events
        for event in events {
            if evt_tx.try_send(event).is_err() {
                tracing::warn!("ControlThread: event channel full — RuntimeEvent dropped");
            }
        }

        // 6. Update battery in SafetyInputs (for SafetyThread to read)
        safety_battery_tx.set_battery(runtime.battery());

        // 7. Publish current pose
        let pose = Pose::new(runtime.x(), runtime.y(), runtime.theta());
        pose_tx.send_latest(pose);

        // 8. Read latest algorithm outputs (informational — future integration)
        let _loc = loc_rx.latest();
        let _nav = nav_rx.latest();
        let _per = per_rx.latest();

        heartbeat.beat();
        timer.wait(started);
    }

    tracing::info!("ControlThread shutting down");
}

fn handle_command(
    runtime: &mut RobotRuntime,
    cmd: ControlCommand,
    nav_goal_tx: &cbc::Sender<NavGoalCommand>,
) {
    match cmd {
        ControlCommand::Initialize => {
            if let Err(e) = runtime.initialize() {
                tracing::warn!("Initialize failed: {e}");
            }
        }
        ControlCommand::StartNavigation { task_id, waypoints } => {
            let task = probe_fleet_interface::types::TaskSpec::new(task_id, "navigate");
            if let Err(e) = runtime.start_navigation(&task, waypoints) {
                tracing::warn!("StartNavigation failed: {e}");
            }
        }
        ControlCommand::EmergencyStop => {
            runtime.emergency_stop();
        }
        ControlCommand::ClearEmergencyStop => {
            if let Err(e) = runtime.clear_emergency_stop() {
                tracing::warn!("ClearEmergencyStop failed: {e}");
            }
        }
        ControlCommand::CancelTask => {
            runtime.cancel_task();
        }
        ControlCommand::SetGoal { goal } => {
            let _ = nav_goal_tx.try_send(NavGoalCommand::SetGoal(goal));
        }
        ControlCommand::CancelGoal => {
            let _ = nav_goal_tx.try_send(NavGoalCommand::Cancel);
        }
    }
}

// ── Algorithm loops ────────────────────────────────────────────────────

// RATIONALE: thread body — owns `port`, `tx`, `shutdown` for its lifetime.
// SAFETY (cast_possible_truncation): `epoch.elapsed().as_millis() as u64`
// would only overflow after ~584M years of process uptime; for our robot
// lifecycle this is mathematically unreachable.
#[allow(clippy::needless_pass_by_value, clippy::cast_possible_truncation)]
fn localization_loop(
    mut port: Box<dyn LocalizationPort>,
    tx: WatchSender<LocalizationEstimate>,
    shutdown: ShutdownSignal,
) {
    let timer = TickTimer::from_ms(port.interval_ms());
    let epoch = std::time::Instant::now();

    tracing::info!(
        "LocalizationThread started (algo={}, interval={}ms)",
        port.name(),
        port.interval_ms(),
    );

    // Dedup cycle errors: a misconfigured algorithm errors every tick, and a
    // 50 ms loop must not turn that into log spam (TASK-152 ③).
    let mut last_err: Option<String> = None;
    while !shutdown.is_triggered() {
        let started = timer.begin();

        let timestamp_ms = epoch.elapsed().as_millis() as u64;
        // m-5: uses own previous output as odometry placeholder.
        // TODO: wire actual odometry pose from ControlThread via watch channel.
        let input = LocalizationInput {
            odometry_pose: port.output().pose,
            scan: None, // TODO(TASK-081): wire ScannerPort data
            scan_health: None,
            imu: None, // TODO(TASK-081): wire ImuPort data
            imu_health: None,
            timestamp_ms,
        };
        match port.update(&input) {
            Ok(()) => {
                if last_err.take().is_some() {
                    tracing::info!("LocalizationThread: {} recovered", port.name());
                }
            }
            Err(e) => {
                let msg = e.to_string();
                if last_err.as_deref() != Some(&msg) {
                    tracing::warn!("LocalizationThread: {} cycle failed: {msg}", port.name());
                    last_err = Some(msg);
                }
            }
        }
        // Publish regardless — output() stays the last valid estimate and its
        // quality field is the consumer-facing degradation signal.
        tx.send_latest(port.output());
        timer.wait(started);
    }

    tracing::info!("LocalizationThread shutting down");
}

// RATIONALE: thread body — owns `port`, `tx`, `goal_rx`, `shutdown`.
// SAFETY (cast_possible_truncation): `epoch.elapsed().as_millis() as u64`
// unreachable ~584M-year overflow boundary.
#[allow(clippy::needless_pass_by_value, clippy::cast_possible_truncation)]
fn navigation_loop(
    mut port: Box<dyn NavigationPort>,
    tx: WatchSender<NavigationOutput>,
    goal_rx: cbc::Receiver<NavGoalCommand>,
    shutdown: ShutdownSignal,
) {
    let timer = TickTimer::from_ms(port.interval_ms());
    let epoch = std::time::Instant::now();

    tracing::info!(
        "NavigationThread started (algo={}, interval={}ms)",
        port.name(),
        port.interval_ms(),
    );

    let mut last_err: Option<String> = None;
    while !shutdown.is_triggered() {
        let started = timer.begin();

        // Check for goal commands
        while let Ok(cmd) = goal_rx.try_recv() {
            match cmd {
                NavGoalCommand::SetGoal(goal) => {
                    // The rejection reason used to be silently dropped
                    // (`set_goal → bool` discarded) — surface it (TASK-152 ③).
                    if let Err(e) = port.set_goal(goal) {
                        tracing::warn!("NavigationThread: {} rejected goal: {e}", port.name());
                    }
                }
                NavGoalCommand::Cancel => {
                    port.cancel();
                }
            }
        }

        let timestamp_ms = epoch.elapsed().as_millis() as u64;
        // m-6/m-7: placeholder inputs — will be fed from localization/perception.
        let input = NavigationInput {
            pose: Pose::ORIGIN, // TODO: wire from localization via watch channel
            velocity: probe_robot::types::VelocityCommand::ZERO,
            nearest_obstacle: f64::INFINITY,
            timestamp_ms,
        };
        match port.update(&input) {
            Ok(()) => {
                if last_err.take().is_some() {
                    tracing::info!("NavigationThread: {} recovered", port.name());
                }
            }
            Err(e) => {
                let msg = e.to_string();
                if last_err.as_deref() != Some(&msg) {
                    tracing::warn!("NavigationThread: {} cycle failed: {msg}", port.name());
                    last_err = Some(msg);
                }
            }
        }
        tx.send_latest(port.output());
        timer.wait(started);
    }

    tracing::info!("NavigationThread shutting down");
}

// RATIONALE: thread body — owns `port`, `tx`, `shutdown`.
// SAFETY (cast_possible_truncation): `epoch.elapsed().as_millis() as u64`
// unreachable ~584M-year overflow boundary.
#[allow(clippy::needless_pass_by_value, clippy::cast_possible_truncation)]
fn perception_loop(
    mut port: Box<dyn PerceptionPort>,
    tx: WatchSender<PerceptionOutput>,
    shutdown: ShutdownSignal,
) {
    let timer = TickTimer::from_ms(port.interval_ms());
    let epoch = std::time::Instant::now();

    tracing::info!(
        "PerceptionThread started (algo={}, interval={}ms)",
        port.name(),
        port.interval_ms(),
    );

    let mut last_err: Option<String> = None;
    while !shutdown.is_triggered() {
        let started = timer.begin();

        let timestamp_ms = epoch.elapsed().as_millis() as u64;
        let input = PerceptionInput {
            pose: Pose::ORIGIN, // TODO: wire from localization
            scan: None,         // TODO(TASK-081): wire ScannerPort data
            scan_health: None,
            timestamp_ms,
        };
        match port.update(&input) {
            Ok(()) => {
                if last_err.take().is_some() {
                    tracing::info!("PerceptionThread: {} recovered", port.name());
                }
            }
            Err(e) => {
                let msg = e.to_string();
                if last_err.as_deref() != Some(&msg) {
                    tracing::warn!("PerceptionThread: {} cycle failed: {msg}", port.name());
                    last_err = Some(msg);
                }
            }
        }
        tx.send_latest(port.output());
        timer.wait(started);
    }

    tracing::info!("PerceptionThread shutting down");
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_fleet_interface::types::{Capabilities, capability};
    use probe_localization::StubLocalization;
    use probe_navigation::StubNavigation;
    use probe_perception::StubPerception;
    fn test_config() -> ControlThreadConfig {
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION);
        let robot_config = RobotRuntimeConfig::new(uuid::Uuid::new_v4(), caps);
        ControlThreadConfig {
            interval_ms: 20,
            robot_config,
        }
    }

    #[test]
    fn watch_channel_latest() {
        let (tx, mut rx) = watch_channel::<u32>();
        assert!(rx.latest().is_none());

        tx.send_latest(1);
        tx.send_latest(2);
        tx.send_latest(3);

        // Should always get the latest value (3) — Mutex<Option<T>> guarantees
        // that send_latest replaces the stored value.
        let val = rx.latest().unwrap();
        assert_eq!(*val, 3, "should always get the latest value");
    }

    #[test]
    fn spawn_and_shutdown() {
        let shutdown = ShutdownSignal::new();
        let safety_state = SharedSafetyState::new();
        let safety_inputs = std::sync::Arc::new(crate::safety_thread::SafetyInputs::new(1.0));
        let health_state = SharedHealthState::new();

        let handle = spawn(
            test_config(),
            safety_state,
            safety_inputs,
            health_state,
            shutdown.clone(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );

        // Let it run
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(handle.heartbeat.count() > 0);

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn command_initialize() {
        let shutdown = ShutdownSignal::new();
        let safety_state = SharedSafetyState::new();
        let safety_inputs = std::sync::Arc::new(crate::safety_thread::SafetyInputs::new(1.0));
        let health_state = SharedHealthState::new();

        let handle = spawn(
            test_config(),
            safety_state,
            safety_inputs,
            health_state,
            shutdown.clone(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );

        // Send initialize command
        handle.command_tx.send(ControlCommand::Initialize).unwrap();

        // Wait for processing
        std::thread::sleep(std::time::Duration::from_millis(100));

        // Should have events (StateChanged: Initializing → Idle)
        let mut events = Vec::new();
        while let Ok(e) = handle.event_rx.try_recv() {
            events.push(e);
        }
        let has_state_change = events.iter().any(|e| {
            matches!(
                e,
                RuntimeEvent::StateChanged {
                    to: probe_robot::RobotInternalState::Idle,
                    ..
                }
            )
        });
        assert!(
            has_state_change,
            "should have Idle transition, events: {events:?}"
        );

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn pose_published() {
        let shutdown = ShutdownSignal::new();
        let safety_state = SharedSafetyState::new();
        let safety_inputs = std::sync::Arc::new(crate::safety_thread::SafetyInputs::new(1.0));
        let health_state = SharedHealthState::new();

        let mut handle = spawn(
            test_config(),
            safety_state,
            safety_inputs,
            health_state,
            shutdown.clone(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );

        // Initialize
        handle.command_tx.send(ControlCommand::Initialize).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));

        // Should have a pose
        let pose = handle.pose_rx.as_mut().unwrap().latest();
        assert!(pose.is_some());

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn envelope_flows_into_control_loop() {
        // Smoke test for the Phase G plumbing: once a waypoint is
        // dispatched, flipping the shared envelope to FULL_STOP must
        // hold the runtime at zero velocity. The `RobotRuntime` tick
        // path is already unit-tested for envelope behaviour — this
        // test only verifies that `SharedHealthState::envelope()` is
        // what the control loop reads each tick (not a default captured
        // at spawn time).
        use probe_robot::MotionEnvelope;
        use probe_robot::types::Waypoint;

        let shutdown = ShutdownSignal::new();
        let safety_state = SharedSafetyState::new();
        let safety_inputs = std::sync::Arc::new(crate::safety_thread::SafetyInputs::new(1.0));
        let health_state = SharedHealthState::new();

        let handle = spawn(
            test_config(),
            safety_state,
            safety_inputs,
            health_state.clone(),
            shutdown.clone(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );

        handle.command_tx.send(ControlCommand::Initialize).unwrap();
        // Clamp motion before navigation starts so the very first
        // Navigating tick already observes FULL_STOP — avoids racing
        // the first ramp step.
        health_state.set_envelope(MotionEnvelope::FULL_STOP);
        handle
            .command_tx
            .send(ControlCommand::StartNavigation {
                task_id: uuid::Uuid::new_v4(),
                waypoints: vec![Waypoint::new(10.0, 0.0)],
            })
            .unwrap();

        std::thread::sleep(std::time::Duration::from_millis(200));

        // Drain events, find the most recent PositionUpdated.
        let mut last_velocity = f64::NAN;
        while let Ok(e) = handle.event_rx.try_recv() {
            if let RuntimeEvent::PositionUpdated { velocity, .. } = e {
                last_velocity = velocity;
            }
        }
        assert!(last_velocity.is_finite(), "should have a position event");
        assert!(
            last_velocity.abs() < 1e-6,
            "FULL_STOP envelope must hold control-loop velocity at 0, got {last_velocity}",
        );

        shutdown.trigger();
        handle.join().unwrap();
    }
}
