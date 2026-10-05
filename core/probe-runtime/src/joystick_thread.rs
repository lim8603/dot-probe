//! `JoystickThread` — manual-control input polling at 10 ms (RT-high).
//!
//! Runs on a dedicated OS thread (not a tokio task) because manual driving
//! is latency-sensitive — sharing an async runtime risks scheduling jitter.
//! Mirrors the [`SafetyThread`](crate::safety_thread) skeleton: a
//! [`TickTimer`] fixed cadence, a [`Heartbeat`], and a `catch_unwind`
//! fail-safe.
//!
//! Each tick it polls a [`JoystickPort`] + [`Connectable`] driver and
//! republishes the latest input via [`SharedJoystickState`], applying the
//! **staleness / deadman fail-safe**:
//!
//! > If reads have gone stale (`> stale_ticks` since the last success) **or**
//! > the deadman switch is released, publish [`JoystickState::NEUTRAL`] with
//! > `active = false`. A disconnected or released joystick can never latch a
//! > motion command.
//!
//! Auto/manual arbitration is not decided here: the operating switch sets the
//! mode, and the joystick's input counts only while it is on manual. The joystick
//! never changes the mode. See ADR-018.

use std::thread::{self, JoinHandle};
use std::time::Duration;

use probe_device::{Connectable, JoystickPort, JoystickState};

use crate::device_task::{DeviceState, SharedDeviceState};
use crate::thread::{Heartbeat, ShutdownSignal, TickTimer};

// ── JoystickCommand ────────────────────────────────────────

/// The published manual-input command: a [`JoystickState`] plus an
/// `active` flag set by the fail-safe policy.
///
/// When `active` is `false` the `state` is always
/// [`JoystickState::NEUTRAL`]; consumers can gate on `active` alone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JoystickCommand {
    /// Latest manual input (forced to neutral when `!active`).
    pub state: JoystickState,
    /// `true` only when a fresh, deadman-engaged input is available.
    pub active: bool,
}

impl JoystickCommand {
    /// No manual command — neutral state, inactive. The fail-safe value.
    pub const NEUTRAL: Self = Self {
        state: JoystickState::NEUTRAL,
        active: false,
    };
}

impl Default for JoystickCommand {
    fn default() -> Self {
        Self::NEUTRAL
    }
}

// ── SharedJoystickState ────────────────────────────────────

/// Reader slots a joystick channel keeps: the control loop takes one.
const JOYSTICK_READERS: usize = 2;

/// A channel for the latest [`JoystickCommand`], starting at the fail-safe
/// [`JoystickCommand::NEUTRAL`]: one [`JoystickWriter`] (the joystick thread)
/// and a [`SharedJoystickState`] view any thread can clone. Allocates once,
/// here.
#[must_use]
pub fn joystick_channel() -> (JoystickWriter, SharedJoystickState) {
    let writer = crate::exchange::broadcast(JoystickCommand::NEUTRAL, JOYSTICK_READERS);
    let view = SharedJoystickState {
        handle: writer.handle(),
    };
    (JoystickWriter { writer }, view)
}

/// The writing end of a [`joystick_channel`]. Wait-free, no lock.
pub struct JoystickWriter {
    writer: crate::exchange::BroadcastWriter<JoystickCommand>,
}

impl JoystickWriter {
    /// Publish a new command (the joystick thread, each tick).
    pub fn set(&mut self, command: JoystickCommand) {
        self.writer.publish(command);
    }

    /// A view of this channel for readers.
    #[must_use]
    pub fn view(&self) -> SharedJoystickState {
        SharedJoystickState {
            handle: self.writer.handle(),
        }
    }
}

/// A view of a [`joystick_channel`] that any thread can clone. A real-time
/// reader takes its own slot with [`subscribe`](Self::subscribe); other
/// readers use [`get`](Self::get).
#[derive(Clone)]
pub struct SharedJoystickState {
    handle: crate::exchange::BroadcastHandle<JoystickCommand>,
}

impl std::fmt::Debug for SharedJoystickState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("SharedJoystickState")
            .field(&self.get())
            .finish()
    }
}

impl SharedJoystickState {
    /// A reader of its own, or `None` when every reader slot is taken.
    #[must_use]
    pub fn subscribe(&self) -> Option<JoystickReader> {
        self.handle
            .subscribe()
            .map(|reader| JoystickReader { reader })
    }

    /// Read the latest published command once. For non-real-time readers.
    #[must_use]
    pub fn get(&self) -> JoystickCommand {
        self.handle.peek()
    }

    /// Convenience: the latest [`JoystickState`] (neutral when inactive).
    #[must_use]
    pub fn state(&self) -> JoystickState {
        self.get().state
    }

    /// Convenience: whether a fresh, deadman-engaged input is active.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.get().active
    }
}

/// A real-time reader of a [`joystick_channel`], holding its own slot.
pub struct JoystickReader {
    reader: crate::exchange::Subscriber<JoystickCommand>,
}

impl JoystickReader {
    /// Whether a fresh, deadman-engaged input is active. Wait-free.
    pub fn is_active(&mut self) -> bool {
        self.reader.read().active
    }
}

// ── Config ─────────────────────────────────────────────────

/// Configuration for the joystick thread.
#[derive(Debug, Clone)]
pub struct JoystickThreadConfig {
    /// Tick interval in milliseconds. Default: 10.
    pub interval_ms: u64,
    /// Number of ticks without a successful read before the input is
    /// considered stale and forced to neutral. Default: 5 (≈50 ms at the
    /// default cadence).
    pub stale_ticks: u32,
    /// Per-attempt connect timeout in milliseconds. Default: 200.
    pub connect_timeout_ms: u64,
    /// When `true`, drop the connection after a read failure so the next
    /// tick reconnects. When `false`, keep the (possibly dead) connection
    /// and let staleness drive the fail-safe. Default: `true`.
    pub auto_connect: bool,
}

impl Default for JoystickThreadConfig {
    fn default() -> Self {
        Self {
            interval_ms: 10,
            stale_ticks: 5,
            connect_timeout_ms: 200,
            auto_connect: true,
        }
    }
}

// ── Handle ─────────────────────────────────────────────────

/// Handle to a running joystick thread.
pub struct JoystickThreadHandle {
    join: Option<JoinHandle<()>>,
    heartbeat: Heartbeat,
    command: SharedJoystickState,
    device_state: SharedDeviceState,
}

impl JoystickThreadHandle {
    /// Heartbeat, advanced once per tick.
    #[must_use]
    pub fn heartbeat(&self) -> &Heartbeat {
        &self.heartbeat
    }

    /// A clone of the shared command state, for any thread that reads the joystick.
    #[must_use]
    pub fn command(&self) -> SharedJoystickState {
        self.command.clone()
    }

    /// The latest published manual-input command.
    #[must_use]
    pub fn latest(&self) -> JoystickCommand {
        self.command.get()
    }

    /// The current connection state of the joystick driver.
    #[must_use]
    pub fn device_state(&self) -> DeviceState {
        self.device_state.get()
    }

    /// Join the thread (blocks until it exits).
    ///
    /// # Errors
    /// Returns [`RuntimeError::ThreadPanic`](crate::error::RuntimeError::ThreadPanic)
    /// if the joystick thread panicked before exiting.
    pub fn join(mut self) -> Result<(), crate::error::RuntimeError> {
        if let Some(handle) = self.join.take() {
            handle
                .join()
                .map_err(|e| crate::error::RuntimeError::ThreadPanic {
                    name: "JoystickThread".into(),
                    message: format!("{e:?}"),
                })
        } else {
            Ok(())
        }
    }
}

// ── spawn ──────────────────────────────────────────────────

/// Spawn the joystick thread, taking ownership of the driver.
///
/// The driver is any [`JoystickPort`] that also manages its own transport
/// ([`Connectable`]). Returns a handle carrying the heartbeat and the
/// shared command state.
///
/// # Panics
/// Panics if the OS rejects spawning the worker thread.
// RATIONALE: `driver`, `config`, and `shutdown` are all moved into the
// spawned thread's closure; borrowing is impossible across `thread::spawn`.
#[allow(clippy::needless_pass_by_value)]
#[must_use]
pub fn spawn<J>(
    driver: J,
    config: JoystickThreadConfig,
    shutdown: ShutdownSignal,
) -> JoystickThreadHandle
where
    J: JoystickPort + Connectable + Send + 'static,
{
    spawn_into(driver, config, shutdown, joystick_channel().0)
}

/// Like [`spawn`], but writes through an **existing** channel's writer.
///
/// The control thread creates the manual-input slot at start-up, before any
/// joystick (`attach_joystick` runs after start-up), so this thread, attached
/// later, writes into **the same one**. A fresh slot would leave every reader of
/// the control thread's slot neutral forever.
///
/// # Panics
/// Panics if the OS rejects spawning the worker thread.
// RATIONALE: `driver`, `config`, and `shutdown` are all moved into the
// spawned thread's closure; borrowing is impossible across `thread::spawn`.
#[allow(clippy::needless_pass_by_value)]
#[must_use]
#[expect(
    clippy::expect_used,
    reason = "thread spawn at process start-up: the OS refusing a thread means the robot process cannot run at all, and there is no degraded mode to return to a caller that has not finished starting. Documented under # Panics."
)]
pub fn spawn_into<J>(
    driver: J,
    config: JoystickThreadConfig,
    shutdown: ShutdownSignal,
    mut command: JoystickWriter,
) -> JoystickThreadHandle
where
    J: JoystickPort + Connectable + Send + 'static,
{
    let heartbeat = Heartbeat::new();
    let device_state = SharedDeviceState::new();
    let command_view = command.view();

    let hb = heartbeat.clone();
    let ds = device_state.clone();

    let ds_panic = device_state.clone();
    let shutdown_panic = shutdown.clone();

    let join = thread::Builder::new()
        .name("probe-joystick".into())
        .spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                joystick_loop(driver, config, shutdown.clone(), hb, &mut command, ds);
            }));
            if result.is_err() {
                // Fail-safe: neutralize the command and flag the device as
                // errored so no stale manual input survives the panic.
                command.set(JoystickCommand::NEUTRAL);
                ds_panic.set(DeviceState::Error);
                shutdown_panic.trigger();
                tracing::error!("JoystickThread panicked — neutralized manual command");
            }
        })
        .expect("failed to spawn joystick thread");

    JoystickThreadHandle {
        join: Some(join),
        heartbeat,
        command: command_view,
        device_state,
    }
}

// RATIONALE: thread body — every argument is owned for the worker thread's
// lifetime (driver, config, shutdown handle, heartbeat, shared state).
#[allow(clippy::needless_pass_by_value)]
fn joystick_loop<J>(
    mut driver: J,
    config: JoystickThreadConfig,
    shutdown: ShutdownSignal,
    heartbeat: Heartbeat,
    command: &mut JoystickWriter,
    device_state: SharedDeviceState,
) where
    J: JoystickPort + Connectable,
{
    let mut timer = TickTimer::from_ms(config.interval_ms);
    let connect_timeout = Duration::from_millis(config.connect_timeout_ms);
    let stale_threshold = u64::from(config.stale_ticks);

    // Start from the fail-safe value until the first fresh, engaged read.
    command.set(JoystickCommand::NEUTRAL);
    device_state.set(DeviceState::Disconnected);

    let mut tick: u64 = 0;
    let mut last_ok_tick: u64 = 0;
    let mut have_sample = false;

    tracing::info!(
        "JoystickThread started (interval={}ms, stale_ticks={})",
        config.interval_ms,
        config.stale_ticks,
    );

    while !shutdown.is_triggered() {
        let started = timer.begin();

        if !driver.is_connected() {
            device_state.set(DeviceState::Connecting);
            if let Err(e) = driver.connect(connect_timeout) {
                tracing::warn!("JoystickThread: connect failed — {e}");
            }
        }

        if driver.is_connected() {
            match driver.read() {
                Ok(()) => {
                    last_ok_tick = tick;
                    have_sample = true;
                    device_state.set(DeviceState::Running);
                }
                Err(e) => {
                    tracing::warn!("JoystickThread: read failed — {e}");
                    if config.auto_connect {
                        // Drop the connection so the next tick reconnects.
                        let _ = driver.disconnect(connect_timeout);
                        device_state.set(DeviceState::Disconnected);
                    }
                }
            }
        }

        // Staleness / deadman fail-safe.
        let stale = !have_sample || tick.saturating_sub(last_ok_tick) > stale_threshold;
        let raw = driver.latest_state();
        let cmd = if stale || !raw.deadman {
            JoystickCommand::NEUTRAL
        } else {
            JoystickCommand {
                state: raw,
                active: true,
            }
        };
        command.set(cmd);

        heartbeat.beat();
        tick = tick.wrapping_add(1);
        timer.wait(started);
    }

    // On shutdown, publish neutral and release the transport.
    command.set(JoystickCommand::NEUTRAL);
    device_state.set(DeviceState::ShuttingDown);
    let _ = driver.disconnect(connect_timeout);
    tracing::info!("JoystickThread shutting down");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    use probe_device::{DeviceDriver, DeviceError, DeviceInfo, JoyStick, JoystickCapability};
    use probe_device::{SensorHealth, SensorStatus};

    /// Test driver whose state and failure flag are shared via `Arc`, so a
    /// test can mutate them *after* the driver has been moved into the
    /// thread (the production `StubJoystick` is owned by the thread and
    /// cannot be reached once spawned).
    #[derive(Clone)]
    struct JoyControls {
        state: Arc<Mutex<JoystickState>>,
        fail: Arc<AtomicBool>,
    }

    impl JoyControls {
        fn new() -> Self {
            Self {
                state: Arc::new(Mutex::new(JoystickState::NEUTRAL)),
                fail: Arc::new(AtomicBool::new(false)),
            }
        }

        fn set_deadman(&self, engaged: bool) {
            self.state.lock().unwrap().deadman = engaged;
        }

        fn set_left_stick(&self, stick: JoyStick) {
            self.state.lock().unwrap().left_stick = stick;
        }

        fn set_fail(&self, fail: bool) {
            self.fail.store(fail, Ordering::Release);
        }
    }

    struct TestJoystick {
        id: String,
        connected: bool,
        controls: JoyControls,
    }

    impl TestJoystick {
        fn new(controls: JoyControls) -> Self {
            Self {
                id: "joy-test".into(),
                connected: false,
                controls,
            }
        }
    }

    impl DeviceInfo for TestJoystick {
        fn device_id(&self) -> &str {
            &self.id
        }
        fn update_rate_hz(&self) -> f64 {
            100.0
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

    impl JoystickPort for TestJoystick {
        fn capabilities(&self) -> JoystickCapability {
            JoystickCapability::all()
        }
        fn latest_state(&self) -> JoystickState {
            *self.controls.state.lock().unwrap()
        }
    }

    impl DeviceDriver for TestJoystick {
        fn read(&mut self) -> Result<(), DeviceError> {
            if !self.connected {
                return Err(DeviceError::NotConnected);
            }
            if self.controls.fail.load(Ordering::Acquire) {
                return Err(DeviceError::Transport("injected failure".into()));
            }
            let mut s = self.controls.state.lock().unwrap();
            s.seq = s.seq.wrapping_add(1);
            Ok(())
        }
        fn write(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
    }

    impl Connectable for TestJoystick {
        fn connect(&mut self, _timeout: Duration) -> Result<(), DeviceError> {
            if self.controls.fail.load(Ordering::Acquire) {
                return Err(DeviceError::Timeout);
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
            Ok(())
        }
    }

    fn fast_config() -> JoystickThreadConfig {
        JoystickThreadConfig {
            interval_ms: 5,
            stale_ticks: 3,
            connect_timeout_ms: 50,
            auto_connect: true,
        }
    }

    fn wait_until<F: Fn() -> bool>(predicate: F, timeout_ms: u64) -> bool {
        let deadline = std::time::Instant::now() + Duration::from_millis(timeout_ms);
        while std::time::Instant::now() < deadline {
            if predicate() {
                return true;
            }
            thread::sleep(Duration::from_millis(2));
        }
        predicate()
    }

    #[test]
    fn shared_state_roundtrip() {
        let (mut w, s) = joystick_channel();
        assert_eq!(s.get(), JoystickCommand::NEUTRAL);
        assert!(!s.is_active());

        let cmd = JoystickCommand {
            state: JoystickState {
                left_stick: JoyStick::sanitized(0.5, 0.0),
                deadman: true,
                ..JoystickState::NEUTRAL
            },
            active: true,
        };
        w.set(cmd);
        assert_eq!(s.get(), cmd);
        assert!(s.is_active());
    }

    #[test]
    // RATIONALE: literal pass-through — the axis literal injected into the
    // driver is republished verbatim, so byte-exact equality is correct.
    #[allow(clippy::float_cmp)]
    fn spawn_publishes_active_command_when_engaged() {
        let controls = JoyControls::new();
        controls.set_deadman(true);
        controls.set_left_stick(JoyStick::sanitized(0.7, -0.3));

        let shutdown = ShutdownSignal::new();
        let handle = spawn(
            TestJoystick::new(controls.clone()),
            fast_config(),
            shutdown.clone(),
        );

        assert!(
            wait_until(|| handle.latest().active, 500),
            "expected active manual command, got {:?}",
            handle.latest(),
        );
        let cmd = handle.latest();
        assert!(cmd.state.deadman);
        assert_eq!(cmd.state.left_stick.x, 0.7);
        assert_eq!(handle.device_state(), DeviceState::Running);
        assert!(handle.heartbeat().count() > 0);

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn deadman_released_forces_neutral() {
        let controls = JoyControls::new();
        controls.set_deadman(true);
        controls.set_left_stick(JoyStick::sanitized(0.7, 0.0));

        let shutdown = ShutdownSignal::new();
        let handle = spawn(
            TestJoystick::new(controls.clone()),
            fast_config(),
            shutdown.clone(),
        );

        assert!(wait_until(|| handle.latest().active, 500));

        // Release the deadman switch — command must go neutral immediately.
        controls.set_deadman(false);
        assert!(
            wait_until(|| !handle.latest().active, 500),
            "expected neutral after deadman release",
        );
        assert_eq!(handle.latest().state, JoystickState::NEUTRAL);

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn stale_reads_force_neutral() {
        let controls = JoyControls::new();
        controls.set_deadman(true);
        controls.set_left_stick(JoyStick::sanitized(0.6, 0.0));

        let shutdown = ShutdownSignal::new();
        let handle = spawn(
            TestJoystick::new(controls.clone()),
            fast_config(),
            shutdown.clone(),
        );

        assert!(wait_until(|| handle.latest().active, 500));

        // Reads (and reconnects) now fail — staleness must neutralize the
        // command even though the deadman flag is still engaged.
        controls.set_fail(true);
        assert!(
            wait_until(|| !handle.latest().active, 500),
            "expected neutral after reads went stale",
        );
        assert_eq!(handle.latest().state, JoystickState::NEUTRAL);

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn never_active_without_connection() {
        let controls = JoyControls::new();
        controls.set_deadman(true);
        controls.set_left_stick(JoyStick::sanitized(1.0, 0.0));
        controls.set_fail(true); // connect() will fail → never connected

        let shutdown = ShutdownSignal::new();
        let handle = spawn(
            TestJoystick::new(controls.clone()),
            fast_config(),
            shutdown.clone(),
        );

        // Give it time to attempt several connect cycles.
        thread::sleep(Duration::from_millis(60));
        assert!(!handle.latest().active);
        assert_eq!(handle.latest().state, JoystickState::NEUTRAL);

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn shutdown_leaves_neutral_command() {
        let controls = JoyControls::new();
        controls.set_deadman(true);
        controls.set_left_stick(JoyStick::sanitized(0.5, 0.0));

        let shutdown = ShutdownSignal::new();
        let handle = spawn(
            TestJoystick::new(controls.clone()),
            fast_config(),
            shutdown.clone(),
        );
        assert!(wait_until(|| handle.latest().active, 500));

        shutdown.trigger();
        let command = handle.command();
        handle.join().unwrap();
        assert_eq!(command.get(), JoystickCommand::NEUTRAL);
    }
}
