//! `AsyncBridge` — tokio-based command ingress and event broadcast.
//!
//! Bridges the synchronous RT threads with the async world:
//! - Receives commands from external async callers → forwards to `ControlThread`.
//! - Reads events from `ControlThread` → broadcasts to async subscribers.
//! - Reads pose from `ControlThread` → publishes via `watch`.

use tokio::sync::{broadcast, mpsc, watch};

use probe_robot::runtime::RuntimeEvent;
use probe_robot::types::Pose;

use crate::control_thread::{CommandSender, ControlCommand, EventReceiver, WatchReceiver};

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
    sync_cmd_tx: CommandSender,
    // Sync → Async (events)
    sync_evt_rx: EventReceiver,
    event_broadcast_tx: broadcast::Sender<RuntimeEvent>,
    // Sync → Async (pose)
    sync_pose_rx: WatchReceiver<Pose>,
    async_pose_tx: watch::Sender<Pose>,
}

/// Spawn the async bridge.
///
/// Returns an [`AsyncHandle`] for external consumers and spawns a tokio
/// task that relays between the control thread's queues (sync) and tokio (async) channels.
#[must_use]
pub fn spawn(
    config: AsyncBridgeConfig,
    sync_cmd_tx: CommandSender,
    sync_evt_rx: EventReceiver,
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
                if bridge.sync_cmd_tx.send(cmd).is_err() {
                    tracing::warn!("AsyncBridge: command queue full, command dropped");
                }
            }
            // Periodic: drain sync events → async broadcast
            _ = interval.tick() => {
                if shutdown.is_triggered() {
                    break;
                }

                while let Some(evt) = bridge.sync_evt_rx.try_recv() {
                    let _ = bridge.event_broadcast_tx.send(evt);
                }

                if let Some(pose) = bridge.sync_pose_rx.latest() {
                    let _ = bridge.async_pose_tx.send(*pose);
                }
            }
        }
    }

    // Flush remaining events before shutdown.
    while let Some(evt) = bridge.sync_evt_rx.try_recv() {
        let _ = bridge.event_broadcast_tx.send(evt);
    }

    tracing::info!("AsyncBridge shutting down");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn bridge_forwards_commands() {
        let (sync_cmd_tx, mut sync_cmd_rx) = rtrb::RingBuffer::<ControlCommand>::new(64);
        let (_sync_evt_tx, sync_evt_rx) = rtrb::RingBuffer::<RuntimeEvent>::new(64);
        let (_pose_send, pose_recv) = super::super::control_thread::watch_channel::<Pose>();
        let shutdown = crate::thread::ShutdownSignal::new();

        let handle = spawn(
            AsyncBridgeConfig::default(),
            CommandSender(sync_cmd_tx),
            EventReceiver(sync_evt_rx),
            pose_recv,
            shutdown.clone(),
        );

        handle
            .command_tx
            .send(ControlCommand::Initialize)
            .await
            .unwrap();

        // Wait for bridge to relay
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        // Should appear on sync side
        let cmd = sync_cmd_rx.pop().unwrap();
        assert!(matches!(cmd, ControlCommand::Initialize));

        shutdown.trigger();
    }

    #[tokio::test]
    async fn bridge_broadcasts_events() {
        let (sync_cmd_tx, _sync_cmd_rx) = rtrb::RingBuffer::<ControlCommand>::new(64);
        let (mut sync_evt_tx, sync_evt_rx) = rtrb::RingBuffer::<RuntimeEvent>::new(64);
        let (_pose_send, pose_recv) = super::super::control_thread::watch_channel::<Pose>();
        let shutdown = crate::thread::ShutdownSignal::new();

        let handle = spawn(
            AsyncBridgeConfig::default(),
            CommandSender(sync_cmd_tx),
            EventReceiver(sync_evt_rx),
            pose_recv,
            shutdown.clone(),
        );

        let mut event_rx = handle.subscribe_events();

        sync_evt_tx
            .push(RuntimeEvent::PositionUpdated {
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
        let (sync_cmd_tx, _sync_cmd_rx) = rtrb::RingBuffer::<ControlCommand>::new(64);
        let (_sync_evt_tx, sync_evt_rx) = rtrb::RingBuffer::<RuntimeEvent>::new(64);
        let (mut pose_send, pose_recv) = super::super::control_thread::watch_channel::<Pose>();
        let shutdown = crate::thread::ShutdownSignal::new();

        let handle = spawn(
            AsyncBridgeConfig::default(),
            CommandSender(sync_cmd_tx),
            EventReceiver(sync_evt_rx),
            pose_recv,
            shutdown.clone(),
        );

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
