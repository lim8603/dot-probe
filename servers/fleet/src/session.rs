//! Robot Session: the server-side owner of one robot's interface. See ADR-015.

use std::sync::mpsc::Receiver;

use probe_fleet_interface::{
    AdapterError, Capabilities, FleetInterfacePort, Interrupt, RobotTaskEvent, TaskSpec,
};
use uuid::Uuid;

use crate::snapshot::RobotSnapshot;

/// Owns one robot's [`FleetInterfacePort`], its state and event receivers, and
/// the latest [`RobotSnapshot`].
///
/// The session itself is synchronous. [`FleetRuntime`](crate::runtime::FleetRuntime)
/// wraps each one in a Robot Session Actor, a tokio task that polls it and
/// publishes a report over a `watch` channel;
/// [`FleetServer`](crate::server::FleetServer) calls [`reconcile`](Self::reconcile)
/// inline from its tick.
pub struct RobotSession {
    port: Box<dyn FleetInterfacePort>,
    state_rx: Receiver<probe_fleet_interface::RobotStateUpdated>,
    event_rx: Receiver<RobotTaskEvent>,
    snapshot: RobotSnapshot,
    consecutive_failures: u32,
    serial_number: Option<String>,
}

impl std::fmt::Debug for RobotSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RobotSession")
            .field("robot_id", &self.snapshot.robot_id)
            .field("consecutive_failures", &self.consecutive_failures)
            .finish_non_exhaustive()
    }
}

impl RobotSession {
    /// Adopt a robot interface, taking its state and event receivers.
    #[must_use]
    pub fn new(port: Box<dyn FleetInterfacePort>) -> Self {
        let robot_id = port.robot_id();
        let state_rx = port.subscribe_state();
        let event_rx = port.subscribe_events();
        Self {
            port,
            state_rx,
            event_rx,
            snapshot: RobotSnapshot::initial(robot_id),
            consecutive_failures: 0,
            serial_number: None,
        }
    }

    /// Attach the master-data serial this robot was registered as.
    ///
    /// The runtime id is minted by the adapter, so it cannot be joined to
    /// `robot_instances` on its own. The serial is the join key: the console links a
    /// live robot to its master record by it, and `InitFleet` declarations match
    /// robots by it. Only registration knows the pairing, so whoever registers the
    /// robot supplies it.
    #[must_use]
    pub fn with_serial_number(mut self, serial_number: impl Into<String>) -> Self {
        self.serial_number = Some(serial_number.into());
        self
    }

    /// Robot identifier.
    #[must_use]
    pub fn robot_id(&self) -> Uuid {
        self.snapshot.robot_id
    }

    /// The master-data serial, when registration supplied one.
    #[must_use]
    pub fn serial_number(&self) -> Option<&str> {
        self.serial_number.as_deref()
    }

    /// The robot's declared capabilities.
    #[must_use]
    pub fn capabilities(&self) -> &Capabilities {
        self.port.capabilities()
    }

    /// The latest server-side snapshot.
    #[must_use]
    pub fn snapshot(&self) -> &RobotSnapshot {
        &self.snapshot
    }

    /// Consecutive task failures since the last success (circuit-breaker input).
    #[must_use]
    pub fn consecutive_failures(&self) -> u32 {
        self.consecutive_failures
    }

    /// Clear the circuit breaker: the work it stopped resumed (TASK-169).
    pub fn reset_failures(&mut self) {
        self.consecutive_failures = 0;
    }

    /// Reconcile stage: drain all pending state updates and task events, folding
    /// the state into the snapshot and returning the task events for the core to
    /// apply to its missions.
    ///
    /// Not every adapter emits task events. The conduit adapter reports task progress
    /// only on the state stream (`executing_task`, `completed_tasks`); that lands in
    /// the snapshot ([`RobotSnapshot::current_task`],
    /// [`RobotSnapshot::reported_completed`]) and the core applies it each tick.
    pub fn reconcile(&mut self) -> Vec<RobotTaskEvent> {
        while let Ok(state) = self.state_rx.try_recv() {
            self.snapshot.apply_state(&state);
        }

        let mut events = Vec::new();
        while let Ok(event) = self.event_rx.try_recv() {
            match &event {
                RobotTaskEvent::TaskStarted { task_id, .. } => {
                    self.snapshot.current_task = Some(*task_id);
                }
                RobotTaskEvent::TaskCompleted { .. } => {
                    self.snapshot.current_task = None;
                    self.consecutive_failures = 0;
                }
                RobotTaskEvent::TaskFailed { .. } => {
                    self.snapshot.current_task = None;
                    self.consecutive_failures = self.consecutive_failures.saturating_add(1);
                }
                // Progress and any future event kind (`RobotTaskEvent` is
                // `#[non_exhaustive]`) leave the snapshot untouched but are still forwarded.
                _ => {}
            }
            events.push(event);
        }
        events
    }

    /// Dispatch a task to the robot. Returns whether the adapter accepted it.
    ///
    /// On acceptance the snapshot's `current_task` is set, so the robot is not offered
    /// work again until a `TaskCompleted` or `TaskFailed` event clears it, or a state
    /// report lists the task as completed.
    ///
    /// # Errors
    /// Propagates [`AdapterError`] from the underlying interface.
    pub fn dispatch(&mut self, spec: &TaskSpec) -> Result<bool, AdapterError> {
        let accepted = self.port.dispatch(spec)?.is_accepted();
        if accepted {
            self.snapshot.current_task = Some(spec.task_id);
        }
        Ok(accepted)
    }

    /// Send an interrupt (e.g. cancel) to the robot.
    ///
    /// # Errors
    /// Propagates [`AdapterError`] from the underlying interface.
    pub fn interrupt(&mut self, interrupt: &Interrupt) -> Result<bool, AdapterError> {
        Ok(self.port.interrupt(interrupt)?.is_accepted())
    }

    /// Advance any adapter-internal state by `dt_ms` (e.g. step an in-process
    /// simulator). No-op for real I/O-driven adapters. See
    /// [`FleetInterfacePort::advance`].
    pub fn advance(&mut self, dt_ms: u64) {
        self.port.advance(dt_ms);
    }
}
