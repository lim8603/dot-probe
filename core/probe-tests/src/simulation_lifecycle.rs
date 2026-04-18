//! Integration: Full simulation lifecycle — World + Clock + Events + `RunBundle`.

use probe_clock::{DeterminismLevel, SeededRng, SimClock};
use probe_event::{
    DeterminismInputSet, EventEnvelope, EventLog, KpiReport, ProbeEvent, RunBundle, SimTime,
};
use probe_world::{WorldPack, WorldPackManifest};

fn sample_world_pack() -> WorldPack {
    WorldPack {
        manifest: WorldPackManifest {
            version: "1.0".into(),
            layout_id: "sim-test".into(),
            created_at: "2026-04-04T00:00:00Z".into(),
            description: None,
        },
        world_ir_json: r#"{
            "geometry": {
                "structures": [],
                "obstacles": [],
                "walkable_areas": [{"id":"wa","polygon":{"vertices":[[0,0],[100,0],[100,100],[0,100]]}}]
            },
            "semantic": {
                "zones": [{"id":"zone-a","polygon":{"vertices":[[0,0],[50,0],[50,50],[0,50]]},"tags":["Semantic"]}],
                "equipments": [],
                "anchors": []
            },
            "operational": {"state_variables":{},"initial_state":{},"reservations":[]},
            "navigation": {
                "route_nodes": [
                    {"id":"N1","position":{"x":10,"y":10,"theta":0},"constraints":[]},
                    {"id":"N2","position":{"x":90,"y":90,"theta":0},"constraints":[]}
                ],
                "route_links": [
                    {"id":"L1","from":"N1","to":"N2","direction":"Bidirectional"}
                ]
            }
        }"#.into(),
        meta_mapping_json: None,
    }
}

/// Simulate a minimal mission: start → robot moves → complete.
fn run_simulation(seed: u64) -> (EventLog, u64) {
    let pack = sample_world_pack();
    let world = pack.load_world_model().unwrap();
    let world_hash = pack.compute_hash();

    let mut clock = SimClock::new(DeterminismLevel::FullyDeterministic, 100);
    let mut rng = SeededRng::new(seed);
    let mut log = EventLog::new();

    // 1. SimulationStarted.
    clock.tick().unwrap();
    log.append(ProbeEvent::SimulationStarted {
        envelope: EventEnvelope::new(SimTime::from_ms(clock.sim_time_ms()), "sim"),
        solution_id: "sol-test".into(),
        seed,
        determinism_level: 0,
        fidelity: 1,
    })
    .unwrap();

    // 2. MissionStarted.
    clock.tick().unwrap();
    log.append(ProbeEvent::MissionStarted {
        envelope: EventEnvelope::new(SimTime::from_ms(clock.sim_time_ms()), "orchestrator"),
        mission_id: "M-001".into(),
    })
    .unwrap();

    // 3. TaskStarted.
    clock.tick().unwrap();
    log.append(ProbeEvent::TaskStarted {
        envelope: EventEnvelope::new(SimTime::from_ms(clock.sim_time_ms()), "orchestrator"),
        task_id: "T-001".into(),
        robot_id: "R-01".into(),
    })
    .unwrap();

    // 4. Robot moves — emit RobotStateUpdated at each tick.
    let path = world.shortest_path("N1", "N2").unwrap();
    let move_ticks = rng.next_u32_below(5) + 3; // 3~7 ticks
    for _ in 0..move_ticks {
        clock.tick().unwrap();
        log.append(ProbeEvent::RobotStateUpdated {
            envelope: EventEnvelope::new(SimTime::from_ms(clock.sim_time_ms()), "adapter"),
            robot_id: "R-01".into(),
            state: serde_json::json!({
                "path_cost": path.total_cost,
                "moving": true,
            }),
        })
        .unwrap();
    }

    // 5. TaskCompleted.
    clock.tick().unwrap();
    log.append(ProbeEvent::TaskCompleted {
        envelope: EventEnvelope::new(SimTime::from_ms(clock.sim_time_ms()), "orchestrator"),
        task_id: "T-001".into(),
        robot_id: "R-01".into(),
    })
    .unwrap();

    // 6. MissionCompleted.
    clock.tick().unwrap();
    log.append(ProbeEvent::MissionCompleted {
        envelope: EventEnvelope::new(SimTime::from_ms(clock.sim_time_ms()), "orchestrator"),
        mission_id: "M-001".into(),
    })
    .unwrap();

    // 7. SimulationStopped.
    clock.tick().unwrap();
    log.append(ProbeEvent::SimulationStopped {
        envelope: EventEnvelope::new(SimTime::from_ms(clock.sim_time_ms()), "sim"),
        solution_id: "sol-test".into(),
        reason: "mission_complete".into(),
    })
    .unwrap();

    let _ = world_hash; // Used for RunBundle below.
    (log, clock.sim_time_ms())
}

#[test]
fn full_simulation_lifecycle() {
    let (log, final_time) = run_simulation(42);

    // Verify event sequence.
    let events = log.events();
    assert!(events.len() >= 7); // At minimum 7 structural events + robot moves.

    // First event is SimulationStarted.
    assert!(matches!(events[0], ProbeEvent::SimulationStarted { .. }));
    // Last event is SimulationStopped.
    assert!(matches!(
        events[events.len() - 1],
        ProbeEvent::SimulationStopped { .. }
    ));

    // Time is monotonically increasing.
    for pair in events.windows(2) {
        assert!(pair[1].sim_time() >= pair[0].sim_time());
    }

    // Final clock time matches last event.
    assert_eq!(log.last_sim_time().as_ms(), final_time);
}

#[test]
fn run_bundle_from_simulation() {
    let (log, duration) = run_simulation(42);
    let pack = sample_world_pack();

    let bundle = RunBundle::new(
        "sol-test",
        DeterminismInputSet {
            seed: 42,
            world_pack_hash: pack.compute_hash().0,
            mission_spec: "{}".into(),
            plugin_set: vec!["greedy".into()],
            instruction_pack_set: vec![],
            determinism_level: 0,
            fidelity_level: 1,
            external_inputs: vec![],
        },
        KpiReport {
            #[allow(clippy::cast_precision_loss)] // Sim duration in ms fits f64 mantissa.
            makespan_seconds: duration as f64 / 1000.0,
            utilization_percent: 85.0,
            autonomy_percent: 100.0,
        },
        log.len() as u64,
        duration,
    );

    // Verify bundle structure.
    assert!(!bundle.id.is_empty());
    assert_eq!(bundle.solution_id, "sol-test");
    assert_eq!(bundle.inputs.seed, 42);
    assert_eq!(bundle.event_count, log.len() as u64);
    assert_eq!(bundle.duration_ms, duration);

    // Serde roundtrip.
    let json = serde_json::to_string(&bundle).unwrap();
    let parsed: RunBundle = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed.inputs.world_pack_hash, pack.compute_hash().0);
}

#[test]
fn event_log_serialization_after_simulation() {
    let (log, _) = run_simulation(42);

    let json = log.to_json().unwrap();
    let restored = EventLog::from_json(&json).unwrap();

    assert_eq!(restored.len(), log.len());
    assert_eq!(restored.last_sim_time(), log.last_sim_time());

    // Verify type distribution.
    let missions = restored.events_by_type("MissionStarted");
    assert_eq!(missions.len(), 1);
    let tasks = restored.events_by_type("TaskStarted");
    assert_eq!(tasks.len(), 1);
}
