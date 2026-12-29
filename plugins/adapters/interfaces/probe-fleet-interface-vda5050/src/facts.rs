//! What a robot can do, from its factsheet, and as the announcement the fleet reads.

use std::collections::{HashMap, HashSet};

use probe_fleet_interface::handover::{AnnouncedDrive, AnnouncedLimits, Kinematics};
use probe_fleet_interface::types::capability;
use probe_fleet_interface::{CONTRACT_VERSION, RobotAnnounce};
use probe_motion::drive_limits::Axes;
use uuid::Uuid;

use crate::messages::{Factsheet, Support};
use crate::work::{LOAD_TYPE, START_CHARGING, STOP_CHARGING};

/// How far off a link's axis (mrad) a robot is taken to hold its heading: the
/// factsheet has no field for it. Five degrees, as our own models announce.
const DEPART_MRAD: u32 = 87;

/// A robot's factsheet, as far as the fleet acts on it.
#[derive(Debug, Clone, PartialEq)]
pub struct Facts {
    model: String,
    version: String,
    kinematics: Option<Kinematics>,
    /// m/s.
    pub max_speed: f64,
    limits: AnnouncedLimits,
    /// The optional fields of a message the robot reads, by path.
    reads: HashSet<String>,
    /// The actions the robot does, each with where it may be asked for.
    actions: HashMap<String, Vec<String>>,
    /// The parameters each action takes.
    parameters: HashMap<String, HashSet<String>>,
    /// The types of the loads the robot handles; `None` when it lists none.
    load_types: Option<Vec<String>>,
    /// How many nodes of an order the robot takes; `None` when it names no limit.
    pub most_nodes: Option<u32>,
    /// The most instant actions its list may have.
    pub most_instants: Option<u32>,
    /// Seconds: the shortest time the robot leaves between two states.
    pub min_state_interval: f64,
    /// Seconds: the shortest time the fleet may leave between two orders.
    pub min_order_interval: f64,
}

impl Facts {
    #[must_use]
    pub fn of(sheet: &Factsheet) -> Self {
        // An action may be listed more than once, as for each scope.
        let mut actions: HashMap<String, Vec<String>> = HashMap::new();
        let mut parameters: HashMap<String, HashSet<String>> = HashMap::new();
        for action in &sheet.protocol_features.mobile_robot_actions {
            let kind = &action.action_type;
            let scopes = actions.entry(kind.clone()).or_default();
            scopes.extend(action.action_scopes.iter().cloned());
            let keys = action.action_parameters.iter().map(|p| p.key.clone());
            parameters.entry(kind.clone()).or_default().extend(keys);
        }
        let kinematics = match sheet.type_specification.mobile_robot_kinematics.as_str() {
            "DIFFERENTIAL" => Some(Kinematics::Differential),
            "OMNIDIRECTIONAL" => Some(Kinematics::Mecanum),
            "THREE_WHEEL" => Some(Kinematics::SingleSteer),
            _ => None,
        };
        let body = &sheet.physical_parameters;
        let positive = |v: f64| Some(v).filter(|v| v.is_finite() && *v > 0.0);
        let seconds = |v: f64| if v.is_finite() { v.max(0.0) } else { 0.0 };
        let features = &sheet.protocol_features;
        let most = |path: &str| {
            let given = sheet.protocol_limits.maximum_array_lengths.get(path);
            let given = given.and_then(serde_json::Value::as_u64).filter(|n| *n > 0);
            given.map(|n| u32::try_from(n).unwrap_or(u32::MAX))
        };
        // What the robot holds of an order it says by others. It has an edge to every node
        // ahead of it.
        let held = most("state.nodeStates")
            .into_iter()
            .chain(most("state.edgeStates"));
        let mut listed: Vec<String> = sheet
            .load_specification
            .load_sets
            .iter()
            .map(|set| set.load_type.clone())
            .filter(|kind| !kind.is_empty())
            .collect();
        listed.sort();
        listed.dedup();
        let by_edges = most("order.edges").map(|edges| edges.saturating_add(1));
        Self {
            model: sheet.type_specification.series_name.clone(),
            version: sheet.header.version.clone(),
            kinematics,
            // One that gives none is not known to stay under any limit.
            max_speed: positive(body.maximum_speed).unwrap_or(f64::INFINITY),
            limits: AnnouncedLimits::from_axes(&Axes {
                speed_mps: positive(body.maximum_speed),
                accel_mps2: positive(body.maximum_acceleration),
                decel_mps2: positive(body.maximum_deceleration),
                ..Axes::default()
            }),
            reads: features
                .optional_parameters
                .iter()
                .filter(|p| p.support != Support::Unknown)
                .map(|p| p.parameter.clone())
                .collect(),
            actions,
            parameters,
            load_types: Some(listed).filter(|listed| !listed.is_empty()),
            most_instants: most("state.instantActionStates"),
            most_nodes: most("order.nodes")
                .into_iter()
                .chain(by_edges)
                .chain(held)
                .min(),
            min_state_interval: seconds(sheet.protocol_limits.timing.minimum_state_interval),
            min_order_interval: seconds(sheet.protocol_limits.timing.minimum_order_interval),
        }
    }

    /// Whether the robot reads the optional field at `path`. The standard has one it
    /// does not list refused with the whole order.
    #[must_use]
    pub fn reads(&self, path: &str) -> bool {
        self.reads.contains(path)
    }

    /// Whether the robot drives an edge along its curve.
    #[must_use]
    pub fn follows_curves(&self) -> bool {
        self.reads("order.edges.trajectory")
    }

    /// Whether the robot does `action` on a node of its order.
    #[must_use]
    pub fn does_on_node(&self, action: &str) -> bool {
        self.does(action, "NODE")
    }

    /// Whether the robot does `action` outside its order.
    #[must_use]
    pub fn does_at_once(&self, action: &str) -> bool {
        self.does(action, "INSTANT")
    }

    /// Whether the robot charges when an order asks it to, and ends that when told at
    /// once: the fleet decides how long it charges.
    #[must_use]
    pub fn charges(&self) -> bool {
        self.does_on_node(START_CHARGING) && self.does_at_once(STOP_CHARGING)
    }

    /// Whether the robot handles loads of `kind`, as far as it says which it handles.
    #[must_use]
    pub fn handles(&self, kind: &str) -> bool {
        let listed = self.load_types.as_ref();
        listed.is_none_or(|listed| listed.iter().any(|one| one == kind))
    }

    /// Whether the robot lists the parameter `key` with `action`. The standard has it refuse
    /// an action with one it does not list, and the whole order with it.
    #[must_use]
    pub fn takes(&self, action: &str, key: &str) -> bool {
        let listed = self.parameters.get(action);
        listed.is_some_and(|keys| keys.contains(key))
    }

    /// Whether `action` is to name the load of `kind` it handles: the robot lists the type,
    /// and the parameter with the action.
    #[must_use]
    pub fn takes_load_type(&self, action: &str, kind: &str) -> bool {
        self.load_types.is_some() && self.handles(kind) && self.takes(action, LOAD_TYPE)
    }

    fn does(&self, action: &str, scope: &str) -> bool {
        self.actions
            .get(action)
            .is_some_and(|scopes| scopes.iter().any(|s| s == scope))
    }

    /// The robot's announcement. The adapter speaks the fleet's contract for it, so
    /// it says what the fleet may not ask through a VDA 5050 channel: to join a link
    /// partway, to stop partway along one, and to hold a speed below that of the
    /// links it was already released on.
    ///
    /// Only what is fitted is compared with the roster. Of that a factsheet says whether
    /// the robot takes payloads and whether it charges at a charger it signals with. It
    /// has no field for what the robot signals over, nor for a load sensor.
    #[must_use]
    pub fn announce(&self, robot_id: Uuid, boot_id: &str, now_ms: i64) -> RobotAnnounce {
        let handles_loads = self.does_on_node("pick") && self.does_on_node("drop");
        RobotAnnounce {
            robot_id,
            boot_id: boot_id.to_owned(),
            software_version: format!("VDA 5050 {}", self.version),
            contract_version: CONTRACT_VERSION,
            model: self.model.clone(),
            capabilities: [
                (handles_loads, capability::LOAD_HANDLING),
                (self.charges(), capability::CHARGE_CONTACTOR),
            ]
            .into_iter()
            .filter(|(fitted, _)| *fitted)
            .map(|(_, name)| name.to_owned())
            .collect(),
            // The signals it may exchange with equipment are left out, so it gets no work
            // that needs them: it would drive into the dock before it exchanged any, where
            // ADR-094 D5 has a robot wait at the entry for the equipment's leave.
            unsaid: vec![capability::PAYLOAD_PRESENCE_DETECTION.to_owned()],
            load_types: self.load_types.clone(),
            announced_at_ms: now_ms,
            drive: self.kinematics.map(|kinematics| AnnouncedDrive {
                kinematics,
                transfer_sides_mrad: Vec::new(),
                depart_mrad: DEPART_MRAD,
                follows_curves: self.follows_curves(),
                joins_links: false,
                stops_on_links: false,
                takes_speed_caps: false,
            }),
            hardware: Some(self.limits),
            software_features: Vec::new(),
            counters_chain_id: String::new(),
            host_id: String::new(),
            slots: Vec::new(),
        }
    }
}
