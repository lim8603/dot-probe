//! Turns a world model into what the fleet installs: one path for the boot world
//! read from `WORLD_IR_PATH` and a world delivered by `InitFleet` (ADR-039
//! Amendment 4), so the two cannot drift.

use probe_charger::StubCharger;
use probe_router_astar::AstarRouter;
use probe_world::{RouteGraph, WorldModel, equipment_type};

use crate::fleet_core::WorldParts;
use crate::runtime::WorldInstall;

/// Rated power of a stub charge station, W.
pub const STUB_CHARGER_POWER_W: f64 = 7_400.0;

/// The map a boot world is drawn on. A world IR file names no map, unlike a
/// world pack, whose manifest carries the background's map id.
pub const BOOT_WORLD_MAP: &str = "boot";

/// Everything `model` brings: its topology drawn on `map`, an A* planner on its
/// graph, and a stub charge station per `charger` equipment.
///
/// Chargers take the equipment's id, so the fanout's `ChargerLive.charger_id`
/// joins the console's equipment markers without a mapping table. Master data
/// writes `Charger` and the world constant is `charger`, hence the
/// case-insensitive match.
#[must_use]
pub fn world_install(model: &WorldModel, hash: Option<String>, map: &str) -> WorldInstall {
    let graph = model
        .route_graph()
        .cloned()
        .unwrap_or_else(RouteGraph::default);
    let chargers = model
        .semantic
        .equipments
        .iter()
        .filter(|eq| {
            eq.equipment_type
                .eq_ignore_ascii_case(equipment_type::CHARGER)
        })
        .map(|eq| {
            Box::new(StubCharger::new(
                eq.id.as_str(),
                (eq.pose.x, eq.pose.y),
                STUB_CHARGER_POWER_W,
            )) as Box<dyn probe_charger::ChargerPort>
        })
        .collect();
    WorldInstall {
        hash,
        parts: WorldParts {
            planner: Box::new(AstarRouter::new(graph.clone())),
            graph,
            zones: model.semantic.zones.clone(),
            ports: model.semantic.ports.clone(),
            equipments: model.semantic.equipments.clone(),
            protocols: model.protocols.clone(),
            map: map.to_owned(),
            chargers,
        },
    }
}
