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
    /// The task the fleet itself ended with an interrupt the robot took. Its
    /// `TaskFailed` is a withdrawal, a charge release or an emergency stop, not the
    /// robot failing, so it does not count toward the circuit breaker.
    ended_by_fleet: Option<Uuid>,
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
            ended_by_fleet: None,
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
    /// Not every adapter emits every task event. The conduit adapter reports progress
    /// and completion on the state stream (`executing_task`, `completed_tasks`) and
    /// only a task that ended otherwise as a `TaskFailed` event; the state lands in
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
                RobotTaskEvent::TaskFailed { task_id, .. } => {
                    self.snapshot.current_task = None;
                    if self.ended_by_fleet == Some(*task_id) {
                        self.ended_by_fleet = None;
                    } else {
                        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
                    }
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

    /// Send an interrupt (e.g. cancel) to the robot. Returns whether the robot
    /// took it; `false` or an error means it was not carried out.
    ///
    /// # Errors
    /// Propagates [`AdapterError`] from the underlying interface.
    pub fn interrupt(&mut self, interrupt: &Interrupt) -> Result<bool, AdapterError> {
        let accepted = self.port.interrupt(interrupt)?.is_accepted();
        if accepted {
            let ends = match interrupt {
                Interrupt::CancelTask { task_id } => {
                    Some(*task_id).filter(|t| self.snapshot.current_task == Some(*t))
                }
                Interrupt::EmergencyStop => self.snapshot.current_task,
                _ => None,
            };
            if ends.is_some() {
                self.ended_by_fleet = ends;
            }
        }
        Ok(accepted)
    }

    /// Advance any adapter-internal state by `dt_ms` (e.g. step an in-process
    /// simulator). No-op for real I/O-driven adapters. See
    /// [`FleetInterfacePort::advance`].
    pub fn advance(&mut self, dt_ms: u64) {
        self.port.advance(dt_ms);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::mpsc::{self, Sender};

    use probe_fleet_interface::{AdapterAck, RobotStateUpdated};

    use super::*;

    /// A port that takes everything and lets the test say how each task ended.
    struct Port {
        robot_id: Uuid,
        caps: Capabilities,
        state_rx: Mutex<Option<Receiver<RobotStateUpdated>>>,
        event_rx: Mutex<Option<Receiver<RobotTaskEvent>>>,
    }

    impl FleetInterfacePort for Port {
        fn adapter_id(&self) -> Uuid {
            self.robot_id
        }
        fn robot_id(&self) -> Uuid {
            self.robot_id
        }
        fn capabilities(&self) -> &Capabilities {
            &self.caps
        }
        fn dispatch(&mut self, _task: &TaskSpec) -> Result<AdapterAck, AdapterError> {
            Ok(AdapterAck::Accepted)
        }
        fn interrupt(&mut self, _interrupt: &Interrupt) -> Result<AdapterAck, AdapterError> {
            Ok(AdapterAck::Accepted)
        }
        fn subscribe_state(&self) -> Receiver<RobotStateUpdated> {
            self.state_rx.lock().unwrap().take().unwrap()
        }
        fn subscribe_events(&self) -> Receiver<RobotTaskEvent> {
            self.event_rx.lock().unwrap().take().unwrap()
        }
    }

    fn session() -> (
        RobotSession,
        Sender<RobotTaskEvent>,
        Sender<RobotStateUpdated>,
    ) {
        let (state_tx, state_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        let port = Port {
            robot_id: Uuid::new_v4(),
            caps: Capabilities::new(),
            state_rx: Mutex::new(Some(state_rx)),
            event_rx: Mutex::new(Some(event_rx)),
        };
        (RobotSession::new(Box::new(port)), event_tx, state_tx)
    }

    /// Runs a task on the robot and ends it: the fleet's `interrupt` first when
    /// given, then the robot's report that the task failed with `error`.
    fn run_and_end(
        session: &mut RobotSession,
        events: &Sender<RobotTaskEvent>,
        interrupt: Option<fn(Uuid) -> Interrupt>,
        error: &str,
    ) {
        let task_id = Uuid::new_v4();
        assert!(
            session
                .dispatch(&TaskSpec::new(task_id, "navigate"))
                .unwrap()
        );
        if let Some(interrupt) = interrupt {
            assert!(session.interrupt(&interrupt(task_id)).unwrap());
        }
        events
            .send(RobotTaskEvent::TaskFailed {
                robot_id: session.robot_id(),
                task_id,
                error: error.to_owned(),
            })
            .unwrap();
        session.reconcile();
        assert_eq!(session.snapshot().current_task, None);
    }

    /// Withdrawn orders, charge releases and emergency stops end tasks the robot
    /// did not fail. Counting them would trip the breaker on a healthy robot and
    /// take it off work.
    #[test]
    fn tasks_the_fleet_ended_do_not_count_as_the_robots_failures() {
        let (mut session, events, _states) = session();
        for _ in 0..3 {
            run_and_end(
                &mut session,
                &events,
                Some(|task_id| Interrupt::CancelTask { task_id }),
                "cancelled",
            );
            run_and_end(
                &mut session,
                &events,
                Some(|_| Interrupt::EmergencyStop),
                "emergency_stop",
            );
        }
        assert_eq!(session.consecutive_failures(), 0);
    }

    #[test]
    fn a_task_the_robot_gave_up_on_counts() {
        let (mut session, events, _states) = session();
        run_and_end(&mut session, &events, None, "blocked");
        // A cancel the robot never took ends nothing of the fleet's.
        run_and_end(&mut session, &events, None, "cancelled");
        assert_eq!(session.consecutive_failures(), 2);
    }
}
