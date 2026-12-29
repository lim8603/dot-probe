//! One robot, assembled from its `ModelConfig.toml` and started: the same steps
//! for `robot-serve`, which runs one, and for a simulator that runs many in one
//! process, so a simulated robot is the robot server's robot and not a likeness of
//! it. See ADR-070.
//!
//! What a process has once stays with the caller: the real-time plan, the log
//! writer, the agent's lower axis and the OS signals. Everything here is the
//! robot's own.

use std::path::PathBuf;
use std::sync::Arc;

use probe_device::{PioCapability, PioMedium};
use probe_fleet_interface::AnnouncedLimits;
use probe_fleet_interface::types::{Capabilities, capability};
use probe_fleet_interface_conduit::settings_from_pb;
use probe_robot::HandOnWheels;
use probe_robot::runtime::RobotRuntimeConfig;
use probe_runtime::IdentifierReader;
use probe_runtime::attachment_runtime::AttachmentRuntimeConfig;
use probe_runtime::config::ModelConfig;
use probe_runtime::control_thread::InitialPose;
use probe_runtime::maintenance::MaintenanceConfig;
use probe_runtime::model_settings::Fitted;
use probe_runtime::{
    ChargeContactor, ControlCommand, DataStore, PermissiveInterlock, RobotProcess,
    RobotProcessConfig,
};

use crate::boot::Boot;
use crate::counters::{
    self, COMMIT_INTERVAL, CounterBook, CounterWriterHandle, REPORT_INTERVAL, Reporting, items,
};
use crate::data_dir::{self, DataDir};
use crate::deck::{Deck, DeckSlot};
use crate::dock_marker::DockMarker;
use crate::factory::{self, DeviceRole, DoorSetUp, FittedPio, PortSetUp, TransferPeer};
use crate::fleet_link::mqtt::{Brokers, PortTools, RobotFeed};
use crate::fleet_link::{FirstPose, Identity, Link, ModelInForce};
use crate::kept_frontier::{FrontierFile, FrontierKeeper, take_back};
use crate::kept_settings::{KeptSettings, SettingsFile, SettingsKeeper};
use crate::lifetime;
use crate::port_work::TransferSensing;
use crate::port_work::{DockingModel, Fork};
use crate::sampler::{Sampler, Sources};

/// What makes one robot of a model: who it is, where its fleet is and where it
/// keeps what outlasts a run.
#[derive(Debug)]
pub struct RobotSpec {
    /// The robot's id in the fleet's roster, which names its broker tenant and
    /// topics.
    pub robot_id: uuid::Uuid,
    /// Its fleet's brokers, with its own mutual TLS: the broker reads the robot's
    /// tenant from its client certificate. `None` runs it with no fleet link.
    pub brokers: Option<Brokers>,
    /// Its data directory, for what must outlive the run, such as the lifetime counters
    /// and the dock marker; `None` keeps nothing.
    pub data_dir: Option<PathBuf>,
    /// This run of the robot.
    pub boot: Boot,
    /// Whoever supervises the process starts it again on a system reset, so the
    /// robot may take one.
    pub restarted_on_reset: bool,
}

/// A robot assembled and running its threads, not yet initialized.
pub struct AssembledRobot {
    pub process: RobotProcess,
    /// The lifetime counters' writer, when it keeps them; joined once the process
    /// has shut down and nothing counts any more.
    pub counter_writer: Option<CounterWriterHandle>,
    /// The robot may stand docked as this start finds it, so nothing this start
    /// does may move it inside equipment: its dock marker stands, or its data
    /// directory or marker cannot be read. See ADR-090.
    pub docked_at_start: bool,
    /// The handles a simulation puts causes on its virtual devices by. See ADR-101.
    pub causes: factory::Causes,
    /// The hand a simulation has a person move the robot by; `None` for a model that is
    /// not simulated. See ADR-101.
    pub by_hand: Option<HandOnWheels>,
    /// The params of its raised alarms: work off the real-time path sets them as
    /// it raises its code, and the fleet link reports them.
    pub alarm_params: crate::alarm_params::AlarmParams,
    fleet: Option<FleetStart>,
    /// The robot's wireless link as something reads it, which the state frames
    /// report; `None` reports none. See ADR-110.
    link:
        Option<tokio::sync::watch::Receiver<Option<probe_fleet_interface_conduit::pb::LinkReport>>>,
    /// The work its fleet link holds, which the link publishes as it reports;
    /// stays `None` for a robot without a link.
    work: tokio::sync::watch::Sender<Option<String>>,
    /// Keeps the work the fleet link reported on disk, once the link has started
    /// and when the robot has a data directory.
    kept: Option<Arc<FrontierKeeper>>,
    /// Keeps the settings its fleet set on disk, as `kept` does the work.
    kept_settings: Option<Arc<SettingsKeeper>>,
    /// Set once the robot takes a system reset and its process ends for it, which
    /// its fleet link reports on every state frame from then on.
    pub system_reset: Arc<std::sync::atomic::AtomicBool>,
    /// What the program asks of the fleet link as it ends, once
    /// [`start`](Self::start) started one.
    link_ending: Arc<std::sync::OnceLock<crate::fleet_link::mqtt::LinkEnding>>,
}

impl AssembledRobot {
    /// The work the robot's fleet link holds, for the host agent's last check
    /// before it stops, restarts or updates the robot.
    #[must_use]
    pub fn link_work(&self) -> tokio::sync::watch::Receiver<Option<String>> {
        self.work.subscribe()
    }

    /// What keeps the work the fleet link reported on disk, for a stop asked for
    /// to wait on before it ends; `None` before [`start`](Self::start), or for a
    /// robot that keeps none.
    #[must_use]
    pub fn kept_work(&self) -> Option<Arc<FrontierKeeper>> {
        self.kept.clone()
    }

    /// What keeps the settings its fleet set on disk, for a stop asked for to wait on;
    /// `None` as [`kept_work`](Self::kept_work) is.
    #[must_use]
    pub fn kept_settings(&self) -> Option<Arc<SettingsKeeper>> {
        self.kept_settings.clone()
    }

    /// What the program asks of the fleet link as it ends, set once
    /// [`start`](Self::start) started one: taken before the robot is handed to
    /// what serves it, so the program can close the link after the counters'
    /// last commit.
    #[must_use]
    pub fn link_ending(&self) -> Arc<std::sync::OnceLock<crate::fleet_link::mqtt::LinkEnding>> {
        Arc::clone(&self.link_ending)
    }

    /// The handle a simulation puts a way of failing the fleet's flow cap on this
    /// robot through; `None` once [`start`](Self::start) took the fleet link, or
    /// for a robot without one.
    #[must_use]
    pub fn cap_fault(&self) -> Option<crate::fleet_link::CapFaultHandle> {
        self.fleet.as_ref().map(|fleet| fleet.link.cap_fault())
    }

    /// Reports the wireless link `link` reads in the state frames, from the next
    /// [`start`](Self::start) on. See ADR-110.
    pub fn reads_link(
        &mut self,
        link: tokio::sync::watch::Receiver<Option<probe_fleet_interface_conduit::pb::LinkReport>>,
    ) {
        self.link = Some(link);
    }

    /// Initializes the robot, then starts its fleet link when it has one.
    ///
    /// # Errors
    /// The robot refusing the command, or a fleet link that cannot start.
    pub async fn start(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        self.process
            .send_command(ControlCommand::Initialize)
            .await?;
        let Some(fleet) = self.fleet.take() else {
            return Ok(());
        };
        let judge = self.process.take_judge().map(std::sync::Mutex::new);
        let process = &self.process;
        let mut link = fleet.link;
        // What an earlier run was set holds until the fleet hands its settings over.
        let mut drive = process.drive.clone();
        if let Some(held) = link.settings() {
            drive.set_settings(held.drive.as_deref());
        }
        if let Some(limits) = link.deviation() {
            let limits = crate::fleet_link::leg_deviation(limits);
            process
                .send_command(ControlCommand::SetLegDeviation(Some(limits)))
                .await?;
        }
        let kept_settings = fleet.settings_file.map(|file| {
            let sender = process.async_handle.sender();
            Arc::new(SettingsKeeper::start(
                file,
                link.kept_settings(),
                move |failed| {
                    sender.set_data_store_failed(DataStore::Settings, failed);
                },
            ))
        });
        let settings_keeper = kept_settings.clone();
        let kept = fleet.kept_frontier.map(|file| {
            let sender = process.async_handle.sender();
            Arc::new(take_back(file, &mut link, move |failed| {
                sender.set_data_store_failed(DataStore::Frontier, failed);
            }))
        });
        let kept_work = kept.clone();
        let feed = RobotFeed {
            motion: process.async_handle.motion_rx.clone(),
            duty: process.async_handle.duty_rx.clone(),
            alarms: process.async_handle.alarms_rx.clone(),
            self_check: process.async_handle.self_check_rx.clone(),
            events: process.async_handle.subscribe_events(),
            control: process.async_handle.sender(),
            judge,
            deck: deck_of(process, fleet.deck),
            port: fleet.port,
            dock_marker: fleet.dock_marker,
            kept,
            kept_settings,
            counters: fleet.counters,
            drive: std::sync::Mutex::new(drive),
            drive_report: process.async_handle.drive_report_rx.clone(),
            field_sets: fleet.field_sets.map(|sets| *sets),
            alarm_params: self.alarm_params.clone(),
            link: self.link.take(),
            work: self.work.clone(),
            ending_for_system_reset: Arc::clone(&self.system_reset),
        };
        tracing::info!(
            "fleet link: robot {} via {:?}{}",
            link.robot_id(),
            fleet.brokers.addrs,
            if fleet.brokers.tls.is_some() {
                " over mutual TLS"
            } else {
                " in plaintext"
            }
        );
        let ending = crate::fleet_link::mqtt::spawn(link, feed, fleet.brokers)?;
        let _ = self.link_ending.set(ending);
        self.kept = kept_work;
        self.kept_settings = settings_keeper;
        Ok(())
    }
}

/// Plans the brake release test `config` asks for at start-up, if any, for a robot
/// that may stand `docked`.
fn plan_release_test(
    process: &RobotProcess,
    config: &ModelConfig,
    docked: bool,
) -> Result<(), probe_runtime::RuntimeError> {
    let Some(limit) = config.self_test.release_test_limit_rad() else {
        return Ok(());
    };
    // A robot with a slot that senses no load cannot tell it carries none.
    let devices = process.attachment_handles().iter();
    let load = devices
        .filter(|_| factory::senses_every_load(config))
        .map(probe_runtime::attachment_runtime::AttachmentRuntimeHandle::shared_snapshot)
        .collect();
    process.test_brake_release_at_start(limit, load, docked)
}

/// Assembles the robot `config` builds as `spec` names it: its algorithms, its
/// devices, its transfer device, its lifetime counters and its fleet link, ready
/// to [`start`](AssembledRobot::start).
///
/// # Errors
/// A model that does not assemble or a device the process refuses.
pub async fn assemble(
    config: &ModelConfig,
    spec: RobotSpec,
) -> Result<AssembledRobot, Box<dyn std::error::Error>> {
    let docking = docking_model(config)?;
    let (kept_settings, settings_lost) = settings_kept(&spec, &config.robot.name);
    let (localization, place_lost) =
        factory::localization_for(&config.algorithms.localization, config.simulation)?;
    let started_by = started_by(config, kept_settings.as_deref());
    let algorithm = localization.initial_pose_timeout();
    let first_pose = FirstPose {
        now: started_by.first_pose_timeout()?.unwrap_or(algorithm),
        algorithm,
    };
    let (mut process, alarm_table, by_hand) = spawn_on(
        &started_by,
        localization,
        spec.robot_id,
        spec.restarted_on_reset,
    )?;
    // Until its fleet hands them over again and they are written.
    let sender = process.async_handle.sender();
    sender.set_data_store_failed(DataStore::Settings, settings_lost);
    let mut fitted = attach_devices(&mut process, config)?;
    let causes = std::mem::take(&mut fitted.causes).with_place_lost(place_lost);
    if config.self_test.brake == probe_runtime::config::BrakeTest::Feedback {
        process.check_brake_hold_at_start()?;
    }
    if config.self_test.main_contactor == probe_runtime::config::MainContactorTest::OpenRequest {
        process.test_main_contactor_at_start()?;
    }
    let (set_ups, peers) = fitted
        .sim
        .take()
        .map(|sim| {
            let peers = (sim.transfer_peer, sim.slot_peer);
            ((sim.set_up, sim.set_up_door), peers)
        })
        .unzip();
    let (mut transfer_peer, slot_peer) = peers.unzip();
    let (set_up, set_up_door) = set_ups.unzip();
    attach_attachment(
        &mut process,
        config,
        |slot| match slot {
            None => transfer_peer.take(),
            Some(_) => slot_peer.as_ref().map(|peer| peer()),
        },
        &fitted.work_until,
    )?;
    let kept = keep_lifetime(&mut process, spec.data_dir, spec.robot_id).await;
    plan_release_test(&process, config, kept.docked_at_start)?;
    let counter_writer = kept.counter_writer;
    let counters = counter_writer.as_ref().map(CounterWriterHandle::book);
    let charge = charge_contactor(&process, &fitted.roles);
    if config
        .behavior_check
        .as_ref()
        .is_some_and(probe_runtime::BehaviorCheckSection::checks_contactor)
    {
        process.check_charge_contactor_after_charges()?;
    }
    let hardware = AnnouncedLimits::from_axes(process.drive.hardware());
    let model = ModelInForce::new(
        config.clone(),
        Fitted {
            charge_aux: process.check_charge_contactor_after_charges().is_ok(),
        },
        first_pose,
    );
    let sensed = (fitted.sensing, fitted.reader);
    let fleet = spec.brokers.map(|brokers| {
        FleetStart::new(
            config,
            (spec.robot_id, brokers),
            spec.boot,
            &alarm_table,
            (fitted.pio, (set_up, set_up_door), charge, sensed),
            (docking, hardware, model, kept_settings.as_deref()),
            (
                kept.dock_marker,
                counters,
                kept.frontier,
                kept.settings_file,
            ),
        )
    });
    Ok(AssembledRobot {
        process,
        counter_writer,
        docked_at_start: kept.docked_at_start,
        causes,
        by_hand,
        alarm_params: crate::alarm_params::AlarmParams::default(),
        fleet,
        link: None,
        work: tokio::sync::watch::Sender::new(None),
        kept: None,
        kept_settings: None,
        system_reset: Arc::default(),
        link_ending: Arc::default(),
    })
}

/// The settings an earlier run of the robot `spec` names, a `model`, kept. They are for its
/// link to lay over whole: on no fleet a robot goes by its file and has none. Returns
/// beside them whether there were some that cannot be read. Boxed: the caller holds them
/// across its awaits, and by value they would swell its future.
fn settings_kept(spec: &RobotSpec, model: &str) -> (Option<Box<KeptSettings>>, bool) {
    match &spec.data_dir {
        Some(dir) if spec.brokers.is_some() => {
            let kept = SettingsFile::in_dir(dir).load(model);
            let lost = kept.is_err();
            (kept.unwrap_or_default().map(Box::new), lost)
        }
        _ => (None, false),
    }
}

/// The model as this start runs its threads by it: `config` with the settings an
/// earlier run `kept` laid over it, docking as it did then while a payload it took in
/// so is aboard.
///
/// Whether the devices a setting needs are fitted is not known before they are
/// attached, and nothing read here turns on it: the link judges the settings again
/// with what is fitted.
fn started_by(config: &ModelConfig, kept: Option<&KeptSettings>) -> ModelConfig {
    let Some(sent) = kept.and_then(|kept| kept.settings.as_ref()) else {
        return config.clone();
    };
    let (mut settings, _) = settings_from_pb(sent);
    let fitted = Fitted { charge_aux: true };
    let (mut model, _) = config.overlaid(&mut settings.model, settings.deviation, fitted);
    if let Some(docks_by) = kept.and_then(|kept| kept.docks_by.as_ref()) {
        let (mut docks_by, _) = settings_from_pb(docks_by);
        let (docked, _) = config.overlaid(&mut docks_by.model, None, fitted);
        model.hold_docking_back_from(&docked);
    }
    model
}

/// How the model docks.
///
/// A fork needs no load sensor of its own: at equipment that trades no signals the
/// robot checks the port with what sensors it has and trusts the upstream for the
/// rest. Work over signals, which ends on that sensor, is refused where it is
/// taken. See ADR-085.
///
/// # Errors
/// A model whose transfer sides, charge sides, dock tolerance, kinematics, leg
/// tuning or fork do not parse, or one with a fork and no lift to move it.
pub fn docking_model(config: &ModelConfig) -> Result<DockingModel, Box<dyn std::error::Error>> {
    let fork = config.fork()?;
    if fork.is_some() && !config.attachment.as_ref().is_some_and(factory::lifts) {
        return Err("[fork] needs a lift as the model's [attachment]".into());
    }
    Ok(DockingModel {
        sides: config.transfer_sides()?,
        charge_sides: config.charge_sides()?,
        tolerance: config.dock_tolerance()?,
        kinematics: config.kinematics()?.0,
        tuning: config.leg_tuning()?,
        fork: fork.as_ref().map(Fork::from),
        senses_load: factory::senses_every_load(config),
        looks_in: factory::looks_into_ports(config),
    })
}

/// Assembles the model's algorithm strategies and spawns the robot process on them;
/// returns it with the alarm table it grades by. `restarted_on_reset` says whether
/// whoever supervises the process starts it again on a system reset.
///
/// # Errors
/// A model whose algorithms, kinematics, alarm table, battery temperatures, field sets,
/// start warning, leg tuning or long press do not assemble.
pub fn spawn_robot(
    config: &ModelConfig,
    robot_id: uuid::Uuid,
    restarted_on_reset: bool,
) -> Result<(RobotProcess, Box<probe_robot::AlarmTable>), Box<dyn std::error::Error>> {
    let (localization, _) =
        factory::localization_for(&config.algorithms.localization, config.simulation)?;
    let (process, alarm_table, _) = spawn_on(config, localization, robot_id, restarted_on_reset)?;
    Ok((process, alarm_table))
}

/// What [`spawn_on`] spawned: the robot's process, the alarm table it grades by and the
/// hand on its simulated wheels.
type Spawned = (
    RobotProcess,
    Box<probe_robot::AlarmTable>,
    Option<HandOnWheels>,
);

/// [`spawn_robot`] on the `localization` built already, with the hand on its wheels where
/// they are simulated.
fn spawn_on(
    config: &ModelConfig,
    localization: Box<dyn probe_localization::LocalizationPort>,
    robot_id: uuid::Uuid,
    restarted_on_reset: bool,
) -> Result<Spawned, Box<dyn std::error::Error>> {
    let by_hand = config.simulation.map(|_| HandOnWheels::default());
    let navigation = factory::build_navigation(&config.algorithms.navigation)?;
    let perception = factory::build_perception(&config.algorithms.perception)?;
    tracing::info!(
        "algorithms: localization={} navigation={} perception={}",
        config.algorithms.localization.kind,
        config.algorithms.navigation.kind,
        config.algorithms.perception.kind,
    );

    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    let (kinematics, wheelbase) = config.kinematics()?;
    let mut robot_config = RobotRuntimeConfig::new(robot_id, caps)
        .with_kinematics(kinematics, wheelbase)
        .with_max_steer_angle(config.max_steer_angle()?)
        // Whether it checks after a charge is the link's to say; a drive the check does
        // not fit has none.
        .with_steer_check(config.fitting_steer_check().ok())
        .with_steer_fault(
            config
                .simulation
                .and_then(|s| s.steer_fault)
                .map(|f| f.fault()),
        )
        .with_by_hand(by_hand.clone());
    if let Some(start) = config.simulation.and_then(|s| s.start) {
        robot_config = robot_config.with_position(start.x, start.y, start.theta);
    }
    let alarm_table = config.alarm_table()?;
    let battery_temperature = config.battery_temperature()?;
    let field_sets = config.field_sets()?;
    let start_warning = config.start_warning()?;
    let leg_tuning = config.leg_tuning()?;
    let mut process_config = RobotProcessConfig::new(robot_config)
        .with_leg_tuning(leg_tuning)
        .with_control_interval(config.robot.control_interval_ms)
        .with_alarm_table(alarm_table)
        .with_battery_temperature(battery_temperature)
        .with_brakes_without_regen(config.brakes_without_regen())
        .with_initial_pose(InitialPose::Wait {
            timeout: config.first_pose_timeout()?,
        });
    if let Some(field_sets) = field_sets {
        process_config = process_config.with_field_sets(field_sets);
    }
    if factory::takes_battery_from_device(config) {
        process_config = process_config
            .with_battery_from_device()
            .with_battery_capacity(factory::battery_capacity_ah(config)?);
    }
    process_config = process_config
        .with_start_warning(start_warning)
        .with_blocked_danger_ms(config.blocked_danger_ms())
        .with_system_reset(probe_runtime::SystemResetConfig {
            long_press_ms: config.long_press_ms()?,
            agent: restarted_on_reset,
        });
    let process = RobotProcess::spawn(process_config, localization, navigation, perception);
    Ok((process, Box::new(alarm_table), by_hand))
}

/// Assembles every device of the model, safety devices onto the safety thread, and
/// logs what each became.
///
/// # Errors
/// [`factory::FactoryError`] for a device it cannot assemble.
pub fn attach_devices(
    process: &mut RobotProcess,
    config: &ModelConfig,
) -> Result<factory::Fitted, factory::FactoryError> {
    let fitted = factory::attach_devices(process, config)?;
    for (device, role) in config.devices.iter().zip(&fitted.roles) {
        tracing::info!("device '{}' ({}) attached: {role}", device.id, device.kind);
    }
    Ok(fitted)
}

/// Attaches the Direct-Control sub-runtime of the model's transfer device, if it
/// has one, or one for each slot of its deck; `transfer_peer` is asked, with the slot,
/// where each device moves a payload on a simulated
/// robot, and `work_until` where it notes when it stops moving.
///
/// # Errors
/// [`factory::FactoryError`] if the device's selector is unknown or its feature
/// is disabled.
pub fn attach_attachment(
    process: &mut RobotProcess,
    config: &ModelConfig,
    mut transfer_peer: impl FnMut(Option<&str>) -> Option<TransferPeer>,
    work_until: &factory::WorkUntil,
) -> Result<(), factory::FactoryError> {
    let lowered = config.fork.as_ref().map(|fork| fork.lowered_mm);
    for (slot, att) in config.transfer_devices() {
        let work_until = Some(work_until.clone());
        let runtime = factory::build_attachment(att, transfer_peer(slot), lowered, work_until)?;
        process.attach_attachment_runtime(
            runtime,
            Box::new(PermissiveInterlock),
            AttachmentRuntimeConfig {
                attachment_id: att.id.clone(),
                cycle_interval_ms: 20,
            },
        );
        tracing::info!("attachment '{}' ({}) attached", att.id, att.kind);
    }
    Ok(())
}

/// The payload deck of `process`, whose transfer devices were attached in the order
/// of `slots`.
fn deck_of(process: &RobotProcess, slots: Vec<(Option<String>, bool)>) -> Deck {
    let devices = process.attachment_handles().iter();
    let slots = slots.into_iter().zip(devices);
    let slots = slots.map(|((name, senses_load), device)| DeckSlot {
        name,
        ends: device.ends(),
        senses_load,
    });
    Deck::new(slots.collect())
}

/// What the robot keeps in its data directory.
pub struct Kept {
    /// The dock marker; `None` when the directory cannot be opened.
    pub dock_marker: Option<DockMarker>,
    /// The robot may stand docked as this start finds it.
    pub docked_at_start: bool,
    /// The lifetime counters' writer; `None` when they cannot be kept.
    pub counter_writer: Option<CounterWriterHandle>,
    /// What the robot reports of its work that must outlive the program; `None`
    /// when there is no directory to keep it in.
    pub frontier: Option<FrontierFile>,
    /// Where the settings the fleet sets are kept; `None` without the directory.
    pub settings_file: Option<SettingsFile>,
}

/// Opens the data directory at `path`, reads the dock marker, counts this start in
/// the lifetime counters and starts their writer, which reports them as `robot_id`;
/// without a `path`, as in the
/// demos, it keeps nothing and the robot does not stand docked. Neither a directory
/// that cannot be created nor a store that cannot be opened stops the robot: it runs
/// without what they keep, and is taken to stand docked when it cannot tell.
pub async fn keep_lifetime(
    process: &mut RobotProcess,
    path: Option<PathBuf>,
    robot_id: uuid::Uuid,
) -> Kept {
    let Some(path) = path else {
        return Kept {
            dock_marker: None,
            docked_at_start: false,
            counter_writer: None,
            frontier: None,
            settings_file: None,
        };
    };
    let sender = process.async_handle.sender();
    let dir = match DataDir::at(path) {
        Ok(dir) => dir,
        Err(e) => {
            sender.set_data_store_failed(DataStore::Counters, true);
            sender.set_data_store_failed(DataStore::DockMarker, true);
            sender.set_data_store_failed(DataStore::Frontier, true);
            sender.set_data_store_failed(DataStore::Settings, true);
            tracing::warn!(
                "{e}: running without lifetime counters, a dock marker, the work it \
                 reported or the settings its fleet set, taken to stand docked ({})",
                data_dir::ENV
            );
            return Kept {
                dock_marker: None,
                docked_at_start: true,
                counter_writer: None,
                frontier: None,
                settings_file: None,
            };
        }
    };
    tracing::info!(
        "data directory {} ({})",
        dir.path().display(),
        data_dir::ENV
    );
    let marker = DockMarker::in_dir(dir.path());
    let docked_at_start = marker.stands();
    if docked_at_start {
        tracing::info!("the robot stood docked when it last stopped, or cannot tell");
    }
    let writer = match lifetime::start(&dir).await {
        Ok(lifetime) => {
            tracing::info!(
                "lifetime counters: start {} · host boot {}",
                lifetime.book.value(items::SERVER_STARTS),
                lifetime.book.value(items::OS_BOOTS)
            );
            let sources = Sources {
                duty: process.async_handle.duty_rx.clone(),
                tally: Arc::clone(&process.async_handle.tally),
            };
            let mut sampler = Sampler::new(Arc::clone(&lifetime.book), sources.read(), lifetime.pc)
                .with_parts(sources.parts());
            let host_id = probe_system::host::host_id();
            if host_id.is_empty() {
                tracing::warn!(
                    "lifetime counters: this computer's hardware value cannot be read; \
                     a copy of this disk on another computer is told by its chain alone \
                     (run as root, or pass it in {})",
                    probe_system::host::HOST_ID_ENV
                );
            } else {
                tracing::info!(host_id = %host_id, "lifetime counters: this computer's hardware value");
            }
            let reporting = Reporting {
                robot_id,
                host_id,
                every: REPORT_INTERVAL,
            };
            let writer = counters::spawn_reporting(
                Arc::new(lifetime.store.clone()),
                lifetime.book,
                (COMMIT_INTERVAL, Some(reporting)),
                move |failed| sender.set_data_store_failed(DataStore::Counters, failed),
                move || sampler.sample(sources.read()),
            );
            process.attach_maintenance(Box::new(lifetime.store), MaintenanceConfig::default());
            Some(writer)
        }
        Err(e) => {
            tracing::warn!("lifetime counters: {e}; running without them");
            process
                .async_handle
                .sender()
                .set_data_store_failed(DataStore::Counters, true);
            None
        }
    };
    Kept {
        dock_marker: Some(marker),
        docked_at_start,
        counter_writer: writer,
        frontier: Some(FrontierFile::in_dir(dir.path())),
        settings_file: Some(SettingsFile::in_dir(dir.path())),
    }
}

/// The charge sequence's end of the charge contactor, when a contactor bank is
/// fitted to close it.
fn charge_contactor(process: &RobotProcess, roles: &[DeviceRole]) -> Option<ChargeContactor> {
    roles
        .contains(&DeviceRole::Contactor)
        .then(|| process.charge_contactor().ok())
        .flatten()
}

/// What puts a task's port, and a door on its route, in front of a simulated
/// robot.
type SetUps = (Option<PortSetUp>, Option<DoorSetUp>);

/// The robot's link to its fleet, ready to start.
struct FleetStart {
    link: Link,
    brokers: Brokers,
    /// The slots of the payload deck, in the order their devices are attached, each
    /// with whether its device has a load sensor.
    deck: Vec<(Option<String>, bool)>,
    /// How the robot works at equipment, when it has a PIO module or a transfer
    /// device.
    port: Option<std::sync::Arc<PortTools>>,
    /// The dock marker, when the robot has a data directory.
    dock_marker: Option<DockMarker>,
    /// The lifetime counters, when the robot keeps them.
    counters: Option<Arc<CounterBook>>,
    /// What the robot reports of its work that must outlive the program, when it
    /// has a data directory.
    kept_frontier: Option<FrontierFile>,
    /// Where the settings the fleet sets are kept, when it has a data directory.
    settings_file: Option<SettingsFile>,
    /// The scanner's field sets, whose reach the state frame reports; `None` for
    /// a robot without them. Boxed: the robot is held across the server's
    /// awaits, and the sets by value would swell its future.
    field_sets: Option<Box<probe_robot::FieldSetConfig>>,
}

impl FleetStart {
    /// The link of the robot `config` builds, `fleet` naming its id and brokers,
    /// for this `boot`; `pio` is its PIO module, if it has one, and `set_up` puts a
    /// task's port, and `set_up_door` a door on its route, in front of it when it is
    /// simulated; `hardware` is what its hardware can do at all; the fleet's settings
    /// go over `model`, those an earlier run kept first; `dock_marker` keeps its docking
    /// across a stop, `counters` count its tasks and transfers, `kept_frontier` keeps
    /// the work it reported and `settings_file` the settings, when it has a data
    /// directory.
    fn new(
        config: &ModelConfig,
        (robot_id, brokers): (uuid::Uuid, Brokers),
        boot: Boot,
        alarm_table: &probe_robot::AlarmTable,
        (pio, (set_up, set_up_door), charge, (sensing, reader)): (
            Option<FittedPio>,
            SetUps,
            Option<ChargeContactor>,
            (TransferSensing, Option<IdentifierReader>),
        ),
        (docking, hardware, model, kept_settings): (
            DockingModel,
            AnnouncedLimits,
            ModelInForce,
            Option<&KeptSettings>,
        ),
        (dock_marker, counters, kept_frontier, settings_file): (
            Option<DockMarker>,
            Option<Arc<CounterBook>>,
            Option<FrontierFile>,
            Option<SettingsFile>,
        ),
    ) -> Self {
        let senses_load = factory::senses_every_load(config);
        let devices = config.transfer_devices();
        let deck: Vec<_> = devices
            .map(|(slot, device)| (slot.map(str::to_owned), factory::senses_load(device)))
            .collect();
        // The drive's values parsed already when the robot was spawned on them.
        let corner_radius = config
            .kinematics()
            .ok()
            .zip(config.max_steer_angle().ok())
            .and_then(|((model, wheelbase), steer)| {
                probe_robot::kinematics::corner_radius(model, wheelbase, steer)
            });
        let mut link = Link::new(
            Identity {
                robot_id,
                model: config.robot.name.clone(),
                capabilities: fitted_capabilities(
                    config,
                    pio.as_ref().map(|p| p.media),
                    charge.is_some(),
                    sensing.before_entry.is_some() || sensing.before_lift.is_some(),
                ),
                charges: charge.is_some(),
                senses_load,
                slots: deck
                    .iter()
                    .filter_map(|(slot, senses_load)| {
                        Some(crate::deck::NamedSlot {
                            name: slot.clone()?,
                            senses_load: *senses_load,
                        })
                    })
                    .collect(),
                docking,
                corner_radius,
                hardware,
            },
            boot,
            *alarm_table,
        )
        .with_model(model);
        if let Some(kept) = kept_settings {
            link.restore_settings(kept);
        }
        Self {
            link,
            brokers,
            port: (pio.is_some() || !deck.is_empty()).then(|| {
                std::sync::Arc::new(PortTools {
                    pio: tokio::sync::Mutex::new(pio.map(|p| p.handle)),
                    set_up,
                    set_up_door,
                    charge,
                    sensing,
                    reader: reader.map(tokio::sync::Mutex::new),
                    after_charge: tokio::sync::watch::Sender::new(None),
                    in_dock: std::sync::Mutex::default(),
                    ended: std::sync::atomic::AtomicU64::new(0),
                })
            }),
            deck,
            dock_marker,
            counters,
            kept_frontier,
            settings_file,
            // Parsed already when the robot was spawned on them.
            field_sets: config.field_sets().ok().flatten().map(Box::new),
        }
    }
}

/// What the model fits, by the fleet's capability names: what the robot
/// announces, so the fleet gives it only work it can carry out. `pio` is the
/// media of its PIO module, if it has one; `charges`, whether a charge contactor
/// is fitted; `senses_ports`, whether a payload sensor checks a port before the
/// payload moves.
///
/// A robot senses the payload when any of its layers does, the load sensor on its
/// transfer device or a sensor that checks the port: either gives a transfer
/// without signals its evidence, at every port the robot works. See ADR-085.
fn fitted_capabilities(
    config: &ModelConfig,
    pio: Option<PioCapability>,
    charges: bool,
    senses_ports: bool,
) -> Vec<String> {
    let mut fitted = vec![capability::NAVIGATION.to_owned()];
    if config.transfer_devices().next().is_some() {
        fitted.push(capability::LOAD_HANDLING.to_owned());
        if factory::senses_every_load(config) || senses_ports {
            fitted.push(capability::PAYLOAD_PRESENCE_DETECTION.to_owned());
        }
    }
    for (medium, name) in [
        (PioMedium::Rf, capability::PIO_RF),
        (PioMedium::Ir, capability::PIO_IR),
    ] {
        if pio.is_some_and(|media| media.speaks(medium)) {
            fitted.push(name.to_owned());
        }
    }
    if charges {
        fitted.push(capability::CHARGE_CONTACTOR.to_owned());
    }
    fitted
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// The default virtual model checking its brake by the release switches, with a
    /// virtual brake that is `stuck` released or not.
    fn checking_its_brake(stuck: bool) -> ModelConfig {
        let text = include_str!("../models/virtual_default.toml").replace(
            "brake = \"none\"                 # none",
            "brake = \"feedback\"             # none",
        );
        ModelConfig::from_toml_str(&format!(
            "{text}
[[devices]]
id = \"brake\"
type = \"virtual_brake\"
stuck_released = {stuck}
"
        ))
        .unwrap()
    }

    fn spec() -> RobotSpec {
        RobotSpec {
            robot_id: uuid::Uuid::new_v4(),
            brokers: None,
            data_dir: None,
            boot: Boot {
                id: uuid::Uuid::new_v4(),
                utc_offset: chrono::FixedOffset::east_opt(0).unwrap(),
            },
            restarted_on_reset: false,
        }
    }

    /// The settings an earlier run kept, `set` by the fleet, the robot docking by `docks_by`.
    fn kept(
        config: &ModelConfig,
        set: serde_json::Value,
        docks_by: Option<serde_json::Value>,
    ) -> KeptSettings {
        let pb = |set| {
            probe_fleet_interface_conduit::settings_to_pb(&probe_fleet_interface::RobotSettings {
                model: serde_json::from_value(set).unwrap(),
                ..probe_fleet_interface::RobotSettings::default()
            })
        };
        KeptSettings {
            model: config.robot.name.clone(),
            hash: "set".to_owned(),
            settings: Some(pb(set)),
            laden: docks_by.is_some(),
            docks_by: docks_by.map(pb),
            ..KeptSettings::default()
        }
    }

    /// Started again with a payload aboard, the robot's threads drive its docks as it took
    /// the payload in, and by what waits for that in nothing else.
    #[test]
    fn a_start_with_a_payload_aboard_docks_as_before_from_its_first_cycle() {
        let config =
            ModelConfig::from_toml_str(include_str!("../models/virtual_default.toml")).unwrap();
        let departs = |urad: u32| serde_json::json!({ "precise_drive": { "depart_urad": urad } });
        let set = serde_json::json!({
            "precise_drive": { "depart_urad": 30_000 },
            "start_warning": { "standstill_ms": 5_000, "warning_ms": 3_000 },
        });
        for (docks_by, expected) in [(None, 0.03), (Some(departs(80_000)), 0.08)] {
            let kept = kept(&config, set.clone(), docks_by);
            let started = started_by(&config, Some(&kept));
            let tuning = started.leg_tuning().unwrap();
            assert!((tuning.depart_rad - expected).abs() < 1e-9, "{expected}");
            assert_eq!(started.start_warning().unwrap().warning_ms, 3_000);
        }
    }

    /// Started again, the robot is told of as blocked after the time the site set: the fleet
    /// hands it the same settings again, which change nothing.
    #[test]
    fn a_start_goes_by_the_time_a_block_may_last_the_fleet_set_before() {
        use probe_fleet_interface::robot_settings::AlarmSettings;
        let config =
            ModelConfig::from_toml_str(include_str!("../models/virtual_default.toml")).unwrap();
        let mut kept = kept(&config, serde_json::json!({}), None);
        let mut set = probe_fleet_interface::RobotSettings::default();
        set.model.alarms = Some(AlarmSettings {
            blocked_danger_ms: Some(60_000),
            ..AlarmSettings::default()
        });
        kept.settings = Some(probe_fleet_interface_conduit::settings_to_pb(&set));
        let started = started_by(&config, Some(&kept));
        assert_eq!(started.blocked_danger_ms(), 60_000);
        assert_eq!(started_by(&config, None).blocked_danger_ms(), 180_000);
    }

    /// A robot started on no fleet goes by its file, whole: what a fleet set would come
    /// back in part only, the drive and deviation limits being the link's to lay over.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_robot_on_no_fleet_goes_by_its_file_alone() {
        use probe_robot::{AlarmGrade, alarm::codes::IMU_COMM_LOSS};
        let config =
            ModelConfig::from_toml_str(include_str!("../models/virtual_default.toml")).unwrap();
        let set = serde_json::json!({
            "alarms": { "codes": [{ "code": "IMU_COMM_LOSS", "grade": "Danger" }] },
        });
        let brokers = Brokers {
            addrs: vec![("127.0.0.1".to_owned(), 1883)],
            tls: None,
        };
        for (brokers, expected) in [
            (Some(brokers), AlarmGrade::Danger),
            (None, AlarmGrade::Warning),
        ] {
            let spec = spec();
            let dir = std::env::temp_dir().join(format!("probe-no-fleet-{}", spec.robot_id));
            std::fs::create_dir_all(&dir).unwrap();
            let keeper = SettingsKeeper::start(
                SettingsFile::in_dir(&dir),
                Some(kept(&config, set.clone(), None)),
                |_| {},
            );
            assert!(keeper.flush(Duration::from_secs(10)).await);
            let spec = RobotSpec {
                brokers,
                data_dir: Some(dir.clone()),
                ..spec
            };
            let robot = Box::pin(assemble(&config, spec)).await.unwrap();
            let judged = robot.process.async_handle.sender().judged();
            assert_eq!(judged.now().alarm_table.grade(IMU_COMM_LOSS), expected);
            robot.process.shutdown().await.unwrap();
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// A record the robot cannot read was there and is lost: it says so until one is
    /// written that somebody gave it since, not only for as long as it takes to write the
    /// empty one it goes on with.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_record_that_cannot_be_read_is_told_of() {
        use probe_robot::alarm::codes::ROBOT_DATA_STORE_FAILED;
        let config =
            ModelConfig::from_toml_str(include_str!("../models/virtual_default.toml")).unwrap();
        for broken in [None, Some("settings.pb"), Some("frontier.pb")] {
            let spec = spec();
            let dir = std::env::temp_dir().join(format!("probe-unread-{}", spec.robot_id));
            std::fs::create_dir_all(&dir).unwrap();
            if let Some(name) = broken {
                std::fs::write(dir.join(name), [0xff; 7]).unwrap();
            }
            let spec = RobotSpec {
                brokers: Some(Brokers {
                    addrs: vec![("127.0.0.1".to_owned(), 1)],
                    tls: None,
                }),
                data_dir: Some(dir.clone()),
                ..spec
            };
            let mut robot = Box::pin(assemble(&config, spec)).await.unwrap();
            robot.start().await.unwrap();
            tokio::time::sleep(Duration::from_millis(1_500)).await;
            let raised = *robot.process.async_handle.alarms_rx.borrow();
            assert_eq!(
                raised.contains(ROBOT_DATA_STORE_FAILED),
                broken.is_some(),
                "{broken:?}: {raised:?}"
            );
            robot.process.shutdown().await.unwrap();
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// The robot announces what its hardware can do at all, as its runtime starts
    /// with it and works every limit out within it.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_robot_announces_the_hardware_ceiling_it_drives_within() {
        let config =
            ModelConfig::from_toml_str(include_str!("../models/virtual_default.toml")).unwrap();
        let spec = RobotSpec {
            brokers: Some(Brokers {
                addrs: vec![("127.0.0.1".to_owned(), 1883)],
                tls: None,
            }),
            ..spec()
        };
        let robot = Box::pin(assemble(&config, spec)).await.unwrap();
        let hardware = robot
            .fleet
            .as_ref()
            .unwrap()
            .link
            .announcement(0)
            .hardware
            .expect("what its hardware can do at all");
        let within = AnnouncedLimits::from_axes(robot.process.drive.hardware());
        assert!(hardware.speed_mmps.is_some(), "it bounds its speed");
        assert_eq!(
            (
                hardware.speed_mmps,
                hardware.accel_mmps2,
                hardware.decel_mmps2,
                hardware.jerk_mmps3
            ),
            (
                within.speed_mmps,
                within.accel_mmps2,
                within.decel_mmps2,
                within.jerk_mmps3
            )
        );
    }

    /// A protective-stop device that reports its self test failed faults the start;
    /// one that reports it passed starts.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_failed_scanner_self_test_faults_the_start() {
        use probe_robot::alarm::codes::SAFETY_SELF_TEST_FAILED;
        use probe_robot::{RobotFaultState, RobotRunState};
        for fails in [false, true] {
            let config = ModelConfig::from_toml_str(
                &include_str!("../models/virtual_safety_fields.toml").replace(
                    "# self_test_fails = false",
                    &format!("self_test_fails = {fails}"),
                ),
            )
            .unwrap();
            let robot = assemble(&config, spec()).await.unwrap();
            robot
                .process
                .send_command(ControlCommand::Initialize)
                .await
                .unwrap();
            let mut duty = robot.process.async_handle.duty_rx.clone();
            let over = tokio::time::timeout(
                Duration::from_secs(20),
                duty.wait_for(|d| d.run == RobotRunState::Idle),
            )
            .await
            .expect("start-up over")
            .unwrap()
            .fault;
            assert_eq!(
                over != RobotFaultState::None,
                fails,
                "self test fails: {fails}"
            );
            let mut alarms = robot.process.async_handle.alarms_rx.clone();
            let raised = tokio::time::timeout(
                Duration::from_secs(5),
                alarms.wait_for(|a| a.contains(SAFETY_SELF_TEST_FAILED)),
            )
            .await
            .is_ok();
            assert_eq!(raised, fails, "self test fails: {fails}");
            robot.process.shutdown().await.unwrap();
        }
    }

    /// A protective-stop device that answers but reports no self-test result holds the
    /// start, showing the step running against its time, and faults it once the time
    /// is out: the step failed with its own code, not the first answer's.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_scanner_without_a_self_test_result_faults_the_start_once_its_time_is_out() {
        use probe_robot::alarm::codes::{DEVICE_NO_ANSWER_AT_BOOT, SAFETY_SELF_TEST_NO_RESULT};
        use probe_robot::{CheckItem, RobotFaultState, RobotRunState, StepState};
        let config = ModelConfig::from_toml_str(
            &include_str!("../models/virtual_safety_fields.toml").replace(
                "# self_test_fails = false",
                "self_test_silent = true\nself_test_s = 2",
            ),
        )
        .unwrap();
        let robot = assemble(&config, spec()).await.unwrap();
        robot
            .process
            .send_command(ControlCommand::Initialize)
            .await
            .unwrap();
        let mut check = robot.process.async_handle.self_check_rx.clone();
        let running = tokio::time::timeout(
            Duration::from_secs(10),
            check.wait_for(|c| {
                c.step(CheckItem::SafetySelfTest)
                    .is_some_and(|s| s.state == StepState::Running)
            }),
        )
        .await
        .expect("the self test runs")
        .unwrap()
        .step(CheckItem::SafetySelfTest)
        .copied()
        .unwrap();
        assert_eq!(running.limit_ms, Some(2_000));
        assert_eq!(
            robot.process.async_handle.duty_rx.borrow().run,
            RobotRunState::Initializing,
            "held while it runs"
        );

        let mut duty = robot.process.async_handle.duty_rx.clone();
        let over = tokio::time::timeout(
            Duration::from_secs(20),
            duty.wait_for(|d| d.run == RobotRunState::Idle),
        )
        .await
        .expect("start-up over")
        .unwrap()
        .fault;
        assert_ne!(over, RobotFaultState::None);
        let alarms = *robot.process.async_handle.alarms_rx.borrow();
        assert!(alarms.contains(SAFETY_SELF_TEST_NO_RESULT), "{alarms:?}");
        assert!(!alarms.contains(DEVICE_NO_ANSWER_AT_BOOT), "it answered");
        let step = tokio::time::timeout(Duration::from_secs(5), check.wait_for(|c| c.finished))
            .await
            .expect("the check is over")
            .unwrap()
            .step(CheckItem::SafetySelfTest)
            .copied()
            .unwrap();
        assert_eq!(step.state, StepState::Failed);
        assert_eq!(step.code, Some(SAFETY_SELF_TEST_NO_RESULT));
        robot.process.shutdown().await.unwrap();
    }

    /// The safety-fields model tests its main contactor: the virtual bank starts closed,
    /// is asked open, opens and closes again once the request is withdrawn, and the
    /// robot starts. A welded one faults the start.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_main_contactor_is_seen_open_at_start_and_a_welded_one_faults_it() {
        use probe_robot::alarm::codes::CONTACTOR_WELD_DETECTED;
        use probe_robot::{RobotFaultState, RobotRunState};
        for welded in [false, true] {
            let config = ModelConfig::from_toml_str(
                &include_str!("../models/virtual_safety_fields.toml")
                    .replace("# main_welded = false", &format!("main_welded = {welded}")),
            )
            .unwrap();
            let robot = assemble(&config, spec()).await.unwrap();
            robot
                .process
                .send_command(ControlCommand::Initialize)
                .await
                .unwrap();
            let mut duty = robot.process.async_handle.duty_rx.clone();
            let over = tokio::time::timeout(
                Duration::from_secs(20),
                duty.wait_for(|d| d.run == RobotRunState::Idle),
            )
            .await
            .expect("start-up over")
            .unwrap()
            .fault;
            assert_eq!(over != RobotFaultState::None, welded, "welded: {welded}");
            let mut alarms = robot.process.async_handle.alarms_rx.clone();
            let raised = tokio::time::timeout(
                Duration::from_secs(5),
                alarms.wait_for(|a| a.contains(CONTACTOR_WELD_DETECTED)),
            )
            .await
            .is_ok();
            assert_eq!(raised, welded, "welded: {welded}");
            if !welded {
                let tally = std::sync::Arc::clone(&robot.process.async_handle.tally);
                tokio::time::timeout(Duration::from_secs(10), async {
                    while tally.contactor_closes().map(|(_, main, _)| main) != Some(1) {
                        tokio::time::sleep(Duration::from_millis(20)).await;
                    }
                })
                .await
                .expect("the main contactor closed again once");
            }
            robot.process.shutdown().await.unwrap();
        }
    }

    #[test]
    fn an_open_request_needs_a_bank_with_a_main_contactor() {
        let config =
            ModelConfig::from_toml_str(&include_str!("../models/virtual_default.toml").replace(
                "main_contactor = \"none\"",
                "main_contactor = \"open_request\"\nmain_contactor_reclose = \"manual_reset\"",
            ))
            .unwrap();
        let refused = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(assemble(&config, spec()))
            .err()
            .expect("refused without a contactor bank");
        assert!(refused.to_string().contains("main contactor"), "{refused}");
    }

    /// The safety-fields model running the brake release test, with an IMU and, when
    /// `load_sensor`, a conveyor that senses its load.
    fn testing_the_release(imu: bool, load_sensor: bool) -> ModelConfig {
        let mut text = include_str!("../models/virtual_safety_fields.toml").replace(
            "brake_release_test = false     # release",
            "level_limit_deg = 2.0\nbrake_release_test = true      # release",
        );
        if imu {
            text.push_str("\n[[devices]]\nid = \"imu\"\ntype = \"virtual_imu\"\n");
        }
        if load_sensor {
            text.push_str("\n[attachment]\nid = \"conveyor-1\"\ntype = \"virtual_conveyor\"\n");
        }
        ModelConfig::from_toml_str(&text).unwrap()
    }

    /// The brake release test releases the brakes and engages them again before the
    /// robot is idle; a robot that cannot tell it carries nothing starts without it,
    /// the warning standing; a model without an IMU does not start.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_brake_release_test_runs_at_start_on_a_robot_that_can_tell_it_may() {
        use probe_robot::RobotRunState;
        use probe_robot::alarm::codes::BRAKE_REENGAGE_UNCONFIRMED;
        let start = |config: ModelConfig| async move {
            let robot = assemble(&config, spec()).await.unwrap();
            robot
                .process
                .send_command(ControlCommand::Initialize)
                .await
                .unwrap();
            let mut duty = robot.process.async_handle.duty_rx.clone();
            tokio::time::timeout(
                Duration::from_secs(20),
                duty.wait_for(|d| d.run == RobotRunState::Idle),
            )
            .await
            .expect("started")
            .unwrap();
            robot
        };

        let tested = start(testing_the_release(true, true)).await;
        let engaged = tested.process.async_handle.tally.brake_engagements();
        assert_eq!(
            engaged.map(|(_, n)| n),
            Some(1),
            "released and engaged once; alarms {:?}",
            tested
                .process
                .async_handle
                .alarms_rx
                .borrow()
                .iter()
                .map(probe_robot::AlarmCode::name)
                .collect::<Vec<_>>()
        );
        assert!(
            !tested
                .process
                .async_handle
                .alarms_rx
                .borrow()
                .contains(BRAKE_REENGAGE_UNCONFIRMED)
        );
        tested.process.shutdown().await.unwrap();

        let untested = start(testing_the_release(true, false)).await;
        let engaged = untested.process.async_handle.tally.brake_engagements();
        assert_eq!(engaged.map(|(_, n)| n), Some(0), "never released");
        assert!(
            untested
                .process
                .async_handle
                .alarms_rx
                .borrow()
                .contains(BRAKE_REENGAGE_UNCONFIRMED)
        );
        untested.process.shutdown().await.unwrap();

        assert!(
            assemble(&testing_the_release(false, true), spec())
                .await
                .is_err()
        );
    }

    /// A model that checks its brake by the release switches starts once they
    /// report it held; a brake that does not hold faults the start with the
    /// brake's own engage timeout, and a model with no such brake does not start.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_model_checking_its_brake_starts_only_on_a_brake_that_holds() {
        use probe_robot::{RobotFaultState, RobotRunState};
        let wait =
            |process: &RobotProcess,
             done: fn(&probe_runtime::control_thread::DutySample) -> bool| {
                let mut duty = process.async_handle.duty_rx.clone();
                async move {
                    tokio::time::timeout(Duration::from_secs(10), duty.wait_for(done))
                        .await
                        .is_ok()
                }
            };

        let held = assemble(&checking_its_brake(false), spec()).await.unwrap();
        held.process
            .send_command(ControlCommand::Initialize)
            .await
            .unwrap();
        assert!(
            wait(&held.process, |d| d.run == RobotRunState::Idle
                && d.fault == RobotFaultState::None)
            .await,
            "started on a brake that holds"
        );
        held.process.shutdown().await.unwrap();

        let stuck = assemble(&checking_its_brake(true), spec()).await.unwrap();
        stuck
            .process
            .send_command(ControlCommand::Initialize)
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(
            stuck.process.async_handle.duty_rx.borrow().run,
            RobotRunState::Initializing,
            "not started on a brake whose switches have not reported it held"
        );
        assert!(
            wait(&stuck.process, |d| d.run == RobotRunState::Idle
                && d.fault != RobotFaultState::None)
            .await,
            "the start faults"
        );
        assert!(
            stuck
                .process
                .async_handle
                .alarms_rx
                .borrow()
                .contains(probe_robot::alarm::codes::BRAKE_ENGAGE_TIMEOUT)
        );
        stuck.process.shutdown().await.unwrap();

        let mut no_brake = checking_its_brake(false);
        no_brake
            .devices
            .retain(|device| device.kind != "virtual_brake");
        assert!(assemble(&no_brake, spec()).await.is_err());
    }

    /// A model that checks its charge contactor after a charge needs a bank that
    /// reports the charge contactor's auxiliary contact.
    #[tokio::test(flavor = "multi_thread")]
    async fn checking_the_charge_contactor_needs_its_aux_contact() {
        let checking = |bank: &str| {
            ModelConfig::from_toml_str(&format!(
                "{}
[behavior_check]
after_charge = [\"contactor\"]
",
                include_str!("../models/virtual_safety_fields.toml")
                    .replace("# main_welded = false", bank)
            ))
            .unwrap()
        };
        let refused = assemble(&checking(""), spec())
            .await
            .err()
            .expect("refused without the auxiliary contact");
        assert!(
            refused.to_string().contains("auxiliary contact"),
            "{refused}"
        );
        let robot = assemble(&checking("aux_feedback = true"), spec())
            .await
            .unwrap();
        robot.process.shutdown().await.unwrap();
    }

    fn senses_payload(config: &ModelConfig, senses_ports: bool) -> bool {
        fitted_capabilities(config, None, false, senses_ports)
            .iter()
            .any(|c| c == capability::PAYLOAD_PRESENCE_DETECTION)
    }

    #[test]
    fn a_robot_senses_the_payload_with_any_layer() {
        let no_load_sensor =
            ModelConfig::from_toml_str(include_str!("../models/virtual_default.toml")).unwrap();
        assert!(!senses_payload(&no_load_sensor, false), "nothing senses it");
        assert!(
            senses_payload(&no_load_sensor, true),
            "a sensor checking the port is enough"
        );
        assert!(!docking_model(&no_load_sensor).unwrap().senses_load);

        let load_sensor =
            ModelConfig::from_toml_str(include_str!("../../../deploy/robot-sim/dev-fork.toml"))
                .unwrap();
        assert!(
            senses_payload(&load_sensor, false),
            "the load sensor is enough"
        );
        assert!(docking_model(&load_sensor).unwrap().senses_load);
    }

    /// Each slot of a robot of several has a device and a sensor of its own: a payload
    /// put in one is read there and in no other, and the robot is loaded as a whole.
    #[tokio::test]
    async fn a_robot_of_two_slots_reads_each_by_its_own_device() {
        use probe_robot::Load;
        let model = include_str!("../../../deploy/robot-sim/dev-two-conveyors.toml");
        for (loaded, right, whole) in [
            ("true", Load::Present, Load::Present),
            ("false", Load::Absent, Load::Absent),
        ] {
            let model = format!("{model}loaded = {loaded}\n");
            let config = ModelConfig::from_toml_str(&model).unwrap();
            assert!(docking_model(&config).unwrap().senses_load);
            let spec = spec();
            let robot = assemble(&config, spec).await.unwrap();
            let slots = ["left", "right"].map(|slot| (Some(slot.to_owned()), true));
            let deck = deck_of(&robot.process, slots.to_vec());
            assert_eq!(
                deck.slot_loads(),
                [
                    ("left".to_owned(), Load::Absent),
                    ("right".to_owned(), right)
                ]
            );
            assert_eq!(deck.load(), whole);
        }
    }

    #[test]
    fn a_fork_needs_a_lift_and_no_load_sensor_of_its_own() {
        let mut config =
            ModelConfig::from_toml_str(include_str!("../../../deploy/robot-sim/dev-fork.toml"))
                .unwrap();
        config
            .attachment
            .as_mut()
            .unwrap()
            .params
            .insert("load_sensor".into(), toml::Value::Boolean(false));
        assert!(
            docking_model(&config).unwrap().fork.is_some(),
            "it checks ports with the sensors it has"
        );
        config.attachment = None;
        assert!(docking_model(&config).is_err(), "nothing lifts the fork");
    }

    /// The seed archetypes' models assemble, the conveyor top over a PIO module and
    /// the three lifts working ports with their lift, each lift's travel covering the
    /// height of the ports the reference site gives it: 1.0 m roll latches for the
    /// roll lift, 0.7 m line ports for the others. Each announces the IR PIO and the
    /// charge contactor the seed fits every model with, follows curves, and carries
    /// a safety scanner with sized field sets. Their devices are virtual, so only a
    /// build with them assembles the models.
    #[cfg(feature = "virtual")]
    #[tokio::test(flavor = "multi_thread")]
    async fn the_seed_models_assemble_and_their_lifts_reach_their_ports() {
        let models = [
            (
                include_str!("../../../deploy/robot-sim/seed-roll-lift.toml"),
                Some(1_000),
            ),
            (
                include_str!("../../../deploy/robot-sim/seed-conveyor-top.toml"),
                None,
            ),
            (
                include_str!("../../../deploy/robot-sim/seed-module-pack.toml"),
                Some(700),
            ),
            (
                include_str!("../../../deploy/robot-sim/seed-small-lift.toml"),
                Some(700),
            ),
        ];
        for (text, port_mm) in models {
            let config = ModelConfig::from_toml_str(text).unwrap();
            let name = config.robot.name.clone();
            match (&config.fork, port_mm) {
                (Some(fork), Some(port)) => {
                    assert!(
                        fork.lowered_mm <= port - fork.under_mm,
                        "{name} comes in under"
                    );
                    assert!(fork.raised_mm >= port + fork.over_mm, "{name} lifts over");
                }
                (None, None) => {
                    assert!(
                        config.devices.iter().any(|d| d.kind == "virtual_pio"),
                        "{name}"
                    );
                }
                _ => panic!("{name}: a lift works ports with [fork], a conveyor without"),
            }
            let spec = RobotSpec {
                robot_id: uuid::Uuid::new_v4(),
                brokers: Some(Brokers {
                    addrs: vec![("127.0.0.1".to_owned(), 1883)],
                    tls: None,
                }),
                data_dir: None,
                boot: crate::boot::Boot::start(),
                restarted_on_reset: false,
            };
            let robot = Box::pin(assemble(&config, spec)).await.unwrap();
            let announcement = robot.fleet.as_ref().unwrap().link.announcement(0);
            // The seed layouts draw curves a site's robot drives, and a rejoin's
            // arc is one.
            assert!(
                announcement
                    .drive
                    .as_ref()
                    .is_some_and(|d| d.follows_curves),
                "{name} follows curves"
            );
            let announced = announcement.capabilities;
            for fitted in [capability::PIO_IR, capability::CHARGE_CONTACTOR] {
                assert!(
                    announced.iter().any(|c| c == fitted),
                    "{name} announces {fitted}: {announced:?}"
                );
            }
            // A drill judges its robots by their scanners: each model carries one,
            // and field sets drawn long enough to stop from their speed.
            let sets = config.field_sets().unwrap().expect("field sets");
            assert!(sets.sizes_warnings(), "{name} sizes its fields");
            assert!(
                robot.causes.scanner_world().is_some(),
                "{name} has a scanner"
            );
            robot.process.shutdown().await.unwrap();
        }
    }

    /// The model's charge contacts come from its own `[[charge_sides]]`, apart
    /// from the faces it transfers through.
    #[test]
    fn the_charge_contacts_come_from_the_model() {
        let text = include_str!("../../../deploy/robot-sim/dev-amr.toml");
        let plain = docking_model(&ModelConfig::from_toml_str(text).unwrap()).unwrap();
        assert!(plain.charge_sides.is_empty(), "contacts at the front");
        let rear = format!("{text}\n[[charge_sides]]\nangle_rad = 3.0\n");
        let rear = docking_model(&ModelConfig::from_toml_str(&rear).unwrap()).unwrap();
        assert_eq!(
            rear.charge_sides,
            [probe_robot::types::TransferSide { angle_rad: 3.0 }]
        );
        assert_eq!(rear.sides, plain.sides, "its transfer sides as they were");
    }

    /// The development stack's curve robot is the plain one that also drives
    /// curves: the same faces, and a lateral acceleration where the other has none.
    #[test]
    fn the_dev_curve_robot_is_the_dev_robot_with_curves() {
        let plain =
            ModelConfig::from_toml_str(include_str!("../../../deploy/robot-sim/dev-amr.toml"))
                .unwrap();
        let curve = ModelConfig::from_toml_str(include_str!(
            "../../../deploy/robot-sim/dev-amr-curve.toml"
        ))
        .unwrap();
        assert_eq!(plain.leg_tuning().unwrap().curve_lateral_accel, None);
        assert_eq!(curve.leg_tuning().unwrap().curve_lateral_accel, Some(0.5));
        assert_eq!(
            docking_model(&curve).unwrap().sides,
            docking_model(&plain).unwrap().sides
        );
    }

    /// The development stack's charge-drill robots steer double and check their
    /// charge contactor and steering after each charge; of the two that fail a
    /// check, only the reversed one fails a steering wheel, and the hanging one's
    /// contactor bank is the other's but for the hang.
    #[test]
    fn the_dev_charge_robots_check_themselves_and_fail_as_named() {
        let text = include_str!("../../../deploy/robot-sim/dev-amr-charge.toml");
        let hang_text = include_str!("../../../deploy/robot-sim/dev-amr-charge-hang.toml");
        let reversed_text = include_str!("../../../deploy/robot-sim/dev-amr-charge-reversed.toml");
        let plain = ModelConfig::from_toml_str(text).unwrap();
        let hang = ModelConfig::from_toml_str(hang_text).unwrap();
        let reversed = ModelConfig::from_toml_str(reversed_text).unwrap();
        for config in [&plain, &hang, &reversed] {
            assert_eq!(
                config.kinematics().unwrap().0,
                probe_robot::KinematicsModel::DoubleSteer
            );
            let checks = config.behavior_check.as_ref().unwrap();
            assert!(checks.checks_contactor());
            assert!(checks.steer_check().is_some());
        }
        let fault = |config: &ModelConfig| config.simulation.and_then(|s| s.steer_fault);
        assert_eq!(fault(&plain), None);
        assert_eq!(fault(&hang), None);
        assert_eq!(
            fault(&reversed).map(|f| f.fault()),
            Some((1, probe_robot::drive::SteerFault::Reversed))
        );
        assert!(!text.contains("charge_aux_hangs"));
        assert!(hang_text.contains("\ncharge_aux_hangs = true\n"));
        // Driving with a reversed wheel it would not reach a charger: it starts on one.
        let start = |config: &ModelConfig| config.simulation.and_then(|s| s.start);
        assert_eq!(start(&plain), None);
        assert_eq!(start(&hang), None);
        assert!(start(&reversed).is_some());
    }
}
