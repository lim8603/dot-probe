//! Device lifecycle manager.
//!
//! [`DeviceManager`] spawns and manages device task threads. It provides
//! a unified interface for adding devices, querying their states, and
//! performing graceful shutdown.
//!
//! The manager does **not** own drivers directly — each spawned thread
//! owns its driver exclusively (ownership model B, ADR-006).
//! Reconnection logic lives inside [`DeviceTask`](crate::device_task)
//! threads; the manager is a passive lifecycle coordinator.

use probe_device::{Connectable, DeviceDriver};

use crate::device_task::{
    DeviceState, DeviceTaskConfig, DeviceTaskHandle, SensorUpdateTaskConfig,
    SensorUpdateTaskHandle, spawn_connectable, spawn_publishing, spawn_relay,
};
use crate::thread::ShutdownSignal;

/// Passive lifecycle manager for device task threads.
///
/// Spawns [`DeviceTaskHandle`]s for [`Connectable`] devices and
/// [`SensorUpdateTaskHandle`]s for relay devices, sharing a single
/// [`ShutdownSignal`] across all tasks.
///
/// # Shutdown
///
/// [`shutdown_all`](Self::shutdown_all) triggers the shared signal
/// and joins all task threads. After shutdown, the manager is empty.
///
/// If the manager is dropped without explicit shutdown, the `Drop`
/// impl triggers shutdown automatically.
pub struct DeviceManager {
    shutdown: ShutdownSignal,
    device_tasks: Vec<DeviceTaskHandle>,
    sensor_update_tasks: Vec<SensorUpdateTaskHandle>,
}

impl DeviceManager {
    /// Creates a new manager with its own [`ShutdownSignal`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            shutdown: ShutdownSignal::new(),
            device_tasks: Vec::new(),
            sensor_update_tasks: Vec::new(),
        }
    }

    /// Creates a new manager sharing an external [`ShutdownSignal`].
    ///
    /// Use this when integrating with [`RobotProcess`] so that a
    /// single signal shuts down both the process and all devices.
    ///
    /// [`RobotProcess`]: crate::process::RobotProcess
    #[must_use]
    pub fn with_shutdown(shutdown: ShutdownSignal) -> Self {
        Self {
            shutdown,
            device_tasks: Vec::new(),
            sensor_update_tasks: Vec::new(),
        }
    }

    /// Spawns a device task thread for a [`Connectable`] device.
    ///
    /// Returns the index of the new task handle in the internal list.
    pub fn add_connectable(
        &mut self,
        driver: Box<dyn Connectable + Send>,
        config: DeviceTaskConfig,
    ) -> usize {
        let handle = spawn_connectable(driver, config, self.shutdown.clone());
        self.device_tasks.push(handle);
        self.device_tasks.len() - 1
    }

    /// [`add_connectable`](Self::add_connectable) for a driver whose type is known, with
    /// `publish` called on the device thread after every successful cycle; what it stages
    /// on the driver goes out with the next write.
    pub fn add_publishing<D, F>(&mut self, driver: D, config: DeviceTaskConfig, publish: F) -> usize
    where
        D: Connectable + Send + 'static,
        F: FnMut(&mut D) + Send + 'static,
    {
        let handle = spawn_publishing(driver, config, self.shutdown.clone(), publish);
        self.device_tasks.push(handle);
        self.device_tasks.len() - 1
    }

    /// [`add_publishing`](Self::add_publishing) for a fieldbus master: its thread takes
    /// the bus real-time class (bus priority, bus core) while the bus is up.
    pub fn add_fieldbus<D, F>(&mut self, bus: D, config: DeviceTaskConfig, publish: F) -> usize
    where
        D: Connectable + Send + 'static,
        F: FnMut(&mut D) + Send + 'static,
    {
        let handle = crate::device_task::spawn_publishing_as(
            crate::realtime::ThreadClass::Bus,
            bus,
            config,
            self.shutdown.clone(),
            publish,
        );
        self.device_tasks.push(handle);
        self.device_tasks.len() - 1
    }

    /// The heartbeat of the device task at `index`, which beats once per good cycle.
    #[must_use]
    pub fn device_heartbeat(&self, index: usize) -> Option<crate::thread::Heartbeat> {
        self.device_tasks.get(index).map(|t| t.heartbeat().clone())
    }

    /// Spawns a sensor update task thread for a relay device.
    ///
    /// Returns the index of the new task handle in the internal list.
    pub fn add_relay(
        &mut self,
        driver: Box<dyn DeviceDriver + Send>,
        config: SensorUpdateTaskConfig,
    ) -> usize {
        let handle = spawn_relay(driver, config, self.shutdown.clone());
        self.sensor_update_tasks.push(handle);
        self.sensor_update_tasks.len() - 1
    }

    /// Returns the current state of all managed devices.
    ///
    /// Each entry is `(id, state)` — device tasks use their
    /// `device_id`, sensor update tasks use their `task_id`.
    #[must_use]
    pub fn device_states(&self) -> Vec<(&str, DeviceState)> {
        let mut states =
            Vec::with_capacity(self.device_tasks.len() + self.sensor_update_tasks.len());
        for h in &self.device_tasks {
            states.push((h.device_id(), h.state()));
        }
        for h in &self.sensor_update_tasks {
            states.push((h.task_id(), h.state()));
        }
        states
    }

    /// Total number of managed device tasks (both types combined).
    #[must_use]
    pub fn device_count(&self) -> usize {
        self.device_tasks.len() + self.sensor_update_tasks.len()
    }

    /// Reference to the shared shutdown signal.
    #[must_use]
    pub fn shutdown_signal(&self) -> &ShutdownSignal {
        &self.shutdown
    }

    /// Triggers shutdown and joins all device task threads.
    ///
    /// After this call, the manager holds no task handles and
    /// [`device_count`](Self::device_count) returns 0.
    pub fn shutdown_all(&mut self) {
        self.shutdown.trigger();

        for mut handle in self.device_tasks.drain(..) {
            if let Err(e) = handle.join() {
                tracing::error!("device task thread panicked: {e:?}");
            }
        }

        for mut handle in self.sensor_update_tasks.drain(..) {
            if let Err(e) = handle.join() {
                tracing::error!("sensor update task thread panicked: {e:?}");
            }
        }
    }
}

impl Default for DeviceManager {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for DeviceManager {
    fn drop(&mut self) {
        if !self.device_tasks.is_empty() || !self.sensor_update_tasks.is_empty() {
            tracing::warn!(
                "DeviceManager dropped with {} active task(s) — triggering shutdown",
                self.device_count(),
            );
            self.shutdown_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_task::ReconnectConfig;
    use probe_device::{DeviceError, DeviceInfo, SensorHealth, SensorStatus};
    use std::time::Duration;

    // ── Minimal stubs (manager tests need only lifecycle) ──

    struct StubConnectable {
        id: String,
        connected: bool,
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
                status: SensorStatus::Ok,
                last_update_ms: 0,
                error_count: 0,
            }
        }
    }

    impl DeviceDriver for StubConnectable {
        fn read(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
        fn write(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
    }

    impl Connectable for StubConnectable {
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

    struct StubRelay {
        id: String,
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
            Ok(())
        }
        fn write(&mut self) -> Result<(), DeviceError> {
            Ok(())
        }
    }

    // ── Tests ──────────────────────────────────────────────

    #[test]
    fn manager_add_and_query_states() {
        let mut mgr = DeviceManager::new();

        mgr.add_connectable(
            Box::new(StubConnectable {
                id: "dev-1".into(),
                connected: false,
            }),
            DeviceTaskConfig {
                device_id: "dev-1".into(),
                cycle_interval_ms: 5,
                reconnect: ReconnectConfig::default(),
                auto_connect: true,
            },
        );

        mgr.add_relay(
            Box::new(StubRelay {
                id: "relay-1".into(),
            }),
            SensorUpdateTaskConfig {
                task_id: "relay-1".into(),
                cycle_interval_ms: 5,
            },
        );

        assert_eq!(mgr.device_count(), 2);

        // Allow tasks to start up
        std::thread::sleep(Duration::from_millis(50));

        let states = mgr.device_states();
        assert_eq!(states.len(), 2);
        for (id, state) in &states {
            assert_eq!(
                *state,
                DeviceState::Running,
                "device {id} should be Running",
            );
        }

        mgr.shutdown_all();
        assert_eq!(mgr.device_count(), 0);
    }

    #[test]
    fn manager_shutdown_all_joins_threads() {
        let mut mgr = DeviceManager::new();

        mgr.add_connectable(
            Box::new(StubConnectable {
                id: "d1".into(),
                connected: false,
            }),
            DeviceTaskConfig {
                device_id: "d1".into(),
                cycle_interval_ms: 5,
                reconnect: ReconnectConfig::default(),
                auto_connect: true,
            },
        );
        mgr.add_connectable(
            Box::new(StubConnectable {
                id: "d2".into(),
                connected: false,
            }),
            DeviceTaskConfig {
                device_id: "d2".into(),
                cycle_interval_ms: 5,
                reconnect: ReconnectConfig::default(),
                auto_connect: true,
            },
        );

        std::thread::sleep(Duration::from_millis(30));
        mgr.shutdown_all();

        assert_eq!(mgr.device_count(), 0);
    }

    #[test]
    fn manager_with_shared_shutdown() {
        let shutdown = ShutdownSignal::new();
        let mut mgr = DeviceManager::with_shutdown(shutdown.clone());

        mgr.add_relay(
            Box::new(StubRelay { id: "r1".into() }),
            SensorUpdateTaskConfig {
                task_id: "r1".into(),
                cycle_interval_ms: 5,
            },
        );

        std::thread::sleep(Duration::from_millis(30));

        // External shutdown trigger works
        shutdown.trigger();
        mgr.shutdown_all();
        assert_eq!(mgr.device_count(), 0);
    }
}
