//! `RobotProcess` — unified lifecycle for all robot threads.
//!
//! `RobotProcess::spawn()` creates `SafetyThread`, `ControlThread`,
//! `AlgorithmThreads`, `AsyncBridge`, and Supervisor in one call.
//! `shutdown()` tears everything down gracefully.

use probe_device::bms::BmsPort;
use probe_device::brake::BrakePort;
use probe_device::contactor::{ContactorCapability, ContactorId, ContactorPort};
use probe_device::protective_stop::{ProtectiveStopCapability, ProtectiveStopPort};
use probe_device::{BusSlave, Connectable, FieldbusPort, JoystickPort, OperatingSwitchPort};
use probe_localization::LocalizationPort;
use probe_navigation::NavigationPort;
use probe_perception::PerceptionPort;
use probe_robot::alarm::codes;
use probe_robot::runtime::RobotRuntimeConfig;

use crate::async_bridge::{AsyncBridgeConfig, AsyncHandle};
use crate::attachment_runtime::{
    AttachmentRuntime, AttachmentRuntimeConfig, AttachmentRuntimeHandle,
};
use crate::control_thread::{
    ControlCommand, ControlThreadConfig, ControlThreadHandle, InitialPose,
};
use crate::device_manager::DeviceManager;
use crate::device_task::DeviceTaskConfig;
use crate::error::RuntimeError;
use crate::fieldbus::SlaveBinding;
use crate::joystick_thread::{JoystickThreadConfig, JoystickThreadHandle, SharedJoystickState};
use crate::maintenance::{MaintenanceConfig, MaintenanceHandle};
use crate::recording::{RecordingConfig, RecordingHandle};
use crate::safety_thread::{
    BatteryFeed, ContactorFeed, FieldFeed, FirstReport, PowerRail, SafetyThreadConfig,
    SafetyThreadHandle, WatchedDevice,
};
use crate::supervisor::SupervisorConfig;
use crate::teleop::TeleopInterlock;
use crate::thread::ShutdownSignal;
use probe_recording::{MaintenanceStore, RecordingSink};

/// Configuration for spawning a complete robot process.
pub struct RobotProcessConfig {
    pub robot: RobotRuntimeConfig,
    pub control_interval_ms: u64,
    pub safety: SafetyThreadConfig,
    pub async_bridge: AsyncBridgeConfig,
    pub supervisor: SupervisorConfig,
    /// Whether `Initialize` waits for the first pose. Default: it waits, for as long
    /// as the localization says.
    pub initial_pose: InitialPose,
    /// How the system panel's reset button is read.
    pub system_reset: crate::control_thread::SystemResetConfig,
}

impl RobotProcessConfig {
    /// Create a config with defaults and the given robot config.
    #[must_use]
    pub fn new(robot: RobotRuntimeConfig) -> Self {
        Self {
            robot,
            control_interval_ms: 20,
            safety: SafetyThreadConfig::default(),
            async_bridge: AsyncBridgeConfig::default(),
            supervisor: SupervisorConfig::default(),
            initial_pose: InitialPose::Wait { timeout: None },
            system_reset: crate::control_thread::SystemResetConfig::default(),
        }
    }

    /// How the system panel's reset button is read
    /// ([`RobotProcess::attach_system_panel`]).
    #[must_use]
    pub fn with_system_reset(mut self, config: crate::control_thread::SystemResetConfig) -> Self {
        self.system_reset = config;
        self
    }

    /// How `Initialize` treats the search for the first pose.
    #[must_use]
    pub fn with_initial_pose(mut self, initial_pose: InitialPose) -> Self {
        self.initial_pose = initial_pose;
        self
    }

    #[must_use]
    pub fn with_control_interval(mut self, ms: u64) -> Self {
        self.control_interval_ms = ms;
        self
    }

    /// Replaces the safety thread's config, alarm table included — set the
    /// model's table with [`with_alarm_table`](Self::with_alarm_table) after this.
    #[must_use]
    pub fn with_safety(mut self, config: SafetyThreadConfig) -> Self {
        self.safety = config;
        self
    }

    /// The model's alarm table, for both the safety thread and the runtime, so the
    /// two grade the same alarm alike (ADR-079 D2).
    #[must_use]
    pub fn with_alarm_table(mut self, table: probe_robot::AlarmTable) -> Self {
        self.robot.alarm_table = table;
        self.safety.alarm_table = table;
        self
    }

    /// Whether the model's drive slows the robot without feeding the pack, so its
    /// charge-current limit bounds no slowing down. Set after
    /// [`with_safety`](Self::with_safety), which replaces it. See ADR-099.
    #[must_use]
    pub fn with_brakes_without_regen(mut self, brakes: bool) -> Self {
        self.safety.power_envelope.brakes_without_regen = brakes;
        self
    }

    /// The cell temperatures the battery is judged by. Set after
    /// [`with_safety`](Self::with_safety), which replaces them.
    #[must_use]
    pub fn with_battery_temperature(
        mut self,
        limits: probe_robot::BatteryTemperatureLimits,
    ) -> Self {
        self.safety.battery_temperature = limits;
        self
    }

    /// The pack's capacity, Ah, by which the charge-progress monitor sets the
    /// current that flowed against the `SoC` rise; `None` judges only a rise with
    /// no current. Set after [`with_safety`](Self::with_safety), which replaces it.
    #[must_use]
    pub fn with_battery_capacity(mut self, capacity_ah: Option<f32>) -> Self {
        self.safety.charge_progress.capacity_ah = capacity_ah;
        self
    }

    #[must_use]
    pub fn with_supervisor(mut self, config: SupervisorConfig) -> Self {
        self.supervisor = config;
        self
    }

    /// The battery comes from a BMS device ([`RobotProcess::attach_bms`]): the control
    /// thread stops publishing its simulated level and the runtime stops grading it.
    #[must_use]
    pub fn with_battery_from_device(mut self) -> Self {
        self.robot = self.robot.with_battery_from_device();
        self
    }

    /// The safety scanner's field sets ([`RobotProcess::attach_safety_scanner`]): the
    /// control loop selects one every tick and holds the robot to the confirmed set's
    /// speed. Until a scanner confirms a set the robot does not move.
    #[must_use]
    pub fn with_field_sets(mut self, field_sets: probe_robot::FieldSetConfig) -> Self {
        self.robot = self.robot.with_field_sets(field_sets);
        self
    }

    /// How long a standstill calls for the start warning and how long it lasts
    /// ([`RobotProcess::attach_indicator`] shows it).
    #[must_use]
    pub fn with_start_warning(mut self, start_warning: probe_robot::StartWarningConfig) -> Self {
        self.robot = self.robot.with_start_warning(start_warning);
        self
    }

    /// How long the robot is blocked by its software protective field before that alarm
    /// rises to a danger, ms.
    #[must_use]
    pub fn with_blocked_danger_ms(mut self, ms: u32) -> Self {
        self.robot = self.robot.with_blocked_danger_ms(ms);
        self
    }

    /// How the robot drives a leg with a held heading, docking included.
    #[must_use]
    pub fn with_leg_tuning(mut self, leg_tuning: probe_robot::LegTuning) -> Self {
        self.robot = self.robot.with_leg_tuning(leg_tuning);
        self
    }
}

/// How long a BMS, contactor or protective-stop device may stay silent before its values
/// are stale: its communication-loss code is raised and the robot pauses.
pub const DEVICE_STALE_MS: u32 = 1_000;

/// How a device starts up, as the model sets it: its first-answer time, when the
/// model sets one over its driver's, and the power it runs on. See ADR-090.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DeviceBoot {
    pub first_answer: Option<std::time::Duration>,
    pub rail: PowerRail,
    /// How long a protective-stop device that tests itself may take to report the
    /// result after its first answer, when the model sets one over its driver's.
    pub self_test: Option<std::time::Duration>,
}

/// A running robot process — owns all threads and the async bridge.
///
/// Drop triggers graceful shutdown.
pub struct RobotProcess {
    shutdown: ShutdownSignal,
    device_manager: DeviceManager,
    safety_handle: Option<SafetyThreadHandle>,
    control_handle: Option<ControlThreadHandle>,
    supervisor_handle: Option<tokio::task::JoinHandle<()>>,
    /// Optional manual-control input thread — present only when a joystick
    /// has been attached via [`RobotProcess::attach_joystick`].
    joystick_handle: Option<JoystickThreadHandle>,
    /// Direct-Control attachment sub-runtimes (tokio tasks), attached
    /// post-spawn via [`RobotProcess::attach_attachment_runtime`]. A robot may
    /// carry more than one (e.g. a lift + a conveyor).
    attachment_handles: Vec<AttachmentRuntimeHandle>,
    /// Optional time-series recording task, attached post-spawn
    /// via [`RobotProcess::attach_recording`].
    recording_handle: Option<RecordingHandle>,
    /// Optional predictive-maintenance task, attached post-spawn
    /// via [`RobotProcess::attach_maintenance`].
    maintenance_handle: Option<MaintenanceHandle>,
    judge: Option<crate::judged_by::Judge>,
    /// The battery end of the safety feeds, waiting for a BMS device; present only
    /// when the process was configured to take the battery from one.
    battery_feed: Option<BatteryFeed>,
    /// The pack current, in A, a charge must exceed to count: the charge-progress
    /// monitor's no-flow threshold, so both agree on when current flows.
    charge_flow_a: f32,
    /// The contactor end, waiting for a contactor device.
    contactor_feed: Option<ContactorFeed>,
    /// How each device named here starts up, set before it is attached.
    device_boot: std::collections::HashMap<String, DeviceBoot>,
    /// The field end, waiting for a protective-stop device.
    field_feed: Option<FieldFeed>,
    /// The localization's IMU end, waiting for an IMU.
    imu_feed: Option<crate::imu_feed::ImuFeed>,
    /// Who holds the robot to its field set's top speed, when the model selects field
    /// sets; its protective-stop device must then take them.
    field_speed_guard: Option<probe_robot::SpeedGuard>,
    /// What a field set's confirmation must fit in, when the model selects field sets.
    field_confirm: Option<FieldConfirm>,
    /// The real-time threads by name, whose heartbeats record their ticks.
    real_time: Vec<(String, crate::thread::Heartbeat)>,
    pub async_handle: AsyncHandle,
    /// Works out what the robot drives by for what it carries, from its hardware
    /// as the runtime starts with it, for a fleet link to feed and hand on as
    /// [`ControlCommand::SetDriveLimits`](crate::ControlCommand). See ADR-099.
    pub drive: probe_robot::payload_limits::DriveComposer,
}

impl RobotProcess {
    /// Spawn all threads and the async bridge.
    ///
    /// Must be called from within a tokio runtime context.
    ///
    /// # Arguments
    ///
    /// * `config` — process configuration.
    /// * `localization` — localization algorithm plugin.
    /// * `navigation` — navigation algorithm plugin.
    /// * `perception` — perception algorithm plugin.
    ///
    /// # Panics
    /// Panics if any worker thread (safety / control / algorithm / bridge /
    /// supervisor) fails to spawn, or if the control link is unexpectedly absent
    /// from the `ControlThreadHandle`. Both are unrecoverable startup errors.
    #[must_use]
    pub fn spawn(
        config: RobotProcessConfig,
        localization: Box<dyn LocalizationPort>,
        navigation: Box<dyn NavigationPort>,
        perception: Box<dyn PerceptionPort>,
    ) -> Self {
        let shutdown = ShutdownSignal::new();
        let drive = probe_robot::payload_limits::DriveComposer::new(config.robot.hardware_limits());

        // 0. Device manager (shares shutdown signal; devices added post-spawn)
        let device_manager = DeviceManager::with_shutdown(shutdown.clone());

        // 1. Safety thread
        let charge_flow_a = config.safety.charge_progress.no_current_threshold_a;
        let safety_interval_ms = config.safety.interval_ms;
        let mut safety_handle = crate::safety_thread::spawn(config.safety, shutdown.clone());
        #[expect(
            clippy::expect_used,
            reason = "unreachable: a freshly spawned safety thread still holds its feeds and this is their only taker"
        )]
        let mut safety_feeds = safety_handle
            .take_feeds()
            .expect("safety feeds should be present");
        // Nothing simulates the contactor bank, so its end always waits for a device.
        let contactor_feed = safety_feeds.take_contactor();
        let field_feed = safety_feeds.take_fields();
        let judge = safety_feeds.take_judge();
        let field_speed_guard = config
            .robot
            .field_sets
            .as_ref()
            .map(probe_robot::FieldSetConfig::speed_guard);
        let field_confirm = config.robot.field_sets.as_ref().map(|sets| FieldConfirm {
            timeout_ms: sets.confirm_timeout_ms(),
            loops_ms: safety_interval_ms.saturating_add(config.control_interval_ms),
        });
        if config.robot.battery_from_device {
            safety_handle.inputs.await_battery();
        }
        let battery_feed = if config.robot.battery_from_device {
            safety_feeds.take_battery()
        } else {
            None
        };

        // 2. Control thread + algorithm threads
        let control_config = ControlThreadConfig {
            interval_ms: config.control_interval_ms,
            robot_config: config.robot,
            initial_pose: config.initial_pose,
            system_reset: config.system_reset,
        };
        let (imu_feed, imu_input) = crate::imu_feed::imu_channel();
        let mut control_handle = crate::control_thread::spawn(
            control_config,
            safety_handle.inputs.clone(),
            safety_feeds,
            safety_handle.health.clone(),
            shutdown.clone(),
            localization,
            navigation,
            perception,
            imu_input,
        );

        // 3. Async bridge — takes the control link whole. `control_thread::spawn`
        // always fills it and this is its only taker.
        #[expect(
            clippy::expect_used,
            reason = "unreachable: control_thread::spawn always populates the link and this is its only taker"
        )]
        let link = control_handle.link.take().expect("control link present");
        let async_handle = crate::async_bridge::spawn(
            config.async_bridge,
            link,
            safety_handle.inputs.clone(),
            shutdown.clone(),
        );

        // 4. Supervisor
        let real_time = vec![
            ("SafetyThread".to_owned(), safety_handle.heartbeat.clone()),
            ("ControlThread".to_owned(), control_handle.heartbeat.clone()),
        ];
        let supervisor_handle =
            crate::supervisor::spawn(config.supervisor, real_time.clone(), shutdown.clone());

        Self {
            shutdown,
            device_manager,
            safety_handle: Some(safety_handle),
            control_handle: Some(control_handle),
            supervisor_handle: Some(supervisor_handle),
            joystick_handle: None,
            attachment_handles: Vec::new(),
            recording_handle: None,
            maintenance_handle: None,
            real_time,
            battery_feed,
            charge_flow_a,
            contactor_feed,
            device_boot: std::collections::HashMap::new(),
            field_feed,
            imu_feed: Some(imu_feed),
            field_speed_guard,
            field_confirm,
            judge,
            async_handle,
            drive,
        }
    }

    /// Takes out what changes the values the safety and control loops judge the robot by
    /// while they run; `None` once taken. See [`crate::judged_by`].
    pub fn take_judge(&mut self) -> Option<crate::judged_by::Judge> {
        self.judge.take()
    }

    /// Runs a BMS device on its own thread, publishing each frame to the safety thread,
    /// which raises `BMS_COMMUNICATION_LOST` when the device stays silent for
    /// [`DEVICE_STALE_MS`]. Returns the device's index in the device manager.
    ///
    /// # Errors
    /// [`RuntimeError::DeviceFeed`] when the process was not configured with
    /// [`RobotProcessConfig::with_battery_from_device`], a BMS is already attached,
    /// or the safety thread watches as many devices as it can, or once `Initialize` was sent.
    pub fn attach_bms<D>(
        &mut self,
        driver: D,
        config: DeviceTaskConfig,
    ) -> Result<usize, RuntimeError>
    where
        D: Connectable + BmsPort + Send + 'static,
    {
        let (publish, first) = self.bms_publisher()?;
        self.attach_reporting_device(
            driver,
            config,
            publish,
            || {},
            codes::BMS_COMMUNICATION_LOST,
            Some(first),
        )
    }

    /// A BMS on a fieldbus: [`attach_bms`](Self::attach_bms)'s work for slave `index`,
    /// to pass to [`attach_fieldbus`](Self::attach_fieldbus).
    ///
    /// # Errors
    /// As [`attach_bms`](Self::attach_bms), except the watch, which
    /// [`attach_fieldbus`](Self::attach_fieldbus) takes.
    pub fn bus_bms<S>(&mut self, index: usize, slave: S) -> Result<SlaveBinding, RuntimeError>
    where
        S: BusSlave + BmsPort + Send + 'static,
    {
        let (publish, first) = self.bms_publisher()?;
        Ok(
            SlaveBinding::new(index, codes::BMS_COMMUNICATION_LOST, slave, publish)
                .reporting(first),
        )
    }

    /// The BMS's cycle, and what it marks on its first frame: a BMS answers its
    /// cycle before it has telemetry to give.
    fn bms_publisher<D: BmsPort>(
        &mut self,
    ) -> Result<(impl FnMut(&mut D) + Send + 'static, FirstReport), RuntimeError> {
        // Checked before the feed is taken, which a refusal would otherwise lose.
        let inputs = self.room_to_watch(1)?;
        let mut feed = self.battery_feed.take().ok_or_else(|| {
            RuntimeError::DeviceFeed("the battery is simulated or a BMS is already attached".into())
        })?;
        let tally = std::sync::Arc::clone(&self.async_handle.tally);
        let mut meter = crate::tally::ChargeMeter::new(self.charge_flow_a);
        let first = FirstReport::default();
        let reported = first.clone();
        let publish = move |bms: &mut D| {
            if let Some(frame) = bms.latest_telemetry() {
                let hottest_cell = frame.cell_temperatures_c.iter().copied().reduce(f32::max);
                meter.frame(
                    &tally,
                    crate::tally::ChargeFrame {
                        stamp_ms: frame.timestamp_ms,
                        charging: frame.charge_state == probe_device::bms::ChargeState::Charging,
                        current_a: frame.pack_current_a,
                        soc: frame.soc_estimated.unwrap_or(frame.soc_reported),
                        max_cell_temp_c: hottest_cell.or(frame.pack_temperature_c),
                    },
                );
                feed.publish(probe_robot::snapshot::BatteryStatus::from_frame(
                    frame,
                    bms.capabilities(),
                ));
                reported.mark();
                inputs.battery_reported();
            }
        };
        Ok((publish, first))
    }

    /// Runs a contactor controller on its own thread, publishing each frame to the
    /// safety thread and asking the PLC to cut the main contactor while safety demands
    /// a full stop. The safety thread raises `CONTACTOR_CONTROLLER_COMM_LOSS` when the
    /// controller stays silent for [`DEVICE_STALE_MS`]. Returns the device's index.
    ///
    /// # Errors
    /// [`RuntimeError::DeviceFeed`] when a contactor controller is already attached or
    /// the safety thread watches as many devices as it can, or once `Initialize` was sent.
    pub fn attach_contactor<D>(
        &mut self,
        driver: D,
        config: DeviceTaskConfig,
    ) -> Result<usize, RuntimeError>
    where
        D: Connectable + ContactorPort + Send + 'static,
    {
        let main = driver.supported_ids().contains(&ContactorId::Main);
        let charge_aux = reports_charge_aux(&driver);
        let (publish, lost, first) = self.contactor_publisher(&config.device_id)?;
        let inputs = self.safety_inputs()?;
        inputs.note_main_contactor(main);
        inputs.note_charge_aux(charge_aux);
        self.attach_reporting_device(
            driver,
            config,
            publish,
            move || lost.mark(),
            codes::CONTACTOR_CONTROLLER_COMM_LOSS,
            Some(first),
        )
    }

    /// A contactor controller on a fieldbus: [`attach_contactor`](Self::attach_contactor)'s
    /// work for slave `index`, to pass to [`attach_fieldbus`](Self::attach_fieldbus).
    ///
    /// # Errors
    /// [`RuntimeError::DeviceFeed`] when a contactor controller is already attached, or once `Initialize` was sent.
    pub fn bus_contactor<S>(&mut self, index: usize, slave: S) -> Result<SlaveBinding, RuntimeError>
    where
        S: BusSlave + ContactorPort + Send + 'static,
    {
        let main = slave.supported_ids().contains(&ContactorId::Main);
        let charge_aux = reports_charge_aux(&slave);
        let (publish, lost, first) = self.contactor_publisher(slave.device_id())?;
        let inputs = self.safety_inputs()?;
        inputs.note_main_contactor(main);
        inputs.note_charge_aux(charge_aux);
        let shutdown = self.shutdown.clone();
        // Inputs it cannot trust are not published, but the cut request does not come
        // from them and is still staged.
        Ok(SlaveBinding::holding(
            index,
            codes::CONTACTOR_CONTROLLER_COMM_LOSS,
            slave,
            publish,
            move |controller: &mut S| {
                lost.mark();
                crate::contactor_binding::command(controller, &inputs, &shutdown);
            },
        )
        .reporting(first))
    }

    /// The contactor bank's cycle, its closes counted under `name`, and what tells the
    /// count the bank was lost.
    fn contactor_publisher<D: ContactorPort>(
        &mut self,
        name: &str,
    ) -> Result<
        (
            impl FnMut(&mut D) + Send + Sync + 'static,
            crate::tally::Lost,
            FirstReport,
        ),
        RuntimeError,
    > {
        let inputs = self.room_to_watch(1)?;
        let shutdown = self.shutdown.clone();
        let mut feed = self.contactor_feed.take().ok_or_else(|| {
            RuntimeError::DeviceFeed("a contactor controller is already attached".into())
        })?;
        inputs.fit_contactor();
        let tally = std::sync::Arc::clone(&self.async_handle.tally);
        tally.name_contactor(name);
        let mut closing = crate::tally::ContactorCycles::default();
        let lost = closing.lost();
        let first = FirstReport::default();
        let reported = first.clone();
        let publish = move |controller: &mut D| {
            let status = controller
                .latest_telemetry()
                .map(probe_robot::snapshot::ContactorBankStatus::from);
            let closed = |state: fn(&probe_robot::snapshot::ContactorBankStatus) -> _| {
                status
                    .as_ref()
                    .and_then(state)
                    .map(|s| s == probe_device::contactor::ContactorState::Closed)
            };
            closing.see(&tally, closed(|s| s.main_state), closed(|s| s.charge_state));
            if let Some(status) = status {
                feed.publish(status);
                reported.mark();
            }
            crate::contactor_binding::command(controller, &inputs, &shutdown);
        };
        Ok((publish, lost, first))
    }

    /// Runs a protective-stop device (a safety scanner, or the safety controller in front
    /// of several) on its own thread. Each cycle publishes its E-Stop input, breached
    /// fields and confirmed field set to the safety thread, and each write sends the field
    /// set the control loop asks for at that moment. The safety thread raises
    /// `SAFETY_SCANNER_COMM_LOSS` when the device stays silent for [`DEVICE_STALE_MS`].
    /// Returns the device's index in the device manager.
    ///
    /// A set asked for is confirmed at the latest two device cycles and one safety and
    /// one control period later, plus the time the device takes to switch: it goes out on
    /// the next write, shows on the read after it, and the loops pass it on. The model's
    /// confirm timeout must leave room past that path, or a sound device would leave its
    /// sets unconfirmed and the robot would stand on a false alarm. See ADR-108.
    ///
    /// # Errors
    /// [`RuntimeError::DeviceFeed`] when a protective-stop device is already attached,
    /// the model selects field sets and this device does not declare
    /// [`FIELD_SETS`](ProtectiveStopCapability::FIELD_SETS), the model's confirm timeout
    /// is no longer than the path above at this device's cycle, the model's speed guard
    /// is a safety controller and the device does not declare
    /// [`SPEED_MONITORING`](ProtectiveStopCapability::SPEED_MONITORING), or the safety
    /// thread watches as many devices as it can.
    pub fn attach_safety_scanner<D>(
        &mut self,
        driver: D,
        config: DeviceTaskConfig,
    ) -> Result<usize, RuntimeError>
    where
        D: Connectable + ProtectiveStopPort + Send + 'static,
    {
        self.fit_field_confirm(config.cycle_interval_ms)?;
        let deadline = self
            .device_boot
            .get(&config.device_id)
            .and_then(|boot| boot.self_test)
            .unwrap_or_else(|| driver.self_test_deadline());
        let (mut publish, inputs) = self.scanner_publisher(driver.capabilities(), deadline)?;
        let driver = SendsAskedSet {
            device: driver,
            inputs,
        };
        self.attach_device(
            driver,
            config,
            move |scanner: &mut SendsAskedSet<D>| publish(&mut scanner.device),
            codes::SAFETY_SCANNER_COMM_LOSS,
        )
    }

    /// Fails when the model selects field sets and their confirm timeout is no longer
    /// than the path a set asked for takes to be confirmed by a protective-stop device
    /// written and read every `cycle_ms`: two of its cycles, then the safety thread's
    /// period and the control loop's. See ADR-108.
    fn fit_field_confirm(&self, cycle_ms: u64) -> Result<(), RuntimeError> {
        let Some(confirm) = self.field_confirm else {
            return Ok(());
        };
        let path_ms = cycle_ms.saturating_mul(2).saturating_add(confirm.loops_ms);
        if confirm.timeout_ms <= path_ms {
            return Err(RuntimeError::DeviceFeed(format!(
                "the field sets' confirm timeout of {} ms is no longer than the {path_ms} ms a set takes to be confirmed at a device cycle of {cycle_ms} ms",
                confirm.timeout_ms
            )));
        }
        Ok(())
    }

    /// A protective-stop device on a fieldbus:
    /// [`attach_safety_scanner`](Self::attach_safety_scanner)'s work for slave `index`, to
    /// pass to [`attach_fieldbus`](Self::attach_fieldbus).
    ///
    /// # Errors
    /// As [`attach_safety_scanner`](Self::attach_safety_scanner), except the watch and
    /// the confirm timeout, which [`attach_fieldbus`](Self::attach_fieldbus) takes at the
    /// bus's cycle.
    pub fn bus_safety_scanner<S>(
        &mut self,
        index: usize,
        slave: S,
    ) -> Result<SlaveBinding, RuntimeError>
    where
        S: BusSlave + ProtectiveStopPort + Send + 'static,
    {
        let (mut publish, inputs) =
            self.scanner_publisher(slave.capabilities(), slave.self_test_deadline())?;
        // The set goes out on the next bus cycle, which is far shorter than any device
        // cycle.
        Ok(SlaveBinding::new(
            index,
            codes::SAFETY_SCANNER_COMM_LOSS,
            slave,
            move |scanner: &mut S| {
                publish(scanner);
                if let Some(set) = inputs.requested_field_set() {
                    scanner.select_field_set(set);
                }
            },
        )
        .confirming_field_sets())
    }

    /// What publishes a protective-stop device's report each cycle, and the safety
    /// thread's inputs that hold the field set the control loop asks for.
    fn scanner_publisher<D: ProtectiveStopPort>(
        &mut self,
        capabilities: ProtectiveStopCapability,
        self_test_deadline: std::time::Duration,
    ) -> Result<
        (
            impl FnMut(&mut D) + Send + 'static,
            std::sync::Arc<crate::safety_thread::SafetyInputs>,
        ),
        RuntimeError,
    > {
        if self.field_speed_guard == Some(probe_robot::SpeedGuard::SafetyController)
            && !capabilities.contains(ProtectiveStopCapability::SPEED_MONITORING)
        {
            return Err(RuntimeError::DeviceFeed(
                "the model's speed guard is a safety controller and this protective-stop device does not monitor speed".into(),
            ));
        }
        if self.field_speed_guard.is_some()
            && !capabilities.contains(ProtectiveStopCapability::FIELD_SETS)
        {
            return Err(RuntimeError::DeviceFeed(
                "the model selects field sets and this protective-stop device takes none".into(),
            ));
        }
        let inputs = self.room_to_watch(1)?;
        let mut feed = self.field_feed.take().ok_or_else(|| {
            RuntimeError::DeviceFeed("a protective-stop device is already attached".into())
        })?;
        let answered = FirstReport::default();
        if capabilities.contains(ProtectiveStopCapability::SELF_TEST) {
            let limit_ms = u64::try_from(self_test_deadline.as_millis()).unwrap_or(u64::MAX);
            inputs.fit_self_test(limit_ms, answered.clone());
        }
        let publish = move |scanner: &mut D| {
            feed.publish(probe_robot::ProtectiveFieldStatus::read(scanner));
            answered.mark();
        };
        Ok((publish, inputs))
    }

    /// Runs the safety brake's controller on its own thread. Each cycle publishes the
    /// fault the brake reports to the safety thread and whether it is released to the
    /// control loop, and stages `Released` for the next write only while the robot drives
    /// and safety demands no hold (an E-Stop or a full-stop alarm); otherwise `Engaged`,
    /// and after shutdown a last write leaves it engaged. The robot drives only once the
    /// brake reports released. The safety thread raises `BRAKE_CONTROLLER_COMM_LOSS` when
    /// the controller stays silent for [`DEVICE_STALE_MS`]. Returns the device's index in
    /// the device manager.
    ///
    /// The driver belongs to that thread alone: the loops only write their wishes and
    /// read what it reports, so neither locks nor waits on the brake.
    ///
    /// # Errors
    /// [`RuntimeError::DeviceFeed`] when a brake controller is already attached or the
    /// safety thread watches as many devices as it can, or once `Initialize` was sent.
    pub fn attach_brake<D>(
        &mut self,
        driver: D,
        config: DeviceTaskConfig,
    ) -> Result<usize, RuntimeError>
    where
        D: Connectable + BrakePort + Send + 'static,
    {
        let switches = driver
            .capabilities()
            .contains(probe_device::brake::BrakeCapability::RELEASE_SWITCH_FEEDBACK);
        let (publish, lost) = self.brake_publisher(&config.device_id)?;
        self.safety_inputs()?.note_brake_switches(switches);
        self.attach_device_until_lost(
            driver,
            config,
            publish,
            move || lost.mark(),
            codes::BRAKE_CONTROLLER_COMM_LOSS,
        )
    }

    /// A brake controller on a fieldbus: [`attach_brake`](Self::attach_brake)'s work for
    /// slave `index`, to pass to [`attach_fieldbus`](Self::attach_fieldbus).
    ///
    /// # Errors
    /// [`RuntimeError::DeviceFeed`] when a brake controller is already attached.
    pub fn bus_brake<S>(&mut self, index: usize, slave: S) -> Result<SlaveBinding, RuntimeError>
    where
        S: BusSlave + BrakePort + Send + 'static,
    {
        let inputs = self.fit_brake()?;
        inputs.note_brake_switches(
            slave
                .capabilities()
                .contains(probe_device::brake::BrakeCapability::RELEASE_SWITCH_FEEDBACK),
        );
        let tally = std::sync::Arc::clone(&self.async_handle.tally);
        tally.name_brake(slave.device_id());
        Ok(crate::brake_binding::bus_slave(
            index,
            slave,
            inputs,
            self.shutdown.clone(),
            tally,
        ))
    }

    /// Has start-up wait until the main contactor has been seen open since the robot
    /// started: one found conducting is asked open, the request withdrawn once it
    /// opens, and one that stays conducting fails start-up as welded until the process
    /// restarts. One found open, as after a cold start, needs nothing more. Call it
    /// once the contactor bank is attached and before `Initialize`. See ADR-090.
    ///
    /// # Errors
    /// [`RuntimeError::DeviceFeed`] without a contactor bank that has a main contactor,
    /// or once `Initialize` was sent.
    pub fn test_main_contactor_at_start(&self) -> Result<(), RuntimeError> {
        let inputs = self.assembling()?;
        if !inputs.main_contactor_fitted() {
            return Err(RuntimeError::DeviceFeed(
                "main_contactor = \"open_request\" needs a contactor bank with a main contactor"
                    .into(),
            ));
        }
        inputs.test_main_open();
        Ok(())
    }

    /// Checks that the robot can check its charge contactor after a charge: a contactor
    /// bank is attached that reports the charge contactor's auxiliary contact. Call it
    /// once the bank is attached. See ADR-090.
    ///
    /// # Errors
    /// [`RuntimeError::DeviceFeed`] without such a bank.
    pub fn check_charge_contactor_after_charges(&self) -> Result<(), RuntimeError> {
        if !self.safety_inputs()?.charge_aux_fitted() {
            return Err(RuntimeError::DeviceFeed(
                "[behavior_check] after_charge = [\"contactor\"] needs a contactor bank that                  reports its charge contactor's auxiliary contact"
                    .into(),
            ));
        }
        Ok(())
    }

    /// Has start-up wait until the brake's release switches report every brake held:
    /// the robot is not `Idle` before, and an engage timeout reported first fails
    /// start-up until the process restarts. Call it once the brake is attached and
    /// before `Initialize`. See ADR-090.
    ///
    /// # Errors
    /// [`RuntimeError::DeviceFeed`] without a brake, with one that does not report its
    /// release switches, or once `Initialize` was sent.
    pub fn check_brake_hold_at_start(&self) -> Result<(), RuntimeError> {
        let inputs = self.assembling()?;
        if !inputs.brake_switches_fitted() {
            return Err(RuntimeError::DeviceFeed(
                "brake = \"feedback\" needs a brake that reports its release switches".into(),
            ));
        }
        inputs.check_brake_hold();
        Ok(())
    }

    /// Has start-up release the brakes and engage them again once the checks that
    /// move nothing have passed: with the robot within `level_limit_rad` of level by
    /// its IMU, nothing on it by its `load` sensor, nothing in its safety fields, no
    /// stop demanded and, unless `docked` says it may stand docked, the brakes are
    /// released and engaged again by their release switches. Start-up waits for it.
    /// A test that cannot run, its load sensor absent included, leaves
    /// `BRAKE_REENGAGE_UNCONFIRMED` standing until the robot releases and engages
    /// its brakes on its own; an engage that does not come fails start-up. Call it
    /// after [`check_brake_hold_at_start`](Self::check_brake_hold_at_start) and an
    /// IMU is attached, before `Initialize`. See ADR-090.
    ///
    /// # Errors
    /// [`RuntimeError::DeviceFeed`] without an IMU, without the start-up check of the
    /// brake's hold, when asked twice, or once `Initialize` was sent.
    pub fn test_brake_release_at_start(
        &self,
        level_limit_rad: f64,
        load: Vec<crate::attachment_runtime::SharedSnapshot>,
        docked: bool,
    ) -> Result<(), RuntimeError> {
        let inputs = self.assembling()?;
        if self.imu_feed.is_some() {
            return Err(RuntimeError::DeviceFeed(
                "brake_release_test needs an IMU attached".into(),
            ));
        }
        if !inputs.brake_hold_is_checked() {
            return Err(RuntimeError::DeviceFeed(
                "brake_release_test needs the brake's hold checked by its release switches".into(),
            ));
        }
        let planned = inputs.plan_release_test(crate::safety_thread::ReleaseTestPlan {
            level_limit_rad,
            load,
            docked,
        });
        if planned {
            Ok(())
        } else {
            Err(RuntimeError::DeviceFeed(
                "the brake release test is already planned".into(),
            ))
        }
    }

    /// The brake's cycle, its engagements counted under `name`, and what tells the
    /// count the brake was lost.
    fn brake_publisher<D: BrakePort>(
        &mut self,
        name: &str,
    ) -> Result<(impl FnMut(&mut D) + Send + 'static, crate::tally::Lost), RuntimeError> {
        let inputs = self.fit_brake()?;
        let shutdown = self.shutdown.clone();
        let tally = std::sync::Arc::clone(&self.async_handle.tally);
        tally.name_brake(name);
        let mut engaging = crate::tally::BrakeCycles::default();
        let lost = engaging.lost();
        let mut device = crate::brake_binding::BrakeDevice::default();
        let publish = move |brake: &mut D| {
            engaging.see(&tally, device.cycle(brake, &inputs, &shutdown));
        };
        Ok((publish, lost))
    }

    /// Runs the robot's indicators (tower lamp, buzzer, display) on their own thread.
    /// Each cycle shows what the control loop last decided: a full stop, the start
    /// warning, a pause or slow-down, work, or idle. The safety thread raises
    /// `INDICATOR_COMM_LOSS` when they stay silent for [`DEVICE_STALE_MS`]: a robot that
    /// cannot give the start warning does not start. Returns the device's index.
    ///
    /// # Errors
    /// [`RuntimeError::DeviceFeed`] when the safety thread watches as many devices as it
    /// can, or once `Initialize` was sent.
    pub fn attach_indicator<D>(
        &mut self,
        driver: D,
        config: DeviceTaskConfig,
    ) -> Result<usize, RuntimeError>
    where
        D: Connectable + probe_device::IndicatorPort + Send + 'static,
    {
        let inputs = self.safety_inputs()?;
        self.attach_device(
            driver,
            config,
            move |indicator: &mut D| indicator.set_mode(inputs.indicator_mode()),
            codes::INDICATOR_COMM_LOSS,
        )
    }

    /// Runs the robot's PIO module on its own thread and hands back the handshake's end
    /// of it. After every read the thread stages the peer and lines the handshake last
    /// declared and publishes what the module heard. The safety thread raises
    /// `PIO_DEVICE_COMM_LOSS` when the module stays silent for [`DEVICE_STALE_MS`], and
    /// `PIO_TRANSFER_FAULT` when that, or a dropped link, happens while a payload moves.
    ///
    /// # Errors
    /// [`RuntimeError::DeviceFeed`] when a PIO module is already attached or the safety
    /// thread watches as many devices as it can.
    pub fn attach_pio<D>(
        &mut self,
        driver: D,
        config: DeviceTaskConfig,
    ) -> Result<crate::pio_binding::PioHandle, RuntimeError>
    where
        D: Connectable + probe_device::PioPort + Send + 'static,
    {
        let inputs = self.room_to_watch(1)?;
        if !inputs.fit_pio() {
            return Err(RuntimeError::DeviceFeed(
                "a PIO module is already attached".into(),
            ));
        }
        let (handle, mut device) = crate::pio_binding::link(inputs);
        self.attach_device(
            driver,
            config,
            move |pio: &mut D| device.cycle(pio),
            codes::PIO_DEVICE_COMM_LOSS,
        )?;
        Ok(handle)
    }

    /// Marks the brake device fitted and hands back the inputs it serves.
    fn fit_brake(
        &self,
    ) -> Result<std::sync::Arc<crate::safety_thread::SafetyInputs>, RuntimeError> {
        let inputs = self.room_to_watch(1)?;
        if !inputs.fit_brake() {
            return Err(RuntimeError::DeviceFeed(
                "a brake controller is already attached".into(),
            ));
        }
        Ok(inputs)
    }

    /// Runs the operating switch (automatic, manual, maintenance) on its own thread. The
    /// control loop reads the position every tick; until the first read the mode is
    /// unknown and a moving robot stops. From then on the software switch is refused, and
    /// the safety thread raises `OPERATING_SWITCH_COMM_LOSS` when the switch stays silent
    /// for [`DEVICE_STALE_MS`], the mode unknown again until it answers. Returns the
    /// device's index in the device manager.
    ///
    /// # Errors
    /// [`RuntimeError::DeviceFeed`] when an operating switch is already attached or the
    /// safety thread watches as many devices as it can, or once `Initialize` was sent.
    pub fn attach_operating_switch<D>(
        &mut self,
        driver: D,
        config: DeviceTaskConfig,
    ) -> Result<usize, RuntimeError>
    where
        D: Connectable + OperatingSwitchPort + Send + 'static,
    {
        let publish = self.switch_publisher()?;
        self.attach_device(driver, config, publish, codes::OPERATING_SWITCH_COMM_LOSS)
    }

    /// Runs a payload sensor on its own thread and returns what it last read, for the
    /// robot's work at equipment: no reading once it falls silent. The safety thread
    /// raises `PAYLOAD_SENSOR_COMM_LOSS` when it stays silent for [`DEVICE_STALE_MS`].
    /// See ADR-085.
    ///
    /// # Errors
    /// [`RuntimeError::DeviceFeed`] when the safety thread watches as many devices as
    /// it can, or once `Initialize` was sent.
    pub fn attach_payload_sensor<D>(
        &mut self,
        driver: D,
        config: DeviceTaskConfig,
    ) -> Result<crate::PayloadReading, RuntimeError>
    where
        D: Connectable + probe_device::PayloadSensorPort + Send + 'static,
    {
        let reading = crate::PayloadReading::default();
        let (read, lost) = (reading.clone(), reading.clone());
        self.attach_device_until_lost(
            driver,
            config,
            move |sensor: &mut D| read.store(sensor.payload()),
            move || lost.fall_silent(),
            codes::PAYLOAD_SENSOR_COMM_LOSS,
        )?;
        Ok(reading)
    }

    /// Runs a reader of payload identifiers on its own thread and returns the end the
    /// robot's work asks it to read by. The safety thread raises
    /// `IDENTIFIER_READER_COMM_LOSS` when it stays silent for [`DEVICE_STALE_MS`]. See
    /// ADR-115.
    ///
    /// # Errors
    /// [`RuntimeError::DeviceFeed`] when the safety thread watches as many devices as
    /// it can, or once `Initialize` was sent.
    pub fn attach_identifier_reader<D>(
        &mut self,
        driver: D,
        config: DeviceTaskConfig,
    ) -> Result<crate::IdentifierReader, RuntimeError>
    where
        D: Connectable + probe_device::IdentificationPort + Send + 'static,
    {
        let (reader, mut device) = crate::identifier_reader::link(driver.capabilities());
        self.attach_device(
            driver,
            config,
            move |driver: &mut D| device.cycle(driver),
            codes::IDENTIFIER_READER_COMM_LOSS,
        )?;
        Ok(reader)
    }

    /// Runs the robot's IMU on its own thread, feeding the localization each reading;
    /// a silent IMU reaches it as no reading with an error health. The safety thread
    /// raises `IMU_COMM_LOSS` when it stays silent for [`DEVICE_STALE_MS`]. Returns the
    /// device's index in the device manager.
    ///
    /// # Errors
    /// [`RuntimeError::DeviceFeed`] when an IMU is already attached or the safety
    /// thread watches as many devices as it can, or once `Initialize` was sent.
    pub fn attach_imu<D>(
        &mut self,
        driver: D,
        config: DeviceTaskConfig,
    ) -> Result<usize, RuntimeError>
    where
        D: Connectable + probe_device::ImuPort + Send + 'static,
    {
        // Checked before the feed is taken, which a refusal would otherwise lose.
        let inputs = self.room_to_watch(1)?;
        let feed = self
            .imu_feed
            .take()
            .ok_or_else(|| RuntimeError::DeviceFeed("an IMU is already attached".into()))?;
        let (publish, lost) = feed.into_publishers::<D>(inputs);
        self.attach_device_until_lost(driver, config, publish, lost, codes::IMU_COMM_LOSS)
    }

    /// Runs the system panel on its own thread: the control loop reads its reset button
    /// every tick, times the press and acts on release. The safety thread raises
    /// `SYSTEM_PANEL_COMM_LOSS` when the panel stays silent for [`DEVICE_STALE_MS`].
    /// Returns the device's index in the device manager. See ADR-090.
    ///
    /// # Errors
    /// [`RuntimeError::DeviceFeed`] when a system panel is already attached or the
    /// safety thread watches as many devices as it can, or once `Initialize` was sent.
    pub fn attach_system_panel<D>(
        &mut self,
        driver: D,
        config: DeviceTaskConfig,
    ) -> Result<usize, RuntimeError>
    where
        D: Connectable + probe_device::SystemPanelPort + Send + 'static,
    {
        // Checked before the panel is noted as fitted, which a refusal would leave so.
        let inputs = self.room_to_watch(1)?;
        if !inputs.fit_panel() {
            return Err(RuntimeError::DeviceFeed(
                "a system panel is already attached".into(),
            ));
        }
        let on_loss = inputs.clone();
        self.attach_device_until_lost(
            driver,
            config,
            move |panel: &mut D| inputs.store_reset_button(panel.reset_pressed()),
            move || on_loss.lose_reset_button(),
            codes::SYSTEM_PANEL_COMM_LOSS,
        )
    }

    /// An operating switch on a fieldbus (an input module reading its contacts):
    /// [`attach_operating_switch`](Self::attach_operating_switch)'s work for slave
    /// `index`, to pass to [`attach_fieldbus`](Self::attach_fieldbus).
    ///
    /// # Errors
    /// [`RuntimeError::DeviceFeed`] when an operating switch is already attached.
    pub fn bus_operating_switch<S>(
        &mut self,
        index: usize,
        slave: S,
    ) -> Result<SlaveBinding, RuntimeError>
    where
        S: BusSlave + OperatingSwitchPort + Send + 'static,
    {
        let publish = self.switch_publisher()?;
        Ok(SlaveBinding::new(
            index,
            codes::OPERATING_SWITCH_COMM_LOSS,
            slave,
            publish,
        ))
    }

    fn switch_publisher<D: OperatingSwitchPort>(
        &mut self,
    ) -> Result<impl FnMut(&mut D) + Send + 'static, RuntimeError> {
        // Checked before the switch is noted as fitted: a refusal would leave the mode
        // unknown for good, for a switch nobody reads.
        let inputs = self.room_to_watch(1)?;
        if !inputs.fit_switch() {
            return Err(RuntimeError::DeviceFeed(
                "an operating switch is already attached".into(),
            ));
        }
        Ok(move |switch: &mut D| inputs.store_switch(switch.position()))
    }

    /// Runs a fieldbus master on the bus thread with the slaves bound to it. Each cycle
    /// is one exchange, then every slave the exchange carried decodes its inputs, does
    /// the same work its device would do on a thread of its own, and encodes its
    /// outputs for the next exchange. The bus recovers like any device; each slave has
    /// its own heartbeat, so a slave that drops out raises its own communication-loss
    /// code while the rest of the bus runs on. Returns the bus's index in the device
    /// manager.
    ///
    /// # Errors
    /// [`RuntimeError::DeviceFeed`] when two bindings name the same slave, a slave
    /// confirms field sets and the model's confirm timeout is no longer than the path a
    /// set takes to be confirmed at the bus's cycle (see
    /// [`attach_safety_scanner`](Self::attach_safety_scanner)), or the safety thread
    /// cannot watch every slave, or once `Initialize` was sent.
    pub fn attach_fieldbus<F>(
        &mut self,
        bus: F,
        config: DeviceTaskConfig,
        slaves: Vec<SlaveBinding>,
    ) -> Result<usize, RuntimeError>
    where
        F: FieldbusPort + Send + 'static,
    {
        for (i, slave) in slaves.iter().enumerate() {
            if slaves[..i].iter().any(|s| s.index() == slave.index()) {
                return Err(RuntimeError::DeviceFeed(format!(
                    "fieldbus slave {} is bound twice",
                    slave.index()
                )));
            }
        }
        self.room_to_watch(slaves.len())?;
        if slaves.iter().any(SlaveBinding::confirms_field_sets) {
            self.fit_field_confirm(config.cycle_interval_ms)?;
        }
        let boot = self.device_boot(&config.device_id, None);
        for slave in &slaves {
            self.watch_heartbeat(
                format!("{} slave {}", config.device_id, slave.index()),
                (slave.heartbeat(), slave.first_report()),
                slave.code(),
                boot,
            )?;
        }
        let name = config.device_id.clone();
        let index = self.device_manager.add_fieldbus(
            crate::fieldbus::ServedBus::new(bus, slaves),
            config,
            crate::fieldbus::ServedBus::serve,
        );
        if let Some(heartbeat) = self.device_manager.device_heartbeat(index) {
            self.real_time.push((name, heartbeat));
        }
        Ok(index)
    }

    /// Runs `driver` on its own device thread with `publish` after every good cycle,
    /// and watches it for silence with `code`.
    fn attach_device<D, P>(
        &mut self,
        driver: D,
        config: DeviceTaskConfig,
        publish: P,
        code: probe_robot::AlarmCode,
    ) -> Result<usize, RuntimeError>
    where
        D: Connectable + Send + 'static,
        P: FnMut(&mut D) + Send + 'static,
    {
        self.attach_device_until_lost(driver, config, publish, || {}, code)
    }

    /// [`attach_device`](Self::attach_device) with `lost` called on the device thread
    /// each time what `publish` last copied stops being current.
    fn attach_device_until_lost<D, P, L>(
        &mut self,
        driver: D,
        config: DeviceTaskConfig,
        publish: P,
        lost: L,
        code: probe_robot::AlarmCode,
    ) -> Result<usize, RuntimeError>
    where
        D: Connectable + Send + 'static,
        P: FnMut(&mut D) + Send + 'static,
        L: FnMut() + Send + 'static,
    {
        self.attach_reporting_device(driver, config, publish, lost, code, None)
    }

    /// [`attach_device_until_lost`](Self::attach_device_until_lost) for a device whose
    /// first answer is `first_report`, marked by `publish`, when it has one.
    fn attach_reporting_device<D, P, L>(
        &mut self,
        driver: D,
        config: DeviceTaskConfig,
        publish: P,
        lost: L,
        code: probe_robot::AlarmCode,
        first_report: Option<FirstReport>,
    ) -> Result<usize, RuntimeError>
    where
        D: Connectable + Send + 'static,
        P: FnMut(&mut D) + Send + 'static,
        L: FnMut() + Send + 'static,
    {
        // Refused before its thread starts, which nothing would then watch.
        self.room_to_watch(1)?;
        let name = config.device_id.clone();
        let boot = self.device_boot(&name, Some(driver.first_answer_deadline()));
        let index = self
            .device_manager
            .add_publishing_until_lost(driver, config, publish, lost);
        let heartbeat = self.device_manager.device_heartbeat(index).ok_or_else(|| {
            RuntimeError::DeviceFeed("the device task just added is missing".into())
        })?;
        self.real_time.push((name.clone(), heartbeat.clone()));
        self.watch_heartbeat(name, (heartbeat, first_report), code, boot)?;
        Ok(index)
    }

    /// How each real-time thread keeps its deadlines, by name: the safety and
    /// control threads and every device thread attached so far, a bus master's
    /// included. A reader takes these once and reads them off the real-time path.
    #[must_use]
    pub fn tick_stats(&self) -> Vec<(String, std::sync::Arc<crate::tick_stats::TickStats>)> {
        self.real_time
            .iter()
            .map(|(name, heartbeat)| (name.clone(), std::sync::Arc::clone(heartbeat.ticks())))
            .collect()
    }

    /// Tells how the device named `device_id`, attached later, starts up: its
    /// first-answer time, which wins over the one its driver declares, and the power
    /// it runs on. See ADR-090.
    pub fn set_device_boot(&mut self, device_id: impl Into<String>, boot: DeviceBoot) {
        self.device_boot.insert(device_id.into(), boot);
    }

    /// How the device named `device_id` starts up: what the model set, else
    /// `declared` by its driver, else the default, on the control power.
    fn device_boot(
        &self,
        device_id: &str,
        declared: Option<std::time::Duration>,
    ) -> (std::time::Duration, PowerRail) {
        let set = self.device_boot.get(device_id);
        (
            set.and_then(|b| b.first_answer)
                .or(declared)
                .unwrap_or(probe_device::DEFAULT_FIRST_ANSWER_DEADLINE),
            set.map(|b| b.rail).unwrap_or_default(),
        )
    }

    /// [`assembling`](Self::assembling) where the safety thread can watch `more` devices yet.
    fn room_to_watch(
        &self,
        more: usize,
    ) -> Result<std::sync::Arc<crate::safety_thread::SafetyInputs>, RuntimeError> {
        let inputs = self.assembling()?;
        if inputs.watched_count() + more > crate::safety_thread::MAX_WATCHED_DEVICES {
            return Err(RuntimeError::DeviceFeed(format!(
                "the safety thread watches at most {} devices",
                crate::safety_thread::MAX_WATCHED_DEVICES
            )));
        }
        Ok(inputs)
    }

    fn watch_heartbeat(
        &mut self,
        name: String,
        (heartbeat, first_report): (crate::thread::Heartbeat, Option<FirstReport>),
        code: probe_robot::AlarmCode,
        (first_answer, rail): (std::time::Duration, PowerRail),
    ) -> Result<(), RuntimeError> {
        if self.assembling()?.watch_device(WatchedDevice {
            name,
            code,
            heartbeat,
            stale_ms: DEVICE_STALE_MS,
            first_answer_ms: u64::try_from(first_answer.as_millis()).unwrap_or(u64::MAX),
            rail,
            first_report,
        }) {
            Ok(())
        } else {
            Err(RuntimeError::DeviceFeed(
                "the safety thread cannot watch another device".into(),
            ))
        }
    }

    /// The charge sequence's end of the robot's charge contactor. The contactor bank
    /// carries the request out; without one, nothing closes.
    ///
    /// # Errors
    /// [`RuntimeError::DeviceFeed`] once the safety thread is gone.
    pub fn charge_contactor(
        &self,
    ) -> Result<crate::contactor_binding::ChargeContactor, RuntimeError> {
        Ok(crate::contactor_binding::ChargeContactor::new(
            self.safety_inputs()?,
        ))
    }

    /// The safety inputs while devices may still be attached: a device watched or a
    /// contactor fitted after `Initialize` would change what start-up was judged on.
    fn assembling(
        &self,
    ) -> Result<std::sync::Arc<crate::safety_thread::SafetyInputs>, RuntimeError> {
        let inputs = self.safety_inputs()?;
        if inputs.is_assembled() {
            return Err(RuntimeError::DeviceFeed(
                "devices are attached before Initialize is sent".into(),
            ));
        }
        Ok(inputs)
    }

    fn safety_inputs(
        &self,
    ) -> Result<std::sync::Arc<crate::safety_thread::SafetyInputs>, RuntimeError> {
        self.safety_handle
            .as_ref()
            .map(|safety| safety.inputs.clone())
            .ok_or_else(|| RuntimeError::DeviceFeed("the safety thread is gone".into()))
    }

    /// Attach a manual-control joystick, spawning its dedicated thread.
    ///
    /// Optional and post-spawn — mirrors how connectable devices are added
    /// via [`device_manager`](RobotProcess::device_manager). The joystick
    /// thread shares the process [`ShutdownSignal`] and is joined during
    /// [`shutdown`](RobotProcess::shutdown). Read the published manual
    /// command via [`joystick_command`](RobotProcess::joystick_command).
    ///
    /// Intended to be called at most once. If a joystick is already
    /// attached, this logs a warning and drops `driver` without spawning,
    /// so the running thread is never leaked.
    pub fn attach_joystick<J>(&mut self, driver: J, config: JoystickThreadConfig)
    where
        J: JoystickPort + Connectable + Send + 'static,
    {
        if self.joystick_handle.is_some() {
            tracing::warn!("RobotProcess: joystick already attached — ignoring second attach");
            return;
        }
        // Write into the manual-input slot the control thread created at start-up
        // (`ControlThreadHandle::manual_input`), so a reader of that slot sees this
        // joystick. A fresh channel would leave that slot neutral forever.
        let writer = self
            .control_handle
            .as_mut()
            .and_then(|h| h.manual_writer.take())
            .unwrap_or_else(|| crate::joystick_thread::joystick_channel().0);
        let handle =
            crate::joystick_thread::spawn_into(driver, config, self.shutdown.clone(), writer);
        self.joystick_handle = Some(handle);
    }

    /// The shared manual-input command, if a joystick is attached: the latest
    /// [`JoystickCommand`](crate::joystick_thread::JoystickCommand) it published.
    /// Returns `None` when no joystick is attached.
    ///
    /// The control loop does not drive by it yet, and the joystick never changes the
    /// mode: its input counts only while the operating switch is on manual.
    #[must_use]
    pub fn joystick_command(&self) -> Option<SharedJoystickState> {
        self.joystick_handle
            .as_ref()
            .map(JoystickThreadHandle::command)
    }

    /// Attach a Direct-Control attachment sub-runtime, spawning its tokio task.
    ///
    /// Optional and post-spawn — mirrors [`attach_joystick`](Self::attach_joystick)
    /// and the device manager. The runtime shares the process
    /// [`ShutdownSignal`] and is joined first during
    /// [`shutdown`](Self::shutdown) so actuators reach a safe rest before the
    /// control / safety threads stop. May be called more than once for robots
    /// carrying multiple Direct attachments.
    ///
    /// Pass [`PermissiveInterlock`](crate::teleop::PermissiveInterlock) until
    /// the control integration binds a whole-robot interlock. Query the
    /// resulting handle via [`attachment_handles`](Self::attachment_handles).
    ///
    /// Must be called from within a tokio runtime context.
    pub fn attach_attachment_runtime(
        &mut self,
        runtime: AttachmentRuntime,
        interlock: Box<dyn TeleopInterlock + Send>,
        config: AttachmentRuntimeConfig,
    ) {
        // An attachment the robot drives stops and is released with the robot.
        let robot = self.safety_handle.as_ref().map(|safety| {
            crate::attachment_runtime::RobotStop::new(
                safety.health(),
                self.async_handle.duty_rx.clone(),
            )
        });
        let handle = crate::attachment_runtime::spawn(
            runtime,
            interlock,
            config,
            self.shutdown.clone(),
            robot,
        );
        self.attachment_handles.push(handle);
    }

    /// The attached attachment sub-runtime handles, in attach order.
    ///
    /// Used to inject [`AttachmentCommand`](crate::attachment_runtime::AttachmentCommand)s
    /// and read each attachment's [`RuntimeMode`](crate::control_runtime::RuntimeMode).
    #[must_use]
    pub fn attachment_handles(&self) -> &[AttachmentRuntimeHandle] {
        &self.attachment_handles
    }

    /// Attach the time-series recording task, spawning its tokio
    /// task. Optional and post-spawn. The task shares the process
    /// [`ShutdownSignal`] and is joined last during
    /// [`shutdown`](Self::shutdown) so it drains the final samples produced
    /// while the control / device threads were stopping.
    ///
    /// Push samples via [`recording`](Self::recording). Intended to be
    /// called at most once; a second call logs a warning and drops `sink`.
    ///
    /// Must be called from within a tokio runtime context.
    pub fn attach_recording(&mut self, sink: Box<dyn RecordingSink>, config: RecordingConfig) {
        if self.recording_handle.is_some() {
            tracing::warn!("RobotProcess: recording already attached — ignoring second attach");
            return;
        }
        self.recording_handle = Some(crate::recording::spawn(sink, config));
    }

    /// The recording task handle, if attached. Use it to push
    /// [`RecordPoint`](probe_recording::RecordPoint)s from the control loop
    /// or device tasks.
    #[must_use]
    pub fn recording(&self) -> Option<&RecordingHandle> {
        self.recording_handle.as_ref()
    }

    /// Attach the predictive-maintenance task, spawning its tokio
    /// task. Optional and post-spawn, mirroring
    /// [`attach_recording`](Self::attach_recording).
    ///
    /// Push records via [`maintenance`](Self::maintenance). Intended to be
    /// called at most once; a second call logs a warning and drops `store`.
    ///
    /// Must be called from within a tokio runtime context.
    pub fn attach_maintenance(
        &mut self,
        store: Box<dyn MaintenanceStore>,
        config: MaintenanceConfig,
    ) {
        if self.maintenance_handle.is_some() {
            tracing::warn!("RobotProcess: maintenance already attached — ignoring second attach");
            return;
        }
        self.maintenance_handle = Some(crate::maintenance::spawn(store, config));
    }

    /// The maintenance task handle, if attached. Use it to push
    /// [`MaintenanceRecord`](probe_recording::MaintenanceRecord)s.
    #[must_use]
    pub fn maintenance(&self) -> Option<&MaintenanceHandle> {
        self.maintenance_handle.as_ref()
    }

    /// Send a command to the control thread (async).
    ///
    /// `Initialize` also ends the assembly: every device is attached before it, and
    /// attaching one after it is refused. The safety thread's start-up check then
    /// knows the robot's whole set of devices, a missing contactor included.
    ///
    /// # Errors
    /// Returns [`RuntimeError::ChannelClosed`] if the async→sync command
    /// channel has been closed (e.g., after shutdown).
    pub async fn send_command(&self, cmd: ControlCommand) -> Result<(), RuntimeError> {
        if matches!(cmd, ControlCommand::Initialize)
            && let Some(safety) = &self.safety_handle
        {
            safety.inputs.close_assembly();
        }
        self.async_handle
            .send(cmd)
            .await
            .map_err(|_| RuntimeError::ChannelClosed("command".into()))
    }

    /// Mutable access to the device manager for adding/querying devices.
    ///
    /// Devices are added post-spawn via
    /// [`DeviceManager::add_connectable`], or with the `attach_*` methods.
    pub fn device_manager(&mut self) -> &mut DeviceManager {
        &mut self.device_manager
    }

    /// Check if the process is still running.
    #[must_use]
    pub fn is_running(&self) -> bool {
        !self.shutdown.is_triggered()
    }

    /// A view of whether the process still runs, for a host to watch after the process
    /// has moved into [`shutdown`](Self::shutdown) or while it awaits something else.
    #[must_use]
    pub fn liveness(&self) -> crate::thread::Liveness {
        crate::thread::Liveness::new(self.shutdown.clone())
    }

    /// Trigger graceful shutdown and wait for all threads to finish.
    ///
    /// # Errors
    /// Returns [`RuntimeError::ThreadPanic`] if the control thread or safety
    /// thread panicked, or if the `spawn_blocking` join task itself failed.
    pub async fn shutdown(mut self) -> Result<(), RuntimeError> {
        tracing::info!("RobotProcess: initiating shutdown");
        self.shutdown.trigger();

        // 0. Shutdown device tasks first (blocking joins)
        let mut dm = std::mem::take(&mut self.device_manager);
        tokio::task::spawn_blocking(move || dm.shutdown_all())
            .await
            .map_err(|e| RuntimeError::ThreadPanic {
                name: "DeviceManager-shutdown".into(),
                message: format!("{e}"),
            })?;

        // 0a. Join attachment sub-runtimes (tokio tasks). Each brings its
        // actuator to a safe rest on shutdown before exiting.
        for handle in std::mem::take(&mut self.attachment_handles) {
            handle.join().await?;
        }

        // 0b. Join the joystick thread (input device layer). It publishes
        // a neutral command on exit, so the control loop sees no manual
        // input once it stops.
        if let Some(joystick) = self.joystick_handle.take() {
            tokio::task::spawn_blocking(move || joystick.join())
                .await
                .map_err(|e| RuntimeError::ThreadPanic {
                    name: "JoystickThread-join".into(),
                    message: format!("{e}"),
                })??;
        }

        // 1. Wait for supervisor
        if let Some(sup) = self.supervisor_handle.take() {
            let _ = sup.await;
        }

        // Join control thread (includes algorithm threads)
        if let Some(ctrl) = self.control_handle.take() {
            tokio::task::spawn_blocking(move || ctrl.join())
                .await
                .map_err(|e| RuntimeError::ThreadPanic {
                    name: "ControlThread-join".into(),
                    message: format!("{e}"),
                })??;
        }

        // Join safety thread
        if let Some(safety) = self.safety_handle.take() {
            tokio::task::spawn_blocking(move || safety.join())
                .await
                .map_err(|e| RuntimeError::ThreadPanic {
                    name: "SafetyThread-join".into(),
                    message: format!("{e}"),
                })??;
        }

        // Observability tasks last — their producers (control / device
        // threads) have now stopped, so the final drain captures the tail
        // of the run before the sinks flush.
        if let Some(recording) = self.recording_handle.take() {
            recording.join().await?;
        }
        if let Some(maintenance) = self.maintenance_handle.take() {
            maintenance.join().await?;
        }

        tracing::info!("RobotProcess: shutdown complete");
        Ok(())
    }

    /// Get a reference to the shutdown signal (for external monitoring).
    #[must_use]
    pub fn shutdown_signal(&self) -> &ShutdownSignal {
        &self.shutdown
    }
}

impl Drop for RobotProcess {
    fn drop(&mut self) {
        // Ensure shutdown is triggered even if shutdown() wasn't called.
        self.shutdown.trigger();
        // The observability tasks own their stop flag (not the shared signal),
        // so signal them too or they would keep draining a closed channel.
        if let Some(recording) = &self.recording_handle {
            recording.stop();
        }
        if let Some(maintenance) = &self.maintenance_handle {
            maintenance.stop();
        }
        // DeviceManager::drop will handle its own shutdown_all.
        if self.safety_handle.is_some()
            || self.control_handle.is_some()
            || self.joystick_handle.is_some()
            || !self.attachment_handles.is_empty()
            || self.recording_handle.is_some()
            || self.maintenance_handle.is_some()
        {
            tracing::warn!(
                "RobotProcess dropped without calling shutdown() — threads may not be joined"
            );
        }
    }
}

/// Whether `bank` has a charge contactor whose auxiliary contact it reports.
fn reports_charge_aux(bank: &impl ContactorPort) -> bool {
    bank.supported_ids().contains(&ContactorId::Charge)
        && bank
            .capabilities()
            .contains(ContactorCapability::AUX_FEEDBACK)
}

/// What a field set's confirmation must fit in.
#[derive(Debug, Clone, Copy)]
struct FieldConfirm {
    /// How long the scanner may take to confirm a set asked for, ms.
    timeout_ms: u64,
    /// The safety thread's period plus the control loop's, ms: a confirmed set reaches
    /// the selection at most this long after the device reports it.
    loops_ms: u64,
}

/// A protective-stop device whose every write first takes the field set the control
/// loop asks for at that moment.
///
/// The device task reads, writes, then publishes. Selected while publishing, a set
/// would wait a whole cycle for the write after next; selected on the write, it goes
/// out on the first write after it was asked for.
struct SendsAskedSet<D> {
    device: D,
    inputs: std::sync::Arc<crate::safety_thread::SafetyInputs>,
}

impl<D: probe_device::DeviceInfo> probe_device::DeviceInfo for SendsAskedSet<D> {
    fn device_id(&self) -> &str {
        self.device.device_id()
    }
    fn update_rate_hz(&self) -> f64 {
        self.device.update_rate_hz()
    }
    fn health(&self) -> probe_device::SensorHealth {
        self.device.health()
    }
    fn maintenance(&self) -> probe_device::MaintenanceCounters {
        self.device.maintenance()
    }
    fn first_answer_deadline(&self) -> std::time::Duration {
        self.device.first_answer_deadline()
    }
}

impl<D: probe_device::DeviceDriver + ProtectiveStopPort> probe_device::DeviceDriver
    for SendsAskedSet<D>
{
    fn read(&mut self) -> Result<(), probe_device::DeviceError> {
        self.device.read()
    }
    fn write(&mut self) -> Result<(), probe_device::DeviceError> {
        if let Some(set) = self.inputs.requested_field_set() {
            self.device.select_field_set(set);
        }
        self.device.write()
    }
}

impl<D: Connectable + ProtectiveStopPort> Connectable for SendsAskedSet<D> {
    fn connect(&mut self, timeout: std::time::Duration) -> Result<(), probe_device::DeviceError> {
        self.device.connect(timeout)
    }
    fn disconnect(
        &mut self,
        timeout: std::time::Duration,
    ) -> Result<(), probe_device::DeviceError> {
        self.device.disconnect(timeout)
    }
    fn is_connected(&self) -> bool {
        self.device.is_connected()
    }
    fn reset(&mut self) -> Result<(), probe_device::DeviceError> {
        self.device.reset()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_task::{DeviceState, DeviceTaskConfig, ReconnectConfig};
    use probe_device::{
        Connectable, DeviceDriver, DeviceError, DeviceInfo, SensorHealth, SensorStatus,
    };
    use probe_fleet_interface::types::{Capabilities, capability};
    use probe_localization::StubLocalization;
    use probe_navigation::StubNavigation;
    use probe_perception::StubPerception;
    use probe_robot::types::Pose;

    fn test_process_config() -> RobotProcessConfig {
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION);
        // The start warning has a test of its own; the rest start without it.
        let robot = RobotRuntimeConfig::new(uuid::Uuid::new_v4(), caps).with_start_warning(
            probe_robot::StartWarningConfig {
                warning_ms: 0,
                ..probe_robot::StartWarningConfig::default()
            },
        );
        RobotProcessConfig::new(robot).with_supervisor(SupervisorConfig {
            check_interval_ms: 50,
            max_stall_count: 10,
        })
    }

    #[test]
    fn a_drive_that_brakes_without_regen_reaches_the_safety_threads_envelope() {
        let config = test_process_config()
            .with_safety(SafetyThreadConfig::default())
            .with_brakes_without_regen(true);
        assert!(config.safety.power_envelope.brakes_without_regen);
        assert!(
            !test_process_config()
                .safety
                .power_envelope
                .brakes_without_regen
        );
    }

    #[tokio::test]
    async fn spawn_and_shutdown() {
        let process = RobotProcess::spawn(
            test_process_config(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );

        assert!(process.is_running());

        // Let threads warm up
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;

        process.shutdown().await.unwrap();
    }

    /// A switch or a panel refused for coming after `Initialize` leaves the robot as one
    /// without it: its mode is known and its software switch still turns.
    #[tokio::test]
    async fn a_switch_refused_after_start_up_leaves_the_mode_known() {
        use probe_robot::RobotModeState;

        let mut process = RobotProcess::spawn(
            test_process_config(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        process
            .send_command(ControlCommand::Initialize)
            .await
            .unwrap();
        let switch = TestSwitch {
            inner: probe_device::StubOperatingSwitch::new("mode", None),
            turned: std::sync::Arc::default(),
            silent: std::sync::Arc::default(),
            connected: false,
        };
        assert!(process.attach_operating_switch(switch, bms_task()).is_err());
        let panel = TestPanel {
            inner: probe_device::StubSystemPanel::new("panel", None),
            button: TestButton::default(),
            connected: false,
        };
        assert!(process.attach_system_panel(panel, bms_task()).is_err());

        let inputs = process.safety_inputs().unwrap();
        assert!(inputs.fit_panel(), "no panel is fitted");
        assert_eq!(inputs.operating_mode(), RobotModeState::Automatic);
        assert!(inputs.set_software_switch(probe_device::SwitchPosition::Manual));
        process.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn send_command_and_receive_event() {
        let process = RobotProcess::spawn(
            test_process_config(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );

        // Subscribe to events
        let mut event_rx = process.async_handle.subscribe_events();

        // Initialize
        process
            .send_command(ControlCommand::Initialize)
            .await
            .unwrap();

        let idle = async {
            loop {
                let event = event_rx.recv().await.expect("the bridge runs");
                if matches!(
                    event,
                    probe_robot::runtime::RuntimeEvent::StateChanged {
                        to: probe_robot::RobotRunState::Idle,
                        ..
                    }
                ) {
                    break;
                }
            }
        };
        // The wall clock only gives up on a process that has stopped.
        tokio::time::timeout(STALLED_WAIT, idle)
            .await
            .expect("should have received Idle state change");

        process.shutdown().await.unwrap();
    }

    // ── Stub device for integration tests ────────────────

    struct StubDevice {
        connected: bool,
    }

    impl DeviceInfo for StubDevice {
        // RATIONALE: trait signature returns `&str`, literal is acceptable for test stubs.
        #[allow(clippy::unnecessary_literal_bound)]
        fn device_id(&self) -> &str {
            "stub-dev"
        }
        fn update_rate_hz(&self) -> f64 {
            10.0
        }
        fn health(&self) -> SensorHealth {
            SensorHealth {
                status: SensorStatus::Ok,
                last_update_ms: 0,
                error_count: 0,
            }
        }
    }

    impl DeviceDriver for StubDevice {
        fn read(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
        fn write(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
    }

    impl Connectable for StubDevice {
        fn connect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
            self.connected = true;
            Ok(())
        }
        fn disconnect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
            self.connected = false;
            Ok(())
        }
        fn is_connected(&self) -> bool {
            self.connected
        }
        fn reset(&mut self) -> Result<(), DeviceError> {
            self.connected = false;
            Ok(())
        }
    }

    // ── Integration tests ──────────────────────────────────

    #[tokio::test]
    async fn spawn_with_device_and_shutdown() {
        let mut process = RobotProcess::spawn(
            test_process_config(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );

        // Add a device post-spawn
        process.device_manager().add_connectable(
            Box::new(StubDevice { connected: false }),
            DeviceTaskConfig {
                device_id: "stub-dev".into(),
                cycle_interval_ms: 5,
                reconnect: ReconnectConfig::default(),
                auto_connect: true,
            },
        );

        assert_eq!(process.device_manager().device_states().len(), 1);
        let since = std::time::Instant::now();
        while process.device_manager().device_states()[0].1 != DeviceState::Running {
            assert!(since.elapsed() < STALLED_WAIT, "the device runs");
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }

        // Shutdown should clean up everything
        process.shutdown().await.unwrap();
    }

    #[tokio::test]
    // RATIONALE: literal pass-through — the injected axis literal is
    // republished verbatim through the shared command, so byte-exact
    // equality is the intended assertion.
    #[allow(clippy::float_cmp)]
    async fn spawn_with_joystick_and_shutdown() {
        use crate::joystick_thread::JoystickThreadConfig;
        use probe_device::{JoyStick, JoystickCapability, JoystickState, StubJoystick};

        let mut process = RobotProcess::spawn(
            test_process_config(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );

        assert!(process.joystick_command().is_none());

        // Configure an engaged joystick, then attach it post-spawn.
        let mut stub = StubJoystick::new("joy-1", JoystickCapability::all());
        stub.set_state(JoystickState {
            left_stick: JoyStick::sanitized(0.5, 0.0),
            deadman: true,
            ..JoystickState::NEUTRAL
        });
        process.attach_joystick(
            stub,
            JoystickThreadConfig {
                interval_ms: 5,
                stale_ticks: 3,
                connect_timeout_ms: 50,
                auto_connect: true,
            },
        );

        let command = process.joystick_command().expect("joystick attached");
        assert!(
            robot_until(&process, || command.is_active()).await,
            "expected active manual command"
        );
        assert_eq!(command.state().left_stick.x, 0.5);

        // Shutdown joins the joystick thread and leaves a neutral command.
        process.shutdown().await.unwrap();
        assert_eq!(
            command.get(),
            crate::joystick_thread::JoystickCommand::NEUTRAL
        );
    }

    #[tokio::test]
    async fn spawn_with_attachment_runtime_and_shutdown() {
        use crate::attachment_runtime::{
            AttachmentCommand, AttachmentRuntime, AttachmentRuntimeConfig,
        };
        use crate::control_runtime::RuntimeMode;
        use crate::teleop::{AttachmentAction, PermissiveInterlock};
        use probe_attachment::{LiftCapability, StubLift};

        let mut process = RobotProcess::spawn(
            test_process_config(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );

        assert!(process.attachment_handles().is_empty());

        // Attach a Direct-Control lift sub-runtime post-spawn.
        process.attach_attachment_runtime(
            AttachmentRuntime::lift("fork-1", StubLift::new("lift-1", LiftCapability::all())),
            Box::new(PermissiveInterlock),
            AttachmentRuntimeConfig {
                attachment_id: "fork-1".into(),
                cycle_interval_ms: 5,
            },
        );

        // Drive the lift up via the runtime's command channel.
        assert_eq!(process.attachment_handles().len(), 1);
        process.attachment_handles()[0]
            .send(AttachmentCommand::Action(AttachmentAction::LiftUp))
            .unwrap();

        let handle = &process.attachment_handles()[0];
        assert_eq!(handle.attachment_id(), "fork-1");
        let active = || handle.mode() == RuntimeMode::Active && handle.heartbeat().count() > 0;
        assert!(robot_until(&process, active).await, "the lift is driven");

        // Shutdown joins the attachment task (actuator brought to safe rest).
        process.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn spawn_with_recording_and_maintenance_and_shutdown() {
        use probe_recording::{MaintenanceRecord, MemorySink, MemoryStore, RecordPoint};
        use std::sync::Arc;

        // Shared sinks: hand a Box to the process, keep an Arc to inspect.
        let sink = Arc::new(MemorySink::new());
        let store = Arc::new(MemoryStore::new());

        let mut process = RobotProcess::spawn(
            test_process_config(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );

        assert!(process.recording().is_none());
        assert!(process.maintenance().is_none());

        process.attach_recording(
            Box::new(RecSink(sink.clone())),
            crate::recording::RecordingConfig {
                channel_capacity: 16,
                batch_size: 4,
                flush_interval_ms: 5,
            },
        );
        process.attach_maintenance(
            Box::new(MntStore(store.clone())),
            crate::maintenance::MaintenanceConfig {
                channel_capacity: 16,
                batch_size: 4,
                flush_interval_ms: 5,
            },
        );

        assert!(
            process
                .recording()
                .expect("recording attached")
                .submit(RecordPoint::new("pose").field("x", 1.0_f64))
        );
        assert!(
            process
                .maintenance()
                .expect("maintenance attached")
                .submit(MaintenanceRecord::new("lift-1", 3.0, 2, 0, 1_000))
        );

        // Shutdown joins both tasks last; the final drain flushes the tail.
        process.shutdown().await.unwrap();
        assert_eq!(sink.len(), 1);
        assert_eq!(store.len(), 1);
    }

    // Shared-sink test adapters.
    struct RecSink(std::sync::Arc<probe_recording::MemorySink>);
    #[async_trait::async_trait]
    impl probe_recording::RecordingSink for RecSink {
        async fn write(
            &self,
            points: &[probe_recording::RecordPoint],
        ) -> Result<(), probe_recording::RecordingError> {
            self.0.write(points).await
        }
    }
    struct MntStore(std::sync::Arc<probe_recording::MemoryStore>);
    #[async_trait::async_trait]
    impl probe_recording::MaintenanceStore for MntStore {
        async fn upsert(
            &self,
            records: &[probe_recording::MaintenanceRecord],
        ) -> Result<(), probe_recording::MaintenanceError> {
            self.0.upsert(records).await
        }
    }

    #[tokio::test]
    async fn pose_updates_via_async() {
        let process = RobotProcess::spawn(
            test_process_config(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );

        let motion_rx = &process.async_handle.motion_rx;

        // Wait for motion to be published
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;

        let pose = motion_rx.borrow().pose;
        // Should be near origin (robot hasn't moved)
        assert!(
            pose.x.abs() < 1.0 && pose.y.abs() < 1.0,
            "pose should be near origin: {pose:?}",
        );

        process.shutdown().await.unwrap();
    }

    /// A BMS on a device thread: its state of charge comes from the test, and it goes
    /// silent (every read fails) when the test says so.
    struct TestBms {
        inner: probe_device::bms::StubBms,
        soc_percent: std::sync::Arc<std::sync::atomic::AtomicU32>,
        silent: std::sync::Arc<std::sync::atomic::AtomicBool>,
        connected: bool,
        at_ms: u64,
        /// Reports charging at 10 A.
        charging: bool,
        /// Answers its cycles without ever giving a frame.
        frameless: bool,
        /// Capabilities it declares beyond what its frames fill.
        declared: probe_device::bms::BmsCapability,
    }

    impl TestBms {
        fn new() -> (
            Self,
            std::sync::Arc<std::sync::atomic::AtomicU32>,
            std::sync::Arc<std::sync::atomic::AtomicBool>,
        ) {
            let soc = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(50));
            let silent = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            (
                Self {
                    inner: probe_device::bms::StubBms::new(
                        "bms",
                        probe_device::bms::BmsCapability::empty(),
                        4,
                        20.0,
                    ),
                    soc_percent: soc.clone(),
                    silent: silent.clone(),
                    connected: false,
                    at_ms: 0,
                    charging: false,
                    frameless: false,
                    declared: probe_device::bms::BmsCapability::empty(),
                },
                soc,
                silent,
            )
        }
    }

    impl DeviceInfo for TestBms {
        fn device_id(&self) -> &str {
            self.inner.device_id()
        }
        fn update_rate_hz(&self) -> f64 {
            self.inner.update_rate_hz()
        }
        fn health(&self) -> SensorHealth {
            self.inner.health()
        }
    }

    impl DeviceDriver for TestBms {
        fn read(&mut self) -> Result<(), DeviceError> {
            if self.silent.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(DeviceError::Timeout);
            }
            if self.frameless {
                return Ok(());
            }
            self.at_ms += 1;
            let mut frame = probe_device::bms::StubBms::idle_frame(
                probe_device::bms::BmsCapability::empty(),
                4,
                3.7,
                self.at_ms,
            );
            #[allow(clippy::cast_precision_loss)]
            {
                frame.soc_reported =
                    self.soc_percent.load(std::sync::atomic::Ordering::Relaxed) as f32 / 100.0;
            }
            if self.charging {
                frame.charge_state = probe_device::bms::ChargeState::Charging;
                frame.pack_current_a = -10.0;
            }
            self.inner.set_telemetry(frame);
            Ok(())
        }
        fn write(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
    }

    impl Connectable for TestBms {
        fn connect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
            if self.silent.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(DeviceError::Timeout);
            }
            self.connected = true;
            Ok(())
        }
        fn disconnect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
            self.connected = false;
            Ok(())
        }
        fn is_connected(&self) -> bool {
            self.connected
        }
        fn reset(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
    }

    impl probe_device::bms::BmsPort for TestBms {
        fn capabilities(&self) -> probe_device::bms::BmsCapability {
            self.inner.capabilities() | self.declared
        }
        fn cell_count(&self) -> u32 {
            self.inner.cell_count()
        }
        fn latest_telemetry(&self) -> Option<&probe_device::bms::BmsTelemetry> {
            self.inner.latest_telemetry()
        }
    }

    fn bms_task() -> DeviceTaskConfig {
        DeviceTaskConfig {
            device_id: "bms".into(),
            cycle_interval_ms: 20,
            reconnect: ReconnectConfig {
                retry_interval_ms: 20,
                max_connect_retries: u32::MAX,
                ..ReconnectConfig::default()
            },
            auto_connect: true,
        }
    }

    /// How long, in the robot's time, a test waits for its control loop to show an
    /// outcome.
    const ROBOT_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

    /// The wall time after which a control loop that stopped ticking is given up on.
    const STALLED_WAIT: std::time::Duration = std::time::Duration::from_mins(1);

    /// How many times the control loop has ticked so far, and its period.
    fn control_ticks(process: &RobotProcess) -> (u64, std::time::Duration) {
        let (_, stats) = process
            .tick_stats()
            .into_iter()
            .find(|(name, _)| name == "ControlThread")
            .expect("every process runs a control loop");
        let summary = stats.summary();
        (
            summary.ticks,
            std::time::Duration::from_micros(summary.interval_us),
        )
    }

    /// Waits up to [`ROBOT_WAIT`] of the robot's time for `check`, counted in the
    /// control loop's ticks rather than on the wall clock.
    ///
    /// A host that runs the loop late stalls it, and the loop does not make the
    /// lost time up, so on a slow host the robot takes longer than its own time to
    /// get anywhere; a wall-clock bound fails a robot that is only slow there. A
    /// loop that stops ticking altogether is given up on after [`STALLED_WAIT`].
    async fn robot_until(process: &RobotProcess, mut check: impl FnMut() -> bool) -> bool {
        let started = std::time::Instant::now();
        let (from, period) = control_ticks(process);
        let period = if period.is_zero() {
            std::time::Duration::from_millis(20)
        } else {
            period
        };
        let budget = u64::try_from(ROBOT_WAIT.as_micros() / period.as_micros()).unwrap_or(u64::MAX);
        loop {
            if check() {
                return true;
            }
            let (ticks, _) = control_ticks(process);
            if ticks.saturating_sub(from) >= budget || started.elapsed() >= STALLED_WAIT {
                return false;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }

    /// Lets the control loop run `ms` of the robot's time, however long the host takes.
    async fn robot_runs(process: &RobotProcess, ms: u64) {
        let started = std::time::Instant::now();
        let (from, period) = control_ticks(process);
        let ticks = std::time::Duration::from_millis(ms)
            .as_micros()
            .div_ceil(period.as_micros().max(1));
        while u128::from(control_ticks(process).0 - from) < ticks {
            assert!(started.elapsed() < STALLED_WAIT, "the control loop stalled");
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    }

    /// Waits up to [`ROBOT_WAIT`] for the raised alarms to satisfy `check`.
    async fn alarms_until(
        process: &RobotProcess,
        check: impl Fn(&probe_robot::ActiveAlarms) -> bool,
    ) -> bool {
        robot_until(process, || check(&process.async_handle.alarms_rx.borrow())).await
    }

    /// Waits up to [`ROBOT_WAIT`] for the published duty to satisfy `check`.
    async fn duty_until(
        process: &RobotProcess,
        check: impl Fn(&crate::control_thread::DutySample) -> bool,
    ) -> bool {
        robot_until(process, || check(&process.async_handle.duty_rx.borrow())).await
    }

    use probe_robot::runtime::RuntimeEvent;

    /// A system panel whose reset button the test holds and lets go, and whose link
    /// the test breaks and mends.
    struct TestPanel {
        inner: probe_device::StubSystemPanel,
        button: TestButton,
        connected: bool,
    }

    /// The test's hand on a [`TestPanel`].
    #[derive(Clone, Default)]
    struct TestButton {
        pressed: std::sync::Arc<std::sync::atomic::AtomicBool>,
        /// The panel fails every read and connect while set.
        failing: std::sync::Arc<std::sync::atomic::AtomicBool>,
        /// How many of the panel's reads found the button held.
        held_reads: std::sync::Arc<std::sync::atomic::AtomicU64>,
    }

    impl TestButton {
        fn set(flag: &std::sync::atomic::AtomicBool, value: bool) {
            flag.store(value, std::sync::atomic::Ordering::Relaxed);
        }

        fn failing(&self) -> bool {
            self.failing.load(std::sync::atomic::Ordering::Relaxed)
        }

        fn lost() -> DeviceError {
            DeviceError::Transport("the test broke the panel's link".into())
        }
    }

    impl DeviceInfo for TestPanel {
        fn device_id(&self) -> &str {
            self.inner.device_id()
        }
        fn update_rate_hz(&self) -> f64 {
            self.inner.update_rate_hz()
        }
        fn health(&self) -> SensorHealth {
            self.inner.health()
        }
    }

    impl DeviceDriver for TestPanel {
        fn read(&mut self) -> Result<(), DeviceError> {
            if self.button.failing() {
                return Err(TestButton::lost());
            }
            let pressed = self
                .button
                .pressed
                .load(std::sync::atomic::Ordering::Relaxed);
            self.inner.set_pressed(Some(pressed));
            if pressed {
                self.button
                    .held_reads
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            Ok(())
        }
        fn write(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
    }

    impl Connectable for TestPanel {
        fn connect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
            if self.button.failing() {
                return Err(TestButton::lost());
            }
            self.connected = true;
            Ok(())
        }
        fn disconnect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
            self.connected = false;
            Ok(())
        }
        fn is_connected(&self) -> bool {
            self.connected
        }
        fn reset(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
    }

    impl probe_device::SystemPanelPort for TestPanel {
        fn reset_pressed(&self) -> Option<bool> {
            probe_device::SystemPanelPort::reset_pressed(&self.inner)
        }
    }

    /// A device past those the safety thread can watch is refused before anything of it is
    /// kept: no thread runs for it, and the robot is not taken to have the switch or panel.
    #[tokio::test]
    async fn a_device_there_is_no_room_to_watch_leaves_nothing_behind() {
        let mut process = RobotProcess::spawn(
            test_process_config().with_battery_from_device(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        let named = |id: String| DeviceTaskConfig {
            device_id: id,
            ..bms_task()
        };
        for n in 0..crate::safety_thread::MAX_WATCHED_DEVICES {
            let sensor = TestPayloadSensor {
                inner: probe_device::StubPayloadSensor::new("load", None),
                set: std::sync::Arc::default(),
                connected: false,
            };
            process
                .attach_payload_sensor(sensor, named(format!("load-{n}")))
                .expect("there is room");
        }
        let devices = process.device_manager.device_count();
        let panel = TestPanel {
            inner: probe_device::StubSystemPanel::new("panel", None),
            button: TestButton::default(),
            connected: false,
        };
        let switch = TestSwitch {
            inner: probe_device::StubOperatingSwitch::new("switch", None),
            turned: std::sync::Arc::default(),
            silent: std::sync::Arc::default(),
            connected: false,
        };
        let imu = TestImu {
            inner: probe_device::StubImu::new_6dof("imu", 50.0),
            broken: std::sync::Arc::default(),
            reads: 0,
            connected: false,
        };
        let refused = [
            process.attach_system_panel(panel, named("panel".into())),
            process.attach_operating_switch(switch, named("switch".into())),
            process.attach_brake(TestBrake::new(), named("brake".into())),
            process.attach_imu(imu, named("imu".into())),
            process.attach_bms(TestBms::new().0, named("bms".into())),
        ];
        assert!(refused.iter().all(Result::is_err));
        assert!(process.imu_feed.is_some(), "no IMU was taken for attached");
        assert!(process.battery_feed.is_some(), "nor a BMS");
        let inputs = process.safety_inputs().expect("running");
        assert!(inputs.fit_panel(), "no panel was noted as fitted");
        assert!(inputs.fit_switch(), "no switch was noted as fitted");
        assert!(inputs.fit_brake(), "no brake was noted as fitted");
        assert_eq!(
            process.device_manager.device_count(),
            devices,
            "no thread was started"
        );
    }

    /// A process with a panel whose long press is `long_press_ms`; `agent` says an
    /// agent starts the server again. Returns the process, the button and the event
    /// receiver.
    async fn with_panel(
        agent: bool,
        long_press_ms: u64,
    ) -> (
        RobotProcess,
        TestButton,
        tokio::sync::broadcast::Receiver<RuntimeEvent>,
    ) {
        let mut process = RobotProcess::spawn(
            test_process_config().with_system_reset(crate::SystemResetConfig {
                long_press_ms,
                agent,
            }),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        let button = TestButton::default();
        process
            .attach_system_panel(
                TestPanel {
                    inner: probe_device::StubSystemPanel::new("panel", None),
                    button: button.clone(),
                    connected: false,
                },
                DeviceTaskConfig {
                    device_id: "panel".into(),
                    ..bms_task()
                },
            )
            .unwrap();
        let events = process.async_handle.subscribe_events();
        process
            .send_command(ControlCommand::Initialize)
            .await
            .unwrap();
        assert!(duty_until(&process, |d| d.run == probe_robot::RobotRunState::Idle).await);
        (process, button, events)
    }

    /// Holds the button for `ms`, then lets it go.
    async fn press(button: &TestButton, ms: u64) {
        TestButton::set(&button.pressed, true);
        tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
        TestButton::set(&button.pressed, false);
    }

    /// Presses the button and lets it go once the control loop has seen it held: the
    /// panel has read it down twice, so the first read has reached the loop's inputs
    /// (a read is counted before it is stored), and the loop has ticked twice since,
    /// the first of which may have begun before that. A press held for a set time
    /// instead can fall between two ticks of a loop that a slow host runs late.
    async fn tap(process: &RobotProcess, button: &TestButton) {
        TestButton::set(&button.pressed, true);
        let read = robot_until(process, || {
            button.held_reads.load(std::sync::atomic::Ordering::Relaxed) >= 2
        })
        .await;
        assert!(read, "the panel never read the button held");
        let (from, _) = control_ticks(process);
        assert!(
            robot_until(process, || control_ticks(process).0 >= from + 2).await,
            "the control loop stopped"
        );
        TestButton::set(&button.pressed, false);
    }

    /// The next system-reset event within [`ROBOT_WAIT`].
    async fn system_reset_event(
        process: &RobotProcess,
        events: &mut tokio::sync::broadcast::Receiver<RuntimeEvent>,
    ) -> Option<RuntimeEvent> {
        use tokio::sync::broadcast::error::TryRecvError;
        let mut found = None;
        robot_until(process, || {
            loop {
                match events.try_recv() {
                    Ok(
                        event @ (RuntimeEvent::SystemResetRequested
                        | RuntimeEvent::SystemResetRefused { .. }),
                    ) => {
                        found = Some(event);
                        return true;
                    }
                    Ok(_) | Err(TryRecvError::Lagged(_)) => {}
                    Err(TryRecvError::Empty | TryRecvError::Closed) => return false,
                }
            }
        })
        .await;
        found
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_long_press_set_anew_reaches_the_reset_button() {
        // Far longer than the press below, however late a slow host lets it go.
        let (process, button, mut events) = with_panel(true, 600_000).await;
        process
            .send_command(ControlCommand::SetLongPress(100))
            .await
            .unwrap();
        let (from, _) = control_ticks(&process);
        assert!(robot_until(&process, || control_ticks(&process).0 >= from + 2).await);
        press(&button, 400).await;
        assert!(system_reset_event(&process, &mut events).await.is_some());
        process.shutdown().await.unwrap();
    }

    /// An alarm graded a pause while the robot runs pauses it: the control loop goes by
    /// the table it is handed as the safety loop does.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_alarm_table_set_anew_reaches_the_control_loop() {
        let (mut process, _button, _events) = with_panel(false, 10_000).await;
        let mut judge = process.take_judge().expect("not taken yet");
        assert!(process.take_judge().is_none(), "one writer");
        let sender = process.async_handle.sender();
        let paused = || process.async_handle.duty_rx.borrow().paused;
        sender.set_fleet_link_lost(true);
        let lost = codes::FLEET_LINK_LOST;
        assert!(
            robot_until(&process, || process
                .async_handle
                .alarms_rx
                .borrow()
                .contains(lost))
            .await
        );
        assert!(!paused(), "a caution by the catalog");
        let by = sender.judged().now();
        judge.judge_by(crate::JudgedBy {
            alarm_table: by
                .alarm_table
                .with_grade(lost, probe_robot::AlarmGrade::Danger),
            ..by
        });
        assert!(robot_until(&process, paused).await);
        process.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_short_press_of_the_reset_button_resets_the_alarms() {
        // The long press is far off: how long the tap is held depends on the host.
        let (process, button, _events) = with_panel(true, 10_000).await;
        process
            .send_command(ControlCommand::EmergencyStop)
            .await
            .unwrap();
        assert!(
            duty_until(&process, |d| d.fault
                == probe_robot::RobotFaultState::EmergencyStop)
            .await
        );
        tap(&process, &button).await;
        assert!(duty_until(&process, |d| d.fault == probe_robot::RobotFaultState::None).await);
        process.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_long_press_resets_a_robot_that_needs_recovery_and_not_one_at_work_in_automatic() {
        use probe_robot::system_reset::SystemResetRefusal;

        let (process, button, mut events) = with_panel(true, 300).await;
        press(&button, 500).await;
        assert!(matches!(
            system_reset_event(&process, &mut events).await,
            Some(RuntimeEvent::SystemResetRefused {
                reason: SystemResetRefusal::AutomaticWithNothingToRecover
            })
        ));

        process
            .send_command(ControlCommand::EmergencyStop)
            .await
            .unwrap();
        assert!(
            duty_until(&process, |d| d.fault
                == probe_robot::RobotFaultState::EmergencyStop)
            .await
        );
        press(&button, 500).await;
        assert!(matches!(
            system_reset_event(&process, &mut events).await,
            Some(RuntimeEvent::SystemResetRequested)
        ));
        assert_eq!(
            process.async_handle.duty_rx.borrow().fault,
            probe_robot::RobotFaultState::EmergencyStop,
            "a long press is no alarm reset"
        );
        process.shutdown().await.unwrap();
    }

    /// The button let go while the panel was lost, for longer than the long press, asks
    /// for nothing once the panel is back: the time it went unread is no press. A new
    /// press is timed from when it is read.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_press_the_panel_lost_asks_for_nothing_once_it_is_back() {
        let (process, button, mut events) = with_panel(true, 300).await;
        process
            .send_command(ControlCommand::EmergencyStop)
            .await
            .unwrap();
        assert!(
            duty_until(&process, |d| d.fault
                == probe_robot::RobotFaultState::EmergencyStop)
            .await
        );
        TestButton::set(&button.pressed, true);
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        TestButton::set(&button.failing, true);
        TestButton::set(&button.pressed, false);
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        TestButton::set(&button.failing, false);
        assert!(system_reset_event(&process, &mut events).await.is_none());
        assert_eq!(
            process.async_handle.duty_rx.borrow().fault,
            probe_robot::RobotFaultState::EmergencyStop,
            "nor an alarm reset"
        );

        press(&button, 500).await;
        assert!(matches!(
            system_reset_event(&process, &mut events).await,
            Some(RuntimeEvent::SystemResetRequested)
        ));
        process.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_robot_no_agent_would_start_again_refuses_a_system_reset() {
        use probe_robot::system_reset::SystemResetRefusal;

        let (process, button, mut events) = with_panel(false, 300).await;
        process
            .send_command(ControlCommand::EmergencyStop)
            .await
            .unwrap();
        press(&button, 500).await;
        assert!(matches!(
            system_reset_event(&process, &mut events).await,
            Some(RuntimeEvent::SystemResetRefused {
                reason: SystemResetRefusal::NoAgent
            })
        ));
        process.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn start_up_ends_once_every_device_has_answered() {
        let mut process = RobotProcess::spawn(
            test_process_config().with_battery_from_device(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        process.attach_bms(TestBms::new().0, bms_task()).unwrap();
        process
            .send_command(ControlCommand::Initialize)
            .await
            .unwrap();
        assert!(
            duty_until(&process, |d| d.run == probe_robot::RobotRunState::Idle
                && d.fault == probe_robot::RobotFaultState::None)
            .await
        );
        process.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_bms_that_declares_a_temperature_and_sends_none_raises_the_temperature_fault() {
        use probe_robot::alarm::codes;
        let mut process = RobotProcess::spawn(
            test_process_config().with_battery_from_device(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        let (mut bms, _soc, _silent) = TestBms::new();
        bms.declared = probe_device::bms::BmsCapability::PACK_TEMPERATURE;
        process.attach_bms(bms, bms_task()).unwrap();
        assert!(alarms_until(&process, |a| a.contains(codes::BATTERY_TEMP_INVALID)).await);
        process.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_charging_bms_adds_its_charge_to_the_tally_and_an_idle_one_does_not() {
        for charging in [false, true] {
            let mut process = RobotProcess::spawn(
                test_process_config().with_battery_from_device(),
                Box::new(StubLocalization::new(Pose::ORIGIN)),
                Box::new(StubNavigation::new()),
                Box::new(StubPerception::new()),
            );
            let (mut bms, _soc, _silent) = TestBms::new();
            bms.charging = charging;
            process.attach_bms(bms, bms_task()).unwrap();
            let tally = std::sync::Arc::clone(&process.async_handle.tally);
            if charging {
                let counted = || tally.charges() == 1 && tally.charge_ah() > 0.0;
                assert!(
                    robot_until(&process, counted).await,
                    "the charge is counted"
                );
            } else {
                tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            }
            process.shutdown().await.unwrap();
            if charging {
                assert_eq!(tally.charges(), 1);
                assert!(tally.charge_s() > 0.0 && tally.charge_ah() > 0.0);
            } else {
                assert_eq!(tally.charges(), 0);
                assert!(tally.charge_ah().abs() < f64::EPSILON);
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_device_attached_after_initialize_is_refused_before_its_thread_starts() {
        let mut process = RobotProcess::spawn(
            test_process_config().with_battery_from_device(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        process
            .send_command(ControlCommand::Initialize)
            .await
            .unwrap();
        let refused = process
            .attach_bms(TestBms::new().0, bms_task())
            .unwrap_err();
        assert!(
            refused.to_string().contains("before Initialize"),
            "{refused}"
        );
        assert!(process.device_manager().device_states().is_empty());
        process.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_bms_that_answers_its_cycles_without_telemetry_never_answered() {
        use probe_robot::alarm::codes;

        let mut process = RobotProcess::spawn(
            test_process_config().with_battery_from_device(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        let (mut bms, _soc, _silent) = TestBms::new();
        bms.frameless = true;
        process.set_device_boot(
            "bms",
            DeviceBoot {
                first_answer: Some(std::time::Duration::from_millis(600)),
                rail: PowerRail::Control,
                self_test: None,
            },
        );
        process.attach_bms(bms, bms_task()).unwrap();
        process
            .send_command(ControlCommand::Initialize)
            .await
            .unwrap();

        assert!(alarms_until(&process, |a| a.contains(codes::BMS_NO_REPORT_AT_BOOT)).await);
        assert!(
            duty_until(&process, |d| d.run == probe_robot::RobotRunState::Idle
                && d.fault == probe_robot::RobotFaultState::Fault)
            .await
        );
        assert!(
            !process
                .async_handle
                .alarms_rx
                .borrow()
                .contains(codes::BMS_COMMUNICATION_LOST),
            "its cycles keep it from being lost"
        );
        process.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_device_that_never_answers_ends_start_up_in_a_fault_a_late_answer_does_not_clear() {
        use probe_robot::alarm::codes;

        let mut process = RobotProcess::spawn(
            test_process_config().with_battery_from_device(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        let (bms, _soc, silent) = TestBms::new();
        silent.store(true, std::sync::atomic::Ordering::Relaxed);
        process.set_device_boot(
            "bms",
            DeviceBoot {
                first_answer: Some(std::time::Duration::from_secs(2)),
                rail: PowerRail::Control,
                self_test: None,
            },
        );
        process.attach_bms(bms, bms_task()).unwrap();
        process
            .send_command(ControlCommand::Initialize)
            .await
            .unwrap();

        // Waited for, not lost: no communication loss while its time runs.
        let watched = || {
            let check = process.async_handle.self_check_rx.borrow();
            check.step(probe_robot::CheckItem::DevicesAnswer).is_some()
        };
        assert!(
            robot_until(&process, watched).await,
            "the device is waited for"
        );
        robot_runs(&process, 300).await;
        assert!(
            !process
                .async_handle
                .alarms_rx
                .borrow()
                .contains(codes::BMS_COMMUNICATION_LOST)
        );
        assert_eq!(
            process.async_handle.duty_rx.borrow().run,
            probe_robot::RobotRunState::Initializing
        );
        let answers = |process: &RobotProcess| {
            let check = *process.async_handle.self_check_rx.borrow();
            (
                check.finished,
                *check
                    .step(probe_robot::CheckItem::DevicesAnswer)
                    .expect("a watched device"),
            )
        };
        let (finished, step) = answers(&process);
        assert!(!finished);
        assert_eq!(step.state, probe_robot::StepState::Running);
        assert_eq!(step.waiting_for, probe_robot::DeviceSet::NONE.with(0));
        assert_eq!(step.limit_ms, Some(2_000), "the BMS's time");

        assert!(alarms_until(&process, |a| a.contains(codes::BMS_NO_REPORT_AT_BOOT)).await);
        assert!(
            duty_until(&process, |d| d.run == probe_robot::RobotRunState::Idle
                && d.fault == probe_robot::RobotFaultState::Fault)
            .await
        );
        assert!(
            robot_until(&process, || answers(&process).0).await,
            "start-up is over, failed"
        );
        let (_, step) = answers(&process);
        assert_eq!(step.state, probe_robot::StepState::Failed);
        assert_eq!(step.code, Some(codes::BMS_NO_REPORT_AT_BOOT));

        silent.store(false, std::sync::atomic::Ordering::Relaxed);
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        assert!(
            process
                .async_handle
                .alarms_rx
                .borrow()
                .contains(codes::BMS_NO_REPORT_AT_BOOT)
        );
        assert_eq!(
            process.async_handle.duty_rx.borrow().fault,
            probe_robot::RobotFaultState::Fault
        );
        process.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn each_real_time_thread_records_how_its_ticks_keep_their_deadlines() {
        let mut process = RobotProcess::spawn(
            test_process_config().with_battery_from_device(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        process.attach_bms(TestBms::new().0, bms_task()).unwrap();
        let stats = process.tick_stats();
        let names: Vec<&str> = stats.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["SafetyThread", "ControlThread", "bms"]);
        assert!(
            robot_until(&process, || stats
                .iter()
                .all(|(_, ticks)| ticks.summary().ticks > 3))
            .await,
            "every thread ticks"
        );
        // A live thread's tick can land between the counters a summary reads one
        // by one, so they are compared once every thread has stopped.
        process.shutdown().await.unwrap();
        for (name, ticks) in &stats {
            let s = ticks.summary();
            assert!(s.ticks > 3, "{name}: {s:?}");
            assert!(s.interval_us > 0, "{name}: {s:?}");
            assert_eq!(s.exec.samples, s.ticks, "{name}");
            assert!(s.response.samples + 1 >= s.ticks, "{name}: {s:?}");
            assert!(s.wake.samples > 0, "{name}: {s:?}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_bms_device_feeds_the_safety_thread_and_its_silence_pauses_the_robot() {
        use probe_robot::alarm::codes;

        let mut process = RobotProcess::spawn(
            test_process_config().with_battery_from_device(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        let (bms, soc, silent) = TestBms::new();
        process.attach_bms(bms, bms_task()).unwrap();
        assert!(
            process.attach_bms(TestBms::new().0, bms_task()).is_err(),
            "one BMS feeds the battery"
        );

        // A healthy pack at 50 %: nothing raised.
        assert!(alarms_until(&process, |a| a.iter().next().is_none()).await);

        // The device's own level reaches the safety thread.
        soc.store(6, std::sync::atomic::Ordering::Relaxed);
        assert!(alarms_until(&process, |a| a.contains(codes::BATTERY_SOC_DANGER)).await);
        soc.store(50, std::sync::atomic::Ordering::Relaxed);
        assert!(alarms_until(&process, |a| !a.contains(codes::BATTERY_SOC_DANGER)).await);

        // Silence past the stale time raises the device's communication loss.
        silent.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(alarms_until(&process, |a| a.contains(codes::BMS_COMMUNICATION_LOST)).await);
        silent.store(false, std::sync::atomic::Ordering::Relaxed);
        assert!(alarms_until(&process, |a| !a.contains(codes::BMS_COMMUNICATION_LOST)).await);

        process.shutdown().await.unwrap();
    }

    /// A robot whose battery is a device reports no charge until the device has given
    /// its first frame: the level its battery starts at is a placeholder, and a fleet
    /// that read it would see the charge fall as the first frame came in. Nor does it
    /// once the device falls silent, until it answers again: the last level grows old and
    /// would pass for the battery's. A simulated battery has its level from the first tick.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_battery_device_that_does_not_answer_reports_no_charge() {
        use std::sync::atomic::Ordering::Relaxed;

        let mut process = RobotProcess::spawn(
            test_process_config().with_battery_from_device(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        let (bms, _soc, silent) = TestBms::new();
        silent.store(true, Relaxed);
        process.attach_bms(bms, bms_task()).unwrap();
        let (from, _) = control_ticks(&process);
        assert!(robot_until(&process, || control_ticks(&process).0 >= from + 10).await);
        assert_eq!(process.async_handle.duty_rx.borrow().battery, None);

        silent.store(false, Relaxed);
        assert!(
            duty_until(&process, |d| d
                .battery
                .is_some_and(|level| (level - 0.5).abs() < 1e-6))
            .await,
            "the device's level once it answers"
        );
        silent.store(true, Relaxed);
        assert!(duty_until(&process, |d| d.battery.is_none()).await);
        silent.store(false, Relaxed);
        assert!(duty_until(&process, |d| d.battery.is_some()).await);
        process.shutdown().await.unwrap();

        let simulated = RobotProcess::spawn(
            test_process_config(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        assert!(duty_until(&simulated, |d| d.battery.is_some()).await);
        simulated.shutdown().await.unwrap();
    }

    /// A safety scanner on a device thread whose fields the test breaches, which
    /// confirms every field set it is asked for and goes silent when told.
    struct TestScanner {
        inner: probe_device::protective_stop::StubProtectiveStop,
        breach: std::sync::Arc<ScannerBreach>,
        connected: bool,
    }

    #[derive(Default)]
    struct ScannerBreach {
        estop: std::sync::atomic::AtomicBool,
        software_protective: std::sync::atomic::AtomicBool,
        warnings: std::sync::atomic::AtomicU16,
        silent: std::sync::atomic::AtomicBool,
    }

    impl TestScanner {
        fn new(capabilities: ProtectiveStopCapability) -> (Self, std::sync::Arc<ScannerBreach>) {
            let breach = std::sync::Arc::new(ScannerBreach::default());
            (
                Self {
                    inner: probe_device::protective_stop::StubProtectiveStop::new(
                        "scanner",
                        capabilities,
                    ),
                    breach: breach.clone(),
                    connected: false,
                },
                breach,
            )
        }
    }

    impl DeviceInfo for TestScanner {
        fn device_id(&self) -> &str {
            self.inner.device_id()
        }
        fn update_rate_hz(&self) -> f64 {
            self.inner.update_rate_hz()
        }
        fn health(&self) -> SensorHealth {
            self.inner.health()
        }
    }

    impl DeviceDriver for TestScanner {
        fn read(&mut self) -> Result<(), DeviceError> {
            use std::sync::atomic::Ordering::Relaxed;
            if self.breach.silent.load(Relaxed) {
                return Err(DeviceError::Timeout);
            }
            self.inner
                .set_emergency_stop(self.breach.estop.load(Relaxed));
            self.inner.set_zone_violated(
                probe_device::protective_stop::SafetyZone::SoftwareProtective,
                self.breach.software_protective.load(Relaxed),
            );
            self.inner
                .set_warning_fields(self.breach.warnings.load(Relaxed));
            Ok(())
        }
        fn write(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
    }

    impl Connectable for TestScanner {
        fn connect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
            if self
                .breach
                .silent
                .load(std::sync::atomic::Ordering::Relaxed)
            {
                return Err(DeviceError::Timeout);
            }
            self.connected = true;
            Ok(())
        }
        fn disconnect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
            self.connected = false;
            Ok(())
        }
        fn is_connected(&self) -> bool {
            self.connected
        }
        fn reset(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
    }

    impl ProtectiveStopPort for TestScanner {
        fn capabilities(&self) -> ProtectiveStopCapability {
            self.inner.capabilities()
        }
        fn emergency_stop_active(&self) -> bool {
            self.inner.emergency_stop_active()
        }
        fn is_zone_violated(&self, zone: probe_device::protective_stop::SafetyZone) -> bool {
            self.inner.is_zone_violated(zone)
        }
        fn warning_fields_violated(&self) -> u16 {
            self.inner.warning_fields_violated()
        }
        fn active_field_set(&self) -> Option<u8> {
            self.inner.active_field_set()
        }
        fn select_field_set(&mut self, set: u8) {
            self.inner.select_field_set(set);
        }
    }

    /// Standing and reverse allow no motion (set 0), forward 0.6 m/s (set 1), rotating
    /// 0.2 m/s (set 2).
    fn field_sets() -> probe_robot::FieldSetConfig {
        use probe_robot::{FieldSet, FieldSetSpec, Situation};
        let spec = |id, max_speed, situations: &[Situation]| FieldSetSpec {
            set: FieldSet { id, max_speed },
            situations: situations.to_vec(),
            protective_m: None,
        };
        probe_robot::FieldSetConfig::new(
            &[
                spec(0, 0.0, &[Situation::Standing, Situation::Reverse]),
                spec(1, 0.6, &[Situation::Forward]),
                spec(2, 0.2, &[Situation::Rotate]),
            ],
            None,
            None,
            None,
        )
        .unwrap()
    }

    fn scanner_task() -> DeviceTaskConfig {
        DeviceTaskConfig {
            device_id: "scanner".into(),
            ..bms_task()
        }
    }

    /// Waits up to [`ROBOT_WAIT`] for the commanded speed to satisfy `check`.
    async fn speed_until(process: &RobotProcess, check: impl Fn(f64) -> bool) -> bool {
        robot_until(process, || {
            check(process.async_handle.motion_rx.borrow().speed)
        })
        .await
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_safety_scanner_sets_the_speed_and_its_fields_pause_or_slow_the_robot() {
        use probe_robot::alarm::codes;
        use std::sync::atomic::Ordering::Relaxed;

        let table = probe_robot::AlarmTable::catalog()
            .with_slow_factor(codes::SAFETY_FIELD_WARNING_1, 0.25);
        let mut process = RobotProcess::spawn(
            test_process_config()
                .with_field_sets(field_sets())
                .with_alarm_table(table)
                .with_blocked_danger_ms(200),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        let (scanner, breach) = TestScanner::new(
            ProtectiveStopCapability::ZONE_MONITORING | ProtectiveStopCapability::FIELD_SETS,
        );
        process
            .attach_safety_scanner(scanner, scanner_task())
            .unwrap();
        assert!(
            process
                .attach_safety_scanner(
                    TestScanner::new(ProtectiveStopCapability::FIELD_SETS).0,
                    scanner_task()
                )
                .is_err(),
            "one protective-stop device feeds the fields"
        );
        process
            .send_command(ControlCommand::Initialize)
            .await
            .unwrap();
        // Start-up lasts until the first pose; a start before it is refused.
        assert!(duty_until(&process, |d| d.run == probe_robot::RobotRunState::Idle).await);
        process
            .send_command(ControlCommand::StartNavigation {
                task_id: uuid::Uuid::new_v4(),
                waypoints: vec![probe_robot::types::Waypoint::new(100.0, 0.0)],
                released: None,
            })
            .await
            .unwrap();

        // The forward set, once confirmed, lets it drive, and no faster than its speed.
        assert!(
            speed_until(&process, |v| v > 0.55).await,
            "drives on the forward set"
        );
        let mut peak = 0.0_f64;
        for _ in 0..25 {
            peak = peak.max(process.async_handle.motion_rx.borrow().speed);
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(peak <= 0.6 + 1e-9, "never above the set's speed: {peak}");

        // The software protective field stops it at once; it waits out the hold.
        breach.software_protective.store(true, Relaxed);
        assert!(alarms_until(&process, |a| a.contains(codes::SAFETY_FIELD_SW_PROTECTIVE)).await);
        assert!(speed_until(&process, |v| v < 1e-9).await, "stopped");
        // The block is long once it lasts the time the robot was started with, and not by
        // the time it is set to go by since.
        assert!(alarms_until(&process, probe_robot::ActiveAlarms::blocked_long).await);
        process
            .send_command(ControlCommand::SetBlockedDanger(600_000))
            .await
            .unwrap();
        assert!(alarms_until(&process, |a| !a.blocked_long()).await);
        breach.software_protective.store(false, Relaxed);
        assert!(alarms_until(&process, |a| !a.contains(codes::SAFETY_FIELD_SW_PROTECTIVE)).await);
        let cleared = std::time::Instant::now();
        tokio::time::sleep(std::time::Duration::from_millis(1_500)).await;
        assert!(
            process.async_handle.motion_rx.borrow().speed < 1e-9,
            "still holding after the field cleared"
        );
        assert!(speed_until(&process, |v| v > 0.1).await, "moves on");
        assert!(
            cleared.elapsed() >= std::time::Duration::from_millis(2_900),
            "not before the 3 s hold: {:?}",
            cleared.elapsed()
        );

        // Warning field 1 slows it by its own factor, which scales the commanded
        // 1.5 m/s to 0.375 m/s, under the forward set's 0.6 m/s.
        assert!(speed_until(&process, |v| v > 0.55).await);
        breach.warnings.store(0b1, Relaxed);
        assert!(alarms_until(&process, |a| a.contains(codes::SAFETY_FIELD_WARNING_1)).await);
        assert!(
            speed_until(&process, |v| (v - 0.375).abs() < 0.01).await,
            "slowed: {}",
            process.async_handle.motion_rx.borrow().speed
        );
        breach.warnings.store(0, Relaxed);

        // Silence is a communication loss.
        breach.silent.store(true, Relaxed);
        assert!(alarms_until(&process, |a| a.contains(codes::SAFETY_SCANNER_COMM_LOSS)).await);

        process.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn a_safety_controller_guard_needs_a_device_that_monitors_speed() {
        let mut process = RobotProcess::spawn(
            test_process_config().with_field_sets(
                field_sets().guarded_by(probe_robot::SpeedGuard::SafetyController),
            ),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        let fields =
            ProtectiveStopCapability::ZONE_MONITORING | ProtectiveStopCapability::FIELD_SETS;
        let err = process
            .attach_safety_scanner(TestScanner::new(fields).0, scanner_task())
            .unwrap_err();
        assert!(matches!(err, RuntimeError::DeviceFeed(_)), "{err}");
        process
            .attach_safety_scanner(
                TestScanner::new(fields | ProtectiveStopCapability::SPEED_MONITORING).0,
                scanner_task(),
            )
            .unwrap();
        process.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn a_model_with_field_sets_needs_a_device_that_takes_them() {
        let mut process = RobotProcess::spawn(
            test_process_config().with_field_sets(field_sets()),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        let (scanner, _) = TestScanner::new(ProtectiveStopCapability::ZONE_MONITORING);
        let err = process
            .attach_safety_scanner(scanner, scanner_task())
            .unwrap_err();
        assert!(matches!(err, RuntimeError::DeviceFeed(_)), "{err}");
        process.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn a_confirm_timeout_must_outlast_the_path_a_set_is_confirmed_by() {
        let mut process = RobotProcess::spawn(
            test_process_config().with_field_sets(field_sets()),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        let fields =
            ProtectiveStopCapability::ZONE_MONITORING | ProtectiveStopCapability::FIELD_SETS;
        let cycle = |ms| DeviceTaskConfig {
            cycle_interval_ms: ms,
            ..scanner_task()
        };
        // Two cycles of 85 ms, the safety thread's 10 ms and the control loop's 20 ms
        // reach the 200 ms timeout.
        let err = process
            .attach_safety_scanner(TestScanner::new(fields).0, cycle(85))
            .unwrap_err();
        assert!(matches!(err, RuntimeError::DeviceFeed(_)), "{err}");
        // Refused before it took the field end: a device that fits still attaches.
        process
            .attach_safety_scanner(TestScanner::new(fields).0, cycle(80))
            .unwrap();
        process.shutdown().await.unwrap();
    }

    /// A safety scanner on a fieldbus that takes field sets and reports nothing breached.
    struct BusScanner {
        inner: probe_device::protective_stop::StubProtectiveStop,
    }

    impl BusScanner {
        fn new() -> Self {
            Self {
                inner: probe_device::protective_stop::StubProtectiveStop::new(
                    "scanner",
                    ProtectiveStopCapability::ZONE_MONITORING
                        | ProtectiveStopCapability::FIELD_SETS,
                ),
            }
        }
    }

    impl DeviceInfo for BusScanner {
        fn device_id(&self) -> &str {
            self.inner.device_id()
        }
        fn update_rate_hz(&self) -> f64 {
            self.inner.update_rate_hz()
        }
        fn health(&self) -> SensorHealth {
            self.inner.health()
        }
    }

    impl probe_device::BusSlave for BusScanner {
        fn decode(&mut self, _inputs: &[u8]) -> Result<(), DeviceError> {
            Ok(())
        }
        fn encode(&mut self, _outputs: &mut [u8]) {}
    }

    impl ProtectiveStopPort for BusScanner {
        fn capabilities(&self) -> ProtectiveStopCapability {
            self.inner.capabilities()
        }
        fn emergency_stop_active(&self) -> bool {
            self.inner.emergency_stop_active()
        }
        fn is_zone_violated(&self, zone: probe_device::protective_stop::SafetyZone) -> bool {
            self.inner.is_zone_violated(zone)
        }
        fn warning_fields_violated(&self) -> u16 {
            self.inner.warning_fields_violated()
        }
        fn active_field_set(&self) -> Option<u8> {
            self.inner.active_field_set()
        }
        fn select_field_set(&mut self, set: u8) {
            self.inner.select_field_set(set);
        }
    }

    /// A scanner on a bus is confirmed through the bus's cycle, so the bus is held to
    /// the confirm timeout as a scanner on its own thread is to its device cycle. The
    /// binding takes the field end, so each case has a process of its own.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_confirm_timeout_must_outlast_the_path_at_the_cycle_of_the_bus_a_scanner_is_on() {
        let bus_at = |ms| async move {
            let mut process = RobotProcess::spawn(
                test_process_config().with_field_sets(field_sets()),
                Box::new(StubLocalization::new(Pose::ORIGIN)),
                Box::new(StubNavigation::new()),
                Box::new(StubPerception::new()),
            );
            let (bus, _) = probe_device::StubFieldbus::new("bus", &[(1, 0)]);
            let scanner = process.bus_safety_scanner(0, BusScanner::new()).unwrap();
            let attached = process.attach_fieldbus(
                bus,
                DeviceTaskConfig {
                    cycle_interval_ms: ms,
                    ..bms_task()
                },
                vec![scanner],
            );
            process.shutdown().await.unwrap();
            attached
        };
        // Two cycles of 85 ms, the safety thread's 10 ms and the control loop's 20 ms
        // reach the 200 ms timeout.
        let err = bus_at(85).await.unwrap_err();
        assert!(matches!(err, RuntimeError::DeviceFeed(_)), "{err}");
        bus_at(80).await.unwrap();
    }

    /// The cycle and the selected set of every write, in order.
    type Writes = std::sync::Arc<std::sync::Mutex<Vec<(u32, Option<u8>)>>>;

    /// A protective-stop device that has set 3 asked for as its third cycle reads, as
    /// the control loop may between a cycle's read and its write, and records its
    /// writes.
    struct AskingScanner {
        inner: probe_device::protective_stop::StubProtectiveStop,
        inputs: std::sync::Arc<crate::safety_thread::SafetyInputs>,
        selected: Option<u8>,
        reads: u32,
        sent: Writes,
        connected: bool,
    }

    impl DeviceInfo for AskingScanner {
        fn device_id(&self) -> &str {
            self.inner.device_id()
        }
        fn update_rate_hz(&self) -> f64 {
            self.inner.update_rate_hz()
        }
        fn health(&self) -> SensorHealth {
            self.inner.health()
        }
    }

    impl DeviceDriver for AskingScanner {
        fn read(&mut self) -> Result<(), DeviceError> {
            self.reads += 1;
            if self.reads == 3 {
                self.inputs.request_field_set(Some(3));
            }
            Ok(())
        }
        fn write(&mut self) -> Result<(), DeviceError> {
            self.sent.lock().unwrap().push((self.reads, self.selected));
            Ok(())
        }
    }

    impl Connectable for AskingScanner {
        fn connect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
            self.connected = true;
            Ok(())
        }
        fn disconnect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
            self.connected = false;
            Ok(())
        }
        fn is_connected(&self) -> bool {
            self.connected
        }
        fn reset(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
    }

    impl ProtectiveStopPort for AskingScanner {
        fn capabilities(&self) -> ProtectiveStopCapability {
            self.inner.capabilities()
        }
        fn emergency_stop_active(&self) -> bool {
            self.inner.emergency_stop_active()
        }
        fn is_zone_violated(&self, zone: probe_device::protective_stop::SafetyZone) -> bool {
            self.inner.is_zone_violated(zone)
        }
        fn select_field_set(&mut self, set: u8) {
            self.selected = Some(set);
        }
    }

    #[test]
    fn a_field_set_asked_for_goes_out_on_the_first_write_after() {
        let inputs = std::sync::Arc::new(crate::safety_thread::SafetyInputs::new(1.0).0);
        let sent = Writes::default();
        let scanner = SendsAskedSet {
            device: AskingScanner {
                inner: probe_device::protective_stop::StubProtectiveStop::new(
                    "scanner",
                    ProtectiveStopCapability::FIELD_SETS,
                ),
                inputs: inputs.clone(),
                selected: None,
                reads: 0,
                sent: sent.clone(),
                connected: false,
            },
            inputs,
        };
        let shutdown = ShutdownSignal::new();
        let mut task = crate::device_task::spawn_publishing(
            scanner,
            DeviceTaskConfig {
                cycle_interval_ms: 5,
                ..scanner_task()
            },
            shutdown.clone(),
            |_| {},
        );
        // No control loop runs here; the wall clock only gives up on a task that has stopped.
        let started = std::time::Instant::now();
        while sent.lock().unwrap().len() < 5 && started.elapsed() < STALLED_WAIT {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        shutdown.trigger();
        task.join().unwrap();
        let sent = sent.lock().unwrap();
        let first = sent.iter().find(|(_, set)| *set == Some(3));
        assert_eq!(
            first.map(|(cycle, _)| *cycle),
            Some(3),
            "sent on the write of the cycle it was asked for in: {sent:?}"
        );
    }

    /// An operating switch on a device thread, turned by the test, silent when told.
    struct TestSwitch {
        inner: probe_device::StubOperatingSwitch,
        turned: std::sync::Arc<std::sync::Mutex<Option<probe_device::SwitchPosition>>>,
        silent: std::sync::Arc<std::sync::atomic::AtomicBool>,
        connected: bool,
    }

    impl DeviceInfo for TestSwitch {
        fn device_id(&self) -> &str {
            self.inner.device_id()
        }
        fn update_rate_hz(&self) -> f64 {
            self.inner.update_rate_hz()
        }
        fn health(&self) -> SensorHealth {
            self.inner.health()
        }
    }

    impl DeviceDriver for TestSwitch {
        fn read(&mut self) -> Result<(), DeviceError> {
            if self.silent.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(DeviceError::Timeout);
            }
            let position = *self.turned.lock().unwrap();
            self.inner.set_position(position);
            Ok(())
        }
        fn write(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
    }

    impl Connectable for TestSwitch {
        fn connect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
            if self.silent.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(DeviceError::Timeout);
            }
            self.connected = true;
            Ok(())
        }
        fn disconnect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
            self.connected = false;
            Ok(())
        }
        fn is_connected(&self) -> bool {
            self.connected
        }
        fn reset(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
    }

    impl probe_device::OperatingSwitchPort for TestSwitch {
        fn position(&self) -> Option<probe_device::SwitchPosition> {
            self.inner.position()
        }
    }

    /// [`TestBrake::state`] before the first write.
    const UNSENT: u8 = 0;
    /// [`TestBrake::state`] after a write sent `Engaged`.
    const ENGAGED: u8 = 1;
    /// [`TestBrake::state`] after a write sent `Released`.
    const RELEASED: u8 = 2;

    /// A brake controller whose bank takes the state each write sends and reports it on
    /// the same cycle. `state` is what the last write sent, `releases` counts the writes
    /// that turned it to `Released`; `fault` makes it report an engage timeout and
    /// `stuck` keeps it reporting engaged whatever it is sent.
    struct TestBrake {
        inner: probe_device::brake::StubBrake,
        state: std::sync::Arc<std::sync::atomic::AtomicU8>,
        releases: std::sync::Arc<std::sync::atomic::AtomicU32>,
        fault: std::sync::Arc<std::sync::atomic::AtomicBool>,
        stuck: std::sync::Arc<std::sync::atomic::AtomicBool>,
        silent: std::sync::Arc<std::sync::atomic::AtomicBool>,
        stamp_ms: u64,
        connected: bool,
    }

    impl TestBrake {
        fn new() -> Self {
            use probe_device::brake::{BrakeCapability, BrakeId, StubBrake};
            let ids = [BrakeId::Parking];
            let mut inner = StubBrake::new("brake", BrakeCapability::empty(), ids.to_vec(), 50.0);
            inner
                .try_set_telemetry(StubBrake::idle_frame(BrakeCapability::empty(), &ids, 0))
                .unwrap();
            Self {
                inner,
                state: std::sync::Arc::new(std::sync::atomic::AtomicU8::new(UNSENT)),
                releases: std::sync::Arc::default(),
                fault: std::sync::Arc::default(),
                stuck: std::sync::Arc::default(),
                silent: std::sync::Arc::default(),
                stamp_ms: 0,
                connected: false,
            }
        }
    }

    impl DeviceInfo for TestBrake {
        fn device_id(&self) -> &str {
            self.inner.device_id()
        }
        fn update_rate_hz(&self) -> f64 {
            self.inner.update_rate_hz()
        }
        fn health(&self) -> SensorHealth {
            self.inner.health()
        }
    }

    impl DeviceDriver for TestBrake {
        fn read(&mut self) -> Result<(), DeviceError> {
            use std::sync::atomic::Ordering::Relaxed;
            if self.silent.load(Relaxed) {
                return Err(DeviceError::Timeout);
            }
            if self.fault.load(Relaxed) {
                self.inner
                    .inject_fault(probe_device::brake::BrakeProtectionFlags::ENGAGE_TIMEOUT)
                    .unwrap();
            }
            Ok(())
        }
        fn write(&mut self) -> Result<(), DeviceError> {
            use probe_device::brake::{
                BrakeCapability, BrakeId, BrakeProtectionFlags, BrakeState, RequestableBrakeState,
                StubBrake,
            };
            use std::sync::atomic::Ordering::Relaxed;
            let Some(desired) = self.inner.desired_state(BrakeId::Parking) else {
                return Ok(());
            };
            let sent = if desired == RequestableBrakeState::Released {
                RELEASED
            } else {
                ENGAGED
            };
            let state = if sent == RELEASED && !self.stuck.load(Relaxed) {
                BrakeState::Released
            } else {
                BrakeState::Engaged
            };
            if self.state.swap(sent, Relaxed) != RELEASED && sent == RELEASED {
                self.releases.fetch_add(1, Relaxed);
            }
            self.stamp_ms += 1;
            let mut frame =
                StubBrake::idle_frame(BrakeCapability::empty(), &[BrakeId::Parking], self.stamp_ms);
            frame.snapshots[0].state = state;
            self.inner.try_set_telemetry(frame).unwrap();
            if self.fault.load(Relaxed) {
                self.inner
                    .inject_fault(BrakeProtectionFlags::ENGAGE_TIMEOUT)
                    .unwrap();
            }
            Ok(())
        }
    }

    impl Connectable for TestBrake {
        fn connect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
            if self.silent.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(DeviceError::Timeout);
            }
            self.connected = true;
            Ok(())
        }
        fn disconnect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
            self.connected = false;
            Ok(())
        }
        fn is_connected(&self) -> bool {
            self.connected
        }
        fn reset(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
    }

    impl probe_device::brake::BrakePort for TestBrake {
        fn capabilities(&self) -> probe_device::brake::BrakeCapability {
            self.inner.capabilities()
        }
        fn supported_ids(&self) -> &[probe_device::brake::BrakeId] {
            self.inner.supported_ids()
        }
        fn latest_telemetry(&self) -> Option<&probe_device::brake::BrakeTelemetry> {
            self.inner.latest_telemetry()
        }
        fn set_desired_state(
            &mut self,
            id: probe_device::brake::BrakeId,
            state: probe_device::brake::RequestableBrakeState,
        ) -> Result<(), probe_device::brake::BrakeCommandError> {
            self.inner.set_desired_state(id, state)
        }
        fn desired_state(
            &self,
            id: probe_device::brake::BrakeId,
        ) -> Option<probe_device::brake::RequestableBrakeState> {
            self.inner.desired_state(id)
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_brake_controller_holds_the_brake_on_an_estop_and_its_silence_is_raised() {
        use probe_robot::alarm::codes;
        use std::sync::atomic::Ordering::Relaxed;

        let mut process = RobotProcess::spawn(
            test_process_config(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        let brake = TestBrake::new();
        let (state, silent) = (brake.state.clone(), brake.silent.clone());
        process.attach_brake(brake, bms_task()).unwrap();
        assert!(
            process.attach_brake(TestBrake::new(), bms_task()).is_err(),
            "one brake controller"
        );

        assert!(
            robot_until(&process, || state.load(Relaxed) == ENGAGED).await,
            "standing, the brake is held"
        );
        start_driving(&process).await;
        assert!(
            robot_until(&process, || state.load(Relaxed) == RELEASED).await,
            "released to drive"
        );
        assert!(
            speed_until(&process, |v| v > 0.1).await,
            "drives once released"
        );

        process
            .send_command(ControlCommand::EmergencyStop)
            .await
            .unwrap();
        assert!(
            robot_until(&process, || state.load(Relaxed) == ENGAGED).await,
            "the E-Stop reaches the brake"
        );
        let tally = std::sync::Arc::clone(&process.async_handle.tally);
        assert!(
            robot_until(&process, || tally.brake_engagements() == Some(("bms", 1))).await,
            "the hold after driving counts once, the one before it none: {:?}",
            tally.brake_engagements()
        );

        silent.store(true, Relaxed);
        assert!(
            alarms_until(&process, |a| a.contains(codes::BRAKE_CONTROLLER_COMM_LOSS)).await,
            "a silent brake controller is raised"
        );
        process.shutdown().await.unwrap();
    }

    /// A brake controller lost between two frames breaks the engagement count: read
    /// released before the silence and held at the first frame after it is no
    /// engagement, as the hold may have come any time in between.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_brake_held_across_a_lost_controller_is_not_counted() {
        use probe_robot::alarm::codes;
        use std::sync::atomic::Ordering::Relaxed;

        let mut process = RobotProcess::spawn(
            test_process_config(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        let brake = TestBrake::new();
        let (state, stuck, silent) = (
            brake.state.clone(),
            brake.stuck.clone(),
            brake.silent.clone(),
        );
        process.attach_brake(brake, bms_task()).unwrap();
        start_driving(&process).await;
        assert!(
            robot_until(&process, || state.load(Relaxed) == RELEASED).await,
            "released to drive"
        );

        silent.store(true, Relaxed);
        assert!(
            alarms_until(&process, |a| a.contains(codes::BRAKE_CONTROLLER_COMM_LOSS)).await,
            "the controller is lost"
        );
        stuck.store(true, Relaxed);
        silent.store(false, Relaxed);
        assert!(
            alarms_until(&process, |a| !a.contains(codes::BRAKE_CONTROLLER_COMM_LOSS)).await,
            "the controller is back"
        );
        let tally = std::sync::Arc::clone(&process.async_handle.tally);
        assert_eq!(tally.brake_engagements(), Some(("bms", 0)));
        process.shutdown().await.unwrap();
    }

    /// A model that checks its brake by the release switches needs a brake that
    /// reports them, attached before `Initialize`.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_brake_check_at_start_needs_a_brake_that_reports_its_switches() {
        let spawn = || {
            RobotProcess::spawn(
                test_process_config(),
                Box::new(StubLocalization::new(Pose::ORIGIN)),
                Box::new(StubNavigation::new()),
                Box::new(StubPerception::new()),
            )
        };
        let process = spawn();
        assert!(process.check_brake_hold_at_start().is_err(), "no brake");
        process.shutdown().await.unwrap();

        let mut process = spawn();
        process.attach_brake(TestBrake::new(), bms_task()).unwrap();
        assert!(
            process.check_brake_hold_at_start().is_err(),
            "a brake without release switches"
        );
        process.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_brake_that_did_not_engage_is_raised_and_shutdown_leaves_the_brake_held() {
        use probe_robot::alarm::codes;
        use std::sync::atomic::Ordering::Relaxed;

        let mut process = RobotProcess::spawn(
            test_process_config(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        let brake = TestBrake::new();
        let state = brake.state.clone();
        process.attach_brake(brake, bms_task()).unwrap();
        start_driving(&process).await;
        assert!(robot_until(&process, || state.load(Relaxed) == RELEASED).await);

        // A clean shutdown still sends the hold before the controller disconnects.
        process.shutdown().await.unwrap();
        assert_eq!(
            state.load(Relaxed),
            ENGAGED,
            "shutdown leaves the brake held"
        );

        let mut process = RobotProcess::spawn(
            test_process_config(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        let brake = TestBrake::new();
        let state = brake.state.clone();
        brake.fault.store(true, Relaxed);
        process.attach_brake(brake, bms_task()).unwrap();
        start_driving(&process).await;
        assert!(
            alarms_until(&process, |a| a.contains(codes::BRAKE_ENGAGE_TIMEOUT)).await,
            "the brake's own fault is raised"
        );
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert_eq!(
            state.load(Relaxed),
            ENGAGED,
            "a brake that did not engage is still told to hold"
        );
        process.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_robot_never_drives_against_a_brake_that_stays_held() {
        use std::sync::atomic::Ordering::Relaxed;

        let mut process = spawn_plain();
        let brake = TestBrake::new();
        let (state, stuck) = (brake.state.clone(), brake.stuck.clone());
        stuck.store(true, Relaxed);
        process.attach_brake(brake, bms_task()).unwrap();
        start_driving(&process).await;
        assert!(
            robot_until(&process, || state.load(Relaxed) == RELEASED).await,
            "the release is sent"
        );
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        assert!(
            process.async_handle.motion_rx.borrow().speed < 1e-9,
            "not while the brake reports held"
        );

        stuck.store(false, Relaxed);
        assert!(
            speed_until(&process, |v| v > 0.1).await,
            "drives once it reports released"
        );
        process.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_reset_while_the_cause_remains_never_releases_the_brake() {
        use std::sync::atomic::Ordering::Relaxed;

        let mut process = spawn_plain();
        let (scanner, breach) = TestScanner::new(ProtectiveStopCapability::E_STOP);
        process
            .attach_safety_scanner(scanner, scanner_task())
            .unwrap();
        let brake = TestBrake::new();
        let (state, releases) = (brake.state.clone(), brake.releases.clone());
        process.attach_brake(brake, bms_task()).unwrap();
        start_driving(&process).await;
        assert!(speed_until(&process, |v| v > 0.1).await);
        assert_eq!(releases.load(Relaxed), 1);

        // The robot's own E-Stop button is pressed: held.
        breach.estop.store(true, Relaxed);
        assert!(robot_until(&process, || state.load(Relaxed) == ENGAGED).await);

        // Reset while the button is still pressed, and a new path to drive: the cause is
        // read again at once, so the brake is never released, not even for one cycle.
        for _ in 0..5 {
            process
                .send_command(ControlCommand::ClearEmergencyStop { through: None })
                .await
                .unwrap();
            process
                .send_command(ControlCommand::StartNavigation {
                    task_id: uuid::Uuid::new_v4(),
                    waypoints: vec![probe_robot::types::Waypoint::new(100.0, 0.0)],
                    released: None,
                })
                .await
                .unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        assert_eq!(releases.load(Relaxed), 1, "never released");
        assert_eq!(state.load(Relaxed), ENGAGED);
        assert!(process.async_handle.motion_rx.borrow().speed < 1e-9);

        // The cause is gone and a person resets: once the first safety cycle after
        // the reset has lowered the stop, it drives again on a released brake.
        breach.estop.store(false, Relaxed);
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        process
            .send_command(ControlCommand::ClearEmergencyStop { through: None })
            .await
            .unwrap();
        assert!(duty_until(&process, |d| d.fault == probe_robot::RobotFaultState::None).await);
        process
            .send_command(ControlCommand::StartNavigation {
                task_id: uuid::Uuid::new_v4(),
                waypoints: vec![probe_robot::types::Waypoint::new(100.0, 0.0)],
                released: None,
            })
            .await
            .unwrap();
        assert!(speed_until(&process, |v| v > 0.1).await, "moves on");
        assert_eq!(releases.load(Relaxed), 2);
        process.shutdown().await.unwrap();
    }

    /// A wired stop that comes and goes within one cycle of the safety loop, which runs
    /// twice as often as the control loop: it stands, its cause with it, until a person
    /// resets at the robot, and letting go of the stop software asked for leaves it.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_wired_stop_of_one_safety_cycle_stands_with_its_cause_until_a_reset() {
        use probe_robot::alarm::codes;
        use probe_robot::{RobotFaultState, StopCause};
        use std::sync::atomic::Ordering::Relaxed;

        let mut process = spawn_plain();
        let (scanner, breach) = TestScanner::new(ProtectiveStopCapability::E_STOP);
        let task = DeviceTaskConfig {
            cycle_interval_ms: 2,
            ..scanner_task()
        };
        process.attach_safety_scanner(scanner, task).unwrap();
        let named = |a: &probe_robot::ActiveAlarms| a.contains(codes::INTERLOCK_ESTOP_INPUT);
        let stands = |d: &crate::control_thread::DutySample| {
            (d.fault, d.stopped_by) == (RobotFaultState::EmergencyStop, Some(StopCause::EstopInput))
        };
        for round in 0..30 {
            // The release comes at once in one round of three, in the very tick it may be.
            let (software, at_once) = (round % 3 != 0, round % 3 == 2);
            if software {
                let stop = ControlCommand::EmergencyStop;
                process.send_command(stop).await.unwrap();
                assert!(duty_until(&process, |d| !d.fault.is_clear()).await);
            }
            breach.estop.store(true, Relaxed);
            let seen = || {
                let health = process.safety_handle.as_ref().unwrap().health_snapshot();
                health.alarms.contains(codes::INTERLOCK_ESTOP_INPUT)
            };
            while !seen() {
                std::thread::yield_now();
            }
            breach.estop.store(false, Relaxed);
            if !at_once {
                assert!(alarms_until(&process, named).await, "round {round}: unsaid");
                robot_runs(&process, 80).await;
            }
            if software {
                let release = ControlCommand::ReleaseStop { through: None };
                process.send_command(release).await.unwrap();
            }
            // The alarm of a cause the control loop saw goes half a second after it, so
            // it is waited for, not looked for once a stalled host has let that pass.
            if at_once {
                assert!(alarms_until(&process, named).await, "round {round}: unsaid");
            }
            assert!(duty_until(&process, stands).await, "round {round}: stands");
            robot_runs(&process, 80).await;
            let duty = *process.async_handle.duty_rx.borrow();
            assert_eq!(
                (duty.fault, duty.stopped_by),
                (RobotFaultState::EmergencyStop, Some(StopCause::EstopInput)),
                "round {round}, a stop software asked for too: {software}"
            );
            assert!(!process.safety_inputs().unwrap().run_permitted());

            let reset = ControlCommand::ClearEmergencyStop { through: None };
            process.send_command(reset).await.unwrap();
            assert!(duty_until(&process, |d| d.fault.is_clear()).await);
        }
        process.shutdown().await.unwrap();
    }

    /// A contactor bank whose main contactor a PLC drops out (`Opening`, then `Open`)
    /// while the robot asks for a cut, and closes again once it no longer does. `cuts`
    /// counts the writes that began dropping a closed contactor out; `closed` is whether
    /// it conducts.
    struct TestPlc {
        inner: probe_device::contactor::StubContactorBank,
        main: probe_device::contactor::ContactorState,
        cuts: std::sync::Arc<std::sync::atomic::AtomicU32>,
        closed: std::sync::Arc<std::sync::atomic::AtomicBool>,
        stamp_ms: u64,
        connected: bool,
    }

    impl TestPlc {
        const IDS: [probe_device::contactor::ContactorId; 1] =
            [probe_device::contactor::ContactorId::Main];

        fn new() -> Self {
            use probe_device::contactor::{ContactorCapability, ContactorState, StubContactorBank};
            let mut plc = Self {
                inner: StubContactorBank::new(
                    "contactor",
                    ContactorCapability::empty(),
                    Self::IDS.to_vec(),
                    50.0,
                ),
                main: ContactorState::Closed,
                cuts: std::sync::Arc::default(),
                closed: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)),
                stamp_ms: 0,
                connected: false,
            };
            plc.report();
            plc
        }

        fn report(&mut self) {
            use probe_device::contactor::{ContactorCapability, StubContactorBank};
            self.stamp_ms += 1;
            let mut frame = StubContactorBank::idle_frame(
                ContactorCapability::empty(),
                &Self::IDS,
                self.stamp_ms,
            );
            frame.snapshots[0].state = self.main;
            self.inner.try_set_telemetry(frame).unwrap();
            self.closed.store(
                self.main.is_conducting(),
                std::sync::atomic::Ordering::Relaxed,
            );
        }
    }

    impl DeviceInfo for TestPlc {
        fn device_id(&self) -> &str {
            self.inner.device_id()
        }
        fn update_rate_hz(&self) -> f64 {
            self.inner.update_rate_hz()
        }
        fn health(&self) -> SensorHealth {
            self.inner.health()
        }
    }

    impl DeviceDriver for TestPlc {
        fn read(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
        fn write(&mut self) -> Result<(), DeviceError> {
            use probe_device::contactor::{ContactorId, ContactorState, RequestableState};
            let cut = self.inner.desired_state(ContactorId::Main) == Some(RequestableState::Open);
            self.main = match (self.main, cut) {
                (ContactorState::Closed, true) => {
                    self.cuts.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    ContactorState::Opening
                }
                (ContactorState::Opening, _) => ContactorState::Open,
                (ContactorState::Open, false) => ContactorState::Closed,
                (state, _) => state,
            };
            self.report();
            Ok(())
        }
    }

    impl Connectable for TestPlc {
        fn connect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
            self.connected = true;
            Ok(())
        }
        fn disconnect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
            self.connected = false;
            Ok(())
        }
        fn is_connected(&self) -> bool {
            self.connected
        }
        fn reset(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
    }

    impl ContactorPort for TestPlc {
        fn capabilities(&self) -> probe_device::contactor::ContactorCapability {
            self.inner.capabilities()
        }
        fn supported_ids(&self) -> &[probe_device::contactor::ContactorId] {
            self.inner.supported_ids()
        }
        fn latest_telemetry(&self) -> Option<&probe_device::contactor::ContactorTelemetry> {
            self.inner.latest_telemetry()
        }
        fn set_desired_state(
            &mut self,
            id: probe_device::contactor::ContactorId,
            state: probe_device::contactor::RequestableState,
        ) -> Result<(), probe_device::contactor::ContactorCommandError> {
            self.inner.set_desired_state(id, state)
        }
        fn desired_state(
            &self,
            id: probe_device::contactor::ContactorId,
        ) -> Option<probe_device::contactor::RequestableState> {
            self.inner.desired_state(id)
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_full_stop_cuts_the_main_contactor_until_a_reset_clears_its_cause() {
        use probe_robot::alarm::codes;
        use std::sync::atomic::Ordering::Relaxed;

        let mut process = spawn_plain();
        let (scanner, breach) = TestScanner::new(ProtectiveStopCapability::E_STOP);
        process
            .attach_safety_scanner(scanner, scanner_task())
            .unwrap();
        let plc = TestPlc::new();
        let (cuts, closed) = (plc.cuts.clone(), plc.closed.clone());
        let task = DeviceTaskConfig {
            device_id: "contactor".into(),
            ..bms_task()
        };
        process.attach_contactor(plc, task).unwrap();

        // Powered and nothing standing: no cut, not even while the loop starts.
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert_eq!(cuts.load(Relaxed), 0, "no cut at start-up");
        assert!(closed.load(Relaxed));
        assert!(
            !process
                .async_handle
                .alarms_rx
                .borrow()
                .contains(codes::CONTACTOR_MAIN_OPEN)
        );

        // The robot's own E-Stop button is pressed: the PLC is asked for the cut, and
        // the open contactor is raised.
        breach.estop.store(true, Relaxed);
        assert!(
            robot_until(&process, || !closed.load(Relaxed)).await,
            "the cut reaches the PLC"
        );
        assert!(alarms_until(&process, |a| a.contains(codes::CONTACTOR_MAIN_OPEN)).await);

        // Reset while the button is still pressed: the cut is never withdrawn.
        for _ in 0..5 {
            process
                .send_command(ControlCommand::ClearEmergencyStop { through: None })
                .await
                .unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            assert!(!closed.load(Relaxed), "still cut");
        }
        assert_eq!(cuts.load(Relaxed), 1, "never closed again in between");

        // The button is released: safety no longer sees the cause, yet nobody has reset,
        // so the cut stays asked for.
        breach.estop.store(false, Relaxed);
        assert!(
            alarms_until(&process, |a| !a.contains(codes::INTERLOCK_ESTOP_INPUT)).await,
            "safety sees the cause gone"
        );
        for _ in 0..10 {
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
            assert!(!closed.load(Relaxed), "no reset, no withdrawal");
        }
        assert_eq!(cuts.load(Relaxed), 1);

        // A person resets: the PLC closes it and the alarm clears.
        process
            .send_command(ControlCommand::ClearEmergencyStop { through: None })
            .await
            .unwrap();
        assert!(
            robot_until(&process, || closed.load(Relaxed)).await,
            "closed again"
        );
        assert!(alarms_until(&process, |a| !a.contains(codes::CONTACTOR_MAIN_OPEN)).await);

        // With nothing standing, a reset cuts nothing.
        for _ in 0..5 {
            process
                .send_command(ControlCommand::ClearEmergencyStop { through: None })
                .await
                .unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(60)).await;
        }
        assert_eq!(cuts.load(Relaxed), 1);
        assert!(closed.load(Relaxed));
        process.shutdown().await.unwrap();
    }

    /// Indicators that keep the last mode they were sent in `shown`, as
    /// [`TestIndicator::code`] numbers it; `silent` makes every read fail.
    struct TestIndicator {
        inner: probe_device::StubIndicator,
        shown: std::sync::Arc<std::sync::atomic::AtomicU8>,
        silent: std::sync::Arc<std::sync::atomic::AtomicBool>,
        connected: bool,
    }

    impl TestIndicator {
        fn new() -> Self {
            Self {
                inner: probe_device::StubIndicator::new(
                    "lamp",
                    probe_device::IndicatorCapability::LAMP,
                ),
                shown: std::sync::Arc::default(),
                silent: std::sync::Arc::default(),
                connected: false,
            }
        }

        fn code(mode: probe_device::IndicatorMode) -> u8 {
            use probe_device::IndicatorMode;
            match mode {
                IndicatorMode::Idle => 1,
                IndicatorMode::Active => 2,
                IndicatorMode::Warning => 3,
                IndicatorMode::StartWarning => 4,
                IndicatorMode::Emergency => 5,
                _ => 0,
            }
        }
    }

    impl DeviceInfo for TestIndicator {
        fn device_id(&self) -> &str {
            self.inner.device_id()
        }
        fn update_rate_hz(&self) -> f64 {
            50.0
        }
        fn health(&self) -> SensorHealth {
            self.inner.health()
        }
    }

    impl DeviceDriver for TestIndicator {
        fn read(&mut self) -> Result<(), DeviceError> {
            if self.silent.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(DeviceError::Timeout);
            }
            Ok(())
        }
        fn write(&mut self) -> Result<(), DeviceError> {
            use probe_device::IndicatorPort;
            self.shown.store(
                Self::code(self.inner.current_mode()),
                std::sync::atomic::Ordering::Relaxed,
            );
            Ok(())
        }
    }

    impl Connectable for TestIndicator {
        fn connect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
            if self.silent.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(DeviceError::Timeout);
            }
            self.connected = true;
            Ok(())
        }
        fn disconnect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
            self.connected = false;
            Ok(())
        }
        fn is_connected(&self) -> bool {
            self.connected
        }
        fn reset(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
    }

    impl probe_device::IndicatorPort for TestIndicator {
        fn capabilities(&self) -> probe_device::IndicatorCapability {
            self.inner.capabilities()
        }
        fn set_mode(&mut self, mode: probe_device::IndicatorMode) {
            self.inner.set_mode(mode);
        }
        fn current_mode(&self) -> probe_device::IndicatorMode {
            self.inner.current_mode()
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_indicators_give_the_start_warning_and_their_silence_stops_the_robot() {
        use probe_device::IndicatorMode;
        use probe_robot::alarm::codes;
        use std::sync::atomic::Ordering::Relaxed;

        let mut process = RobotProcess::spawn(
            test_process_config().with_start_warning(probe_robot::StartWarningConfig {
                standstill_ms: 10_000,
                warning_ms: 600,
            }),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        let indicator = TestIndicator::new();
        let (shown, silent) = (indicator.shown.clone(), indicator.silent.clone());
        let task = DeviceTaskConfig {
            device_id: "lamp".into(),
            ..bms_task()
        };
        process.attach_indicator(indicator, task).unwrap();
        let showing = |mode| shown.load(Relaxed) == TestIndicator::code(mode);

        // The first start after power-up: warned, standing still, then under way.
        start_driving(&process).await;
        assert!(
            robot_until(&process, || showing(IndicatorMode::StartWarning)).await,
            "the start warning"
        );
        assert!(process.async_handle.motion_rx.borrow().speed < 1e-9);
        assert!(speed_until(&process, |v| v > 0.1).await, "starts after it");
        assert!(robot_until(&process, || showing(IndicatorMode::Active)).await);

        // Indicators that fall silent: the robot cannot warn, so it stops.
        silent.store(true, Relaxed);
        assert!(alarms_until(&process, |a| a.contains(codes::INDICATOR_COMM_LOSS)).await);
        assert!(speed_until(&process, |v| v < 1e-9).await, "stands");
        process.shutdown().await.unwrap();
    }

    /// A PIO module whose link a test sets (`link`: 0 none, 1 disconnected, 2 connecting,
    /// 3 connected) and whose reads fail while `silent`; `wired` is the lines it last
    /// wrote.
    struct TestPio {
        inner: probe_device::StubPio,
        link: std::sync::Arc<std::sync::atomic::AtomicU8>,
        silent: std::sync::Arc<std::sync::atomic::AtomicBool>,
        wired: std::sync::Arc<std::sync::atomic::AtomicU8>,
        connected: bool,
    }

    impl TestPio {
        fn new() -> Self {
            Self {
                inner: probe_device::StubPio::new("pio", probe_device::PioCapability::RF),
                link: std::sync::Arc::new(std::sync::atomic::AtomicU8::new(3)),
                silent: std::sync::Arc::default(),
                wired: std::sync::Arc::default(),
                connected: false,
            }
        }
    }

    impl DeviceInfo for TestPio {
        fn device_id(&self) -> &str {
            self.inner.device_id()
        }
        fn update_rate_hz(&self) -> f64 {
            50.0
        }
        fn health(&self) -> SensorHealth {
            self.inner.health()
        }
    }

    impl DeviceDriver for TestPio {
        fn read(&mut self) -> Result<(), DeviceError> {
            use probe_device::{PioLink, PioSample};
            use std::sync::atomic::Ordering::Relaxed;
            if self.silent.load(Relaxed) {
                return Err(DeviceError::Timeout);
            }
            let link = match self.link.load(Relaxed) {
                1 => Some(PioLink::Disconnected),
                2 => Some(PioLink::Connecting),
                3 => Some(PioLink::Connected),
                _ => None,
            };
            self.inner
                .set_sample(link.map(|link| PioSample { inputs: 0b10, link }));
            Ok(())
        }
        fn write(&mut self) -> Result<(), DeviceError> {
            use probe_device::PioPort;
            self.wired
                .store(self.inner.outputs(), std::sync::atomic::Ordering::Relaxed);
            Ok(())
        }
    }

    impl Connectable for TestPio {
        fn connect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
            self.connected = true;
            Ok(())
        }
        fn disconnect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
            self.connected = false;
            Ok(())
        }
        fn is_connected(&self) -> bool {
            self.connected
        }
        fn reset(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
    }

    impl probe_device::PioPort for TestPio {
        fn capabilities(&self) -> probe_device::PioCapability {
            self.inner.capabilities()
        }
        fn select_peer(
            &mut self,
            peer: Option<probe_device::PioPeer>,
        ) -> Result<(), probe_device::PioCommandError> {
            self.inner.select_peer(peer)
        }
        fn peer(&self) -> Option<probe_device::PioPeer> {
            self.inner.peer()
        }
        fn set_outputs(&mut self, lines: u8) {
            self.inner.set_outputs(lines);
        }
        fn outputs(&self) -> u8 {
            self.inner.outputs()
        }
        fn latest_sample(&self) -> Option<probe_device::PioSample> {
            self.inner.latest_sample()
        }
    }

    /// Waits up to [`ROBOT_WAIT`] for the fault axis to satisfy `check`.
    async fn fault_until(
        process: &RobotProcess,
        check: impl Fn(probe_robot::RobotFaultState) -> bool,
    ) -> bool {
        robot_until(process, || {
            check(process.async_handle.duty_rx.borrow().fault)
        })
        .await
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_pio_link_lost_while_a_payload_moves_stops_the_robot_until_a_reset() {
        use crate::pio_binding::PioCommand;
        use probe_device::{PioAddress, PioLink, PioPeer};
        use probe_robot::RobotFaultState;
        use probe_robot::alarm::codes;
        use std::sync::atomic::Ordering::Relaxed;

        let mut process = spawn_plain();
        let pio = TestPio::new();
        let (link, silent, wired) = (pio.link.clone(), pio.silent.clone(), pio.wired.clone());
        let task = |id: &str| DeviceTaskConfig {
            device_id: id.into(),
            ..bms_task()
        };
        let mut handle = process.attach_pio(pio, task("pio")).unwrap();
        assert!(
            process.attach_pio(TestPio::new(), task("pio-2")).is_err(),
            "one PIO module"
        );
        let raised = |code| process.async_handle.alarms_rx.borrow().contains(code);

        // The handshake's command reaches the module, and the owner hears its sample.
        let peer = PioPeer::rf(PioAddress::new(b"STK02A").unwrap()).unwrap();
        handle.command(PioCommand {
            peer: Some(peer),
            lines: 0b0000_0110,
        });
        assert!(
            robot_until(&process, || wired.load(Relaxed) == 0b0000_0110).await,
            "lines wired"
        );
        let mut heard = handle.heard();
        for _ in 0..50 {
            if heard.sample.is_some() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            heard = handle.heard();
        }
        assert_eq!(heard.sample.map(|s| s.link), Some(PioLink::Connected));

        // A dropped link means nothing while no payload moves.
        link.store(2, Relaxed);
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert!(!raised(codes::PIO_TRANSFER_FAULT));

        // While one moves, it is an emergency, and the stop stands until a person resets.
        // A payload starts to move only on a link the module has read as up.
        link.store(3, Relaxed);
        while handle.heard().sample.map(|s| s.link) != Some(PioLink::Connected) {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        handle.set_transferring(true);
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        assert!(
            !raised(codes::PIO_TRANSFER_FAULT),
            "a live link while the payload moves is fine"
        );
        link.store(2, Relaxed);
        assert!(alarms_until(&process, |a| a.contains(codes::PIO_TRANSFER_FAULT)).await);
        assert!(
            fault_until(&process, |f| f == RobotFaultState::EmergencyStop).await,
            "the robot stops as in an E-Stop"
        );
        link.store(3, Relaxed);
        handle.set_transferring(false);
        assert!(alarms_until(&process, |a| !a.contains(codes::PIO_TRANSFER_FAULT)).await);
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert_eq!(
            process.async_handle.duty_rx.borrow().fault,
            RobotFaultState::EmergencyStop,
            "no reset, still stopped"
        );
        process
            .send_command(ControlCommand::ClearEmergencyStop { through: None })
            .await
            .unwrap();
        assert!(fault_until(&process, |f| f != RobotFaultState::EmergencyStop).await);

        // A fault the handshake reports stands until a person resets, who has seen to
        // the payload.
        handle.set_transferring(true);
        handle.report_transfer_fault();
        assert!(alarms_until(&process, |a| a.contains(codes::PIO_TRANSFER_FAULT)).await);
        assert!(fault_until(&process, |f| f == RobotFaultState::EmergencyStop).await);
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert!(raised(codes::PIO_TRANSFER_FAULT), "no reset, still stopped");
        process
            .send_command(ControlCommand::ClearEmergencyStop { through: None })
            .await
            .unwrap();
        assert!(fault_until(&process, |f| f != RobotFaultState::EmergencyStop).await);

        // A silent module raises its own code; while a payload moves, the fault too.
        silent.store(true, Relaxed);
        assert!(alarms_until(&process, |a| a.contains(codes::PIO_DEVICE_COMM_LOSS)).await);
        assert!(!raised(codes::PIO_TRANSFER_FAULT));
        handle.set_transferring(true);
        assert!(alarms_until(&process, |a| a.contains(codes::PIO_TRANSFER_FAULT)).await);
        process.shutdown().await.unwrap();
    }

    /// An input module reading the operating switch: input byte 1 = automatic,
    /// 2 = manual, 3 = maintenance, anything else = no position.
    struct BusSwitch {
        inner: probe_device::StubOperatingSwitch,
    }

    impl BusSwitch {
        fn new() -> Self {
            Self {
                inner: probe_device::StubOperatingSwitch::new("bus-switch", None),
            }
        }
    }

    impl DeviceInfo for BusSwitch {
        fn device_id(&self) -> &str {
            self.inner.device_id()
        }
        fn update_rate_hz(&self) -> f64 {
            self.inner.update_rate_hz()
        }
        fn health(&self) -> SensorHealth {
            self.inner.health()
        }
    }

    impl probe_device::BusSlave for BusSwitch {
        fn decode(&mut self, inputs: &[u8]) -> Result<(), DeviceError> {
            use probe_device::SwitchPosition;
            let position = match inputs.first() {
                Some(1) => Some(SwitchPosition::Automatic),
                Some(2) => Some(SwitchPosition::Manual),
                Some(3) => Some(SwitchPosition::Maintenance),
                _ => None,
            };
            self.inner.set_position(position);
            Ok(())
        }
        fn encode(&mut self, _outputs: &mut [u8]) {}
    }

    impl probe_device::OperatingSwitchPort for BusSwitch {
        fn position(&self) -> Option<probe_device::SwitchPosition> {
            self.inner.position()
        }
    }

    /// A brake bank on the bus: output byte 1 = hold.
    struct BusBrake {
        inner: probe_device::brake::StubBrake,
    }

    impl BusBrake {
        fn new() -> Self {
            Self {
                inner: TestBrake::new().inner,
            }
        }
    }

    impl DeviceInfo for BusBrake {
        fn device_id(&self) -> &str {
            self.inner.device_id()
        }
        fn update_rate_hz(&self) -> f64 {
            self.inner.update_rate_hz()
        }
        fn health(&self) -> SensorHealth {
            self.inner.health()
        }
    }

    impl probe_device::BusSlave for BusBrake {
        fn decode(&mut self, _inputs: &[u8]) -> Result<(), DeviceError> {
            Ok(())
        }
        fn encode(&mut self, outputs: &mut [u8]) {
            use probe_device::brake::{BrakeId, RequestableBrakeState};
            outputs[0] = u8::from(
                self.inner.desired_state(BrakeId::Parking) == Some(RequestableBrakeState::Engaged),
            );
        }
    }

    impl probe_device::brake::BrakePort for BusBrake {
        fn capabilities(&self) -> probe_device::brake::BrakeCapability {
            self.inner.capabilities()
        }
        fn supported_ids(&self) -> &[probe_device::brake::BrakeId] {
            self.inner.supported_ids()
        }
        fn latest_telemetry(&self) -> Option<&probe_device::brake::BrakeTelemetry> {
            self.inner.latest_telemetry()
        }
        fn set_desired_state(
            &mut self,
            id: probe_device::brake::BrakeId,
            state: probe_device::brake::RequestableBrakeState,
        ) -> Result<(), probe_device::brake::BrakeCommandError> {
            self.inner.set_desired_state(id, state)
        }
        fn desired_state(
            &self,
            id: probe_device::brake::BrakeId,
        ) -> Option<probe_device::brake::RequestableBrakeState> {
            self.inner.desired_state(id)
        }
    }

    fn spawn_plain() -> RobotProcess {
        RobotProcess::spawn(
            test_process_config(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        )
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_fieldbus_serves_each_slave_and_a_slave_that_drops_out_is_raised_alone() {
        use probe_robot::RobotModeState;
        use probe_robot::alarm::codes;

        let mut process = spawn_plain();
        let (bus, handle) = probe_device::StubFieldbus::new("bus", &[(1, 0), (0, 1)]);
        let switch = process.bus_operating_switch(0, BusSwitch::new()).unwrap();
        let brake = process.bus_brake(1, BusBrake::new()).unwrap();
        process
            .attach_fieldbus(bus, bms_task(), vec![switch, brake])
            .unwrap();
        let inputs = process.safety_handle.as_ref().unwrap().inputs.clone();

        // The switch's input byte is the robot's mode.
        handle.set_inputs(0, &[2]);
        assert!(
            robot_until(&process, || inputs.operating_mode()
                == RobotModeState::Manual)
            .await
        );
        assert!(
            robot_until(&process, || handle.outputs(1) == [1]).await,
            "standing, the hold is on the bus"
        );

        // On automatic with a path, the release goes out on the bus.
        handle.set_inputs(0, &[1]);
        assert!(
            robot_until(&process, || inputs.operating_mode()
                == RobotModeState::Automatic)
            .await
        );
        start_driving(&process).await;
        assert!(
            robot_until(&process, || handle.outputs(1) == [0]).await,
            "the release reaches the bus"
        );

        // An E-Stop goes out on the bus to the brake.
        process
            .send_command(ControlCommand::EmergencyStop)
            .await
            .unwrap();
        assert!(
            robot_until(&process, || handle.outputs(1) == [1]).await,
            "the hold reaches the bus"
        );

        // The brake drops out of operation: its code alone is raised.
        handle.set_slave_ok(1, false);
        assert!(alarms_until(&process, |a| a.contains(codes::BRAKE_CONTROLLER_COMM_LOSS)).await);
        assert!(
            !process
                .async_handle
                .alarms_rx
                .borrow()
                .contains(codes::OPERATING_SWITCH_COMM_LOSS),
            "the rest of the bus runs on"
        );

        // The link goes down: every slave falls silent. It comes back: both recover.
        handle.set_link_down(true);
        assert!(alarms_until(&process, |a| a.contains(codes::OPERATING_SWITCH_COMM_LOSS)).await);
        assert_eq!(
            inputs.operating_mode(),
            RobotModeState::Unknown,
            "nobody hears where the switch stands"
        );
        handle.set_link_down(false);
        handle.set_slave_ok(1, true);
        assert!(
            alarms_until(&process, |a| {
                !a.contains(codes::OPERATING_SWITCH_COMM_LOSS)
                    && !a.contains(codes::BRAKE_CONTROLLER_COMM_LOSS)
            })
            .await,
            "the bus recovers and its slaves with it"
        );
        assert_eq!(inputs.operating_mode(), RobotModeState::Automatic);
        process.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_fieldbus_leaves_the_brake_held_on_shutdown_and_refuses_a_slave_bound_twice() {
        let mut process = spawn_plain();
        let (bus, handle) = probe_device::StubFieldbus::new("bus", &[(0, 1)]);
        let brake = process.bus_brake(0, BusBrake::new()).unwrap();
        process
            .attach_fieldbus(bus, bms_task(), vec![brake])
            .unwrap();
        assert!(
            robot_until(&process, || handle.exchanges() > 3).await,
            "the bus cycles"
        );
        start_driving(&process).await;
        assert!(
            robot_until(&process, || handle.outputs(0) == [0]).await,
            "released to drive"
        );
        process.shutdown().await.unwrap();
        assert_eq!(
            handle.outputs(0),
            [1],
            "the last exchange leaves the brake held"
        );

        let mut process = spawn_plain();
        let (bus, _handle) = probe_device::StubFieldbus::new("bus", &[(1, 1)]);
        let switch = process.bus_operating_switch(0, BusSwitch::new()).unwrap();
        let brake = process.bus_brake(0, BusBrake::new()).unwrap();
        assert!(
            process
                .attach_fieldbus(bus, bms_task(), vec![switch, brake])
                .is_err(),
            "two slaves at one position"
        );
        process.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_tally_holds_the_distance_driven_and_counts_an_estop_once_per_entry() {
        let process = RobotProcess::spawn(
            test_process_config(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        let tally = std::sync::Arc::clone(&process.async_handle.tally);
        start_driving(&process).await;
        assert!(speed_until(&process, |v| v > 1.0).await, "drives");
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        for _ in 0..2 {
            process
                .send_command(ControlCommand::EmergencyStop)
                .await
                .unwrap();
            assert!(
                duty_until(&process, |d| d.fault
                    == probe_robot::RobotFaultState::EmergencyStop)
                .await
            );
        }
        assert!(speed_until(&process, |v| v < 1e-9).await, "stands");
        let driven = process.async_handle.motion_rx.borrow().pose.x;
        assert!(driven > 0.3, "drove {driven} m");
        assert!(
            (tally.odometer_m() - driven).abs() < 0.01,
            "odometer {} m against {driven} m along a straight line",
            tally.odometer_m()
        );
        assert_eq!(tally.estop_entries(), 1, "a second E-Stop while in one");
        process.shutdown().await.unwrap();
    }

    async fn start_driving(process: &RobotProcess) {
        process
            .send_command(ControlCommand::Initialize)
            .await
            .unwrap();
        assert!(duty_until(process, |d| d.run == probe_robot::RobotRunState::Idle).await);
        process
            .send_command(ControlCommand::StartNavigation {
                task_id: uuid::Uuid::new_v4(),
                waypoints: vec![probe_robot::types::Waypoint::new(100.0, 0.0)],
                released: None,
            })
            .await
            .unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_software_switch_halts_a_moving_robot_and_automatic_resumes_its_task() {
        use probe_device::SwitchPosition;

        let process = RobotProcess::spawn(
            test_process_config(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        start_driving(&process).await;
        assert!(speed_until(&process, |v| v > 1.0).await, "drives");
        let task = process.async_handle.duty_rx.borrow().task;

        process
            .async_handle
            .set_operating_switch(SwitchPosition::Manual)
            .unwrap();
        assert!(speed_until(&process, |v| v < 1e-9).await, "halts");
        let duty = *process.async_handle.duty_rx.borrow();
        assert_eq!(duty.run, probe_robot::RobotRunState::Navigating);
        assert_eq!(duty.task, task, "the task is kept");

        process
            .async_handle
            .set_operating_switch(SwitchPosition::Automatic)
            .unwrap();
        assert!(speed_until(&process, |v| v > 1.0).await, "goes on");
        process.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_host_short_of_memory_slows_the_robot_by_its_grade_and_a_danger_pauses_it() {
        use probe_robot::AlarmGrade;

        let process = RobotProcess::spawn(
            test_process_config(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        start_driving(&process).await;
        assert!(speed_until(&process, |v| v > 1.0).await, "drives");
        let full = process.async_handle.motion_rx.borrow().speed;
        let task = process.async_handle.duty_rx.borrow().task;
        let host = process.async_handle.sender();

        host.set_host_memory(Some(AlarmGrade::Warning));
        assert!(alarms_until(&process, |a| a.contains(codes::HOST_MEMORY_WARNING)).await);
        // A Warning caps the speed at 0.7 m/s.
        assert!(
            speed_until(&process, |v| v > 1e-9 && v <= 0.7 + 1e-6).await,
            "slows from {full}"
        );

        host.set_host_memory(Some(AlarmGrade::Danger));
        assert!(
            alarms_until(&process, |a| a.contains(codes::HOST_MEMORY_DANGER)
                && !a.contains(codes::HOST_MEMORY_WARNING))
            .await,
            "one grade at a time"
        );
        assert!(speed_until(&process, |v| v < 1e-9).await, "pauses");
        assert_eq!(
            process.async_handle.duty_rx.borrow().task,
            task,
            "the task is kept"
        );

        host.set_host_memory_unreported(true);
        assert!(
            alarms_until(&process, |a| a.contains(codes::HOST_MEMORY_UNREPORTED)
                && a.contains(codes::HOST_MEMORY_DANGER))
            .await,
            "beside the grade that stands"
        );

        host.set_host_memory(None);
        host.set_host_memory_unreported(false);
        assert!(
            alarms_until(&process, |a| !a.contains(codes::HOST_MEMORY_DANGER)
                && !a.contains(codes::HOST_MEMORY_UNREPORTED))
            .await
        );
        assert!(speed_until(&process, |v| v > 1.0).await, "goes on");
        process.shutdown().await.unwrap();
    }

    /// Real-time threads that keep running late raise `RT_TICKS_LATE`, a Caution: the
    /// robot keeps its task and drives on, and the alarm clears once they keep their
    /// periods again. The grade's slowing is every Caution's; this robot's top speed
    /// already holds it under it.
    #[tokio::test(flavor = "multi_thread")]
    async fn real_time_threads_running_late_raise_a_caution_the_robot_drives_on_under() {
        let process = RobotProcess::spawn(
            test_process_config(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        start_driving(&process).await;
        assert!(speed_until(&process, |v| v > 1.0).await, "drives");
        let task = process.async_handle.duty_rx.borrow().task;
        let watcher = process.async_handle.sender();

        watcher.set_rt_late(true);
        assert!(alarms_until(&process, |a| a.contains(codes::RT_TICKS_LATE)).await);
        assert_eq!(
            probe_robot::alarm::CATALOG[codes::RT_TICKS_LATE.index()].grade,
            probe_robot::AlarmGrade::Caution
        );
        assert!(speed_until(&process, |v| v > 0.5).await, "drives on");
        assert_eq!(
            process.async_handle.duty_rx.borrow().task,
            task,
            "the task is kept"
        );

        watcher.set_rt_late(false);
        assert!(alarms_until(&process, |a| !a.contains(codes::RT_TICKS_LATE)).await);
        assert!(speed_until(&process, |v| v > 1.0).await, "goes on");
        process.shutdown().await.unwrap();
    }

    /// A transfer gone wrong stops the robot until a person resets, and that reset
    /// clears it; the steering check's Critical outlasts the reset for a restart.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_transfer_fault_clears_on_a_reset_and_a_failed_steering_check_does_not() {
        use crate::safety_thread::WorkFault;
        use probe_robot::RobotFaultState;
        let process = RobotProcess::spawn(
            test_process_config(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        process
            .send_command(ControlCommand::Initialize)
            .await
            .unwrap();
        assert!(duty_until(&process, |d| d.fault == RobotFaultState::None).await);
        let sender = process.async_handle.sender();
        for fault in [WorkFault::LiftShort, WorkFault::LoadMismatch] {
            sender.report_work_fault(fault);
            assert!(
                duty_until(&process, |d| d.fault == RobotFaultState::EmergencyStop).await,
                "{fault:?} stops the robot"
            );
            process
                .send_command(ControlCommand::ClearEmergencyStop { through: None })
                .await
                .unwrap();
            assert!(
                duty_until(&process, |d| d.fault == RobotFaultState::None).await,
                "{fault:?}: the reset clears it"
            );
        }

        sender.report_work_fault(WorkFault::SteerCheckFailed);
        assert!(duty_until(&process, |d| d.fault == RobotFaultState::Fault).await);
        process
            .send_command(ControlCommand::ClearEmergencyStop { through: None })
            .await
            .unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert_eq!(
            process.async_handle.duty_rx.borrow().fault,
            RobotFaultState::Fault,
            "a Critical outlasts the reset"
        );
        process.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_fitted_switch_sets_the_mode_and_refuses_the_software_switch() {
        use probe_device::SwitchPosition;
        use probe_robot::RobotModeState;
        use probe_robot::alarm::codes;

        let mut process = RobotProcess::spawn(
            test_process_config(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        let turned = std::sync::Arc::new(std::sync::Mutex::new(Some(SwitchPosition::Automatic)));
        let silent = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let switch = |turned, silent| TestSwitch {
            inner: probe_device::StubOperatingSwitch::new("mode", None),
            turned,
            silent,
            connected: false,
        };
        process
            .attach_operating_switch(switch(turned.clone(), silent.clone()), bms_task())
            .unwrap();
        assert!(
            process
                .attach_operating_switch(switch(turned.clone(), silent.clone()), bms_task())
                .is_err(),
            "one operating switch"
        );
        assert_eq!(
            process
                .async_handle
                .set_operating_switch(SwitchPosition::Manual),
            Err(crate::SwitchFitted),
            "the switch on the robot wins"
        );

        start_driving(&process).await;
        assert!(
            speed_until(&process, |v| v > 1.0).await,
            "drives on automatic"
        );

        *turned.lock().unwrap() = Some(SwitchPosition::Maintenance);
        assert!(
            speed_until(&process, |v| v < 1e-9).await,
            "halts on maintenance"
        );
        *turned.lock().unwrap() = Some(SwitchPosition::Automatic);
        assert!(speed_until(&process, |v| v > 1.0).await, "goes on");

        silent.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(alarms_until(&process, |a| a.contains(codes::OPERATING_SWITCH_COMM_LOSS)).await);
        assert!(
            duty_until(&process, |d| d.mode == RobotModeState::Unknown).await,
            "it no longer says automatic"
        );
        assert!(speed_until(&process, |v| v < 1e-9).await, "and stands");

        // Turned while its link is down: the mode it comes back with is the one read.
        *turned.lock().unwrap() = Some(SwitchPosition::Manual);
        silent.store(false, std::sync::atomic::Ordering::Relaxed);
        assert!(duty_until(&process, |d| d.mode == RobotModeState::Manual).await);
        process.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn a_bms_needs_a_process_that_takes_the_battery_from_a_device() {
        let mut process = RobotProcess::spawn(
            test_process_config(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        let err = process
            .attach_bms(TestBms::new().0, bms_task())
            .unwrap_err();
        assert!(matches!(err, RuntimeError::DeviceFeed(_)), "{err}");
        process.shutdown().await.unwrap();
    }

    /// A payload sensor whose reading and link the test sets.
    struct TestPayloadSensor {
        inner: probe_device::StubPayloadSensor,
        /// What it reads, and whether its link is broken.
        set: std::sync::Arc<std::sync::Mutex<(Option<bool>, bool)>>,
        connected: bool,
    }

    impl TestPayloadSensor {
        fn broken(&self) -> bool {
            self.set.lock().unwrap().1
        }
    }

    impl DeviceInfo for TestPayloadSensor {
        fn device_id(&self) -> &str {
            self.inner.device_id()
        }
        fn update_rate_hz(&self) -> f64 {
            self.inner.update_rate_hz()
        }
        fn health(&self) -> SensorHealth {
            self.inner.health()
        }
    }

    impl DeviceDriver for TestPayloadSensor {
        fn read(&mut self) -> Result<(), DeviceError> {
            if self.broken() {
                return Err(DeviceError::Transport("the test broke the sensor".into()));
            }
            let payload = self.set.lock().unwrap().0;
            self.inner.set_payload(payload);
            Ok(())
        }
        fn write(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
    }

    impl Connectable for TestPayloadSensor {
        fn connect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
            if self.broken() {
                return Err(DeviceError::Transport("the test broke the sensor".into()));
            }
            self.connected = true;
            Ok(())
        }
        fn disconnect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
            self.connected = false;
            Ok(())
        }
        fn is_connected(&self) -> bool {
            self.connected
        }
        fn reset(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
    }

    impl probe_device::PayloadSensorPort for TestPayloadSensor {
        fn payload(&self) -> Option<bool> {
            probe_device::PayloadSensorPort::payload(&self.inner)
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_payload_sensor_s_reading_reaches_the_work_and_a_silent_one_reads_as_none() {
        let mut process = RobotProcess::spawn(
            test_process_config(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        let set = std::sync::Arc::new(std::sync::Mutex::new((Some(true), false)));
        let reading = process
            .attach_payload_sensor(
                TestPayloadSensor {
                    inner: probe_device::StubPayloadSensor::new("scan", None),
                    set: std::sync::Arc::clone(&set),
                    connected: false,
                },
                DeviceTaskConfig {
                    device_id: "scan".into(),
                    ..bms_task()
                },
            )
            .unwrap();
        process
            .send_command(ControlCommand::Initialize)
            .await
            .unwrap();
        let read_until = |wanted: Option<bool>| {
            let reading = reading.clone();
            robot_until(&process, move || reading.payload() == wanted)
        };
        assert!(read_until(Some(true)).await);
        set.lock().unwrap().0 = Some(false);
        assert!(read_until(Some(false)).await);

        set.lock().unwrap().1 = true;
        assert!(
            read_until(None).await,
            "a silent sensor reads as no reading"
        );
        assert!(alarms_until(&process, |a| a.contains(codes::PAYLOAD_SENSOR_COMM_LOSS)).await);

        set.lock().unwrap().1 = false;
        assert!(alarms_until(&process, |a| !a.contains(codes::PAYLOAD_SENSOR_COMM_LOSS)).await);
        assert!(read_until(Some(false)).await, "it reads again once back");
        process.shutdown().await.unwrap();
    }

    /// An IMU whose link the test breaks; each read stamps a later reading.
    struct TestImu {
        inner: probe_device::StubImu,
        broken: std::sync::Arc<std::sync::atomic::AtomicBool>,
        reads: u64,
        connected: bool,
    }

    impl TestImu {
        fn broken(&self) -> bool {
            self.broken.load(std::sync::atomic::Ordering::Relaxed)
        }
    }

    impl DeviceInfo for TestImu {
        fn device_id(&self) -> &str {
            self.inner.device_id()
        }
        fn update_rate_hz(&self) -> f64 {
            self.inner.update_rate_hz()
        }
        fn health(&self) -> SensorHealth {
            self.inner.health()
        }
    }

    impl DeviceDriver for TestImu {
        fn read(&mut self) -> Result<(), DeviceError> {
            if self.broken() {
                return Err(DeviceError::Transport("the test broke the IMU".into()));
            }
            self.reads += 1;
            self.inner.set_reading(probe_device::ImuData {
                angular_velocity: Some([0.0; 3]),
                linear_acceleration: Some([0.0, 0.0, 9.8]),
                magnetic_field: None,
                orientation: None,
                timestamp_ms: self.reads,
            });
            Ok(())
        }
        fn write(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
    }

    impl Connectable for TestImu {
        fn connect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
            if self.broken() {
                return Err(DeviceError::Transport("the test broke the IMU".into()));
            }
            self.connected = true;
            Ok(())
        }
        fn disconnect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
            self.connected = false;
            Ok(())
        }
        fn is_connected(&self) -> bool {
            self.connected
        }
        fn reset(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
    }

    impl probe_device::ImuPort for TestImu {
        fn capabilities(&self) -> probe_device::ImuCapability {
            self.inner.capabilities()
        }
        fn latest_reading(&self) -> Option<&probe_device::ImuData> {
            self.inner.latest_reading()
        }
    }

    /// What the localization was last given of the IMU: its reading's stamp and its
    /// health's status.
    type SeenImu =
        std::sync::Arc<std::sync::Mutex<Option<(Option<u64>, Option<probe_device::SensorStatus>)>>>;

    /// A localization standing still that keeps what it was last given of the IMU.
    struct ImuWatchingLocalization {
        inner: StubLocalization,
        seen: SeenImu,
    }

    impl LocalizationPort for ImuWatchingLocalization {
        #[allow(clippy::unnecessary_literal_bound)]
        fn name(&self) -> &str {
            "ImuWatchingLocalization"
        }
        fn interval_ms(&self) -> u64 {
            10
        }
        fn update(
            &mut self,
            input: &probe_localization::LocalizationInput,
        ) -> Result<(), probe_localization::LocalizationError> {
            *self.seen.lock().unwrap() = Some((
                input.imu.map(|r| r.timestamp_ms),
                input.imu_health.map(|h| h.status),
            ));
            self.inner.update(input)
        }
        fn output(&self) -> probe_localization::LocalizationEstimate {
            self.inner.output()
        }
        fn reset(&mut self, pose: Pose) {
            self.inner.reset(pose);
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_imu_s_readings_reach_the_localization_and_a_silent_one_reads_as_none() {
        let seen = SeenImu::default();
        let mut process = RobotProcess::spawn(
            test_process_config(),
            Box::new(ImuWatchingLocalization {
                inner: StubLocalization::new(Pose::ORIGIN),
                seen: std::sync::Arc::clone(&seen),
            }),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        );
        let broken = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let imu = |id: &str| TestImu {
            inner: probe_device::StubImu::new_6dof(id, 50.0),
            broken: std::sync::Arc::clone(&broken),
            reads: 0,
            connected: false,
        };
        let task = |id: &str| DeviceTaskConfig {
            device_id: id.into(),
            ..bms_task()
        };
        process.attach_imu(imu("imu"), task("imu")).unwrap();
        let err = process.attach_imu(imu("imu-2"), task("imu-2")).unwrap_err();
        assert!(matches!(err, RuntimeError::DeviceFeed(_)), "{err}");
        process
            .send_command(ControlCommand::Initialize)
            .await
            .unwrap();
        let seen_until = |wanted: fn(Option<u64>, Option<probe_device::SensorStatus>) -> bool| {
            let seen = std::sync::Arc::clone(&seen);
            robot_until(&process, move || {
                let seen = *seen.lock().unwrap();
                seen.is_some_and(|(stamp, status)| wanted(stamp, status))
            })
        };
        let reading = |stamp: Option<u64>, status| {
            stamp.is_some() && status == Some(probe_device::SensorStatus::Ok)
        };
        assert!(seen_until(reading).await, "the localization reads the IMU");

        broken.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(
            seen_until(|stamp, status| stamp.is_none()
                && status == Some(probe_device::SensorStatus::Error))
            .await,
            "a silent IMU reads as no reading"
        );
        assert!(alarms_until(&process, |a| a.contains(codes::IMU_COMM_LOSS)).await);

        broken.store(false, std::sync::atomic::Ordering::Relaxed);
        assert!(alarms_until(&process, |a| !a.contains(codes::IMU_COMM_LOSS)).await);
        assert!(seen_until(reading).await, "it reads again once back");
        process.shutdown().await.unwrap();
    }
}
