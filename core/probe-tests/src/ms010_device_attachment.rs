//! MS-010 integration — Device + Attachment + Safety + Recording +
//! Maintenance composed in one running [`RobotProcess`] (TASK-110).
//!
//! Boots the full MS-010 runtime composition and verifies the pieces work
//! together end-to-end:
//!
//! - **Device** — a virtual battery ([`VirtualBattery`], TASK-087) cycled by
//!   the device manager.
//! - **Attachment** — a virtual lift ([`VirtualLift`], TASK-087) driven via
//!   the Direct-Control attachment sub-runtime (TASK-085); a `LiftUp`
//!   command must carry it `Active → Holding`.
//! - **Safety brake** — a [`BrakePort`] bound to the safety thread
//!   (TASK-103S); on graceful shutdown the safety loop leaves it engaged.
//! - **Recording** — a [`RecordingTask`](probe_runtime::recording) draining
//!   pushed [`RecordPoint`]s to a sink (TASK-089).
//! - **Maintenance** — a [`MaintenanceTask`](probe_runtime::maintenance)
//!   upserting to the **real** `SQLite` store
//!   ([`SqliteStore`], TASK-089) so the embedded driver is exercised in the
//!   live runtime, not just its own unit tests.

use std::sync::Arc;
use std::time::Duration;

use probe_attachment_lift_virtual::VirtualLift;
use probe_device::brake::{BrakeCapability, BrakeId, BrakePort, RequestableBrakeState, StubBrake};
use probe_device_bms_virtual::VirtualBattery;
use probe_fleet_interface::types::{Capabilities, capability};
use probe_localization::StubLocalization;
use probe_maintenance_sqlite::SqliteStore;
use probe_navigation::StubNavigation;
use probe_perception::StubPerception;
use probe_recording::{MaintenanceRecord, MemorySink, RecordPoint, RecordingError, RecordingSink};
use probe_robot::runtime::RobotRuntimeConfig;
use probe_robot::types::Pose;
use probe_runtime::attachment_runtime::{
    AttachmentCommand, AttachmentRuntime, AttachmentRuntimeConfig,
};
use probe_runtime::control_runtime::RuntimeMode;
use probe_runtime::device_task::{DeviceTaskConfig, ReconnectConfig};
use probe_runtime::teleop::{AttachmentAction, PermissiveInterlock};
use probe_runtime::{
    BrakeBinding, ControlCommand, MaintenanceConfig, RecordingConfig, RobotProcess,
    RobotProcessConfig,
};

/// Forwards to a shared [`MemorySink`] so the test can both hand ownership
/// to the recording task and inspect the captured points afterwards.
struct SharedSink(Arc<MemorySink>);

#[async_trait::async_trait]
impl RecordingSink for SharedSink {
    async fn write(&self, points: &[RecordPoint]) -> Result<(), RecordingError> {
        self.0.write(points).await
    }
}

fn brake_with_idle_frame() -> Arc<dyn BrakePort> {
    let ids = [BrakeId::Parking];
    let mut stub = StubBrake::new("brake_main", BrakeCapability::empty(), ids.to_vec(), 50.0);
    stub.try_set_telemetry(StubBrake::idle_frame(BrakeCapability::empty(), &ids, 0))
        .unwrap();
    Arc::new(stub)
}

#[tokio::test]
async fn ms010_full_stack_boots_runs_and_shuts_down() {
    // ── Safety brake bound to the safety thread (kept shared to inspect). ──
    let brake = brake_with_idle_frame();

    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    let robot_config = RobotRuntimeConfig::new(uuid::Uuid::new_v4(), caps);
    let process_config =
        RobotProcessConfig::new(robot_config).with_brake(BrakeBinding::new(brake.clone()));

    let mut process = RobotProcess::spawn(
        process_config,
        Box::new(StubLocalization::new(Pose::ORIGIN)),
        Box::new(StubNavigation::new()),
        Box::new(StubPerception::new()),
    );

    // ── Virtual battery device (Connectable, self-cycling). ──
    process.device_manager().add_connectable(
        Box::new(VirtualBattery::new("bms_main", 0.9, 0.001)),
        DeviceTaskConfig {
            device_id: "bms_main".into(),
            cycle_interval_ms: 20,
            reconnect: ReconnectConfig::default(),
            auto_connect: true,
        },
    );

    // ── Virtual lift attachment (Direct-Control sub-runtime). ──
    process.attach_attachment_runtime(
        AttachmentRuntime::lift("fork-1", VirtualLift::new("lift-1", 5.0, 0.2)),
        Box::new(PermissiveInterlock),
        AttachmentRuntimeConfig {
            attachment_id: "fork-1".into(),
            cycle_interval_ms: 5,
        },
    );

    // ── Recording (MemorySink) + Maintenance (real in-memory SQLite). ──
    let sink = Arc::new(MemorySink::new());
    process.attach_recording(
        Box::new(SharedSink(sink.clone())),
        RecordingConfig {
            channel_capacity: 64,
            batch_size: 8,
            flush_interval_ms: 5,
        },
    );
    let store = SqliteStore::open_in_memory().unwrap();
    process.attach_maintenance(
        Box::new(store.clone()),
        MaintenanceConfig {
            channel_capacity: 64,
            batch_size: 8,
            flush_interval_ms: 5,
        },
    );

    // ── Initialize and raise the lift. ──
    process
        .send_command(ControlCommand::Initialize)
        .await
        .unwrap();
    assert_eq!(process.attachment_handles().len(), 1);
    process.attachment_handles()[0]
        .send(AttachmentCommand::Action(AttachmentAction::LiftUp))
        .unwrap();

    // ── Push some telemetry + a maintenance snapshot (sampler stand-ins). ──
    let recording = process.recording().expect("recording attached");
    for (i, x) in [0.0_f64, 0.5, 1.0, 1.5, 2.0].into_iter().enumerate() {
        let ok = recording.submit(
            RecordPoint::new("pose")
                .tag("robot", "amr-01")
                .field("x", x)
                .at_ms(1_000 + i as u64),
        );
        assert!(ok, "recording channel should accept the point");
    }
    assert!(
        process
            .maintenance()
            .expect("maintenance attached")
            .submit(MaintenanceRecord::new("lift-1", 1.5, 3, 0, 2_000))
    );

    // Let the lift reach its top and the tasks flush at least once.
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(
        process.attachment_handles()[0].mode(),
        RuntimeMode::Holding,
        "virtual lift should reach Holding after LiftUp",
    );

    // ── Graceful shutdown — drains recording, flushes maintenance, and
    //    leaves the brake engaged as a safe rest. ──
    process.shutdown().await.unwrap();

    // Recording captured the pushed samples.
    assert!(
        sink.len() >= 5,
        "recording sink should have captured the pushed points, got {}",
        sink.len(),
    );
    assert!(sink.points().iter().all(|p| p.measurement == "pose"));

    // Maintenance persisted to the real SQLite store.
    assert_eq!(store.count().unwrap(), 1);
    let record = store
        .get("lift-1")
        .unwrap()
        .expect("maintenance row present");
    assert_eq!(record.cycle_count, 3);
    assert_eq!(record.timestamp_ms, 2_000);

    // Safety brake left engaged on shutdown (TASK-103S safe rest).
    assert_eq!(
        brake.desired_state(BrakeId::Parking),
        Some(RequestableBrakeState::Engaged),
        "safety loop should engage the brake on shutdown",
    );
}
