//! Pins the checked-in demo world IR to its parser.
//!
//! `deploy/examples/demo-world.ir.json` is read by both the E2E seed (overlay and
//! world pack of the demo solution) and the fleet runner (`WORLD_IR_PATH`: route
//! graph, traffic zones, charge stations), so the two must agree on it. If a
//! `probe_world` schema change silently drops a layer, this is where it surfaces.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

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

    // Route graph — the milk-run loop plus its combs, every corridor two-way:
    // 16 corridors = 32 one-way links (ADR-072).
    assert_eq!(model.navigation.route_nodes.len(), 16);
    assert_eq!(model.navigation.route_links.len(), 32);
    let graph = model.route_graph().expect("graph built at load");
    assert_eq!(graph.node_count(), 16);

    // Zones: two work, one route, one charge, one restricted.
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

    // A charge dock → warehouse trip must follow the corridors, not fly
    // straight, so the shortest path has several hops. Routes come from the
    // route graph.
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

/// Two levels of a rack share one contact node. Orders name ports as
/// destinations while routing still runs on nodes, so if this mapping breaks the
/// demo's orders come back `DestinationUnavailable`.
#[test]
fn demo_world_ports_name_contact_nodes_that_exist() {
    let model = demo_world();

    assert_eq!(model.semantic.ports.len(), 4);
    assert_eq!(
        model
            .ports_on_node("N-WH-N")
            .iter()
            .map(|p| p.id.as_str())
            .collect::<Vec<_>>(),
        ["P-WH-N-1F", "P-WH-N-2F"],
        "both levels on one node, lowest first"
    );

    // Every port's contact node exists in the graph. `from_json` already
    // validates this; the check here keeps the demo from passing silently if that
    // validation is ever switched off.
    let graph = model.route_graph().expect("graph built at load");
    for port in &model.semantic.ports {
        assert!(
            graph.get_node(&port.node_id).is_some(),
            "port {} names node {} which the graph does not have",
            port.id,
            port.node_id
        );
    }
}
