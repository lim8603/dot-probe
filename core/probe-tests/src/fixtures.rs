//! The one world pack the cross-crate suites share.

use probe_world::{WorldPack, WorldPackManifest};

pub(crate) fn sample_world_pack() -> WorldPack {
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

/// A route graph of four nodes: a dock, a centre, a charger and an exit. Links
/// are one-way, so a two-way connection is a pair (`L1` and `L1~r`).
pub(crate) fn sample_ir_json() -> &'static str {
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
                {"id":"dock-1","node_id":"N-dock"}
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
                {"id":"L1","from":"N-dock","to":"N-center"},
                {"id":"L1~r","from":"N-center","to":"N-dock"},
                {"id":"L2","from":"N-center","to":"N-charger"},
                {"id":"L2~r","from":"N-charger","to":"N-center"},
                {"id":"L3","from":"N-center","to":"N-exit"},
                {"id":"L3~r","from":"N-exit","to":"N-center"},
                {"id":"L4","from":"N-dock","to":"N-exit"}
            ]
        }
    }"#
}
