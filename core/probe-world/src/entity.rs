use std::collections::BTreeMap;

use probe_math::nurbs::Nurbs;
use serde::{Deserialize, Serialize};

use crate::types::{Polygon, Pose, ZoneTaxonomy};

/// A classified region in the world model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    pub id: String,
    /// Human-readable display name (for UI/maps).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub polygon: Polygon,
    pub tags: Vec<ZoneTaxonomy>,
    /// Reference to rules (e.g. speed limit, access control).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rules_ref: Option<String>,
    /// Reference to work instruction pack.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub work_instruction_ref: Option<String>,
    /// For a [`ZoneTaxonomy::Wait`] zone, the robot models (Solution
    /// `robot_models.id`) that may wait on its nodes; a node's own list comes
    /// first. Empty = every model. See ADR-104.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wait_models: Vec<String>,
    /// Design-time switch (ADR-066, ADR-068): `false` = drawn but not in use;
    /// the zone's rules do not apply, the area stays. Absent on the wire means enabled; the live
    /// override layer (ADR-068) sits on top of this value, never inside it.
    #[serde(default = "enabled_by_default", skip_serializing_if = "is_true")]
    pub enabled: bool,
}

/// A physical device placed in the world (charger, door, elevator, workstation).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Equipment {
    pub id: String,
    /// The registered instance this placement stands for (`equipments.id` of
    /// the Solution master data, ADR-062). Absent on hand-compiled IR files and
    /// on older overlays; the Solution server fills `label`, `equipment_type`
    /// and `properties` from the instance when it is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equipment_id: Option<String>,
    /// Human-readable display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Equipment type. Use well-known constants from [`equipment_type`] module.
    pub equipment_type: String,
    pub pose: Pose,
    /// Free-form properties as JSON value.
    #[serde(default)]
    pub properties: serde_json::Value,
    /// Design-time switch (ADR-066, ADR-068): `false` = drawn but not in use;
    /// the placement is out of service and so are all its ports. Absent on the wire means enabled; the live
    /// override layer (ADR-068) sits on top of this value, never inside it.
    #[serde(default = "enabled_by_default", skip_serializing_if = "is_true")]
    pub enabled: bool,
}

/// A port's protocol reference. See ADR-063.
///
/// One equipment's inbound and outbound ports run **different** protocols, so
/// the reference sits on the port rather than on the equipment, the same place
/// as [`Port::comm_id`], because medium, address and procedure are one axis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DirectComm {
    /// `protocols.id` of the Solution master data.
    pub protocol_id: String,
    /// Stage index → seconds, replacing that stage's timeout from the protocol.
    /// The escape hatch for the equipment-response stage that PLC latency makes
    /// the most frequent failure point; empty = protocol defaults.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub timeout_overrides: BTreeMap<u32, u32>,
    /// Who runs the handshake at this port. Fixed per port because it follows
    /// from the equipment: the same port never runs one way for one robot and
    /// another way for the next. Absent on the wire means [`ProtocolExecutor::Robot`],
    /// so a pack written before this field hashes the same. See ADR-085.
    #[serde(default, skip_serializing_if = "ProtocolExecutor::is_robot")]
    pub executor: ProtocolExecutor,
    /// How many times a failure before the transfer may start over at this port.
    /// It belongs to the port because whether starting over is safe depends on
    /// the equipment. 0 (the default, never written) = never. See ADR-085.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub retries: u8,
    /// How long one pause of the equipment may hold a step up at this port, s.
    /// `None` (never written) = the robot's own limit. See ADR-085.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause_limit_s: Option<u32>,
}

#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference"
)]
const fn is_zero(n: &u8) -> bool {
    *n == 0
}

/// Who runs a port's handshake. See ADR-085.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "lowercase")]
pub enum ProtocolExecutor {
    /// The robot talks to the equipment over its own PIO module and runs the
    /// state machine; the Fleet only hands it the protocol.
    #[default]
    Robot,
    /// The Fleet talks to the equipment, for equipment the robot does not act
    /// on (a speed door).
    Fleet,
}

impl ProtocolExecutor {
    /// Whether this is the default, [`ProtocolExecutor::Robot`].
    #[must_use]
    pub const fn is_robot(&self) -> bool {
        matches!(self, Self::Robot)
    }
}

/// A place the site hands a payload over: a rack level, a conveyor end, a
/// station's load port.
///
/// A port always names its **contact node**: the route node a robot stands on
/// to work it. Without that reference a port names a place the router cannot
/// reach, which is why [`node_id`](Self::node_id) is not optional.
///
/// Several ports share one node. A multi-level rack's first and second levels
/// sit at the same `(x, y)` and differ only in height, and a [`RouteNode`]
/// carries no z, so both name node `100` and [`level`](Self::level) is what
/// tells them apart.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Port {
    pub id: String,
    /// Human-readable display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The route node a robot stands on to work this port.
    pub node_id: String,
    /// Where this port sits in its node's stack, low to high. `None` when the
    /// node carries a single port.
    ///
    /// An ordering, not a height: the z a robot lifts to belongs to the site's
    /// rack, and inventing a number here would be a measurement we never took.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<i32>,
    /// Which way payloads move through this port: `In` receives, `Out`
    /// dispenses, `Both` (default) does either. A port authored before this
    /// field existed round-trips as `Both`.
    ///
    /// The **unit** owns this (ADR-066): it is the same axis as the protocol's
    /// direction, and a layout that could set one without the other would let
    /// the two disagree.
    #[serde(default, skip_serializing_if = "PortDirection::is_both")]
    pub direction: PortDirection,
    /// The equipment placement this port belongs to (an [`Equipment::id`] in the
    /// same overlay), so a job template can name "port N of equipment X"
    /// (ADR-060). `None` is not a gap: it means the port is physical only and no
    /// direct-communication target (ADR-061).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equip_id: Option<String>,
    /// How this port talks to a robot (ADR-063): a **reference** to the
    /// protocol plus per-stage timeout overrides. Absent = physical only, no
    /// direct-communication target. The protocol body lives in Solution master
    /// data and is pinned by version at promotion; it is never copied here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direct_comm: Option<DirectComm>,
    /// The address a robot names this port by over a **wireless (RF)** direct
    /// link. Each port has its own sensor, so IN and OUT of one equipment
    /// differ (ADR-061: the communication ID lives on the port). Meaningful only
    /// when [`direct_comm`](Self::direct_comm)'s protocol medium is RF; an IR link
    /// addresses by line of sight and carries none. `None` on an RF port is a gap
    /// the editor flags, not a value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comm_id: Option<String>,
    /// Where this port sits from its contact node (ADR-094). A fact of the unit
    /// and its dock, so it follows the unit into every layout; absent = never
    /// measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_offset: Option<ContactOffset>,
    /// Workspace polygon around the port (optional).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<Polygon>,
    /// Design-time switch (ADR-066, ADR-068): `false` = drawn but not in use;
    /// nothing is handed over here. Absent on the wire means enabled; the live
    /// override layer (ADR-068) sits on top of this value, never inside it.
    #[serde(default = "enabled_by_default", skip_serializing_if = "is_true")]
    pub enabled: bool,
}

/// Where a port sits from its contact node, in millimetres (ADR-094).
///
/// `x` runs into the dock along the entry link's arrival direction, `y` to its
/// left, and `z` up from the floor at the contact node to the port's load
/// surface: the height a robot lifts to. The levels of a rack share a contact
/// node and differ in `z`. Measured against the dock, not the map, so it holds
/// wherever the unit is placed, and no placement turns it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ContactOffset {
    pub x: i32,
    pub y: i32,
    /// Height of the load surface above the contact node's floor. `0` is the
    /// floor, not "unknown".
    pub z: i32,
}

/// Which way payloads move through a [`Port`] — the side a robot works.
///
/// A port hands a payload to, or takes one from, its interaction target. `In`
/// receives, `Out` dispenses, `Both` does either. `Both` is the default so a
/// port that never declared a side means "either", not "unknown".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PortDirection {
    In,
    Out,
    #[default]
    Both,
}

impl PortDirection {
    /// The wire spelling: what serde writes and what the Solution server stores
    /// on a unit's port. Named rather than derived from `Debug`, which is a
    /// developer convenience and not a contract.
    #[must_use]
    pub const fn as_wire(self) -> &'static str {
        match self {
            PortDirection::In => "In",
            PortDirection::Out => "Out",
            PortDirection::Both => "Both",
        }
    }

    /// `true` for the default `Both` — lets serialization skip the common case.
    #[must_use]
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde skip_serializing_if calls this as fn(&PortDirection)"
    )]
    fn is_both(&self) -> bool {
        matches!(self, PortDirection::Both)
    }
}

/// A node in the route graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteNode {
    pub id: String,
    /// Human-readable display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub position: Pose,
    /// Node constraints as free-form strings (e.g. "charging-only").
    /// Consider using [`node_constraint`] constants for well-known values.
    #[serde(default)]
    pub constraints: Vec<String>,
    /// Whether operators marked this a **service point**: a safe place to send a
    /// robot to sit for a software update or maintenance.
    ///
    /// A **dedicated axis**, not a `constraints` string nor a `Safety` zone: a
    /// constraint says *where a robot may not go* and `Safety` a keep-out, while
    /// this says *where we may deliberately send one to wait*. Default `false`;
    /// omitted from serialization when unset so existing IR round-trips unchanged.
    #[serde(default, skip_serializing_if = "is_false")]
    pub service_point: bool,
    /// The robot models (Solution `robot_models.id`) that may wait here when
    /// this is a wait node. Empty = the list of the wait zone the node stands
    /// in, or every model when that is empty too. See ADR-104.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wait_models: Vec<String>,
    /// Metres from this node within which a robot counts as having reached it.
    /// `None` takes the network's
    /// [`node_arrival_radius`](crate::NavigationLayer::node_arrival_radius). See
    /// ADR-094.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrival_radius: Option<f64>,
    /// Design-time switch (ADR-066, ADR-068): `false` = drawn but not in use;
    /// no robot stops here and routing leaves it out. Absent on the wire means enabled; the live
    /// override layer (ADR-068) sits on top of this value, never inside it.
    #[serde(default = "enabled_by_default", skip_serializing_if = "is_true")]
    pub enabled: bool,
}

impl RouteNode {
    /// Whether the node carries `constraint`, one of [`node_constraint`].
    #[must_use]
    pub fn has_constraint(&self, constraint: &str) -> bool {
        self.constraints.iter().any(|c| c == constraint)
    }

    /// Whether a route may pass through the node on its way elsewhere: not one
    /// kept for charging.
    #[must_use]
    pub fn passable(&self) -> bool {
        !self.has_constraint(node_constraint::CHARGING_ONLY)
    }

    /// Whether a move other than a charge may end here: not a node a robot only
    /// passes, nor one kept for charging.
    #[must_use]
    pub fn ends_moves(&self) -> bool {
        self.passable() && !self.has_constraint(node_constraint::NO_STOP)
    }
}

/// serde helper — skip a `false` bool on serialize (there is no `Default`-based
/// skip for scalars).
#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_false(b: &bool) -> bool {
    !*b
}

/// serde helper — skip an `enabled: true` on serialize (the default; only a
/// switched-off object grows the key, so untouched IR round-trips unchanged).
#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_true(b: &bool) -> bool {
    *b
}

const fn enabled_by_default() -> bool {
    true
}

/// A one-way link between two route nodes: travel goes `from` → `to` only
/// (ADR-072). Two-way travel is two links, each with its own speed limit, cost
/// and switch — a rule can differ by direction, as on a road.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteLink {
    pub id: String,
    pub from: String,
    pub to: String,
    /// Maximum speed on this link (m/s). Must be ≥ 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed_limit: Option<f64>,
    /// Traversal cost (distance by default, overridable). Must be ≥ 0.
    /// Negative costs may produce incorrect A* results.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
    /// How a robot drives this link. `None` is [`LinkDrive::default`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drive: Option<LinkDrive>,
    /// The link's shape when it is not the straight line between its nodes: a
    /// curve that starts on `from` and ends on `to`. See ADR-096.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trajectory: Option<Nurbs>,
    /// Design-time switch (ADR-066, ADR-068): `false` = drawn but not in use;
    /// no traffic, connectivity checks see only enabled links. Absent on the wire means enabled; the live
    /// override layer (ADR-068) sits on top of this value, never inside it.
    #[serde(default = "enabled_by_default", skip_serializing_if = "is_true")]
    pub enabled: bool,
}

/// How a robot drives a link: the way it faces, whether it may turn on the spot
/// to set off along it, and whether it drives it in precise mode.
///
/// A docking link is the reason this exists: a robot backs into a rack along
/// the link that ends at the contact node and must not turn inside the dock, so
/// the heading it arrives with is a property of the link, not of a separate
/// docking command. See ADR-094.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct LinkDrive {
    /// Radians. Under [`OrientationType::Tangential`] the robot's heading
    /// relative to the direction of travel (0 forward, π backward, ±π/2
    /// sideways); under [`OrientationType::Global`] its heading in the map
    /// frame, held along the whole link.
    #[serde(default)]
    pub orientation: f64,
    #[serde(default)]
    pub orientation_type: OrientationType,
    /// Whether the robot may turn on the spot at the link's start to take its
    /// heading. A start node marked [`node_constraint::NO_ROTATION`] forbids
    /// it whatever this says.
    #[serde(default = "enabled_by_default")]
    pub rotation_allowed: bool,
    /// Drive the link in precise mode: a slow approach and a millimetre stop
    /// at its end, judged by the precise stop rather than the node's arrival
    /// radius. Links into and out of a dock need it.
    #[serde(default)]
    pub precise: bool,
}

impl Default for LinkDrive {
    /// Facing along the link, turning allowed, ordinary arrival: how every
    /// link was driven before links carried a drive.
    fn default() -> Self {
        Self {
            orientation: 0.0,
            orientation_type: OrientationType::Tangential,
            rotation_allowed: true,
            precise: false,
        }
    }
}

/// The frame a [`LinkDrive::orientation`] is measured in. Named after the
/// VDA5050 edge `orientationType`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "lowercase")]
pub enum OrientationType {
    /// Relative to the direction of travel along the link.
    #[default]
    Tangential,
    /// In the map frame. Only an omnidirectional robot can hold it on a link
    /// that is not straight along it.
    Global,
}

/// Id of the reverse half a retired `Bidirectional` link unfolds into
/// (ADR-072). Deterministic on purpose: frozen world packs unfold on read and
/// the Solution migration `0066_a_link_has_one_direction` unfolds stored
/// overlays; both must name the reverse half alike, or a live override of the
/// old link misses one side.
pub const REVERSE_LINK_SUFFIX: &str = "~r";

/// How far a curved link's end may lie from its node, metres: a curve starts
/// on `from` and ends on `to`, and anything farther is a drawing that moved a
/// node without its curve. See ADR-096.
pub const TRAJECTORY_END_TOLERANCE_M: f64 = 0.001;

/// The retired `direction` field, still carried by frozen world packs and
/// older IR files (ADR-072). Read, never written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
enum LegacyDirection {
    Forward,
    Backward,
    Bidirectional,
}

/// A route link as it may arrive on the wire, the old shape included.
#[derive(Debug, Deserialize)]
struct WireRouteLink {
    id: String,
    from: String,
    to: String,
    #[serde(default)]
    direction: Option<LegacyDirection>,
    #[serde(default)]
    speed_limit: Option<f64>,
    #[serde(default)]
    cost: Option<f64>,
    #[serde(default)]
    drive: Option<LinkDrive>,
    #[serde(default)]
    trajectory: Option<Nurbs>,
    #[serde(default = "enabled_by_default")]
    enabled: bool,
}

impl WireRouteLink {
    /// The one-way links this entry meant: `Backward` turns around,
    /// `Bidirectional` becomes two with the reverse named `{id}~r`. A link that
    /// turns around drives its curve the other way.
    fn unfold(self) -> Vec<RouteLink> {
        let Self {
            id,
            from,
            to,
            direction,
            speed_limit,
            cost,
            drive,
            trajectory,
            enabled,
        } = self;
        let back = trajectory.as_ref().map(Nurbs::reversed);
        let link = |id: String, from: String, to: String, trajectory: Option<Nurbs>| RouteLink {
            id,
            from,
            to,
            speed_limit,
            cost,
            drive,
            trajectory,
            enabled,
        };
        match direction {
            None | Some(LegacyDirection::Forward) => vec![link(id, from, to, trajectory)],
            Some(LegacyDirection::Backward) => vec![link(id, to, from, back)],
            Some(LegacyDirection::Bidirectional) => {
                let reverse = format!("{id}{REVERSE_LINK_SUFFIX}");
                vec![
                    link(id, from.clone(), to.clone(), trajectory),
                    link(reverse, to, from, back),
                ]
            }
        }
    }
}

/// Read `route_links` in either shape (ADR-072). The one place links are read
/// from data, so the one place the old shape is understood.
pub(crate) fn unfold_route_links<'de, D>(deserializer: D) -> Result<Vec<RouteLink>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let wire = Vec::<WireRouteLink>::deserialize(deserializer)?;
    Ok(wire.into_iter().flat_map(WireRouteLink::unfold).collect())
}

/// Well-known node constraint constants. The editor offers them, the overlay
/// stores them and the layout bundle carries them to the robot.
///
/// Direction is a link's attribute (ADR-072), so there is no `bidirectional`
/// node constraint.
pub mod node_constraint {
    /// A robot comes here only to charge: no route passes through it and no
    /// other work ends on it, so a robot on its way elsewhere never stands
    /// across a charger's spot.
    pub const CHARGING_ONLY: &str = "charging-only";
    /// A robot passes but never stands here: no move ends on it, and no robot
    /// is parked or left waiting on it.
    pub const NO_STOP: &str = "no-stop";
    /// A robot does not turn on the spot here: it leaves with the heading it
    /// arrived with. Every contact node carries it, because a robot standing in
    /// a dock has a rack or a machine beside it. See ADR-094.
    pub const NO_ROTATION: &str = "no-rotation";
    /// The node is inside a dock: the contact node a robot stands on to work a
    /// port, reached only by its entry link. See ADR-094.
    pub const DOCK: &str = "dock";
}

/// Well-known equipment type constants.
pub mod equipment_type {
    pub const CHARGER: &str = "charger";
    pub const DOOR: &str = "door";
    pub const ELEVATOR: &str = "elevator";
    pub const WORKSTATION: &str = "workstation";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Polygon, Pose};

    #[test]
    fn zone_serde_roundtrip() {
        let zone = Zone {
            id: "zone-1".into(),
            label: None,
            polygon: Polygon::new(vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]),
            tags: vec![ZoneTaxonomy::Work, ZoneTaxonomy::Safety],
            rules_ref: Some("speed-limit-5".into()),
            work_instruction_ref: None,
            wait_models: Vec::new(),
            enabled: true,
        };
        let json = serde_json::to_string(&zone).unwrap();
        let parsed: Zone = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.id, "zone-1");
        assert_eq!(parsed.tags.len(), 2);
        assert_eq!(parsed.rules_ref.as_deref(), Some("speed-limit-5"));
        assert!(parsed.work_instruction_ref.is_none());
    }

    #[test]
    fn zone_optional_fields_omitted() {
        let json = r#"{"id":"z","polygon":{"vertices":[[0,0],[1,0],[1,1]]},"tags":[]}"#;
        let zone: Zone = serde_json::from_str(json).unwrap();
        assert!(zone.rules_ref.is_none());
        assert!(zone.work_instruction_ref.is_none());
    }

    #[test]
    fn equipment_serde_roundtrip() {
        let eq = Equipment {
            id: "charger-1".into(),
            equipment_id: None,
            label: None,
            equipment_type: "charger".into(),
            pose: Pose::new(10.0, 20.0, 1.57),
            properties: serde_json::json!({"power_kw": 7.5}),
            enabled: true,
        };
        let json = serde_json::to_string(&eq).unwrap();
        let parsed: Equipment = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.id, "charger-1");
        assert_eq!(parsed.properties["power_kw"], 7.5);
    }

    /// A port's protocol reference round-trips with its overrides keyed by
    /// stage index; no overrides means the key is omitted. See ADR-063.
    #[test]
    fn port_direct_comm_roundtrip() {
        let json = r#"{"id":"P-1","node_id":"N-1",
            "direct_comm":{"protocol_id":"p-1","timeout_overrides":{"2":240}}}"#;
        let port: Port = serde_json::from_str(json).unwrap();
        let dc = port.direct_comm.as_ref().unwrap();
        assert_eq!(dc.protocol_id, "p-1");
        assert_eq!(dc.timeout_overrides.get(&2), Some(&240));
        let back = serde_json::to_value(&port).unwrap();
        assert_eq!(back["direct_comm"]["timeout_overrides"]["2"], 240);

        let bare: Port = serde_json::from_str(
            r#"{"id":"P-1","node_id":"N-1","direct_comm":{"protocol_id":"p-1"}}"#,
        )
        .unwrap();
        let back = serde_json::to_value(&bare).unwrap();
        assert!(back["direct_comm"].get("timeout_overrides").is_none());
        assert!(
            serde_json::to_value(&Port {
                direct_comm: None,
                ..bare
            })
            .unwrap()
            .get("direct_comm")
            .is_none(),
            "absent = physical only"
        );
    }

    /// The robot runs the handshake unless the port says otherwise, and that
    /// default never reaches the wire, so packs written before the field keep
    /// their bytes and their hash. See ADR-085.
    #[test]
    fn a_ports_executor_defaults_to_the_robot_and_is_written_only_when_it_is_the_fleet() {
        let bare = r#"{"protocol_id":"p-1"}"#;
        let comm: DirectComm = serde_json::from_str(bare).unwrap();
        assert_eq!(comm.executor, ProtocolExecutor::Robot);
        assert_eq!(serde_json::to_string(&comm).unwrap(), bare);

        let fleet: DirectComm =
            serde_json::from_str(r#"{"protocol_id":"p-1","executor":"fleet"}"#).unwrap();
        assert_eq!(fleet.executor, ProtocolExecutor::Fleet);
        assert_eq!(serde_json::to_value(&fleet).unwrap()["executor"], "fleet");

        assert!(
            serde_json::from_str::<DirectComm>(r#"{"protocol_id":"p-1","executor":"door"}"#)
                .is_err(),
            "an unknown executor is refused, not read as the robot"
        );
    }

    /// A port never retries unless it says so, and the default never reaches the
    /// wire, so packs written before the field keep their hash.
    #[test]
    fn a_ports_retries_default_to_none_and_are_written_only_when_set() {
        let bare = r#"{"protocol_id":"p-1"}"#;
        let comm: DirectComm = serde_json::from_str(bare).unwrap();
        assert_eq!(comm.retries, 0);
        assert_eq!(serde_json::to_string(&comm).unwrap(), bare);

        let twice: DirectComm =
            serde_json::from_str(r#"{"protocol_id":"p-1","retries":2}"#).unwrap();
        assert_eq!(twice.retries, 2);
        assert_eq!(serde_json::to_value(&twice).unwrap()["retries"], 2);
    }

    #[test]
    fn equipment_default_properties() {
        let json = r#"{"id":"e","equipment_type":"door","pose":{"x":0,"y":0,"theta":0}}"#;
        let eq: Equipment = serde_json::from_str(json).unwrap();
        assert!(eq.properties.is_null());
    }

    /// `as_wire` is a contract because it must spell directions the way serde
    /// does: if only one side changes, IR cannot read the direction an
    /// instance's port stored.
    #[test]
    fn port_direction_wire_spelling_matches_serde() {
        for direction in [PortDirection::In, PortDirection::Out, PortDirection::Both] {
            assert_eq!(
                serde_json::to_value(direction).unwrap(),
                serde_json::Value::String(direction.as_wire().to_owned()),
                "{direction:?}"
            );
        }
    }

    #[test]
    fn port_serde_roundtrip() {
        let port = Port {
            id: "P-RACK-1F".into(),
            label: None,
            node_id: "N-100".into(),
            level: Some(1),
            direction: PortDirection::In,
            equip_id: Some("E-RACK-1".into()),
            direct_comm: None,
            comm_id: Some("STK02-A".into()),
            workspace: Some(Polygon::new(vec![
                [4.0, 4.0],
                [6.0, 4.0],
                [6.0, 6.0],
                [4.0, 6.0],
            ])),
            enabled: true,
            contact_offset: Some(ContactOffset {
                x: 0,
                y: -40,
                z: 1250,
            }),
        };
        let json = serde_json::to_string(&port).unwrap();
        let parsed: Port = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.id, "P-RACK-1F");
        assert_eq!(parsed.node_id, "N-100");
        assert_eq!(parsed.level, Some(1));
        assert_eq!(parsed.direction, PortDirection::In);
        assert_eq!(parsed.equip_id.as_deref(), Some("E-RACK-1"));
        assert_eq!(parsed.comm_id.as_deref(), Some("STK02-A"));
        assert_eq!(parsed.contact_offset.map(|o| (o.y, o.z)), Some((-40, 1250)));
        assert!(parsed.workspace.is_some());
    }

    /// The stacked-rack case: only `id` and `node_id` are load-bearing, and two
    /// ports may name the same node.
    #[test]
    fn port_minimal_shape() {
        let json = r#"{"id":"P-1","node_id":"N-100"}"#;
        let port: Port = serde_json::from_str(json).unwrap();
        assert_eq!(port.node_id, "N-100");
        assert!(port.level.is_none());
        // No side declared means either way, not unknown — and it stays absent
        // from the wire so untouched ports don't grow a field.
        assert_eq!(port.direction, PortDirection::Both);
        assert_eq!(
            serde_json::to_value(&port).unwrap().get("direction"),
            None,
            "the default direction must not serialize"
        );
        // Likewise an unowned port stays unowned on the wire — `None` is a
        // meaning ("physical only"), not a field to backfill.
        assert!(port.equip_id.is_none());
        assert_eq!(serde_json::to_value(&port).unwrap().get("equip_id"), None);
    }

    /// A port without its contact node must not parse: that is the one field
    /// the site alone can supply, so silently defaulting it would invent a place.
    #[test]
    fn port_requires_node() {
        let json = r#"{"id":"P-1","level":1}"#;
        assert!(serde_json::from_str::<Port>(json).is_err());
    }

    #[test]
    fn route_node_serde_roundtrip() {
        let node = RouteNode {
            id: "N1".into(),
            label: None,
            position: Pose::new(1.0, 2.0, 0.0),
            constraints: vec!["charging-only".into()],
            service_point: false,
            wait_models: Vec::new(),
            enabled: true,
            arrival_radius: None,
        };
        let json = serde_json::to_string(&node).unwrap();
        let parsed: RouteNode = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.constraints, vec!["charging-only"]);
    }

    /// An old two-way link with a curve unfolds into two links that drive the
    /// same curve in opposite ways. See ADR-072 · ADR-096.
    #[test]
    fn an_old_two_way_curve_unfolds_into_one_curve_each_way() {
        let curve = Nurbs::arc([0.0, 0.0], 0.4, [2.0, 0.0]).unwrap();
        // JSON text reads a float back to within its last bit, not exactly.
        let same = |a: Option<&Nurbs>, b: &Nurbs| {
            let a = a.unwrap();
            a.degree == b.degree
                && a.knot_vector == b.knot_vector
                && a.control_points
                    .iter()
                    .zip(&b.control_points)
                    .all(|(p, q)| {
                        (p.x - q.x).abs() < 1e-12
                            && (p.y - q.y).abs() < 1e-12
                            && (p.weight - q.weight).abs() < 1e-12
                    })
        };
        let wire = serde_json::json!([{
            "id": "L", "from": "A", "to": "B", "direction": "Bidirectional",
            "trajectory": serde_json::to_value(&curve).unwrap(),
        }]);
        let text = wire.to_string();
        let mut de = serde_json::Deserializer::from_str(&text);
        let links = unfold_route_links(&mut de).unwrap();
        assert_eq!(links.len(), 2);
        assert!(same(links[0].trajectory.as_ref(), &curve));
        assert!(same(links[1].trajectory.as_ref(), &curve.reversed()));
    }

    #[test]
    fn route_link_serde_with_optionals() {
        let link = RouteLink {
            trajectory: None,
            id: "L1".into(),
            from: "N1".into(),
            to: "N2".into(),
            speed_limit: Some(2.5),
            cost: Some(10.0),
            enabled: true,
            drive: None,
        };
        let json = serde_json::to_string(&link).unwrap();
        assert!(json.contains("speed_limit"));
        assert!(json.contains("cost"));
        let parsed: RouteLink = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.speed_limit, Some(2.5));
        assert_eq!(parsed.cost, Some(10.0));
    }

    /// `enabled` (ADR-066): absent reads as true on all five, true never
    /// serializes, false round-trips; disabling is not a deletion.
    #[test]
    fn enabled_defaults_true_and_only_false_is_written() {
        let node: RouteNode =
            serde_json::from_str(r#"{"id":"N","position":{"x":0,"y":0,"theta":0}}"#).unwrap();
        assert!(node.enabled);
        assert_eq!(serde_json::to_value(&node).unwrap().get("enabled"), None);

        let link: RouteLink = serde_json::from_str(
            r#"{"id":"L","from":"A","to":"B","direction":"Forward","enabled":false}"#,
        )
        .unwrap();
        assert!(!link.enabled);
        assert_eq!(serde_json::to_value(&link).unwrap()["enabled"], false);

        let port: Port =
            serde_json::from_str(r#"{"id":"P","node_id":"N","enabled":false}"#).unwrap();
        assert!(!port.enabled);
        let zone: Zone = serde_json::from_str(
            r#"{"id":"z","polygon":{"vertices":[[0,0],[1,0],[1,1]]},"tags":[],"enabled":false}"#,
        )
        .unwrap();
        assert!(!zone.enabled);
        let eq: Equipment = serde_json::from_str(
            r#"{"id":"e","equipment_type":"door","pose":{"x":0,"y":0,"theta":0},"enabled":false}"#,
        )
        .unwrap();
        assert!(!eq.enabled);
    }
}
