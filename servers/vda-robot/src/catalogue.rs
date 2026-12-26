//! What the robot can do: its actions and the optional fields it uses. The
//! factsheet lists them and an order is checked against them, so the two cannot
//! differ.

use serde_json::{Value, json};

use crate::message::{Action, BlockingType, Header, Order};
use crate::roster::RobotConfig;

/// The robot's one place for a load.
pub const LOAD_POSITION: &str = "LHD1";
/// Highest a load is picked from or dropped at, m.
pub const MAXIMUM_LIFT_M: f64 = 2.0;
/// Most nodes an order may have.
pub const MAXIMUM_NODES: usize = 200;
/// The actions every robot supports, by section 6.2.3 of the standard.
pub const MANDATORY: [&str; 3] = ["cancelOrder", "startPause", "stopPause"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    Pick,
    Drop,
    StartCharging,
    StopCharging,
    CancelOrder,
    StartPause,
    StopPause,
    StateRequest,
    FactsheetRequest,
    ClearInstantActions,
    InitializePosition,
}

/// Where an action may be asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Instant,
    Node,
}

struct Spec {
    kind: ActionKind,
    name: &'static str,
    scopes: &'static [Scope],
    /// The blocking types it may have on a node.
    on_node: &'static [BlockingType],
    /// Key and JSON type of each parameter.
    parameters: &'static [(&'static str, &'static str)],
    /// Whether every parameter must be given, or each may be left out.
    needs_all: bool,
    pause_allowed: bool,
    cancel_allowed: bool,
}

const ANY: &[BlockingType] = &[
    BlockingType::None,
    BlockingType::Single,
    BlockingType::Soft,
    BlockingType::Hard,
];
const STANDING: &[BlockingType] = &[BlockingType::Soft, BlockingType::Hard];
const TRANSFER: &[(&str, &str)] = &[
    ("loadHandlingDevice", "STRING"),
    ("stationType", "STRING"),
    ("stationName", "STRING"),
    ("loadType", "STRING"),
    ("loadId", "STRING"),
    ("height", "NUMBER"),
];

const PLACE: &[(&str, &str)] = &[
    ("x", "NUMBER"),
    ("y", "NUMBER"),
    ("theta", "NUMBER"),
    ("mapId", "STRING"),
    ("lastNodeId", "STRING"),
];

const fn transfer(kind: ActionKind, name: &'static str) -> Spec {
    Spec {
        kind,
        name,
        scopes: &[Scope::Node],
        on_node: STANDING,
        parameters: TRANSFER,
        needs_all: false,
        pause_allowed: true,
        cancel_allowed: false,
    }
}

const fn charging(kind: ActionKind, name: &'static str) -> Spec {
    Spec {
        kind,
        name,
        scopes: &[Scope::Instant, Scope::Node],
        on_node: ANY,
        parameters: &[],
        needs_all: false,
        pause_allowed: false,
        cancel_allowed: true,
    }
}

const fn instant(
    kind: ActionKind,
    name: &'static str,
    parameters: &'static [(&'static str, &'static str)],
) -> Spec {
    Spec {
        kind,
        name,
        scopes: &[Scope::Instant],
        on_node: &[],
        parameters,
        needs_all: false,
        pause_allowed: false,
        cancel_allowed: false,
    }
}

const ACTIONS: [Spec; 11] = [
    transfer(ActionKind::Pick, "pick"),
    transfer(ActionKind::Drop, "drop"),
    charging(ActionKind::StartCharging, "startCharging"),
    charging(ActionKind::StopCharging, "stopCharging"),
    instant(
        ActionKind::CancelOrder,
        "cancelOrder",
        &[("orderId", "STRING")],
    ),
    instant(ActionKind::StartPause, "startPause", &[]),
    instant(ActionKind::StopPause, "stopPause", &[]),
    instant(ActionKind::StateRequest, "stateRequest", &[]),
    instant(ActionKind::FactsheetRequest, "factsheetRequest", &[]),
    instant(ActionKind::ClearInstantActions, "clearInstantActions", &[]),
    Spec {
        needs_all: true,
        ..instant(ActionKind::InitializePosition, "initializePosition", PLACE)
    },
];

/// Whether `name` is an action of these robots.
#[must_use]
pub fn known(name: &str) -> bool {
    ACTIONS.iter().any(|s| s.name == name)
}

/// Whether `name` is an action of these robots in `scope`.
#[must_use]
pub fn known_in(name: &str, scope: Scope) -> bool {
    ACTIONS
        .iter()
        .any(|s| s.name == name && s.scopes.contains(&scope))
}

/// Whether the standard gives an instant action of `kind` something to do while it
/// is 'RUNNING' (Table 5).
#[must_use]
pub const fn runs(kind: ActionKind) -> bool {
    matches!(
        kind,
        ActionKind::StartPause
            | ActionKind::StopPause
            | ActionKind::CancelOrder
            | ActionKind::StartCharging
            | ActionKind::StopCharging
            | ActionKind::InitializePosition
    )
}

/// The kind of `action` where `robot` can do it as asked in `scope`.
///
/// # Errors
/// What it cannot do about it.
pub fn usable(action: &Action, scope: Scope, robot: &RobotConfig) -> Result<ActionKind, String> {
    let name = &action.action_type;
    let spec = ACTIONS
        .iter()
        .find(|s| s.name == name && s.scopes.contains(&scope) && !robot.lacks.contains(name))
        .ok_or_else(|| format!("no action {name} here"))?;
    let blocking = match scope {
        Scope::Instant => &[BlockingType::None],
        Scope::Node => spec.on_node,
    };
    if !blocking.contains(&action.blocking_type) {
        return Err(format!(
            "{name} cannot be of blocking type {:?}",
            action.blocking_type
        ));
    }
    for given in &action.action_parameters {
        let (key, value) = (&given.key, &given.value);
        let fits = match spec.parameters.iter().find(|(k, _)| k == key) {
            Some((_, "NUMBER")) => value.is_number(),
            Some(_) => value.is_string(),
            None => return Err(format!("{name} takes no parameter {key}")),
        };
        if !fits {
            return Err(format!("{name}: {key} is of the wrong type"));
        }
    }
    let missing = spec
        .parameters
        .iter()
        .find(|(key, _)| spec.needs_all && action.parameter(key).is_none());
    if let Some((key, _)) = missing {
        return Err(format!("{name}: no {key}"));
    }
    if let Some(device) = action.parameter("loadHandlingDevice")
        && device != LOAD_POSITION
    {
        return Err(format!("{name}: no load handling device {device}"));
    }
    if let Some(height) = action.parameter("height").and_then(Value::as_f64)
        && !(0.0..=MAXIMUM_LIFT_M).contains(&height)
    {
        return Err(format!("{name}: height {height} m is out of its reach"));
    }
    Ok(spec.kind)
}

/// Whether a `startPause` holds an action of `kind` up.
#[must_use]
pub fn pause_allowed(kind: ActionKind) -> bool {
    ACTIONS.iter().any(|s| s.kind == kind && s.pause_allowed)
}

/// The optional fields of an order the robot uses, by the names the factsheet
/// gives them. Those of an edge's trajectory come on top where it follows one.
const OPTIONAL: [&str; 19] = [
    "order.orderDescription",
    "order.nodes.nodeDescriptor",
    "order.nodes.nodePosition.theta",
    "order.nodes.nodePosition.allowedDeviationXY",
    "order.nodes.nodePosition.allowedDeviationTheta",
    "order.nodes.actions.actionDescriptor",
    "order.nodes.actions.actionParameters",
    "order.edges.edgeDescriptor",
    "order.edges.maximumSpeed",
    "order.edges.orientation",
    "order.edges.orientationType",
    "order.edges.maximumRotationSpeed",
    "order.edges.length",
    "instantActions.actions.actionDescriptor",
    "instantActions.actions.actionParameters",
    "state.maps",
    "state.mobileRobotPosition",
    "state.velocity",
    "state.loads",
];
const TRAJECTORY: [&str; 4] = [
    "order.edges.trajectory",
    "order.edges.trajectory.degree",
    "order.edges.trajectory.knotVector",
    "order.edges.trajectory.controlPoints.weight",
];

/// The optional fields of `order` the robot cannot use, by the names the
/// factsheet gives such fields.
#[must_use]
pub fn unusable_fields(order: &Order, robot: &RobotConfig) -> Vec<&'static str> {
    let edge = |has: fn(&crate::message::Edge) -> bool| order.edges.iter().any(has);
    [
        (
            "order.nodes.actions.retriable",
            order
                .nodes
                .iter()
                .any(|n| n.actions.iter().any(|a| a.retriable)),
        ),
        (
            "order.edges.trajectory",
            !robot.trajectories && edge(|e| e.trajectory.is_some()),
        ),
        ("order.edges.corridor", edge(|e| e.corridor.is_some())),
        ("order.edges.direction", edge(|e| e.direction.is_some())),
        (
            "order.edges.maximumMobileRobotHeight",
            edge(|e| e.maximum_mobile_robot_height.is_some()),
        ),
        (
            "order.edges.minimumLoadHandlingDeviceHeight",
            edge(|e| e.minimum_load_handling_device_height.is_some()),
        ),
        (
            "order.edges.reachOrientationBeforeEntering",
            edge(|e| e.reach_orientation_before_entering.is_some()),
        ),
    ]
    .into_iter()
    .filter_map(|(name, there)| there.then_some(name))
    .collect()
}

/// The factsheet message of `robot`.
///
/// # Panics
/// Never: a [`Header`] is always a JSON object.
#[must_use]
pub fn factsheet(header: &Header, robot: &RobotConfig) -> Value {
    let trajectory: &[&str] = if robot.trajectories { &TRAJECTORY } else { &[] };
    let mut optional = vec![json!({
        "parameter": "order.nodes.nodePosition",
        "support": "REQUIRED",
        "description": "The robot holds no node positions of its own.",
    })];
    optional.extend(
        OPTIONAL
            .iter()
            .chain(trajectory)
            .map(|name| json!({ "parameter": name, "support": "SUPPORTED" })),
    );
    json!({
        "headerId": header.header_id,
        "timestamp": header.timestamp,
        "version": header.version,
        "manufacturer": header.manufacturer,
        "serialNumber": header.serial_number,
        "typeSpecification": {
            "seriesName": "Probe virtual VDA 5050 robot",
            "mobileRobotKinematics": "DIFFERENTIAL",
            "mobileRobotClass": "CARRIER",
            "maximumLoadMass": 1000.0,
            "localizationTypes": ["NATURAL"],
            "navigationTypes": ["VIRTUAL_LINE_GUIDED"],
        },
        "physicalParameters": {
            "minimumSpeed": 0.0,
            "maximumSpeed": robot.maximum_speed,
            "maximumAngularSpeed": robot.maximum_angular_speed,
            "maximumAcceleration": robot.acceleration,
            "maximumDeceleration": robot.acceleration,
            "minimumHeight": 0.3,
            "maximumHeight": 0.3 + MAXIMUM_LIFT_M,
            "width": 0.8,
            "length": 1.2,
        },
        "protocolLimits": {
            "maximumStringLengths": {},
            "maximumArrayLengths": {
                "order.nodes": MAXIMUM_NODES,
                "order.edges": MAXIMUM_NODES - 1,
                "trajectory.controlPoints": probe_math::nurbs::MAX_CONTROL_POINTS,
                "trajectory.knotVector":
                    probe_math::nurbs::MAX_CONTROL_POINTS + probe_math::nurbs::MAX_DEGREE + 1,
                "state.loads": 1,
            },
            "timing": {
                "minimumOrderInterval": robot.minimum_order_interval_s,
                "minimumStateInterval": robot.minimum_state_interval_s,
                "defaultStateInterval": robot.state_interval_s,
            },
        },
        "protocolFeatures": {
            "optionalParameters": optional,
            "mobileRobotActions": ACTIONS
                .iter()
                .filter(|s| !robot.lacks.iter().any(|name| name == s.name))
                .map(described)
                .collect::<Vec<_>>(),
        },
        "mobileRobotGeometry": {
            "envelopes2d": [{
                "envelope2dId": "body",
                "vertices": [
                    { "x": 0.6, "y": 0.4 },
                    { "x": -0.6, "y": 0.4 },
                    { "x": -0.6, "y": -0.4 },
                    { "x": 0.6, "y": -0.4 },
                ],
            }],
        },
        "loadSpecification": loads(&robot.load_types),
    })
}

fn loads(types: &[String]) -> Value {
    let mut loads = json!({ "loadPositions": [LOAD_POSITION] });
    if !types.is_empty() {
        loads["loadSets"] = types
            .iter()
            .map(|kind| json!({ "setName": kind, "loadType": kind }))
            .collect();
    }
    loads
}

fn described(spec: &Spec) -> Value {
    let mut blocking = spec.on_node.to_vec();
    if spec.scopes.contains(&Scope::Instant) && !blocking.contains(&BlockingType::None) {
        blocking.push(BlockingType::None);
    }
    json!({
        "actionType": spec.name,
        "actionScopes": spec.scopes.iter().map(|s| match s {
            Scope::Instant => "INSTANT",
            Scope::Node => "NODE",
        }).collect::<Vec<_>>(),
        "actionParameters": spec.parameters.iter().map(|(key, kind)| json!({
            "key": key, "valueDataType": kind, "isOptional": !spec.needs_all,
        })).collect::<Vec<_>>(),
        "blockingTypes": blocking,
        "pauseAllowed": spec.pause_allowed,
        "cancelAllowed": spec.cancel_allowed,
    })
}
