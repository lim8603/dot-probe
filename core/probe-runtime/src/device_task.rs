//! Device task threads for the read → write update cycle.
//!
//! Two task types execute device drivers in dedicated threads:
//!
//! - [`DeviceTaskHandle`] — for [`Connectable`] devices with self-managed
//!   connections. Handles connect/disconnect lifecycle and automatic
//!   reconnection with configurable backoff.
//! - [`SensorUpdateTaskHandle`] — for relay devices (IoMap/fieldbus)
//!   that share a bus connection managed externally.
//!
//! Both follow the same core pattern: each tick calls `driver.read()`
//! then `driver.write()` and advances a [`Heartbeat`] counter.
//!
//! # State Machine (Connectable)
//!
//! ```text
//! Disconnected ──connect()──→ Connecting ──ok──→ Running
//!      ↑                         │                  │
//!      │                    fail + backoff     read/write err
//!      │                         │                  │
//!      └─────────────────────────┴── disconnect ────┘
//!                                     + retry
//!
//! connect_failures ≥ max_connect_retries → one reset(), then Error
//! cycle_failures ≥ max_cycle_failures → one reset(), then Error
//! ShutdownSignal → ShuttingDown → exit
//! ```
//!
//! The single `reset()` is shared by both counters. See ADR-006.
//!
//! # Real time
//!
//! A connectable device's thread runs at the device-I/O priority on the
//! real-time CPU only while its device is connected. It starts off real time,
//! steps down whenever the device needs recovering (connecting, waiting to
//! retry, resetting, idling in error) and comes back once it is connected again,
//! so recovery never runs beside the safety and control loops. See
//! [`crate::realtime::step_down`].

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::Duration;

use probe_device::{Connectable, DeviceDriver};

use crate::thread::{Heartbeat, ShutdownSignal, TickTimer};

// ── DeviceState ────────────────────────────────────────────

/// Runtime state of a device task thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum DeviceState {
    /// Not connected to hardware.
    Disconnected = 0,
    /// Connection attempt in progress.
    Connecting = 1,
    /// Read/write cycle running normally.
    Running = 2,
    /// Unrecoverable error (max retries exceeded).
    Error = 3,
    /// Shutdown in progress.
    ShuttingDown = 4,
}

impl DeviceState {
    fn from_u8(val: u8) -> Self {
        match val {
            0 => Self::Disconnected,
            1 => Self::Connecting,
            2 => Self::Running,
            4 => Self::ShuttingDown,
            _ => Self::Error, // fail-safe: unknown → Error
        }
    }
}

impl std::fmt::Display for DeviceState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Disconnected => write!(f, "Disconnected"),
            Self::Connecting => write!(f, "Connecting"),
            Self::Running => write!(f, "Running"),
            Self::Error => write!(f, "Error"),
            Self::ShuttingDown => write!(f, "ShuttingDown"),
        }
    }
}

// ── SharedDeviceState ──────────────────────────────────────

/// Lock-free device state shared between the task thread and manager.
///
/// A single `Arc<AtomicU8>`: one value, published and read on its own, so an
/// atomic is the whole story here. Signals that must agree with each other go
/// through [`SharedHealth`](crate::thread::SharedHealth) instead.
#[derive(Debug, Clone)]
pub struct SharedDeviceState {
    state: Arc<AtomicU8>,
}

impl SharedDeviceState {
    /// Creates a new state initialized to [`DeviceState::Disconnected`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: Arc::new(AtomicU8::new(DeviceState::Disconnected as u8)),
        }
    }

    /// Update the device state (called by the task thread).
    pub fn set(&self, state: DeviceState) {
        self.state.store(state as u8, Ordering::Release);
    }

    /// Read the current device state (called by the manager).
    #[must_use]
    pub fn get(&self) -> DeviceState {
        DeviceState::from_u8(self.state.load(Ordering::Acquire))
    }
}

impl Default for SharedDeviceState {
    fn default() -> Self {
        Self::new()
    }
}

// ── Configs ────────────────────────────────────────────────

/// Reconnection policy for [`Connectable`] device tasks.
///
/// Two independent failure counters protect against different faults:
/// - `max_connect_retries` — consecutive `connect()` failures (e.g.,
///   cable unplugged, device powered off).
/// - `max_cycle_failures` — consecutive `read()`/`write()` failures
///   across reconnects (e.g., persistent protocol error, firmware bug).
#[derive(Debug, Clone)]
pub struct ReconnectConfig {
    /// Maximum consecutive `connect()` failures before entering error state.
    pub max_connect_retries: u32,
    /// Maximum consecutive read/write cycle failures before entering error state.
    pub max_cycle_failures: u32,
    /// Delay between retry attempts in milliseconds.
    pub retry_interval_ms: u64,
    /// Timeout for `connect()` calls in milliseconds.
    pub connect_timeout_ms: u64,
    /// Timeout for `disconnect()` calls in milliseconds.
    pub disconnect_timeout_ms: u64,
}

impl Default for ReconnectConfig {
    fn default() -> Self {
        Self {
            max_connect_retries: 5,
            max_cycle_failures: 5,
            retry_interval_ms: 1000,
            connect_timeout_ms: 5000,
            disconnect_timeout_ms: 3000,
        }
    }
}

/// Configuration for a [`Connectable`] device task thread.
#[derive(Debug, Clone)]
pub struct DeviceTaskConfig {
    /// Human-readable device identifier (used in logs and state queries).
    pub device_id: String,
    /// Read/write cycle interval in milliseconds.
    pub cycle_interval_ms: u64,
    /// Reconnection policy.
    pub reconnect: ReconnectConfig,
    /// Initial value for auto-connect. When `true` (default), the task
    /// automatically connects on start and reconnects after failures.
    /// When `false`, the task idles in `Disconnected` state without
    /// attempting to connect. This option only affects reconnect behavior
    /// — it does NOT disconnect a running connection.
    ///
    /// Can be toggled at runtime via [`DeviceTaskHandle::set_auto_connect`].
    pub auto_connect: bool,
}

/// Configuration for a relay (non-connectable) sensor update task thread.
#[derive(Debug, Clone)]
pub struct SensorUpdateTaskConfig {
    /// Human-readable task identifier (used in logs and state queries).
    pub task_id: String,
    /// Read/write cycle interval in milliseconds.
    pub cycle_interval_ms: u64,
}

// ── DeviceTaskHandle ───────────────────────────────────────

/// Handle to a spawned [`Connectable`] device task thread.
///
/// Provides read-only access to the device's runtime state and
/// heartbeat counter. The thread is joined via [`join`](Self::join)
/// or automatically during [`DeviceManager::shutdown_all`].
///
/// [`DeviceManager::shutdown_all`]: crate::device_manager::DeviceManager::shutdown_all
pub struct DeviceTaskHandle {
    device_id: String,
    shared_state: SharedDeviceState,
    heartbeat: Heartbeat,
    auto_connect: Arc<AtomicBool>,
    join_handle: Option<std::thread::JoinHandle<()>>,
}

#[expect(
    clippy::expect_used,
    reason = "joining twice is a caller bug, not a runtime condition: the handle owns the JoinHandle once and std::thread::Result carries the thread's panic payload, not our misuse."
)]
impl DeviceTaskHandle {
    /// The device identifier from [`DeviceTaskConfig`].
    #[must_use]
    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    /// Current runtime state of the device task.
    #[must_use]
    pub fn state(&self) -> DeviceState {
        self.shared_state.get()
    }

    /// Heartbeat counter, advanced on every successful cycle.
    #[must_use]
    pub fn heartbeat(&self) -> &Heartbeat {
        &self.heartbeat
    }

    /// Returns the current auto-connect setting.
    #[must_use]
    pub fn auto_connect(&self) -> bool {
        self.auto_connect.load(Ordering::Acquire)
    }

    /// Toggles auto-connect. Takes effect on the next loop cycle.
    ///
    /// - `true`: the task will attempt to connect when disconnected.
    /// - `false`: the task will idle when disconnected (no reconnect).
    ///
    /// This does NOT disconnect a currently running connection.
    pub fn set_auto_connect(&self, enabled: bool) {
        self.auto_connect.store(enabled, Ordering::Release);
    }

    /// Blocks until the task thread exits.
    ///
    /// # Errors
    ///
    /// Returns `Err` if the task thread panicked.
    ///
    /// # Panics
    ///
    /// Panics if the thread has already been joined.
    pub fn join(&mut self) -> std::thread::Result<()> {
        self.join_handle
            .take()
            .expect("DeviceTaskHandle already joined")
            .join()
    }
}

// ── SensorUpdateTaskHandle ─────────────────────────────────

/// Handle to a spawned relay device task thread.
///
/// Similar to [`DeviceTaskHandle`] but for non-connectable relay
/// devices that share a fieldbus connection.
pub struct SensorUpdateTaskHandle {
    task_id: String,
    shared_state: SharedDeviceState,
    heartbeat: Heartbeat,
    join_handle: Option<std::thread::JoinHandle<()>>,
}

#[expect(
    clippy::expect_used,
    reason = "joining twice is a caller bug, not a runtime condition: the handle owns the JoinHandle once and std::thread::Result carries the thread's panic payload, not our misuse."
)]
impl SensorUpdateTaskHandle {
    /// The task identifier from [`SensorUpdateTaskConfig`].
    #[must_use]
    pub fn task_id(&self) -> &str {
        &self.task_id
    }

    /// Current runtime state of the task.
    #[must_use]
    pub fn state(&self) -> DeviceState {
        self.shared_state.get()
    }

    /// Heartbeat counter, advanced on every cycle.
    #[must_use]
    pub fn heartbeat(&self) -> &Heartbeat {
        &self.heartbeat
    }

    /// Blocks until the task thread exits.
    ///
    /// # Errors
    ///
    /// Returns `Err` if the task thread panicked.
    ///
    /// # Panics
    ///
    /// Panics if the thread has already been joined.
    pub fn join(&mut self) -> std::thread::Result<()> {
        self.join_handle
            .take()
            .expect("SensorUpdateTaskHandle already joined")
            .join()
    }
}

// ── spawn_connectable ──────────────────────────────────────

/// Spawns a dedicated thread for a [`Connectable`] device.
///
/// The thread manages the full connect → read/write → reconnect
/// lifecycle. On [`ShutdownSignal`], the thread disconnects and exits.
///
/// # Panics
///
/// Panics if the OS thread cannot be spawned.
#[must_use]
#[expect(
    clippy::expect_used,
    reason = "thread spawn at process start-up: the OS refusing a thread means the robot process cannot run at all, and there is no degraded mode to return to a caller that has not finished starting. Documented under # Panics."
)]
pub fn spawn_connectable(
    driver: Box<dyn Connectable + Send>,
    config: DeviceTaskConfig,
    shutdown: ShutdownSignal,
) -> DeviceTaskHandle {
    let heartbeat = Heartbeat::new();
    let shared_state = SharedDeviceState::new();
    let auto_connect = Arc::new(AtomicBool::new(config.auto_connect));

    let hb = heartbeat.clone();
    let ss = shared_state.clone();
    let ac = auto_connect.clone();
    let sd = shutdown;
    let device_id = config.device_id.clone();

    let join_handle = std::thread::Builder::new()
        .name(format!("device-{}", config.device_id))
        .spawn(move || {
            let mut driver = driver;
            device_task_loop(
                &mut *driver,
                &config,
                &sd,
                &hb,
                &ss,
                &ac,
                &mut |_| {},
                &mut ProcessPlan(crate::realtime::ThreadClass::DeviceIo),
            );
        })
        .expect("failed to spawn device task thread");

    DeviceTaskHandle {
        device_id,
        shared_state,
        heartbeat,
        auto_connect,
        join_handle: Some(join_handle),
    }
}

/// [`spawn_connectable`] for a driver whose type the caller knows, with `publish`
/// called after every successful read and write on the device thread.
///
/// This is how a device's values leave its thread and commands reach it: `publish`
/// copies what the safety thread needs into a wait-free channel, and may stage a
/// command (a field set to select, a brake to hold) that the next cycle's write sends.
/// After shutdown a connected device gets one more `publish` and write, so a command
/// staged for shutdown still goes out. The heartbeat still beats once per good cycle,
/// so a reader can tell a silent device from a quiet one. See ADR-079.
///
/// # Panics
///
/// Panics if the OS thread cannot be spawned.
#[must_use]
pub fn spawn_publishing<D, F>(
    driver: D,
    config: DeviceTaskConfig,
    shutdown: ShutdownSignal,
    publish: F,
) -> DeviceTaskHandle
where
    D: Connectable + Send + 'static,
    F: FnMut(&mut D) + Send + 'static,
{
    spawn_publishing_as(
        crate::realtime::ThreadClass::DeviceIo,
        driver,
        config,
        shutdown,
        publish,
    )
}

/// [`spawn_publishing`] whose thread takes the real-time setting of `class` while
/// connected: a fieldbus master runs as [`ThreadClass::Bus`](crate::realtime::ThreadClass::Bus).
///
/// # Panics
///
/// Panics if the OS thread cannot be spawned.
#[must_use]
#[expect(
    clippy::expect_used,
    reason = "thread spawn at process start-up: the OS refusing a thread means the robot process cannot run at all, and there is no degraded mode to return to a caller that has not finished starting. Documented under # Panics."
)]
pub(crate) fn spawn_publishing_as<D, F>(
    class: crate::realtime::ThreadClass,
    driver: D,
    config: DeviceTaskConfig,
    shutdown: ShutdownSignal,
    mut publish: F,
) -> DeviceTaskHandle
where
    D: Connectable + Send + 'static,
    F: FnMut(&mut D) + Send + 'static,
{
    let heartbeat = Heartbeat::new();
    let shared_state = SharedDeviceState::new();
    let auto_connect = Arc::new(AtomicBool::new(config.auto_connect));

    let hb = heartbeat.clone();
    let ss = shared_state.clone();
    let ac = auto_connect.clone();
    let sd = shutdown;
    let device_id = config.device_id.clone();

    let join_handle = std::thread::Builder::new()
        .name(format!("device-{}", config.device_id))
        .spawn(move || {
            let mut driver = driver;
            device_task_loop(
                &mut driver,
                &config,
                &sd,
                &hb,
                &ss,
                &ac,
                &mut publish,
                &mut ProcessPlan(class),
            );
        })
        .expect("failed to spawn device task thread");

    DeviceTaskHandle {
        device_id,
        shared_state,
        heartbeat,
        auto_connect,
        join_handle: Some(join_handle),
    }
}

/// Disconnect with logging. Does NOT call reset — disconnect and reset
/// are separate concerns.
fn graceful_disconnect<D: Connectable + ?Sized>(
    driver: &mut D,
    device_id: &str,
    timeout: Duration,
) {
    if let Err(e) = driver.disconnect(timeout) {
        tracing::warn!(
            device = %device_id,
            error = %e,
            "disconnect failed — next connect() must handle dirty state",
        );
    }
}

/// Attempt reset as a last resort before entering error state.
/// Returns `true` if reset succeeded (caller should retry).
fn try_reset<D: Connectable + ?Sized>(driver: &mut D, device_id: &str) -> bool {
    tracing::warn!(device = %device_id, "attempting reset before error state");
    match driver.reset() {
        Ok(()) => {
            tracing::info!(device = %device_id, "reset succeeded — retrying");
            true
        }
        Err(e) => {
            tracing::error!(
                device = %device_id,
                error = %e,
                "reset failed — hardware intervention required",
            );
            false
        }
    }
}

/// How a device thread moves on and off real time.
trait RealtimeSwitch {
    /// The device is connected: run the cyclic I/O at the device-I/O priority.
    fn enter(&mut self, shutdown: &ShutdownSignal);
    /// The device needs recovering: run off real time.
    fn leave(&mut self);
}

/// The process's installed real-time plan, for a thread of the given class.
struct ProcessPlan(crate::realtime::ThreadClass);

impl RealtimeSwitch for ProcessPlan {
    fn enter(&mut self, shutdown: &ShutdownSignal) {
        crate::realtime::enter_or_stop(self.0, shutdown);
    }

    fn leave(&mut self) {
        crate::realtime::step_down();
    }
}

/// A [`RealtimeSwitch`] and whether the thread is on real time now, so each move
/// happens once.
struct OnRealtime<'a> {
    switch: &'a mut dyn RealtimeSwitch,
    on: bool,
}

impl OnRealtime<'_> {
    fn enter(&mut self, shutdown: &ShutdownSignal) {
        if !self.on {
            self.switch.enter(shutdown);
            self.on = true;
        }
    }

    fn leave(&mut self) {
        if self.on {
            self.switch.leave();
            self.on = false;
        }
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "connect / retry back-off sleeps run off real time: the thread steps down before it recovers a device"
)]
// RATIONALE: the thread body's inputs, each owned or borrowed for the thread's lifetime.
#[allow(clippy::too_many_arguments)]
fn device_task_loop<D: Connectable + ?Sized>(
    driver: &mut D,
    config: &DeviceTaskConfig,
    shutdown: &ShutdownSignal,
    heartbeat: &Heartbeat,
    state: &SharedDeviceState,
    auto_connect: &AtomicBool,
    publish: &mut dyn FnMut(&mut D),
    switch: &mut dyn RealtimeSwitch,
) {
    let mut realtime = OnRealtime { switch, on: false };
    let mut timer = TickTimer::from_ms(config.cycle_interval_ms);
    let connect_timeout = Duration::from_millis(config.reconnect.connect_timeout_ms);
    let disconnect_timeout = Duration::from_millis(config.reconnect.disconnect_timeout_ms);
    let mut connect_failures: u32 = 0;
    let mut cycle_failures: u32 = 0;
    let mut reset_attempted = false;

    tracing::info!(device = %config.device_id, "device task started");

    while !shutdown.is_triggered() {
        // ── Phase 1: ensure connected ──
        if !driver.is_connected() {
            realtime.leave();
            if !auto_connect.load(Ordering::Acquire) {
                // Auto-connect disabled — idle without reconnecting.
                state.set(DeviceState::Disconnected);
                std::thread::sleep(Duration::from_millis(config.cycle_interval_ms));
                continue;
            }

            state.set(DeviceState::Connecting);

            match driver.connect(connect_timeout) {
                Ok(()) => {
                    connect_failures = 0;
                    state.set(DeviceState::Running);
                    tracing::info!(device = %config.device_id, "connected");
                    realtime.enter(shutdown);
                }
                Err(e) => {
                    connect_failures += 1;
                    tracing::warn!(
                        device = %config.device_id,
                        error = %e,
                        retry = connect_failures,
                        max = config.reconnect.max_connect_retries,
                        "connect failed",
                    );

                    if connect_failures >= config.reconnect.max_connect_retries {
                        if !reset_attempted && try_reset(driver, &config.device_id) {
                            reset_attempted = true;
                            connect_failures = 0;
                            state.set(DeviceState::Disconnected);
                            continue;
                        }
                        state.set(DeviceState::Error);
                        tracing::error!(
                            device = %config.device_id,
                            "max connect retries exceeded — entering error state",
                        );
                        break;
                    }

                    state.set(DeviceState::Disconnected);
                    std::thread::sleep(Duration::from_millis(config.reconnect.retry_interval_ms));
                    continue;
                }
            }
        }

        // ── Phase 2: read → write cycle ──
        let started = timer.begin();

        let cycle_ok = if let Err(e) = driver.read() {
            tracing::warn!(device = %config.device_id, error = %e, "read failed");
            false
        } else if let Err(e) = driver.write() {
            tracing::warn!(device = %config.device_id, error = %e, "write failed");
            false
        } else {
            true
        };

        if cycle_ok {
            cycle_failures = 0;
            publish(driver);
            heartbeat.beat();
            timer.wait(started);
        } else {
            realtime.leave();
            graceful_disconnect(driver, &config.device_id, disconnect_timeout);
            cycle_failures += 1;
            tracing::warn!(
                device = %config.device_id,
                cycle_failures,
                max = config.reconnect.max_cycle_failures,
                "cycle failure — disconnecting for retry",
            );

            if cycle_failures >= config.reconnect.max_cycle_failures {
                if !reset_attempted && try_reset(driver, &config.device_id) {
                    reset_attempted = true;
                    cycle_failures = 0;
                    state.set(DeviceState::Disconnected);
                    continue;
                }
                state.set(DeviceState::Error);
                tracing::error!(
                    device = %config.device_id,
                    "max cycle failures exceeded — entering error state",
                );
                break;
            }
            state.set(DeviceState::Disconnected);
        }
    }

    last_write(driver, config, shutdown, state, publish);
    realtime.leave();
    wind_down(driver, config, shutdown, state, disconnect_timeout);
}

/// One more publish and write after shutdown, so a command staged for it (a brake left
/// held) still reaches the device before it is disconnected.
fn last_write<D: Connectable + ?Sized>(
    driver: &mut D,
    config: &DeviceTaskConfig,
    shutdown: &ShutdownSignal,
    state: &SharedDeviceState,
    publish: &mut dyn FnMut(&mut D),
) {
    if shutdown.is_triggered() && state.get() != DeviceState::Error && driver.is_connected() {
        publish(driver);
        if let Err(e) = driver.write() {
            tracing::warn!(device = %config.device_id, error = %e, "last write failed");
        }
    }
}

/// After the cycle loop: an errored device idles until shutdown, then the driver is
/// disconnected.
#[expect(
    clippy::disallowed_methods,
    reason = "an errored device idles off real time until shutdown"
)]
fn wind_down<D: Connectable + ?Sized>(
    driver: &mut D,
    config: &DeviceTaskConfig,
    shutdown: &ShutdownSignal,
    state: &SharedDeviceState,
    disconnect_timeout: Duration,
) {
    if state.get() == DeviceState::Error {
        while !shutdown.is_triggered() {
            std::thread::sleep(Duration::from_millis(config.reconnect.retry_interval_ms));
        }
    }

    state.set(DeviceState::ShuttingDown);
    if driver.is_connected() {
        graceful_disconnect(driver, &config.device_id, disconnect_timeout);
    }
    tracing::info!(device = %config.device_id, "device task stopped");
}

// ── spawn_relay ────────────────────────────────────────────

/// Spawns a dedicated thread for a relay (non-connectable) device.
///
/// The thread calls `read()` → `write()` each cycle. Errors are
/// logged but the cycle continues — the relay bus may recover on
/// the next tick.
///
/// # Panics
///
/// Panics if the OS thread cannot be spawned.
#[must_use]
#[expect(
    clippy::expect_used,
    reason = "thread spawn at process start-up: the OS refusing a thread means the robot process cannot run at all, and there is no degraded mode to return to a caller that has not finished starting. Documented under # Panics."
)]
pub fn spawn_relay(
    driver: Box<dyn DeviceDriver + Send>,
    config: SensorUpdateTaskConfig,
    shutdown: ShutdownSignal,
) -> SensorUpdateTaskHandle {
    let heartbeat = Heartbeat::new();
    let shared_state = SharedDeviceState::new();

    let hb = heartbeat.clone();
    let ss = shared_state.clone();
    let sd = shutdown;
    let task_id = config.task_id.clone();

    let join_handle = std::thread::Builder::new()
        .name(format!("relay-{}", config.task_id))
        .spawn(move || {
            crate::realtime::enter_or_stop(crate::realtime::ThreadClass::DeviceIo, &sd);
            sensor_update_task_loop(driver, &config, &sd, &hb, &ss);
        })
        .expect("failed to spawn sensor update task thread");

    SensorUpdateTaskHandle {
        task_id,
        shared_state,
        heartbeat,
        join_handle: Some(join_handle),
    }
}

fn sensor_update_task_loop(
    mut driver: Box<dyn DeviceDriver + Send>,
    config: &SensorUpdateTaskConfig,
    shutdown: &ShutdownSignal,
    heartbeat: &Heartbeat,
    state: &SharedDeviceState,
) {
    let mut timer = TickTimer::from_ms(config.cycle_interval_ms);
    state.set(DeviceState::Running);

    tracing::info!(task = %config.task_id, "sensor update task started");

    while !shutdown.is_triggered() {
        let started = timer.begin();

        let read_ok = match driver.read() {
            Ok(()) => true,
            Err(e) => {
                tracing::warn!(task = %config.task_id, error = %e, "relay read failed");
                state.set(DeviceState::Error);
                false
            }
        };

        if read_ok {
            if let Err(e) = driver.write() {
                tracing::warn!(task = %config.task_id, error = %e, "relay write failed");
                state.set(DeviceState::Error);
            } else {
                state.set(DeviceState::Running);
            }
        }

        heartbeat.beat();
        timer.wait(started);
    }

    state.set(DeviceState::ShuttingDown);
    tracing::info!(task = %config.task_id, "sensor update task stopped");
}

// ── Tests ──────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use probe_device::{DeviceError, DeviceInfo, SensorHealth, SensorStatus};
    use std::sync::atomic::AtomicU32;

    // ── Test stubs ─────────────────────────────────────────

    struct StubConnectable {
        id: String,
        connected: bool,
        read_count: Arc<AtomicU32>,
        fail_connect: bool,
        /// If `Some(n)`, the n-th read (1-indexed) fails once.
        fail_on_read_n: Option<u32>,
        /// If true, every read fails (for cycle-failure tests).
        fail_all_reads: bool,
    }

    impl StubConnectable {
        fn new(id: &str) -> Self {
            Self {
                id: id.into(),
                connected: false,
                read_count: Arc::new(AtomicU32::new(0)),
                fail_connect: false,
                fail_on_read_n: None,
                fail_all_reads: false,
            }
        }

        fn read_count_handle(&self) -> Arc<AtomicU32> {
            self.read_count.clone()
        }
    }

    impl DeviceInfo for StubConnectable {
        fn device_id(&self) -> &str {
            &self.id
        }
        fn update_rate_hz(&self) -> f64 {
            10.0
        }
        fn health(&self) -> SensorHealth {
            SensorHealth {
                status: if self.connected {
                    SensorStatus::Ok
                } else {
                    SensorStatus::Error
                },
                last_update_ms: 0,
                error_count: 0,
            }
        }
    }

    impl DeviceDriver for StubConnectable {
        fn read(&mut self) -> Result<(), DeviceError> {
            if !self.connected {
                return Err(DeviceError::NotConnected);
            }
            let count = self.read_count.fetch_add(1, Ordering::Relaxed) + 1;
            if self.fail_all_reads {
                return Err(DeviceError::Transport(
                    "simulated persistent read failure".into(),
                ));
            }
            if self.fail_on_read_n == Some(count) {
                return Err(DeviceError::Transport("simulated read failure".into()));
            }
            Ok(())
        }

        fn write(&mut self) -> Result<(), DeviceError> {
            if !self.connected {
                return Err(DeviceError::NotConnected);
            }
            Ok(())
        }
    }

    impl Connectable for StubConnectable {
        fn connect(&mut self, _timeout: Duration) -> Result<(), DeviceError> {
            if self.fail_connect {
                return Err(DeviceError::Transport("simulated connect failure".into()));
            }
            self.connected = true;
            Ok(())
        }

        fn disconnect(&mut self, _timeout: Duration) -> Result<(), DeviceError> {
            self.connected = false;
            Ok(())
        }

        fn is_connected(&self) -> bool {
            self.connected
        }

        fn reset(&mut self) -> Result<(), DeviceError> {
            self.connected = false;
            self.read_count.store(0, Ordering::Relaxed);
            self.fail_all_reads = false;
            Ok(())
        }
    }

    struct StubRelay {
        id: String,
        read_count: Arc<AtomicU32>,
        fail_read: bool,
    }

    impl StubRelay {
        fn new(id: &str) -> Self {
            Self {
                id: id.into(),
                read_count: Arc::new(AtomicU32::new(0)),
                fail_read: false,
            }
        }

        fn read_count_handle(&self) -> Arc<AtomicU32> {
            self.read_count.clone()
        }
    }

    impl DeviceInfo for StubRelay {
        fn device_id(&self) -> &str {
            &self.id
        }
        fn update_rate_hz(&self) -> f64 {
            20.0
        }
        fn health(&self) -> SensorHealth {
            SensorHealth {
                status: SensorStatus::Ok,
                last_update_ms: 0,
                error_count: 0,
            }
        }
    }

    impl DeviceDriver for StubRelay {
        fn read(&mut self) -> Result<(), DeviceError> {
            if self.fail_read {
                return Err(DeviceError::Transport("simulated relay failure".into()));
            }
            self.read_count.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }

        fn write(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
    }

    // ── Helpers ────────────────────────────────────────────

    fn wait_for<F: Fn() -> DeviceState>(
        get_state: F,
        expected: DeviceState,
        timeout_ms: u64,
    ) -> bool {
        let deadline = std::time::Instant::now() + Duration::from_millis(timeout_ms);
        while std::time::Instant::now() < deadline {
            if get_state() == expected {
                return true;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        false
    }

    // ── DeviceState unit tests ─────────────────────────────

    #[test]
    fn device_state_roundtrip() {
        for state in [
            DeviceState::Disconnected,
            DeviceState::Connecting,
            DeviceState::Running,
            DeviceState::Error,
            DeviceState::ShuttingDown,
        ] {
            assert_eq!(DeviceState::from_u8(state as u8), state);
        }
    }

    #[test]
    fn device_state_unknown_maps_to_error() {
        assert_eq!(DeviceState::from_u8(255), DeviceState::Error);
    }

    #[test]
    fn device_state_display() {
        assert_eq!(DeviceState::Running.to_string(), "Running");
        assert_eq!(DeviceState::Error.to_string(), "Error");
    }

    // ── SharedDeviceState unit tests ───────────────────────

    #[test]
    fn shared_device_state_default_is_disconnected() {
        let state = SharedDeviceState::new();
        assert_eq!(state.get(), DeviceState::Disconnected);
    }

    #[test]
    fn shared_device_state_set_get() {
        let state = SharedDeviceState::new();
        state.set(DeviceState::Running);
        assert_eq!(state.get(), DeviceState::Running);
    }

    #[test]
    fn shared_device_state_clone_shares_storage() {
        let s1 = SharedDeviceState::new();
        let s2 = s1.clone();
        s1.set(DeviceState::Error);
        assert_eq!(s2.get(), DeviceState::Error);
    }

    // ── DeviceTask (Connectable) lifecycle tests ───────────

    #[test]
    fn connectable_task_runs_and_shuts_down() {
        let driver = StubConnectable::new("test-dev-1");
        let reads = driver.read_count_handle();
        let shutdown = ShutdownSignal::new();

        let mut handle = spawn_connectable(
            Box::new(driver),
            DeviceTaskConfig {
                device_id: "test-dev-1".into(),
                cycle_interval_ms: 5,
                reconnect: ReconnectConfig::default(),
                auto_connect: true,
            },
            shutdown.clone(),
        );

        assert_eq!(handle.device_id(), "test-dev-1");
        assert!(wait_for(|| handle.state(), DeviceState::Running, 500));

        // Let a few cycles run
        std::thread::sleep(Duration::from_millis(30));
        assert!(reads.load(Ordering::Relaxed) > 0);

        shutdown.trigger();
        handle.join().unwrap();
        assert_eq!(handle.state(), DeviceState::ShuttingDown);
    }

    #[test]
    fn connectable_task_heartbeat_advances() {
        let driver = StubConnectable::new("hb-test");
        let shutdown = ShutdownSignal::new();

        let mut handle = spawn_connectable(
            Box::new(driver),
            DeviceTaskConfig {
                device_id: "hb-test".into(),
                cycle_interval_ms: 5,
                reconnect: ReconnectConfig::default(),
                auto_connect: true,
            },
            shutdown.clone(),
        );

        assert!(wait_for(|| handle.state(), DeviceState::Running, 500));
        std::thread::sleep(Duration::from_millis(30));

        let count = handle.heartbeat().count();
        assert!(count > 0, "heartbeat should advance, got {count}");

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn connectable_task_connect_failure_retries_then_error() {
        let mut driver = StubConnectable::new("fail-dev");
        driver.fail_connect = true;
        let shutdown = ShutdownSignal::new();

        let mut handle = spawn_connectable(
            Box::new(driver),
            DeviceTaskConfig {
                device_id: "fail-dev".into(),
                cycle_interval_ms: 5,
                reconnect: ReconnectConfig {
                    max_connect_retries: 2,
                    max_cycle_failures: 5,
                    retry_interval_ms: 10,
                    connect_timeout_ms: 5000,
                    disconnect_timeout_ms: 3000,
                },
                auto_connect: true,
            },
            shutdown.clone(),
        );

        // Should reach Error state after 2 failed retries
        assert!(wait_for(|| handle.state(), DeviceState::Error, 500));

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn connectable_task_reconnects_on_read_error() {
        let mut driver = StubConnectable::new("reco-dev");
        driver.fail_on_read_n = Some(3); // 3rd read fails once
        let reads = driver.read_count_handle();
        let shutdown = ShutdownSignal::new();

        let mut handle = spawn_connectable(
            Box::new(driver),
            DeviceTaskConfig {
                device_id: "reco-dev".into(),
                cycle_interval_ms: 5,
                reconnect: ReconnectConfig {
                    max_connect_retries: 5,
                    max_cycle_failures: 10,
                    retry_interval_ms: 10,
                    connect_timeout_ms: 5000,
                    disconnect_timeout_ms: 3000,
                },
                auto_connect: true,
            },
            shutdown.clone(),
        );

        // Wait until enough reads prove recovery after the error
        assert!(wait_for(|| handle.state(), DeviceState::Running, 500));
        std::thread::sleep(Duration::from_millis(100));

        let total = reads.load(Ordering::Relaxed);
        assert!(
            total > 3,
            "expected reads beyond the failure point, got {total}",
        );

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn connectable_task_cycle_failures_reset_then_recover() {
        // fail_all_reads = true → cycle_failures hits max →
        // reset() clears fail_all_reads → reads succeed → Running
        let mut driver = StubConnectable::new("reset-ok");
        driver.fail_all_reads = true;
        let reads = driver.read_count_handle();
        let shutdown = ShutdownSignal::new();

        let mut handle = spawn_connectable(
            Box::new(driver),
            DeviceTaskConfig {
                device_id: "reset-ok".into(),
                cycle_interval_ms: 5,
                reconnect: ReconnectConfig {
                    max_connect_retries: 5,
                    max_cycle_failures: 3,
                    retry_interval_ms: 10,
                    connect_timeout_ms: 5000,
                    disconnect_timeout_ms: 3000,
                },
                auto_connect: true,
            },
            shutdown.clone(),
        );

        // reset() clears fail_all_reads → device recovers
        assert!(wait_for(|| handle.state(), DeviceState::Running, 1000));
        std::thread::sleep(Duration::from_millis(50));
        assert!(reads.load(Ordering::Relaxed) > 0);

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn connectable_task_cycle_failures_error_after_reset_exhausted() {
        // Reads always fail and reset() succeeds without fixing them, so the
        // one reset is spent and the task ends in Error.
        struct PersistentFailDriver {
            connected: bool,
        }

        impl DeviceInfo for PersistentFailDriver {
            // RATIONALE: trait signature returns `&str`, literal is acceptable
            // for test stubs.
            #[allow(clippy::unnecessary_literal_bound)]
            fn device_id(&self) -> &str {
                "pf-1"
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

        impl DeviceDriver for PersistentFailDriver {
            fn read(&mut self) -> Result<(), DeviceError> {
                Err(DeviceError::Transport("always fails".into()))
            }
            fn write(&mut self) -> Result<(), DeviceError> {
                Ok(())
            }
        }

        impl Connectable for PersistentFailDriver {
            fn connect(&mut self, _timeout: Duration) -> Result<(), DeviceError> {
                self.connected = true;
                Ok(())
            }
            fn disconnect(&mut self, _timeout: Duration) -> Result<(), DeviceError> {
                self.connected = false;
                Ok(())
            }
            fn is_connected(&self) -> bool {
                self.connected
            }
            fn reset(&mut self) -> Result<(), DeviceError> {
                // Reset succeeds but the device still fails reads
                self.connected = false;
                Ok(())
            }
        }

        let shutdown = ShutdownSignal::new();

        let mut handle = spawn_connectable(
            Box::new(PersistentFailDriver { connected: false }),
            DeviceTaskConfig {
                device_id: "pf-1".into(),
                cycle_interval_ms: 5,
                reconnect: ReconnectConfig {
                    max_connect_retries: 5,
                    max_cycle_failures: 3,
                    retry_interval_ms: 10,
                    connect_timeout_ms: 5000,
                    disconnect_timeout_ms: 3000,
                },
                auto_connect: true,
            },
            shutdown.clone(),
        );

        // First round: 3 cycle failures → reset (succeeds) → retry
        // Second round: 3 more cycle failures → reset already used → Error
        assert!(wait_for(|| handle.state(), DeviceState::Error, 2000));

        shutdown.trigger();
        handle.join().unwrap();
    }

    // ── auto_connect option tests ────────────────────────────

    #[test]
    fn auto_connect_false_prevents_initial_connect() {
        let driver = StubConnectable::new("no-auto");
        let reads = driver.read_count_handle();
        let shutdown = ShutdownSignal::new();

        let mut handle = spawn_connectable(
            Box::new(driver),
            DeviceTaskConfig {
                device_id: "no-auto".into(),
                cycle_interval_ms: 5,
                reconnect: ReconnectConfig::default(),
                auto_connect: false,
            },
            shutdown.clone(),
        );

        // Should stay Disconnected — no connect attempt
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(handle.state(), DeviceState::Disconnected);
        assert_eq!(reads.load(Ordering::Relaxed), 0);
        assert!(!handle.auto_connect());

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn auto_connect_toggle_enables_reconnect() {
        let driver = StubConnectable::new("toggle");
        let reads = driver.read_count_handle();
        let shutdown = ShutdownSignal::new();

        let mut handle = spawn_connectable(
            Box::new(driver),
            DeviceTaskConfig {
                device_id: "toggle".into(),
                cycle_interval_ms: 5,
                reconnect: ReconnectConfig::default(),
                auto_connect: false,
            },
            shutdown.clone(),
        );

        // Initially idle
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(handle.state(), DeviceState::Disconnected);

        // Enable auto-connect → should connect and start cycling
        handle.set_auto_connect(true);
        assert!(wait_for(|| handle.state(), DeviceState::Running, 500));

        std::thread::sleep(Duration::from_millis(30));
        assert!(reads.load(Ordering::Relaxed) > 0);

        shutdown.trigger();
        handle.join().unwrap();
    }

    // ── SensorUpdateTask (Relay) lifecycle tests ───────────

    #[test]
    fn relay_task_runs_and_shuts_down() {
        let driver = StubRelay::new("relay-1");
        let reads = driver.read_count_handle();
        let shutdown = ShutdownSignal::new();

        let mut handle = spawn_relay(
            Box::new(driver),
            SensorUpdateTaskConfig {
                task_id: "relay-1".into(),
                cycle_interval_ms: 5,
            },
            shutdown.clone(),
        );

        assert_eq!(handle.task_id(), "relay-1");
        assert!(wait_for(|| handle.state(), DeviceState::Running, 500));

        std::thread::sleep(Duration::from_millis(30));
        assert!(reads.load(Ordering::Relaxed) > 0);

        shutdown.trigger();
        handle.join().unwrap();
        assert_eq!(handle.state(), DeviceState::ShuttingDown);
    }

    #[test]
    fn relay_task_heartbeat_advances() {
        let driver = StubRelay::new("relay-hb");
        let shutdown = ShutdownSignal::new();

        let mut handle = spawn_relay(
            Box::new(driver),
            SensorUpdateTaskConfig {
                task_id: "relay-hb".into(),
                cycle_interval_ms: 5,
            },
            shutdown.clone(),
        );

        assert!(wait_for(|| handle.state(), DeviceState::Running, 500));
        std::thread::sleep(Duration::from_millis(30));
        assert!(handle.heartbeat().count() > 0);

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn relay_task_continues_on_read_error() {
        let mut driver = StubRelay::new("relay-err");
        driver.fail_read = true;
        let shutdown = ShutdownSignal::new();

        let mut handle = spawn_relay(
            Box::new(driver),
            SensorUpdateTaskConfig {
                task_id: "relay-err".into(),
                cycle_interval_ms: 5,
            },
            shutdown.clone(),
        );

        // Even with persistent errors, the task keeps cycling
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(handle.state(), DeviceState::Error);
        assert!(
            handle.heartbeat().count() > 0,
            "heartbeat should advance even on error",
        );

        shutdown.trigger();
        handle.join().unwrap();
    }

    /// Records the order of connects, reads and real-time moves in one log.
    struct LoggedDevice {
        log: Arc<std::sync::Mutex<Vec<&'static str>>>,
        connected: bool,
        reads: u32,
    }

    impl DeviceInfo for LoggedDevice {
        fn device_id(&self) -> &'static str {
            "logged"
        }
        fn update_rate_hz(&self) -> f64 {
            100.0
        }
        fn health(&self) -> SensorHealth {
            SensorHealth {
                status: SensorStatus::Ok,
                last_update_ms: 0,
                error_count: 0,
            }
        }
    }

    impl DeviceDriver for LoggedDevice {
        fn read(&mut self) -> Result<(), DeviceError> {
            self.log.lock().unwrap().push("read");
            self.reads += 1;
            // The third read fails once: the device is recovered.
            if self.reads == 3 {
                Err(DeviceError::Timeout)
            } else {
                Ok(())
            }
        }
        fn write(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
    }

    impl Connectable for LoggedDevice {
        fn connect(&mut self, _timeout: Duration) -> Result<(), DeviceError> {
            self.log.lock().unwrap().push("connect");
            self.connected = true;
            Ok(())
        }
        fn disconnect(&mut self, _timeout: Duration) -> Result<(), DeviceError> {
            self.log.lock().unwrap().push("disconnect");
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

    struct LoggedSwitch(Arc<std::sync::Mutex<Vec<&'static str>>>);

    impl RealtimeSwitch for LoggedSwitch {
        fn enter(&mut self, _shutdown: &ShutdownSignal) {
            self.0.lock().unwrap().push("rt-on");
        }
        fn leave(&mut self) {
            self.0.lock().unwrap().push("rt-off");
        }
    }

    #[test]
    fn a_device_is_recovered_off_real_time_and_cycles_on_it() {
        let log = Arc::new(std::sync::Mutex::new(Vec::new()));
        let shutdown = ShutdownSignal::new();
        let config = DeviceTaskConfig {
            device_id: "logged".into(),
            cycle_interval_ms: 5,
            reconnect: ReconnectConfig {
                retry_interval_ms: 5,
                ..ReconnectConfig::default()
            },
            auto_connect: true,
        };
        let thread = {
            let (log, shutdown) = (log.clone(), shutdown.clone());
            std::thread::spawn(move || {
                let mut device = LoggedDevice {
                    log: log.clone(),
                    connected: false,
                    reads: 0,
                };
                device_task_loop(
                    &mut device,
                    &config,
                    &shutdown,
                    &Heartbeat::new(),
                    &SharedDeviceState::new(),
                    &AtomicBool::new(true),
                    &mut |_| {},
                    &mut LoggedSwitch(log),
                );
            })
        };
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while log.lock().unwrap().iter().filter(|e| **e == "read").count() < 6 {
            assert!(std::time::Instant::now() < deadline, "the device cycles");
            std::thread::sleep(Duration::from_millis(5));
        }
        shutdown.trigger();
        thread.join().unwrap();

        let log = log.lock().unwrap().clone();
        let mut on = false;
        for event in &log {
            match *event {
                "rt-on" => on = true,
                "rt-off" => on = false,
                "connect" | "disconnect" => assert!(!on, "{event} off real time: {log:?}"),
                "read" => assert!(on, "cyclic I/O on real time: {log:?}"),
                _ => {}
            }
        }
        assert_eq!(log.first(), Some(&"connect"), "starts off real time");
        assert!(
            log.iter().filter(|e| **e == "rt-on").count() >= 2,
            "back on real time after the recovery: {log:?}"
        );
        assert!(!on, "off real time at the end: {log:?}");
    }
}
