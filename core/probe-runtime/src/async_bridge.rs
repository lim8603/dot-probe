//! `AsyncBridge` — tokio-based command ingress and event broadcast.
//!
//! Bridges the synchronous RT threads with the async world:
//! - Receives commands from external async callers → forwards to `ControlThread`,
//!   in order and never dropping one: a full control ring holds the bridge back.
//!   An E-Stop is raised on the safety inputs at send time, so it does not wait
//!   for the queue.
//! - Reads events from `ControlThread` → broadcasts to async subscribers.
//! - Reads the latest motion and raised alarms from `ControlThread` → publishes via `watch`.
//! - Frees the paths the control loop handed back, off the real-time path.

use std::sync::Arc;

use tokio::sync::{broadcast, mpsc, watch};

use probe_robot::alarm::ActiveAlarms;
use probe_robot::runtime::RuntimeEvent;
use probe_robot::self_check::{CheckOccasion, SelfCheck};

use crate::control_thread::{ControlCommand, ControlLink, DutySample, MotionSample};
use crate::safety_thread::SafetyInputs;

/// Configuration for the async bridge.
#[derive(Debug, Clone)]
pub struct AsyncBridgeConfig {
    /// Broadcast buffer depth. A subscriber that falls further behind loses
    /// the oldest events (`RecvError::Lagged`).
    pub event_capacity: usize,
    /// Polling interval for draining the control thread's queues (ms).
    pub poll_interval_ms: u64,
}

impl Default for AsyncBridgeConfig {
    fn default() -> Self {
        Self {
            event_capacity: 64,
            poll_interval_ms: 10,
        }
    }
}

/// The robot has an operating-switch device, so its mode is not set in software.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the robot has an operating switch; its mode is set on the robot")]
pub struct SwitchFitted;

/// Async-side handle for sending commands and subscribing to events.
pub struct AsyncHandle {
    /// Only [`AsyncHandle::send`] writes here, so no caller can skip its E-Stop path.
    command_tx: mpsc::Sender<ControlCommand>,
    safety: Arc<SafetyInputs>,
    /// Subscribe to runtime events (broadcast).
    pub event_rx: broadcast::Receiver<RuntimeEvent>,
    /// Watch the robot's latest motion.
    pub motion_rx: watch::Receiver<MotionSample>,
    /// Watch every alarm raised as of the latest tick. The alarm events can be
    /// lost to a lagging subscriber or a full queue; this cannot.
    pub alarms_rx: watch::Receiver<ActiveAlarms>,
    /// Watch what the robot is doing: run and fault axes and the task it holds.
    pub duty_rx: watch::Receiver<DutySample>,
    /// Watch the start-up check: running, or as it finished.
    pub self_check_rx: watch::Receiver<SelfCheck>,
    /// Watch the report of the drive limits the robot applies; `None` before
    /// any were set. It changes only when they do.
    pub drive_report_rx:
        watch::Receiver<Option<Arc<probe_robot::payload_limits::DriveLimitsReport>>>,
    /// What the control loop counts for the lifetime counters, for a sampler to read.
    pub tally: Arc<crate::tally::Tally>,
}

/// The bridge has shut down.
#[derive(Debug, thiserror::Error)]
#[error("the control command channel is closed")]
pub struct CommandChannelClosed;

impl AsyncHandle {
    /// Turns the software operating switch of a robot without an operating-switch device.
    /// The control loop reads the mode on its next tick.
    ///
    /// # Errors
    /// [`SwitchFitted`] when the robot has an operating-switch device: the switch a
    /// person turned on the robot wins.
    pub fn set_operating_switch(
        &self,
        position: probe_device::SwitchPosition,
    ) -> Result<(), SwitchFitted> {
        if self.safety.set_software_switch(position) {
            Ok(())
        } else {
            Err(SwitchFitted)
        }
    }

    /// Sends a command to the control thread, in order. See [`ControlSender::send`].
    ///
    /// # Errors
    /// [`CommandChannelClosed`] after shutdown. An E-Stop is still raised.
    pub async fn send(&self, cmd: ControlCommand) -> Result<(), CommandChannelClosed> {
        self.sender().send(cmd).await
    }

    /// An end that sends commands as [`AsyncHandle::send`] does, for a task that
    /// outlives a borrow of the handle.
    #[must_use]
    pub fn sender(&self) -> ControlSender {
        ControlSender {
            command_tx: self.command_tx.clone(),
            safety: Arc::clone(&self.safety),
        }
    }

    /// Subscribe to runtime events (creates a new receiver).
    #[must_use]
    pub fn subscribe_events(&self) -> broadcast::Receiver<RuntimeEvent> {
        self.event_rx.resubscribe()
    }
}

/// Sends commands to the control thread, in order, with the E-Stop path of
/// [`AsyncHandle::send`].
#[derive(Debug, Clone)]
pub struct ControlSender {
    command_tx: mpsc::Sender<ControlCommand>,
    safety: Arc<SafetyInputs>,
}

impl ControlSender {
    /// The name of the device watched at `place`, as a start-up check's
    /// [`DeviceSet`](probe_robot::DeviceSet) names it by its place.
    #[must_use]
    pub fn device_name(&self, place: usize) -> Option<&str> {
        self.safety.watched_name(place)
    }

    /// Reads what the loops judge the robot by.
    #[must_use]
    pub fn judged(&self) -> crate::judged_by::Judged {
        self.safety.judged()
    }

    /// Says how short of memory the host runs: the grade of its `HOST_MEMORY_*` alarm,
    /// or `None`. The safety loop raises it on its next cycle.
    pub fn set_host_memory(&self, grade: Option<probe_robot::AlarmGrade>) {
        self.safety.set_host_memory(grade);
    }

    /// Says whether the host's memory went unreported. The safety loop raises
    /// `HOST_MEMORY_UNREPORTED` on its next cycle while it has.
    pub fn set_host_memory_unreported(&self, unreported: bool) {
        self.safety.set_host_memory_unreported(unreported);
    }

    /// Says whether the real-time threads keep running late. The safety loop raises
    /// `RT_TICKS_LATE` on its next cycle while they do.
    pub fn set_rt_late(&self, late: bool) {
        self.safety.set_rt_late(late);
    }

    /// Says whether the robot has lost its fleet's broker. The safety loop raises
    /// `FLEET_LINK_LOST` on its next cycle while it has.
    pub fn set_fleet_link_lost(&self, lost: bool) {
        self.safety.set_fleet_link_lost(lost);
    }

    /// Says whether `store`, one the robot keeps on its own disk, failed its last
    /// write. The safety loop raises `ROBOT_DATA_STORE_FAILED` while any has.
    pub fn set_data_store_failed(&self, store: crate::safety_thread::DataStore, failed: bool) {
        self.safety.set_data_store_failed(store, failed);
    }

    /// Reports `fault` in the robot's work at equipment. The safety loop raises its
    /// alarm until a person resets.
    pub fn report_work_fault(&self, fault: crate::safety_thread::WorkFault) {
        self.safety.report_work_fault(fault);
    }

    /// Reports that step `stage` of a protocol run of `run` outlasted its time. The
    /// safety loop raises its alarm until the robot settles it or a person resets.
    pub fn report_stage_timeout(&self, run: probe_robot::alarm::PioRun, stage: usize) {
        self.safety.report_stage_timeout(run, stage);
    }

    /// Reports that a pick at equipment that trades no signals found no payload at
    /// the port. The safety loop raises its alarm until the robot settles it at the
    /// entry node or a person resets.
    pub fn report_payload_absent(&self) {
        self.safety.report_payload_absent();
    }

    /// Says whether the equipment pauses the step of the handshake under way; the
    /// safety loop raises `EQUIPMENT_PAUSED` meanwhile.
    pub fn set_equipment_paused(&self, paused: bool) {
        self.safety.set_equipment_paused(paused);
    }

    /// Says whether the charge contactor stays closed for want of the charger's
    /// output read off; the safety loop raises `CHARGER_OUTPUT_NOT_OFF` meanwhile.
    pub fn set_charger_live(&self, live: bool) {
        self.safety.set_charger_live(live);
    }

    /// Says whether the robot drives through a door that shows itself not open; the
    /// safety loop raises `DOOR_NOT_OPEN_ON_PASS` meanwhile, which pauses the robot.
    pub fn set_door_not_open(&self, shut: bool) {
        self.safety.set_door_not_open(shut);
    }

    /// Says whether the last check after a charge could not see the charge
    /// contactor open; the safety loop raises `CONTACTOR_OPEN_UNCONFIRMED` meanwhile.
    pub fn set_contactor_open_unconfirmed(&self, unconfirmed: bool) {
        self.safety.set_contactor_open_unconfirmed(unconfirmed);
    }

    /// Says whether the last check of the steering after a charge could not be done
    /// or finished; the safety loop raises `STEER_CHECK_UNCONFIRMED` meanwhile.
    pub fn set_steer_check_unconfirmed(&self, unconfirmed: bool) {
        self.safety.set_steer_check_unconfirmed(unconfirmed);
    }

    /// Every alarm the safety loop raised since the last take, though it may be down
    /// again, for the fleet's state frames. One reader takes them.
    #[must_use]
    pub fn take_raised_since(&self) -> probe_robot::alarm::ActiveAlarms {
        self.safety.take_raised_since()
    }

    /// The alarms the safety loop and the control loop have standing as of their
    /// last cycles, ahead of the standing alarms the bridge passes on. Reading leaves
    /// them in place.
    #[must_use]
    pub fn standing_now(&self) -> probe_robot::alarm::ActiveAlarms {
        self.safety.standing_now()
    }

    /// Settles the entry-node alarms reported so far: the handshake ended off the
    /// dock with its PIO lines dropped.
    pub fn settle_at_entry_node(&self) {
        self.safety.settle_at_entry_node();
    }

    /// Sends a command to the control thread, in order.
    ///
    /// An E-Stop is raised on the safety inputs before this awaits anything:
    /// the safety thread brakes on it whatever the queues hold. A clear
    /// captures the requests made and the work faults reported so far, so it
    /// cannot take back a later stop or fault, however long it waits in the queue.
    ///
    /// # Errors
    /// [`CommandChannelClosed`] after shutdown. An E-Stop is still raised.
    pub async fn send(&self, cmd: ControlCommand) -> Result<(), CommandChannelClosed> {
        let cmd = match cmd {
            ControlCommand::EmergencyStop => {
                self.safety.request_estop();
                cmd
            }
            ControlCommand::ClearEmergencyStop { through: None } => {
                ControlCommand::ClearEmergencyStop {
                    through: Some(self.safety.frontier()),
                }
            }
            ControlCommand::ReleaseStop { through: None } => ControlCommand::ReleaseStop {
                through: Some(self.safety.frontier()),
            },
            other => other,
        };
        self.command_tx
            .send(cmd)
            .await
            .map_err(|_| CommandChannelClosed)
    }

    /// Raises the E-Stop on the safety inputs now, waiting on nothing: the
    /// safety thread brakes on it whatever the queues hold or whoever waits on
    /// them. For a stop received before its command can wait its turn; the
    /// [`ControlCommand::EmergencyStop`] sent later still reaches the control
    /// thread.
    pub fn raise_estop(&self) {
        self.safety.request_estop();
    }
}

/// Internal bridge task state.
pub struct AsyncBridge {
    config: AsyncBridgeConfig,
    async_cmd_rx: mpsc::Receiver<ControlCommand>,
    /// A command the control ring had no room for, sent before any other.
    held: Option<ControlCommand>,
    link: ControlLink,
    event_broadcast_tx: broadcast::Sender<RuntimeEvent>,
    async_motion_tx: watch::Sender<MotionSample>,
    async_alarms_tx: watch::Sender<ActiveAlarms>,
    async_duty_tx: watch::Sender<DutySample>,
    async_check_tx: watch::Sender<SelfCheck>,
    async_report_tx: watch::Sender<Option<Arc<probe_robot::payload_limits::DriveLimitsReport>>>,
}

/// Spawn the async bridge.
///
/// Returns an [`AsyncHandle`] for external consumers and spawns a tokio
/// task that relays between the control thread's queues (sync) and tokio (async) channels.
#[must_use]
pub fn spawn(
    config: AsyncBridgeConfig,
    link: ControlLink,
    safety: Arc<SafetyInputs>,
    shutdown: crate::thread::ShutdownSignal,
) -> AsyncHandle {
    let (async_cmd_tx, async_cmd_rx) = mpsc::channel::<ControlCommand>(64);
    let (event_broadcast_tx, event_broadcast_rx) =
        broadcast::channel::<RuntimeEvent>(config.event_capacity);
    let (async_motion_tx, async_motion_rx) = watch::channel(MotionSample::REST);
    let (async_alarms_tx, async_alarms_rx) = watch::channel(ActiveAlarms::NONE);
    let (async_duty_tx, async_duty_rx) = watch::channel(DutySample::START);
    let (async_check_tx, async_check_rx) = watch::channel(SelfCheck::new(CheckOccasion::Boot));
    let (async_report_tx, async_report_rx) = watch::channel(None);
    let tally = Arc::clone(&link.tally);

    let bridge = AsyncBridge {
        config,
        async_cmd_rx,
        held: None,
        link,
        event_broadcast_tx,
        async_motion_tx,
        async_alarms_tx,
        async_duty_tx,
        async_check_tx,
        async_report_tx,
    };

    tokio::spawn(bridge_task(bridge, shutdown));

    AsyncHandle {
        command_tx: async_cmd_tx,
        safety,
        event_rx: event_broadcast_rx,
        motion_rx: async_motion_rx,
        alarms_rx: async_alarms_rx,
        duty_rx: async_duty_rx,
        self_check_rx: async_check_rx,
        drive_report_rx: async_report_rx,
        tally,
    }
}

async fn bridge_task(mut bridge: AsyncBridge, shutdown: crate::thread::ShutdownSignal) {
    let mut interval = tokio::time::interval(std::time::Duration::from_millis(
        bridge.config.poll_interval_ms,
    ));

    tracing::info!("AsyncBridge started");

    loop {
        tokio::select! {
            // Forward async commands → sync ControlThread. Nothing new is taken
            // while one is held; the channel behind fills and callers wait.
            Some(cmd) = bridge.async_cmd_rx.recv(), if bridge.held.is_none() => {
                forward(&mut bridge, cmd);
            }
            // Periodic: retry a held command, drain sync events → async broadcast
            _ = interval.tick() => {
                // Ends once the control loop has ended too: an event of a tick it
                // ran after the stop was asked for, a path it finished then among
                // them, still reaches the subscribers.
                if shutdown.is_triggered() && bridge.link.events.0.is_abandoned() {
                    break;
                }

                if let Some(cmd) = bridge.held.take() {
                    forward(&mut bridge, cmd);
                }

                while let Some(evt) = bridge.link.events.try_recv() {
                    let _ = bridge.event_broadcast_tx.send(evt);
                }

                if let Some(motion) = bridge.link.motion.latest() {
                    let _ = bridge.async_motion_tx.send(*motion);
                }
                if let Some(alarms) = bridge.link.alarms.latest() {
                    bridge.async_alarms_tx.send_if_modified(|held| {
                        let changed = held != alarms;
                        *held = *alarms;
                        changed
                    });
                }
                if let Some(duty) = bridge.link.duty.latest() {
                    bridge.async_duty_tx.send_if_modified(|held| {
                        let changed = held != duty;
                        *held = *duty;
                        changed
                    });
                }
                if let Some(check) = bridge.link.self_check.latest() {
                    bridge.async_check_tx.send_if_modified(|held| {
                        let changed = held != check;
                        *held = *check;
                        changed
                    });
                }
                if let Some(report) = bridge.link.latest_drive_report() {
                    bridge.async_report_tx.send_replace(Some(report));
                }
                bridge.link.free_retired();
            }
        }
    }

    // Flush remaining events before shutdown.
    while let Some(evt) = bridge.link.events.try_recv() {
        let _ = bridge.event_broadcast_tx.send(evt);
    }

    tracing::info!("AsyncBridge shutting down");
}

/// Pushes `cmd` onto the control ring, or holds it when the ring is full.
fn forward(bridge: &mut AsyncBridge, cmd: ControlCommand) {
    if let Err(cmd) = bridge.link.commands.send(cmd) {
        if bridge.held.is_none() {
            tracing::warn!("AsyncBridge: control ring full, holding commands until it drains");
        }
        bridge.held = Some(cmd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control_thread::control_link;
    use probe_robot::types::{Pose, Waypoint};

    // On a paused clock, which goes on only once the bridge has nothing left to do: a wait
    // holds as many of its polls on a busy host as on an idle one.

    fn inputs() -> Arc<SafetyInputs> {
        Arc::new(SafetyInputs::new(1.0).0)
    }

    /// A full control ring can neither drop nor hold back an E-Stop: the safety
    /// inputs carry it at once, and the command itself arrives once there is room.
    #[tokio::test(start_paused = true)]
    async fn an_estop_stands_at_once_and_arrives_even_past_a_full_ring() {
        let (link, mut ends) = control_link();
        let shutdown = crate::thread::ShutdownSignal::new();
        let safety = inputs();
        let handle = spawn(
            AsyncBridgeConfig::default(),
            link,
            Arc::clone(&safety),
            shutdown.clone(),
        );

        let capacity = ends.commands.buffer().capacity();
        for _ in 0..capacity {
            handle.send(ControlCommand::Initialize).await.unwrap();
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        handle.send(ControlCommand::EmergencyStop).await.unwrap();
        assert!(safety.is_estop_requested(), "raised before any queue");

        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        let mut seen = Vec::new();
        while let Ok(cmd) = ends.commands.pop() {
            seen.push(cmd);
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        while let Ok(cmd) = ends.commands.pop() {
            seen.push(cmd);
        }
        assert_eq!(seen.len(), capacity + 1, "nothing dropped");
        assert!(matches!(seen.last(), Some(ControlCommand::EmergencyStop)));

        shutdown.trigger();
    }

    #[tokio::test(start_paused = true)]
    async fn a_clear_carries_the_requests_its_sender_saw() {
        let (link, mut ends) = control_link();
        let shutdown = crate::thread::ShutdownSignal::new();
        let safety = inputs();
        let handle = spawn(
            AsyncBridgeConfig::default(),
            link,
            Arc::clone(&safety),
            shutdown.clone(),
        );

        handle.send(ControlCommand::EmergencyStop).await.unwrap();
        handle
            .send(ControlCommand::ClearEmergencyStop { through: None })
            .await
            .unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        assert!(matches!(
            ends.commands.pop(),
            Ok(ControlCommand::EmergencyStop)
        ));
        assert!(matches!(
            ends.commands.pop(),
            Ok(ControlCommand::ClearEmergencyStop {
                through: Some(crate::safety_thread::ResetFrontier { stops: 1, work: 0 })
            })
        ));

        shutdown.trigger();
    }

    #[tokio::test(start_paused = true)]
    async fn bridge_forwards_commands() {
        let (link, mut ends) = control_link();
        let shutdown = crate::thread::ShutdownSignal::new();
        let handle = spawn(
            AsyncBridgeConfig::default(),
            link,
            inputs(),
            shutdown.clone(),
        );

        handle.send(ControlCommand::Initialize).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        let cmd = ends.commands.pop().unwrap();
        assert!(matches!(cmd, ControlCommand::Initialize));

        shutdown.trigger();
    }

    #[tokio::test(start_paused = true)]
    async fn bridge_broadcasts_events() {
        let (link, mut ends) = control_link();
        let shutdown = crate::thread::ShutdownSignal::new();
        let handle = spawn(
            AsyncBridgeConfig::default(),
            link,
            inputs(),
            shutdown.clone(),
        );
        let mut event_rx = handle.subscribe_events();

        let task_id = uuid::Uuid::new_v4();
        ends.events
            .push(RuntimeEvent::NavigationCompleted { task_id })
            .unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        let evt = event_rx.try_recv().unwrap();
        assert!(matches!(evt, RuntimeEvent::NavigationCompleted { task_id: t } if t == task_id));

        shutdown.trigger();
    }

    /// An event the control loop sends after the stop was asked for, on a tick it
    /// ran still, reaches the subscribers: the bridge ends only with the loop.
    #[tokio::test(start_paused = true)]
    async fn an_event_of_the_control_loops_last_tick_reaches_the_subscribers() {
        let (link, mut ends) = control_link();
        let shutdown = crate::thread::ShutdownSignal::new();
        let handle = spawn(
            AsyncBridgeConfig::default(),
            link,
            inputs(),
            shutdown.clone(),
        );
        let mut event_rx = handle.subscribe_events();

        shutdown.trigger();
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        let task_id = uuid::Uuid::new_v4();
        ends.events
            .push(RuntimeEvent::NavigationCompleted { task_id })
            .unwrap();
        drop(ends);

        let evt = tokio::time::timeout(std::time::Duration::from_secs(2), event_rx.recv())
            .await
            .expect("the bridge passes the event on or ends");
        assert!(
            matches!(evt, Ok(RuntimeEvent::NavigationCompleted { task_id: t }) if t == task_id),
            "the last tick's event, got {evt:?}"
        );
        assert!(
            matches!(
                event_rx.recv().await,
                Err(broadcast::error::RecvError::Closed)
            ),
            "the bridge ends with the loop"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn bridge_publishes_motion() {
        let (link, mut ends) = control_link();
        let shutdown = crate::thread::ShutdownSignal::new();
        let handle = spawn(
            AsyncBridgeConfig::default(),
            link,
            inputs(),
            shutdown.clone(),
        );

        ends.motion.send_latest(MotionSample {
            pose: Pose::new(3.0, 4.0, 1.0),
            speed: 0.5,
            ..MotionSample::REST
        });
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;

        let motion = *handle.motion_rx.borrow();
        assert!((motion.pose.x - 3.0).abs() < 1e-9);
        assert!((motion.speed - 0.5).abs() < 1e-9);

        shutdown.trigger();
    }

    #[tokio::test(start_paused = true)]
    async fn bridge_publishes_duty() {
        let (link, mut ends) = control_link();
        let shutdown = crate::thread::ShutdownSignal::new();
        let handle = spawn(
            AsyncBridgeConfig::default(),
            link,
            inputs(),
            shutdown.clone(),
        );
        assert_eq!(*handle.duty_rx.borrow(), DutySample::START);

        let duty = DutySample {
            run: probe_robot::RobotRunState::Navigating,
            fault: probe_robot::RobotFaultState::None,
            task: Some(uuid::Uuid::new_v4()),
            ..DutySample::START
        };
        ends.duty.send_latest(duty);
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;

        assert_eq!(*handle.duty_rx.borrow(), duty);

        shutdown.trigger();
    }

    /// An alarm whose raised event was lost still shows in the latest alarms.
    #[tokio::test(start_paused = true)]
    async fn the_raised_alarms_reach_the_async_side_whatever_happened_to_the_events() {
        use probe_robot::alarm::codes;

        let (link, mut ends) = control_link();
        let shutdown = crate::thread::ShutdownSignal::new();
        let handle = spawn(
            AsyncBridgeConfig::default(),
            link,
            inputs(),
            shutdown.clone(),
        );

        let mut raised = ActiveAlarms::NONE;
        raised.raise(codes::ESTOP_REQUESTED);
        ends.alarms.send_latest(raised); // no AlarmRaised event at all
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        assert!(handle.alarms_rx.borrow().contains(codes::ESTOP_REQUESTED));

        shutdown.trigger();
    }

    #[tokio::test(start_paused = true)]
    async fn bridge_frees_the_paths_the_loop_hands_back() {
        let (link, mut ends) = control_link();
        let shutdown = crate::thread::ShutdownSignal::new();
        let _handle = spawn(
            AsyncBridgeConfig::default(),
            link,
            inputs(),
            shutdown.clone(),
        );

        for _ in 0..3 {
            ends.retire.push(vec![Waypoint::new(1.0, 0.0)]).unwrap();
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        assert_eq!(ends.retire.slots(), ends.retire.buffer().capacity());

        shutdown.trigger();
    }
}
