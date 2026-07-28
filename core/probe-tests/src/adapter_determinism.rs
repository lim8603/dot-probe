//! Integration: Determinism verification for adapter + robot layers.
//!
//! Same seed + same dispatch/tick sequence → identical event stream.

use probe_fleet_interface::FleetInterfacePort;
use probe_fleet_interface::state::RobotTaskEvent;
use probe_fleet_interface::types::{Capabilities, TaskSpec, capability};
use probe_fleet_interface_stub::{StubAdapter, StubAdapterConfig};
use probe_robot::{RobotRuntime, RobotRuntimeConfig, Waypoint};
use uuid::Uuid;

/// Same seed produces identical `StubAdapter` event stream.
#[test]
fn stub_adapter_same_seed_identical_events() {
    let run = |seed: u64| -> Vec<String> {
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION);
        let config = StubAdapterConfig::new(Uuid::nil(), caps, seed);
        let mut adapter = StubAdapter::new(config);
        let event_rx = adapter.take_event_rx();
        let _state_rx = adapter.take_state_rx();

        let task = TaskSpec::new(Uuid::nil(), "navigate")
            .with_param("target_x", serde_json::json!(3.0))
            .with_param("target_y", serde_json::json!(4.0));
        adapter.dispatch(&task).unwrap();

        let mut events = Vec::new();
        for _ in 0..60 {
            adapter.tick(100);
            while let Ok(e) = event_rx.try_recv() {
                events.push(format!("{e:?}"));
            }
        }
        events
    };

    let a = run(42);
    let b = run(42);
    assert_eq!(a, b, "same seed must produce identical event stream");
}

/// Same seed reproduces identical work-task completion timing;
/// at least one of several different seeds produces a different result.
#[test]
fn stub_adapter_work_timing_seed_sensitivity() {
    let run = |seed: u64| -> u64 {
        let mut caps = Capabilities::new();
        caps.add(capability::DOCKING);
        let config = StubAdapterConfig::new(Uuid::nil(), caps, seed);
        let mut adapter = StubAdapter::new(config);
        let event_rx = adapter.take_event_rx();
        let _state_rx = adapter.take_state_rx();

        let task = TaskSpec::new(Uuid::nil(), "dock");
        adapter.dispatch(&task).unwrap();

        for i in 0..100 {
            adapter.tick(100);
            while let Ok(e) = event_rx.try_recv() {
                if matches!(e, RobotTaskEvent::TaskCompleted { .. }) {
                    return i + 1;
                }
            }
        }
        100
    };

    // Same seed → same timing (deterministic)
    let a1 = run(42);
    let a2 = run(42);
    assert_eq!(a1, a2, "same seed must produce identical work timing");

    // At least one of several seeds should differ (RNG jitter: 3000 + rng(1000) ms)
    let seeds = [1, 7, 42, 99, 123, 9999];
    let timings: Vec<u64> = seeds.iter().map(|&s| run(s)).collect();
    let all_same = timings.windows(2).all(|w| w[0] == w[1]);
    assert!(
        !all_same,
        "different seeds should produce at least one different timing: {timings:?}"
    );
}

/// `RobotRuntime` produces identical trajectories for same input.
#[test]
fn runtime_deterministic_navigation() {
    let run = || -> Vec<(f64, f64)> {
        let config =
            RobotRuntimeConfig::new(Uuid::nil(), Capabilities::new()).with_position(0.0, 0.0, 0.0);
        let mut rt = RobotRuntime::new(config);
        rt.initialize().unwrap();

        let task = TaskSpec::new(Uuid::nil(), "navigate");
        rt.start_navigation(
            &task,
            vec![Waypoint::new(2.0, 0.0), Waypoint::new(2.0, 2.0)],
        )
        .unwrap();

        let mut positions = Vec::new();
        for _ in 0..50 {
            rt.tick(100);
            positions.push((rt.x(), rt.y()));
        }
        positions
    };

    let a = run();
    let b = run();
    assert_eq!(
        a, b,
        "same input must produce identical multi-waypoint trajectory"
    );
}

/// Verify `StubAdapter` position matches after identical tick sequences.
// RATIONALE: bit-exact sentinel — determinism test. Two runs with seed=42
// must produce byte-identical (x, y, battery) triples. Using tolerance
// comparison here would hide determinism regressions. The whole point is
// strict equality: any drift, no matter how small, is a bug.
#[allow(clippy::float_cmp)]
#[test]
fn stub_adapter_position_determinism() {
    let run = |seed: u64| -> (f64, f64, f64) {
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION);
        let config = StubAdapterConfig::new(Uuid::nil(), caps, seed);
        let mut adapter = StubAdapter::new(config);
        let _event_rx = adapter.take_event_rx();
        let _state_rx = adapter.take_state_rx();

        let task = TaskSpec::new(Uuid::nil(), "navigate")
            .with_param("target_x", serde_json::json!(5.0))
            .with_param("target_y", serde_json::json!(5.0));
        adapter.dispatch(&task).unwrap();

        for _ in 0..15 {
            adapter.tick(100);
        }
        (adapter.x(), adapter.y(), adapter.battery())
    };

    let (x1, y1, b1) = run(42);
    let (x2, y2, b2) = run(42);
    assert_eq!(x1, x2);
    assert_eq!(y1, y2);
    assert_eq!(b1, b2);
}
