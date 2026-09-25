//! Integration: Determinism verification — same seed → same result.
//!
//! This is the **core promise** of Probe: given the same
//! `DeterminismInputSet`, the system produces the identical `EventLog`.

use probe_clock::{DeterminismLevel, SeededRng, SimClock};
use probe_event::{EventEnvelope, EventLog, ProbeEvent, SimTime};
use probe_world::{WorldPack, WorldPackManifest};

fn test_world_pack() -> WorldPack {
    WorldPack {
        manifest: WorldPackManifest {
            version: "1.0".into(),
            layout_id: "det-test".into(),
            created_at: "2026-04-04T00:00:00Z".into(),
            description: None,
        },
        world_ir_json: r#"{
            "geometry": {"structures":[],"obstacles":[],"walkable_areas":[]},
            "semantic": {"zones":[],"equipments":[],"ports":[]},
            "operational": {"state_variables":{},"initial_state":{},"reservations":[]},
            "navigation": {
                "route_nodes": [
                    {"id":"A","position":{"x":0,"y":0,"theta":0},"constraints":[]},
                    {"id":"B","position":{"x":10,"y":0,"theta":0},"constraints":[]},
                    {"id":"C","position":{"x":10,"y":10,"theta":0},"constraints":[]}
                ],
                "route_links": [
                    {"id":"L1","from":"A","to":"B","direction":"Bidirectional"},
                    {"id":"L2","from":"B","to":"C","direction":"Bidirectional"}
                ]
            }
        }"#
        .into(),
        meta_mapping_json: None,
    }
}

/// Run a deterministic simulation that uses RNG for robot behavior.
fn deterministic_run(seed: u64) -> String {
    let pack = test_world_pack();
    let world = pack.load_world_model().unwrap();

    let mut clock = SimClock::new(DeterminismLevel::FullyDeterministic, 50);
    let mut rng = SeededRng::new(seed);
    let mut log = EventLog::new();

    // Start simulation.
    clock.tick().unwrap();
    log.append(ProbeEvent::SimulationStarted {
        envelope: EventEnvelope::new(SimTime::from_ms(clock.sim_time_ms()), "sim"),
        solution_id: "det-test".into(),
        seed,
        determinism_level: 0,
        fidelity: 0,
    })
    .unwrap();

    // Run 20 ticks with RNG-driven behavior.
    for _ in 0..20 {
        clock.tick().unwrap();
        let t = clock.sim_time_ms();

        // RNG decides what event to emit.
        let choice = rng.next_u32_below(3);
        let event = match choice {
            0 => {
                // Path query (deterministic).
                let path = world.shortest_path("A", "C").unwrap();
                ProbeEvent::RobotStateUpdated {
                    envelope: EventEnvelope::new(SimTime::from_ms(t), "adapter"),
                    robot_id: "R-01".into(),
                    state: serde_json::json!({"path_cost": path.total_cost}),
                }
            }
            1 => ProbeEvent::TaskStarted {
                envelope: EventEnvelope::new(SimTime::from_ms(t), "orch"),
                task_id: format!("T-{}", rng.next_u32_below(100)),
                robot_id: "R-01".into(),
            },
            _ => ProbeEvent::WorldStateChanged {
                envelope: EventEnvelope::new(SimTime::from_ms(t), "world"),
                changes: serde_json::json!({"rng_val": rng.next_f64()}),
            },
        };
        log.append(event).unwrap();
    }

    // Stop.
    clock.tick().unwrap();
    log.append(ProbeEvent::SimulationStopped {
        envelope: EventEnvelope::new(SimTime::from_ms(clock.sim_time_ms()), "sim"),
        solution_id: "det-test".into(),
        reason: "done".into(),
    })
    .unwrap();

    log.to_json().unwrap()
}

/// Strip non-deterministic fields (`event_id`) from event log JSON
/// so we can compare the deterministic content.
fn strip_event_ids(json: &str) -> Vec<serde_json::Value> {
    let mut events: Vec<serde_json::Value> = serde_json::from_str(json).unwrap();
    for event in &mut events {
        if let Some(env) = event.get_mut("envelope") {
            env.as_object_mut().unwrap().remove("event_id");
        }
    }
    events
}

#[test]
fn same_seed_produces_identical_event_log() {
    let run_a = deterministic_run(42);
    let run_b = deterministic_run(42);
    let a = strip_event_ids(&run_a);
    let b = strip_event_ids(&run_b);
    assert_eq!(
        a, b,
        "same seed must produce identical event log (ignoring event_id UUIDs)"
    );
}

#[test]
fn different_seed_produces_different_event_log() {
    let run_a = deterministic_run(42);
    let run_b = deterministic_run(99);
    // The start event records the seed itself, so it would differ even if the
    // RNG-driven events did not.
    let rng_driven = |json: &str| -> Vec<serde_json::Value> {
        strip_event_ids(json)
            .into_iter()
            .filter(|e| e["type"] != "SimulationStarted")
            .collect()
    };
    let a = rng_driven(&run_a);
    let b = rng_driven(&run_b);
    assert_eq!(a.len(), 21, "only the start event is excluded");
    assert_ne!(a, b, "different seeds should produce different event logs");
}

#[test]
fn deterministic_run_is_replayable() {
    let json = deterministic_run(42);

    // Replay: deserialize and verify.
    let log = EventLog::from_json(&json).unwrap();
    assert_eq!(log.len(), 22); // 1 start + 20 ticks + 1 stop

    // First event is SimulationStarted.
    assert!(matches!(
        log.events()[0],
        ProbeEvent::SimulationStarted { .. }
    ));
    // Last event is SimulationStopped.
    assert!(matches!(
        log.events()[21],
        ProbeEvent::SimulationStopped { .. }
    ));

    // All events are monotonically ordered.
    for pair in log.events().windows(2) {
        assert!(pair[1].sim_time() >= pair[0].sim_time());
    }
}

#[test]
fn rng_fork_determinism_across_runs() {
    // Simulate plugin-level RNG forking.
    let simulate = |seed: u64| -> Vec<u64> {
        let mut parent = SeededRng::new(seed);
        let mut scheduler = parent.fork();
        let mut planner = parent.fork();
        let mut traffic = parent.fork();

        let mut results = Vec::new();
        for _ in 0..5 {
            results.push(scheduler.next_u64());
            results.push(planner.next_u64());
            results.push(traffic.next_u64());
        }
        results
    };

    let run_a = simulate(42);
    let run_b = simulate(42);
    assert_eq!(run_a, run_b);

    let run_c = simulate(99);
    assert_ne!(run_a, run_c);
}

#[test]
fn world_pack_hash_deterministic() {
    let pack1 = test_world_pack();
    let pack2 = test_world_pack();
    assert_eq!(pack1.compute_hash(), pack2.compute_hash());
}
