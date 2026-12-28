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

    // Route graph — the milk-run loop plus its combs and two rack docks, every
    // corridor two-way: 18 corridors = 36 one-way links (ADR-072).
    assert_eq!(model.navigation.route_nodes.len(), 18);
    assert_eq!(model.navigation.route_links.len(), 36);
    let graph = model.route_graph().expect("graph built at load");
    assert_eq!(graph.node_count(), 18);

    // Zones: two work, one route, one charge, one restricted.
    assert_eq!(model.semantic.zones.len(), 5);

    // Charge stations the runner registers, joined to the overlay by id, and the
    // two warehouse racks.
    assert_eq!(model.semantic.equipments.len(), 5);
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
            .ports_on_node("N-RACK-N")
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

/// Every rack port is worked from inside a dock (ADR-094): its contact node is
/// marked dock and no-rotation and is a dead end off the ring, entered and left
/// by one precise link each. The promotion gate asks the same of the seeded
/// demo solution, so a demo that drifts from it fails here first.
#[test]
fn demo_world_rack_ports_stand_in_docks() {
    use probe_world::node_constraint::{DOCK, NO_ROTATION};

    let model = demo_world();
    let nav = &model.navigation;
    let racked: Vec<_> = model
        .semantic
        .ports
        .iter()
        .filter(|p| p.equip_id.is_some())
        .collect();
    assert_eq!(racked.len(), 3);
    for port in racked {
        let contact = nav
            .route_nodes
            .iter()
            .find(|n| n.id == port.node_id)
            .expect("contact node exists");
        for mark in [DOCK, NO_ROTATION] {
            assert!(
                contact.constraints.iter().any(|c| c == mark),
                "{} lacks {mark}",
                contact.id
            );
        }
        let ins: Vec<_> = nav
            .route_links
            .iter()
            .filter(|l| l.to == contact.id)
            .collect();
        let outs: Vec<_> = nav
            .route_links
            .iter()
            .filter(|l| l.from == contact.id)
            .collect();
        assert_eq!(
            (ins.len(), outs.len()),
            (1, 1),
            "{} is a dead end",
            contact.id
        );
        assert_eq!(ins[0].from, outs[0].to, "one entry node for {}", contact.id);
        for link in [ins[0], outs[0]] {
            assert!(
                link.drive.is_some_and(|d| d.precise),
                "{} is precise",
                link.id
            );
        }
        assert!(port.contact_offset.is_some(), "{} has its offset", port.id);
    }
}

/// The demo racks trade no signals with the robot (ADR-085): every rack port
/// runs a protocol over no medium that the world carries, so no robot needs a
/// PIO module to work them, and its digest is its body's, as promotion writes it.
#[test]
fn demo_world_rack_ports_run_a_protocol_over_no_medium() {
    let model = demo_world();
    for protocol in &model.protocols {
        assert_eq!(
            protocol.digest,
            probe_world::protocol::digest(&protocol.body),
            "{}",
            protocol.id
        );
    }
    let racked: Vec<_> = model
        .semantic
        .ports
        .iter()
        .filter(|p| p.equip_id.is_some())
        .collect();
    assert_eq!(racked.len(), 3);
    for port in racked {
        let dc = port
            .direct_comm
            .as_ref()
            .expect("a rack port runs a protocol");
        let protocol = model
            .protocol(&dc.protocol_id)
            .expect("the world carries it");
        assert_eq!(protocol.medium, "NONE", "{}", port.id);
        assert!(port.comm_id.is_none(), "{} has no address", port.id);
    }
}
