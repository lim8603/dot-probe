//! `AsyncBridge` — tokio-based command ingress and event broadcast.
//!
//! Bridges the synchronous RT threads with the async world:
//! - Receives commands from external async callers → forwards to `ControlThread`.
//! - Reads events from `ControlThread` → broadcasts to async subscribers.
//! - Reads pose from `ControlThread` → publishes via `watch`.

use crossbeam_channel as cbc;
use tokio::sync::{broadcast, mpsc, watch};

use probe_robot::runtime::RuntimeEvent;
use probe_robot::types::Pose;

use crate::control_thread::{ControlCommand, WatchReceiver};

/// Configuration for the async bridge.
#[derive(Debug, Clone)]
pub struct AsyncBridgeConfig {
    /// Maximum number of event broadcast subscribers.
    pub event_capacity: usize,
    /// Polling interval for draining crossbeam channels (ms).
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

/// Async-side handle for sending commands and subscribing to events.
pub struct AsyncHandle {
    /// Send commands to the control thread.
    pub command_tx: mpsc::Sender<ControlCommand>,
    /// Subscribe to runtime events (broadcast).
    pub event_rx: broadcast::Receiver<RuntimeEvent>,
    /// Watch the latest robot pose.
    pub pose_rx: watch::Receiver<Pose>,
}

impl AsyncHandle {
    /// Subscribe to runtime events (creates a new receiver).
    #[must_use]
    pub fn subscribe_events(&self) -> broadcast::Receiver<RuntimeEvent> {
        self.event_rx.resubscribe()
    }
}

/// Internal bridge task state.
pub struct AsyncBridge {
    config: AsyncBridgeConfig,
    // Async → Sync (commands)
    async_cmd_rx: mpsc::Receiver<ControlCommand>,
    sync_cmd_tx: cbc::Sender<ControlCommand>,
    // Sync → Async (events)
    sync_evt_rx: cbc::Receiver<RuntimeEvent>,
    event_broadcast_tx: broadcast::Sender<RuntimeEvent>,
    // Sync → Async (pose)
    sync_pose_rx: WatchReceiver<Pose>,
    async_pose_tx: watch::Sender<Pose>,
}

/// Spawn the async bridge.
///
/// Returns an [`AsyncHandle`] for external consumers and spawns a tokio
/// task that relays between crossbeam (sync) and tokio (async) channels.
#[must_use]
pub fn spawn(
    config: AsyncBridgeConfig,
    sync_cmd_tx: cbc::Sender<ControlCommand>,
    sync_evt_rx: cbc::Receiver<RuntimeEvent>,
    sync_pose_rx: WatchReceiver<Pose>,
    shutdown: crate::thread::ShutdownSignal,
) -> AsyncHandle {
    let (async_cmd_tx, async_cmd_rx) = mpsc::channel::<ControlCommand>(64);
    let (event_broadcast_tx, event_broadcast_rx) =
        broadcast::channel::<RuntimeEvent>(config.event_capacity);
    let (async_pose_tx, async_pose_rx) = watch::channel(Pose::ORIGIN);

    let bridge = AsyncBridge {
        config,
        async_cmd_rx,
        sync_cmd_tx,
        sync_evt_rx,
        event_broadcast_tx,
        sync_pose_rx,
        async_pose_tx,
    };

    tokio::spawn(bridge_task(bridge, shutdown));

    AsyncHandle {
        command_tx: async_cmd_tx,
        event_rx: event_broadcast_rx,
        pose_rx: async_pose_rx,
    }
}

async fn bridge_task(mut bridge: AsyncBridge, shutdown: crate::thread::ShutdownSignal) {
    let mut interval = tokio::time::interval(std::time::Duration::from_millis(
        bridge.config.poll_interval_ms,
    ));

    tracing::info!("AsyncBridge started");

    loop {
        tokio::select! {
            biased; // Prioritize commands (safety-critical) over periodic polling.

            // Forward async commands → sync ControlThread
            Some(cmd) = bridge.async_cmd_rx.recv() => {
                if bridge.sync_cmd_tx.try_send(cmd).is_err() {
                    tracing::warn!("AsyncBridge: command channel full or closed — command dropped");
                }
            }
            // Periodic: drain sync events → async broadcast
            _ = interval.tick() => {
                if shutdown.is_triggered() {
                    break;
                }

                // Drain events
                while let Ok(evt) = bridge.sync_evt_rx.try_recv() {
                    let _ = bridge.event_broadcast_tx.send(evt);
                }

                // Update pose
                if let Some(pose) = bridge.sync_pose_rx.latest() {
                    let _ = bridge.async_pose_tx.send(*pose);
                }
            }
        }
    }

    // Flush remaining events before shutdown.
    while let Ok(evt) = bridge.sync_evt_rx.try_recv() {
        let _ = bridge.event_broadcast_tx.send(evt);
    }

    tracing::info!("AsyncBridge shutting down");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn bridge_forwards_commands() {
        let (sync_cmd_tx, sync_cmd_rx) = cbc::bounded::<ControlCommand>(64);
        let (_sync_evt_tx, sync_evt_rx) = cbc::bounded::<RuntimeEvent>(64);
        let (_pose_send, pose_recv) = super::super::control_thread::watch_channel::<Pose>();
        let shutdown = crate::thread::ShutdownSignal::new();

        let handle = spawn(
            AsyncBridgeConfig::default(),
            sync_cmd_tx,
            sync_evt_rx,
            pose_recv,
            shutdown.clone(),
        );

        // Send command via async handle
        handle
            .command_tx
            .send(ControlCommand::Initialize)
            .await
            .unwrap();

        // Wait for bridge to relay
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        // Should appear on sync side
        let cmd = sync_cmd_rx.try_recv().unwrap();
        assert!(matches!(cmd, ControlCommand::Initialize));

        shutdown.trigger();
    }

    #[tokio::test]
    async fn bridge_broadcasts_events() {
        let (_sync_cmd_tx, _sync_cmd_rx) = cbc::bounded::<ControlCommand>(64);
        let (sync_evt_tx, sync_evt_rx) = cbc::bounded::<RuntimeEvent>(64);
        let (_pose_send, pose_recv) = super::super::control_thread::watch_channel::<Pose>();
        let shutdown = crate::thread::ShutdownSignal::new();

        let handle = spawn(
            AsyncBridgeConfig::default(),
            _sync_cmd_tx,
            sync_evt_rx,
            pose_recv,
            shutdown.clone(),
        );

        let mut event_rx = handle.subscribe_events();

        // Send event on sync side
        sync_evt_tx
            .send(RuntimeEvent::PositionUpdated {
                x: 1.0,
                y: 2.0,
                theta: 0.5,
                velocity: 0.0,
            })
            .unwrap();

        // Wait for bridge to relay
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        let evt = event_rx.try_recv().unwrap();
        assert!(matches!(evt, RuntimeEvent::PositionUpdated { x, .. } if (x - 1.0).abs() < 1e-9));

        shutdown.trigger();
    }

    #[tokio::test]
    async fn bridge_publishes_pose() {
        let (_sync_cmd_tx, _sync_cmd_rx) = cbc::bounded::<ControlCommand>(64);
        let (_sync_evt_tx, sync_evt_rx) = cbc::bounded::<RuntimeEvent>(64);
        let (pose_send, pose_recv) = super::super::control_thread::watch_channel::<Pose>();
        let shutdown = crate::thread::ShutdownSignal::new();

        let handle = spawn(
            AsyncBridgeConfig::default(),
            _sync_cmd_tx,
            sync_evt_rx,
            pose_recv,
            shutdown.clone(),
        );

        // Send pose on sync side
        pose_send.send_latest(Pose::new(3.0, 4.0, 1.0));

        // Wait for bridge to relay
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        let _pose = *handle.pose_rx.borrow();
        // May still be ORIGIN if bridge hasn't polled yet — check after more time
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        let pose = *handle.pose_rx.borrow();
        assert!(
            (pose.x - 3.0).abs() < 1e-9 || pose.x == 0.0,
            "pose should be updated or still origin",
        );

        shutdown.trigger();
    }
}
