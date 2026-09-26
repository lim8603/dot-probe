//! `AsyncBridge` — tokio-based command ingress and event broadcast.
//!
//! Bridges the synchronous RT threads with the async world:
//! - Receives commands from external async callers → forwards to `ControlThread`.
//! - Reads events from `ControlThread` → broadcasts to async subscribers.
//! - Reads the latest motion from `ControlThread` → publishes via `watch`.
//! - Frees the paths the control loop handed back, off the real-time path.

use tokio::sync::{broadcast, mpsc, watch};

use probe_robot::runtime::RuntimeEvent;

use crate::control_thread::{ControlCommand, ControlLink, MotionSample};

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
    /// Watch the robot's latest motion.
    pub motion_rx: watch::Receiver<MotionSample>,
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
    async_cmd_rx: mpsc::Receiver<ControlCommand>,
    link: ControlLink,
    event_broadcast_tx: broadcast::Sender<RuntimeEvent>,
    async_motion_tx: watch::Sender<MotionSample>,
}

/// Spawn the async bridge.
///
/// Returns an [`AsyncHandle`] for external consumers and spawns a tokio
/// task that relays between the control thread's queues (sync) and tokio (async) channels.
#[must_use]
pub fn spawn(
    config: AsyncBridgeConfig,
    link: ControlLink,
    shutdown: crate::thread::ShutdownSignal,
) -> AsyncHandle {
    let (async_cmd_tx, async_cmd_rx) = mpsc::channel::<ControlCommand>(64);
    let (event_broadcast_tx, event_broadcast_rx) =
        broadcast::channel::<RuntimeEvent>(config.event_capacity);
    let (async_motion_tx, async_motion_rx) = watch::channel(MotionSample::REST);

    let bridge = AsyncBridge {
        config,
        async_cmd_rx,
        link,
        event_broadcast_tx,
        async_motion_tx,
    };

    tokio::spawn(bridge_task(bridge, shutdown));

    AsyncHandle {
        command_tx: async_cmd_tx,
        event_rx: event_broadcast_rx,
        motion_rx: async_motion_rx,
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
                if bridge.link.commands.send(cmd).is_err() {
                    tracing::warn!("AsyncBridge: command queue full, command dropped");
                }
            }
            // Periodic: drain sync events → async broadcast
            _ = interval.tick() => {
                if shutdown.is_triggered() {
                    break;
                }

                while let Some(evt) = bridge.link.events.try_recv() {
                    let _ = bridge.event_broadcast_tx.send(evt);
                }

                if let Some(motion) = bridge.link.motion.latest() {
                    let _ = bridge.async_motion_tx.send(*motion);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control_thread::control_link;
    use probe_robot::types::{Pose, Waypoint};

    #[tokio::test]
    async fn bridge_forwards_commands() {
        let (link, mut ends) = control_link();
        let shutdown = crate::thread::ShutdownSignal::new();
        let handle = spawn(AsyncBridgeConfig::default(), link, shutdown.clone());

        handle
            .command_tx
            .send(ControlCommand::Initialize)
            .await
            .unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        let cmd = ends.commands.pop().unwrap();
        assert!(matches!(cmd, ControlCommand::Initialize));

        shutdown.trigger();
    }

    #[tokio::test]
    async fn bridge_broadcasts_events() {
        let (link, mut ends) = control_link();
        let shutdown = crate::thread::ShutdownSignal::new();
        let handle = spawn(AsyncBridgeConfig::default(), link, shutdown.clone());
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

    #[tokio::test]
    async fn bridge_publishes_motion() {
        let (link, mut ends) = control_link();
        let shutdown = crate::thread::ShutdownSignal::new();
        let handle = spawn(AsyncBridgeConfig::default(), link, shutdown.clone());

        ends.motion.send_latest(MotionSample {
            pose: Pose::new(3.0, 4.0, 1.0),
            speed: 0.5,
        });
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;

        let motion = *handle.motion_rx.borrow();
        assert!((motion.pose.x - 3.0).abs() < 1e-9);
        assert!((motion.speed - 0.5).abs() < 1e-9);

        shutdown.trigger();
    }

    #[tokio::test]
    async fn bridge_frees_the_paths_the_loop_hands_back() {
        let (link, mut ends) = control_link();
        let shutdown = crate::thread::ShutdownSignal::new();
        let _handle = spawn(AsyncBridgeConfig::default(), link, shutdown.clone());

        for _ in 0..3 {
            ends.retire.push(vec![Waypoint::new(1.0, 0.0)]).unwrap();
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        assert_eq!(ends.retire.slots(), ends.retire.buffer().capacity());

        shutdown.trigger();
    }
}
