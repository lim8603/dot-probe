//! Integration: `StubAdapter` + `RobotRuntime` cross-crate scenarios.

use probe_fleet_interface::FleetInterfacePort;
use probe_fleet_interface::state::{RobotFaultState, RobotRunState, RobotTaskEvent};
use probe_fleet_interface::types::{AdapterAck, Capabilities, Interrupt, TaskSpec, capability};
use probe_fleet_interface_stub::{StubAdapter, StubAdapterConfig};
use probe_robot::{RobotRuntime, RobotRuntimeConfig, RuntimeEvent, Waypoint};
use uuid::Uuid;

fn make_adapter() -> StubAdapter {
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION).add(capability::DOCKING);
    let config = StubAdapterConfig::new(Uuid::new_v4(), caps, 42);
    StubAdapter::new(config)
}

fn make_runtime() -> RobotRuntime {
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION).add(capability::DOCKING);
    let config = RobotRuntimeConfig::new(Uuid::new_v4(), caps);
    let mut rt = RobotRuntime::new(config);
    rt.initialize().unwrap();
    rt
}

/// `StubAdapter` dispatch → tick → `TaskCompleted` event received.
#[test]
fn stub_adapter_full_dispatch_cycle() {
    let mut adapter = make_adapter();
    let event_rx = adapter.take_event_rx();
    let _state_rx = adapter.take_state_rx();

    let task = TaskSpec::new(Uuid::new_v4(), "navigate")
        .with_param("target_x", serde_json::json!(1.0))
        .with_param("target_y", serde_json::json!(0.0));

    let ack = adapter.dispatch(&task).unwrap();
    assert_eq!(ack, AdapterAck::Accepted);

    // Tick until completed (1m at 1.5m/s ≈ 667ms)
    let mut completed = false;
    for _ in 0..20 {
        adapter.tick(100);
        while let Ok(e) = event_rx.try_recv() {
            if matches!(e, RobotTaskEvent::TaskCompleted { .. }) {
                completed = true;
            }
        }
        if completed {
            break;
        }
    }
    assert!(completed, "task should complete via StubAdapter");
    assert_eq!(adapter.run_state(), RobotRunState::Idle);
}

/// `StubAdapter` dispatch → pause → resume → complete cycle.
// RATIONALE: bit-exact sentinel — paused-state snapshot comparison
// (`adapter.x() == x_moving` where x_moving was captured before pause).
// The pause contract guarantees byte-for-byte position freeze, so strict
// equality is the precise invariant under test.
#[allow(clippy::float_cmp)]
#[test]
fn stub_adapter_pause_resume_cycle() {
    let mut adapter = make_adapter();
    let _event_rx = adapter.take_event_rx();
    let _state_rx = adapter.take_state_rx();

    let task = TaskSpec::new(Uuid::new_v4(), "navigate")
        .with_param("target_x", serde_json::json!(100.0))
        .with_param("target_y", serde_json::json!(0.0));
    adapter.dispatch(&task).unwrap();
    adapter.tick(200);
    let x_moving = adapter.x();
    assert!(x_moving > 0.0);

    // Pause
    adapter.interrupt(&Interrupt::Pause).unwrap();
    adapter.tick(200);
    assert_eq!(adapter.x(), x_moving, "should not move while paused");

    // Resume
    adapter.interrupt(&Interrupt::Resume).unwrap();
    adapter.tick(200);
    assert!(adapter.x() > x_moving, "should move after resume");
}

/// `EmergencyStop` consistency between `StubAdapter` and `RobotRuntime`.
#[test]
fn emergency_stop_adapter_and_runtime_consistency() {
    // StubAdapter side
    let mut adapter = make_adapter();
    let event_rx = adapter.take_event_rx();
    let _state_rx = adapter.take_state_rx();

    let task = TaskSpec::new(Uuid::new_v4(), "navigate")
        .with_param("target_x", serde_json::json!(50.0))
        .with_param("target_y", serde_json::json!(0.0));
    adapter.dispatch(&task).unwrap();
    adapter.tick(100);
    adapter.interrupt(&Interrupt::EmergencyStop).unwrap();

    assert_eq!(adapter.fault(), RobotFaultState::EmergencyStop);

    // Should have TaskFailed event
    let mut has_failed = false;
    while let Ok(e) = event_rx.try_recv() {
        if matches!(e, RobotTaskEvent::TaskFailed { .. }) {
            has_failed = true;
        }
    }
    assert!(has_failed);

    // RobotRuntime side — same scenario
    let mut rt = make_runtime();
    let task2 = TaskSpec::new(Uuid::new_v4(), "navigate");
    rt.start_navigation(&task2, vec![Waypoint::new(50.0, 0.0)])
        .unwrap();
    rt.tick(100);
    rt.emergency_stop();

    assert_eq!(rt.fault(), probe_robot::RobotFaultState::EmergencyStop);
    assert!(rt.current_velocity().is_stopped());
}

/// `RobotRuntime` navigation completes and produces `NavigationCompleted` event.
#[test]
fn runtime_navigation_completion_event() {
    let mut rt = make_runtime();
    let task = TaskSpec::new(Uuid::new_v4(), "navigate");
    let task_id = task.task_id;
    rt.start_navigation(&task, vec![Waypoint::new(0.3, 0.0)])
        .unwrap();

    // Two seconds of start warning, then a robot that slows down to stand at the
    // waypoint's arrival distance.
    let mut completed = false;
    for _ in 0..50 {
        let events = rt.tick(100);
        for e in &events {
            if matches!(e, RuntimeEvent::NavigationCompleted { task_id: tid } if *tid == task_id) {
                completed = true;
            }
        }
        if completed {
            break;
        }
    }
    assert!(completed, "runtime should fire NavigationCompleted");
    assert_eq!(rt.run_state(), probe_robot::RobotRunState::Idle);
}

/// Both adapter and runtime reject dispatch when busy.
#[test]
fn reject_dispatch_when_busy() {
    // Adapter
    let mut adapter = make_adapter();
    let _event_rx = adapter.take_event_rx();
    let _state_rx = adapter.take_state_rx();

    let t1 = TaskSpec::new(Uuid::new_v4(), "navigate")
        .with_param("target_x", serde_json::json!(10.0))
        .with_param("target_y", serde_json::json!(0.0));
    adapter.dispatch(&t1).unwrap();
    let t2 = TaskSpec::new(Uuid::new_v4(), "navigate");
    let ack = adapter.dispatch(&t2).unwrap();
    assert!(!ack.is_accepted());

    // Runtime
    let mut rt = make_runtime();
    let task1 = TaskSpec::new(Uuid::new_v4(), "navigate");
    rt.start_navigation(&task1, vec![Waypoint::new(10.0, 0.0)])
        .unwrap();
    let task2 = TaskSpec::new(Uuid::new_v4(), "navigate");
    assert!(
        rt.start_navigation(&task2, vec![Waypoint::new(20.0, 0.0)])
            .is_err()
    );
}
