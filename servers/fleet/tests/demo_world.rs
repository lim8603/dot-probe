//! Pin test for the checked-in demo world IR (B11, #117 rule: a checked-in
//! asset and its parser are fixed to each other by a test).
//!
//! `deploy/examples/demo-world.ir.json` has two consumers that must agree on
//! it: the E2E seed (overlay + world pack of the live demo solution) and this
//! server's runner (`WORLD_IR_PATH` — route graph, traffic zones, charge
//! stations). If a `probe_world` schema change silently drops a layer the way
//! the DXF crate dropped `$INSUNITS`, this is where it surfaces.

use probe_world::{WorldModel, equipment_type};

fn demo_world() -> WorldModel {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../deploy/examples/demo-world.ir.json"
    );
    let json = std::fs::read_to_string(path).expect("demo-world.ir.json is checked in");
    WorldModel::from_json(&json).expect("demo world IR parses as a valid WorldModel")
}

#[test]
fn demo_world_carries_every_layer_the_runner_consumes() {
    let model = demo_world();

    // Route graph — the milk-run loop plus its combs.
    assert_eq!(model.navigation.route_nodes.len(), 16);
    assert_eq!(model.navigation.route_links.len(), 16);
    let graph = model.route_graph().expect("graph built at load");
    assert_eq!(graph.node_count(), 16);

    // Zones — 작업 2 · 통로 1 · 충전 1 · 제한 1.
    assert_eq!(model.semantic.zones.len(), 5);

    // Charge stations the runner registers, joined to the overlay by id.
    let chargers: Vec<&str> = model
        .semantic
        .equipments
        .iter()
        .filter(|e| {
            e.equipment_type
                .eq_ignore_ascii_case(equipment_type::CHARGER)
        })
        .map(|e| e.id.as_str())
        .collect();
    assert_eq!(chargers, ["EQ-CH1", "EQ-CH2", "EQ-CH3"]);
}

#[test]
fn demo_world_routes_bend_through_the_loop() {
    let model = demo_world();

    // A charge dock → warehouse trip must traverse the corridors, not fly
    // straight: the shortest path bends through the south corridor, the door
    // and the warehouse aisle. This is the property the whole B11 slice hangs
    // on (경로는 라우트 그래프에서 나온다).
    let path = model
        .shortest_path("N-CH3", "N-WH-N")
        .expect("dock and warehouse are connected");
    assert!(
        path.node_ids.len() >= 5,
        "expected a multi-hop route, got {:?}",
        path.node_ids
    );
    assert_eq!(path.node_ids.first().map(String::as_str), Some("N-CH3"));
    assert_eq!(path.node_ids.last().map(String::as_str), Some("N-WH-N"));

    // The loop is a real cycle: both doors reach the warehouse aisle, so the
    // two ends of the ring connect in either direction.
    assert!(model.shortest_path("N-DOOR-S", "N-WH-N").is_ok());
    assert!(model.shortest_path("N-DOOR-N", "N-WH-S").is_ok());
}
