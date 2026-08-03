//! Integration: `WorldPack` → `WorldModel` → `RouteGraph` end-to-end.

use probe_world::{WorldModel, WorldPack, WorldPackHash, WorldPackManifest};

fn sample_world_pack() -> WorldPack {
    WorldPack {
        manifest: WorldPackManifest {
            version: "1.0".into(),
            layout_id: "factory-floor-1".into(),
            created_at: "2026-04-04T00:00:00Z".into(),
            description: Some("Integration test layout".into()),
        },
        world_ir_json: sample_ir_json().into(),
        meta_mapping_json: Some(r#"{"cad_ref":"floor1.dwg"}"#.into()),
    }
}

fn sample_ir_json() -> &'static str {
    r#"{
        "geometry": {
            "structures": [
                {"id":"wall-north","polygon":{"vertices":[[0,0],[100,0],[100,1],[0,1]]},"structure_type":"wall"}
            ],
            "obstacles": [
                {"id":"pillar-1","polygon":{"vertices":[[45,45],[55,45],[55,55],[45,55]]},"obstacle_type":"column"}
            ],
            "walkable_areas": [
                {"id":"wa-main","polygon":{"vertices":[[0,0],[100,0],[100,100],[0,100]]}}
            ]
        },
        "semantic": {
            "zones": [
                {"id":"zone-loading","polygon":{"vertices":[[0,0],[30,0],[30,30],[0,30]]},"tags":["work"]},
                {"id":"zone-charging","polygon":{"vertices":[[70,0],[100,0],[100,30],[70,30]]},"tags":["charge","safety"]}
            ],
            "equipments": [
                {"id":"charger-1","equipment_type":"charger","pose":{"x":85,"y":15,"theta":0},"properties":{"power_kw":7.5}},
                {"id":"door-main","equipment_type":"door","pose":{"x":50,"y":0,"theta":1.57},"properties":{}}
            ],
            "ports": [
                {"id":"dock-1","node_id":"N-dock","pose":{"x":10,"y":10,"theta":0}}
            ]
        },
        "operational": {
            "state_variables": {"door_main_open": true},
            "initial_state": {"door_main_open": false},
            "reservations": []
        },
        "navigation": {
            "route_nodes": [
                {"id":"N-dock","position":{"x":10,"y":10,"theta":0},"constraints":[]},
                {"id":"N-center","position":{"x":50,"y":50,"theta":0},"constraints":[]},
                {"id":"N-charger","position":{"x":85,"y":15,"theta":0},"constraints":["charging-only"]},
                {"id":"N-exit","position":{"x":50,"y":0,"theta":0},"constraints":[]}
            ],
            "route_links": [
                {"id":"L1","from":"N-dock","to":"N-center","direction":"Bidirectional"},
                {"id":"L2","from":"N-center","to":"N-charger","direction":"Bidirectional"},
                {"id":"L3","from":"N-center","to":"N-exit","direction":"Bidirectional"},
                {"id":"L4","from":"N-dock","to":"N-exit","direction":"Forward"}
            ]
        }
    }"#
}

#[test]
fn world_pack_to_model_full_pipeline() {
    let pack = sample_world_pack();

    // 1. Compute hash — deterministic.
    let hash = pack.compute_hash();
    assert_eq!(hash.0.len(), 64);

    // 2. Load world model from pack.
    let model = pack.load_world_model().unwrap();

    // 3. Zone queries.
    assert!(model.zone_by_id("zone-loading").is_some());
    assert!(model.zone_by_id("zone-charging").is_some());
    assert!(model.zone_at_point(15.0, 15.0).is_some());

    // 4. Equipment queries.
    assert!(model.equipment_by_id("charger-1").is_some());
    assert_eq!(model.equipments_by_type("charger").len(), 1);
    assert_eq!(model.equipments_by_type("door").len(), 1);

    // 5. Port queries — and the 접점 노드 it routes through.
    assert!(model.port_by_id("dock-1").is_some());
    assert_eq!(model.port_node("dock-1"), Some("N-dock"));

    // 6. Geometry queries.
    assert!(model.is_walkable(50.0, 50.0));
    assert!(model.is_obstacle(50.0, 50.0)); // pillar at center
    assert!(!model.is_obstacle(10.0, 10.0));

    // 7. Route graph built.
    let graph = model.route_graph().unwrap();
    assert_eq!(graph.node_count(), 4);
}

#[test]
fn pathfinding_across_world() {
    let pack = sample_world_pack();
    let model = pack.load_world_model().unwrap();

    // Dock → Charger (via center).
    let path = model.shortest_path("N-dock", "N-charger").unwrap();
    assert_eq!(path.node_ids.first().unwrap(), "N-dock");
    assert_eq!(path.node_ids.last().unwrap(), "N-charger");
    assert!(path.total_cost > 0.0);

    // Dock → Exit (direct forward link is shorter).
    let path_direct = model.shortest_path("N-dock", "N-exit").unwrap();
    let path_via_center = {
        // Cost through center would be longer.
        let a = model
            .shortest_path("N-dock", "N-center")
            .unwrap()
            .total_cost;
        let b = model
            .shortest_path("N-center", "N-exit")
            .unwrap()
            .total_cost;
        a + b
    };
    assert!(path_direct.total_cost <= path_via_center);
}

#[test]
fn world_pack_hash_changes_with_content() {
    let pack1 = sample_world_pack();
    let mut pack2 = sample_world_pack();
    pack2.manifest.version = "2.0".into();

    assert_ne!(pack1.compute_hash(), pack2.compute_hash());
}

#[test]
fn world_model_json_roundtrip() {
    let model = WorldModel::from_json(sample_ir_json()).unwrap();
    let json = serde_json::to_string(&model).unwrap();
    let restored = WorldModel::from_json(&json).unwrap();

    // Verify core structure survived roundtrip.
    assert_eq!(
        restored.route_graph().unwrap().node_count(),
        model.route_graph().unwrap().node_count()
    );
    assert!(restored.zone_by_id("zone-loading").is_some());
    assert!(restored.equipment_by_id("charger-1").is_some());
}

#[test]
fn world_pack_hash_from_bytes_matches_sha256() {
    let data = b"probe integration test data";
    let h1 = WorldPackHash::from_bytes(data);
    let h2 = WorldPackHash::from_bytes(data);
    assert_eq!(h1, h2);
    // Different data → different hash.
    let h3 = WorldPackHash::from_bytes(b"different data");
    assert_ne!(h1, h3);
}

/// The demo world we ship is loaded by the fleet runner at startup, so a broken
/// one fails where nobody is watching — at the operator's next run rather than
/// in CI. It is also the only place ports are exercised end to end today.
#[test]
fn shipped_demo_world_validates_and_carries_ports() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../deploy/examples/demo-world.ir.json"
    );
    let json = std::fs::read_to_string(path).expect("read the shipped demo world");
    let model = WorldModel::from_json(&json).expect("the shipped demo world must validate");

    // 다단 적재 랙 — 두 포트가 한 접점 노드를 공유한다 (Master #132).
    assert_eq!(model.port_node("P-WH-N-1F"), Some("N-WH-N"));
    assert_eq!(model.port_node("P-WH-N-2F"), Some("N-WH-N"));
    assert_eq!(
        model
            .ports_on_node("N-WH-N")
            .iter()
            .map(|p| p.id.as_str())
            .collect::<Vec<_>>(),
        ["P-WH-N-1F", "P-WH-N-2F"],
        "단 순서대로"
    );
}
