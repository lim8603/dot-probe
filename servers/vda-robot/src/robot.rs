//! One virtual robot: what it holds, how it takes an order and carries it out.
//!
//! Nothing here reads a clock or a network. Messages come in as bytes, time as
//! the seconds given to [`Robot::tick`], and what the robot would send is read off
//! it, so a test drives it as fast as it likes.
//!
//! The robot is a differential drive that follows the line an edge gives it. It
//! counts a node as traversed when it is on the node's position, and at the
//! heading the node asks for where it asks for one.

use std::collections::{BTreeMap, VecDeque};

use probe_math::normalize_angle;
use serde_json::Value;

use crate::catalogue::{self, ActionKind, Scope};
use crate::message::{
    Action, ActionState, ActionStatus, Edge, EdgeState, EmergencyStop, Error, ErrorLevel, Events,
    Header, Load, MobileRobotPosition, Node, NodePosition, NodeState, OperatingMode, Order,
    OrientationType, PowerSupply, SafetyState, State, Velocity,
};
use crate::order::{self, error, refusal, within};
use crate::path::{self, Leg, TrajectoryError};
use crate::roster::{Place, RobotConfig};

mod hands;

/// How near a node's position the robot counts as on it where the node allows no
/// deviation, m.
const ON_NODE_M: f64 = 0.05;
/// How near a heading the robot counts as facing it, rad.
const FACING_RAD: f64 = 0.01;
/// The largest step in heading the robot drives through without stopping, rad.
const SMOOTH_RAD: f64 = 0.02;
/// How far off its heading an `initializePosition` may be, rad.
const FINDS_ITSELF_WITHIN_RAD: f64 = std::f64::consts::FRAC_PI_4;
/// Slowest it drives while it has somewhere to go, m/s.
const CREEP_MPS: f64 = 0.05;
/// It asks for more base with less than this left of it, m.
const NEW_BASE_M: f64 = 5.0;
/// Below this charge it reports a low battery, %.
const LOW_CHARGE: f64 = 10.0;

const TRANSFER_FAILED: &str = "TRANSFER_FAILED";
const CHARGING_FAILED: &str = "CHARGING_FAILED";
const BATTERY_LOW: &str = "BATTERY_LOW";
const BATTERY_EMPTY: &str = "BATTERY_EMPTY";
const NOT_LOCALIZED: &str = "LOCALIZATION_ERROR";
const NOT_AVAILABLE: &str = "MOBILE_ROBOT_NOT_AVAILABLE";
const INVALID_INSTANT_ACTION: &str = "INVALID_INSTANT_ACTION";

/// The way along one released edge.
#[derive(Debug, Clone)]
struct Plan {
    legs: VecDeque<Leg>,
    /// How far along the first of `legs` the robot is, m.
    s: f64,
    backwards: bool,
    speed: f64,
    angular_speed: f64,
}

impl Plan {
    /// Where the robot faces when the way goes along `heading`.
    fn facing(&self, heading: f64) -> f64 {
        if self.backwards {
            normalize_angle(heading + std::f64::consts::PI)
        } else {
            heading
        }
    }

    fn speed_on(&self, leg: &Leg) -> f64 {
        if leg.curvature > 0.0 {
            self.speed.min(self.angular_speed / leg.curvature)
        } else {
            self.speed
        }
    }

    fn left(&self) -> f64 {
        self.legs.iter().map(Leg::length).sum::<f64>() - self.s
    }
}

/// An order's action whose node the robot has traversed.
#[derive(Debug, Clone)]
struct Job {
    action: Action,
    kind: ActionKind,
    left_s: f64,
}

/// An instant action on its way to take effect.
#[derive(Debug, Clone)]
struct Coming {
    action: Action,
    kind: ActionKind,
    /// How long ago it came, s.
    since_s: f64,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each is true or not whatever the others are"
)]
pub struct Robot {
    config: RobotConfig,
    x: f64,
    y: f64,
    theta: f64,
    v: f64,
    omega: f64,

    order_id: String,
    order_update_id: u32,
    /// The last order message taken, to tell a resent one from another.
    content: Value,
    /// The last node of the base: an update goes on from it.
    decision: (String, u32),
    /// Whether the order was canceled: it takes no more updates.
    canceled: bool,
    /// Whether the robot no longer goes on from the last node of its base: the order
    /// was cleared for a mode, or a person drove the robot away from it.
    cleared: bool,
    last_node_id: String,
    last_node_sequence_id: u32,
    since_last_node: f64,
    /// Where the robot reached its last node.
    reached_at: [f64; 2],
    /// The nodes and edges ahead, the horizon with them; an edge leads to the node
    /// of the same index.
    nodes: VecDeque<Node>,
    edges: VecDeque<Edge>,
    /// The way along each edge of the base.
    plans: VecDeque<Plan>,
    jobs: VecDeque<Job>,

    action_states: Vec<ActionState>,
    instant_action_states: Vec<ActionState>,
    errors: Vec<Error>,
    /// In the order they came.
    coming: VecDeque<Coming>,
    /// How many times it still fails to do an instant action, by name.
    refusals: BTreeMap<String, u32>,
    paused: bool,
    /// The `startPause` actions under way: the robot is still coming to a stop.
    pausing: Vec<String>,
    /// Whether the robot is coming to a stop for a pause begun at its panel.
    panel_pausing: bool,
    /// Whether the pause, or the one under way, was begun at the panel.
    panel_holds: bool,
    /// How long the robot has been paused, or not, s.
    pause_changed_s: f64,
    /// The `cancelOrder` actions under way.
    canceling: Vec<String>,

    /// Whether the robot does not know where it is.
    lost: bool,

    mode: OperatingMode,
    /// The mode that clears the order the robot is on its way to, which it does not
    /// report yet.
    leaving_for: Option<OperatingMode>,
    /// Where a person turned the key to meanwhile.
    key_to: Option<OperatingMode>,
    /// How long ago the person last turned the key, s.
    person_s: f64,
    /// How many times the person took the robot over.
    taken_over: usize,
    /// Where the person is going to drive the robot.
    wanted_at: Option<Place>,
    /// Where the person is driving it now.
    hand_to: Option<Place>,
    /// Whether the robot was moved by hand since it last ran its order.
    driven_by_hand: bool,

    loads: Vec<Load>,
    charge: f64,
    charging: bool,

    state_wanted: bool,
    factsheet_wanted: bool,
}

impl Robot {
    #[must_use]
    pub fn new(config: RobotConfig) -> Self {
        Self {
            x: config.start.x,
            y: config.start.y,
            theta: normalize_angle(config.start.theta),
            v: 0.0,
            omega: 0.0,
            order_id: String::new(),
            order_update_id: 0,
            content: Value::Null,
            decision: (String::new(), 0),
            canceled: false,
            cleared: false,
            last_node_id: config.start.node.clone(),
            last_node_sequence_id: 0,
            since_last_node: 0.0,
            reached_at: [config.start.x, config.start.y],
            nodes: VecDeque::new(),
            edges: VecDeque::new(),
            plans: VecDeque::new(),
            jobs: VecDeque::new(),
            action_states: Vec::new(),
            instant_action_states: Vec::new(),
            errors: config.start_lost.then(not_localized).into_iter().collect(),
            coming: VecDeque::new(),
            refusals: config.refuses.clone(),
            paused: false,
            pausing: Vec::new(),
            panel_pausing: false,
            panel_holds: false,
            pause_changed_s: 0.0,
            canceling: Vec::new(),
            lost: config.start_lost,
            mode: config.operating_mode,
            leaving_for: None,
            key_to: None,
            person_s: 0.0,
            taken_over: 0,
            wanted_at: None,
            hand_to: None,
            driven_by_hand: false,
            loads: config
                .start_loaded
                .then(|| Load {
                    load_id: None,
                    load_type: None,
                    load_position: catalogue::LOAD_POSITION.to_owned(),
                })
                .into_iter()
                .collect(),
            charge: config.start_charge,
            charging: false,
            state_wanted: false,
            factsheet_wanted: false,
            config,
        }
    }

    #[must_use]
    pub const fn config(&self) -> &RobotConfig {
        &self.config
    }

    /// Whether a state message is due whatever changed, once: an order came, or
    /// one was asked for.
    pub fn take_state_wanted(&mut self) -> bool {
        std::mem::take(&mut self.state_wanted)
    }

    /// Whether the factsheet was asked for, once.
    pub fn take_factsheet_wanted(&mut self) -> bool {
        std::mem::take(&mut self.factsheet_wanted)
    }

    // --- Orders ------------------------------------------------------------

    /// Takes the message on the topic `order`: an order, an order update, or
    /// neither, which it reports.
    pub fn on_order(&mut self, payload: &[u8]) {
        self.state_wanted = true;
        if let Err(refused) = self.take_order(payload) {
            self.report(refused);
        }
    }

    fn take_order(&mut self, payload: &[u8]) -> Result<(), Error> {
        let order::Read { order, content } = order::read(payload, &self.config)?;
        let id = (order.order_id.as_str(), order.order_update_id);
        if !self.takes_orders() {
            return Err(refusal(
                NOT_AVAILABLE,
                format!("in {:?}", self.leaving_for.unwrap_or(self.mode)),
                id,
                &[],
            ));
        }
        let new = order.order_id != self.order_id || self.content.is_null();
        if new {
            self.check_new(&order)?;
        } else if self.check_update(&order, &content)? {
            return Ok(());
        }
        self.check_usable(&order)?;
        let from = if new {
            [self.x, self.y]
        } else {
            self.base_end()
        };
        let plans = self.plans_for(&order, from)?;

        if new {
            self.nodes.clear();
            self.edges.clear();
            self.plans.clear();
            self.jobs.clear();
            self.action_states.clear();
            self.canceled = false;
            self.cleared = false;
            self.order_id.clone_from(&order.order_id);
        } else {
            self.drop_horizon();
        }
        self.errors.retain(|e| {
            matches!(
                e.error_type,
                INVALID_INSTANT_ACTION
                    | NOT_AVAILABLE
                    | NOT_LOCALIZED
                    | BATTERY_LOW
                    | BATTERY_EMPTY
            ) || (!new && e.error_type == TRANSFER_FAILED)
        });
        self.order_update_id = order.order_update_id;
        self.content = content;
        if let Some(last) = order.nodes.iter().rfind(|n| n.released) {
            self.decision = (last.node_id.clone(), last.sequence_id);
        }

        // The first node is where the robot is, or the last base node it has
        // already: neither is ahead of it.
        let mut nodes = order.nodes.into_iter();
        let first = nodes.next();
        if new && let Some(first) = first {
            self.await_actions(&first);
            self.reach(&first);
        }
        for node in nodes {
            self.await_actions(&node);
            self.nodes.push_back(node);
        }
        self.edges.extend(order.edges);
        self.plans.extend(plans);
        Ok(())
    }

    fn check_new(&self, order: &Order) -> Result<(), Error> {
        let id = (order.order_id.as_str(), order.order_update_id);
        if !self.idle() {
            return Err(refusal(
                "OTHER_ORDER_ACTIVE",
                format!("order {} is not done", self.order_id),
                id,
                &[],
            ));
        }
        if order.order_update_id != 0 {
            return Err(refusal(
                "VALIDATION_FAILURE",
                "an update of an order the robot does not have",
                id,
                &[],
            ));
        }
        let first = &order.nodes[0];
        if first.sequence_id != 0 {
            return Err(refusal(
                "VALIDATION_FAILURE",
                "a new order whose first sequenceId is not 0",
                id,
                &[],
            ));
        }
        self.check_maps(order)?;
        let there = match &first.node_position {
            Some(at) => {
                let (dx, dy) = (self.x - at.x, self.y - at.y);
                at.map_id == self.config.start.map
                    && (dx.hypot(dy) <= ON_NODE_M
                        || within(at.allowed_deviation_xy.as_ref(), dx, dy))
            }
            None => first.node_id == self.last_node_id && self.since_last_node <= ON_NODE_M,
        };
        if there && !self.lost {
            Ok(())
        } else {
            Err(refusal(
                "START_NODE_OUT_OF_RANGE",
                format!("the robot is not on {}", first.node_id),
                id,
                &[("nodeId", &first.node_id)],
            ))
        }
    }

    /// Whether `order` is the update the robot has already, resent. Checked in the
    /// order of the standard's Figure 8.
    fn check_update(&self, order: &Order, content: &Value) -> Result<bool, Error> {
        let id = (order.order_id.as_str(), order.order_update_id);
        if order.order_update_id < self.order_update_id {
            return Err(refusal(
                "OUTDATED_ORDER_UPDATE",
                format!("the robot has update {}", self.order_update_id),
                id,
                &[],
            ));
        }
        if self.canceled {
            return Err(refusal(
                "ORDER_UPDATE_FOLLOWING_CANCEL",
                "the order was canceled",
                id,
                &[],
            ));
        }
        if order.order_update_id == self.order_update_id {
            return if *content == self.content {
                Ok(true)
            } else {
                Err(refusal(
                    "SAME_ORDER_UPDATE_ID",
                    "another content under the update the robot has",
                    id,
                    &[],
                ))
            };
        }
        if self.cleared {
            return Err(refusal(
                "VALIDATION_FAILURE",
                "the robot is no longer where the order would go on",
                id,
                &[],
            ));
        }
        let first = &order.nodes[0];
        if (&first.node_id, first.sequence_id) != (&self.decision.0, self.decision.1) {
            return Err(refusal(
                "VALIDATION_FAILURE",
                format!(
                    "the update starts at {} ({}), the base ends at {} ({})",
                    first.node_id, first.sequence_id, self.decision.0, self.decision.1
                ),
                id,
                &[("nodeId", &first.node_id)],
            ));
        }
        self.check_maps(order)?;
        Ok(false)
    }

    fn check_maps(&self, order: &Order) -> Result<(), Error> {
        let held = |id: &str| self.config.maps.iter().any(|m| m.enabled && m.id == id);
        let unknown = order
            .nodes
            .iter()
            .filter_map(|n| n.node_position.as_ref())
            .find(|p| !held(&p.map_id));
        match unknown {
            None => Ok(()),
            Some(at) => Err(refusal(
                "UNKNOWN_MAP_ID",
                format!("no map {} is enabled here", at.map_id),
                (&order.order_id, order.order_update_id),
                &[("mapId", &at.map_id)],
            )),
        }
    }

    /// Whether the robot can use every field and do every action of `order`.
    fn check_usable(&self, order: &Order) -> Result<(), Error> {
        let id = (order.order_id.as_str(), order.order_update_id);
        let unusable = catalogue::unusable_fields(order, &self.config);
        if !unusable.is_empty() {
            let references: Vec<_> = unusable.iter().map(|f| ("parameter", *f)).collect();
            return Err(Error {
                error_level: ErrorLevel::Critical,
                ..refusal(
                    "UNSUPPORTED_PARAMETER",
                    format!("the robot does not use {}", unusable.join(", ")),
                    id,
                    &references,
                )
            });
        }
        // The factsheet's `order.nodes` is the length of the array in one message. The
        // nodes of an update come in the place of the horizon, not on top of it.
        if order.nodes.len() > catalogue::MAXIMUM_NODES {
            return Err(Error {
                error_level: ErrorLevel::Urgent,
                ..refusal("INSUFFICIENT_MEMORY", "too many nodes", id, &[])
            });
        }
        let on_nodes = order.nodes.iter().flat_map(|n| &n.actions);
        let on_edges = order.edges.iter().flat_map(|e| &e.actions);
        let unable = on_nodes
            .filter_map(|a| Some((a, catalogue::usable(a, Scope::Node, &self.config).err()?)))
            .chain(on_edges.map(|a| (a, "the robot does no action on an edge".to_owned())))
            .next();
        match unable {
            None => Ok(()),
            Some((action, why)) => Err(refusal(
                "INVALID_ORDER_ACTION",
                why,
                id,
                &[("actionId", &action.action_id)],
            )),
        }
    }

    /// The way along each released edge of `order`, driven from `from`. The horizon
    /// is planned too, so that a node the robot cannot reach refuses the order
    /// before it is released.
    fn plans_for(&self, order: &Order, from: [f64; 2]) -> Result<Vec<Plan>, Error> {
        let mut here = from;
        let mut plans = Vec::new();
        for (edge, ends) in order.edges.iter().zip(order.nodes.windows(2)) {
            let plan = self.plan(order, edge, (&ends[0], &ends[1]), here)?;
            if let Some(leg) = plan.legs.back() {
                here = [leg.end().x, leg.end().y];
            }
            if edge.released {
                plans.push(plan);
            }
        }
        Ok(plans)
    }

    fn plan(
        &self,
        order: &Order,
        edge: &Edge,
        (start, end): (&Node, &Node),
        here: [f64; 2],
    ) -> Result<Plan, Error> {
        let id = (order.order_id.as_str(), order.order_update_id);
        let no_route = |why: &str| {
            refusal(
                "NO_ROUTE_TO_TARGET",
                format!("{}: {why}", end.node_id),
                id,
                &[("nodeId", &end.node_id)],
            )
        };
        let Some(to) = &end.node_position else {
            return Err(no_route("the robot does not know where it is"));
        };
        if to.map_id != self.config.start.map {
            return Err(no_route("the robot has no way to another map"));
        }
        if self.config.unreachable_nodes.contains(&end.node_id) {
            return Err(no_route("the robot cannot reach it"));
        }
        let orientation = edge.orientation.unwrap_or(0.0).abs();
        let backwards = orientation >= std::f64::consts::PI - FACING_RAD;
        if edge.orientation_type == Some(OrientationType::Global) && edge.orientation.is_some()
            || !(backwards || orientation <= FACING_RAD)
        {
            return Err(refusal(
                "ORIENTATION_UNREACHABLE",
                "the robot drives forwards or backwards along an edge",
                id,
                &[("edgeId", &edge.edge_id)],
            ));
        }
        let legs = match &edge.trajectory {
            None => Leg::straight(here, [to.x, to.y]).into_iter().collect(),
            Some(trajectory) => {
                let legs = path::legs_of(trajectory).map_err(|e| {
                    let edge_id = ("edgeId", edge.edge_id.as_str());
                    match e {
                        TrajectoryError::Malformed(why) => {
                            refusal("VALIDATION_FAILURE", why, id, &[edge_id])
                        }
                        TrajectoryError::Unsupported(why) => Error {
                            error_level: ErrorLevel::Critical,
                            ..refusal(
                                "UNSUPPORTED_PARAMETER",
                                why,
                                id,
                                &[("parameter", "order.edges.trajectory"), edge_id],
                            )
                        },
                    }
                })?;
                let points = &trajectory.control_points;
                for (node, point) in [(start, &points[0]), (end, &points[points.len() - 1])] {
                    let meets = node.node_position.as_ref().is_none_or(|p| {
                        let (dx, dy) = (point.x - p.x, point.y - p.y);
                        dx.hypot(dy) <= ON_NODE_M || within(p.allowed_deviation_xy.as_ref(), dx, dy)
                    });
                    if !meets {
                        return Err(refusal(
                            "VALIDATION_FAILURE",
                            format!("the trajectory does not meet {}", node.node_id),
                            id,
                            &[("edgeId", &edge.edge_id), ("nodeId", &node.node_id)],
                        ));
                    }
                }
                path::joined_from(here, legs, ON_NODE_M).into()
            }
        };
        let limit = |own: f64, edge: Option<f64>| edge.map_or(own, |v| v.min(own));
        Ok(Plan {
            legs,
            s: 0.0,
            backwards,
            speed: limit(self.config.maximum_speed, edge.maximum_speed),
            angular_speed: limit(
                self.config.maximum_angular_speed,
                edge.maximum_rotation_speed,
            ),
        })
    }

    /// Where the robot will be at the end of its base.
    fn base_end(&self) -> [f64; 2] {
        self.plans
            .iter()
            .rev()
            .find_map(|p| p.legs.back())
            .map_or([self.x, self.y], |leg| [leg.end().x, leg.end().y])
    }

    fn drop_horizon(&mut self) {
        self.edges.truncate(self.plans.len());
        for node in self.nodes.split_off(self.plans.len().min(self.nodes.len())) {
            self.action_states
                .retain(|s| node.actions.iter().all(|a| a.action_id != s.action_id));
        }
    }

    /// Whether the robot has nothing left of its order. See section 6.6.8 of the
    /// standard.
    fn idle(&self) -> bool {
        self.nodes.is_empty()
            && self.edges.is_empty()
            && self.action_states.iter().all(|s| s.action_status.ended())
    }

    // --- Instant actions ---------------------------------------------------

    /// Takes the message on the topic `instantActions`.
    pub fn on_instant_actions(&mut self, payload: &[u8]) {
        match order::read_instant_actions(payload, &self.config) {
            Err(refused) => self.report(refused),
            Ok(message) => {
                for action in &message.actions {
                    self.on_instant_action(action);
                }
            }
        }
    }

    fn on_instant_action(&mut self, action: &Action) {
        // One it has already is a message sent twice.
        if self
            .instant_action_states
            .iter()
            .any(|s| s.action_id == action.action_id)
        {
            return;
        }
        let kind = catalogue::usable(action, Scope::Instant, &self.config).and_then(|kind| {
            if self.runs_orders() || (self.takes_orders() && kind == ActionKind::CancelOrder) {
                Ok(kind)
            } else {
                Err(format!(
                    "not in {:?}",
                    self.leaving_for.unwrap_or(self.mode)
                ))
            }
        });
        let kind = match kind {
            Ok(kind) => kind,
            Err(why) => {
                let status = self.refuse(action, why);
                self.instant(action, status);
                return;
            }
        };
        self.clear_error(INVALID_INSTANT_ACTION);
        let status = if let Some(status) = self.phase(kind, 0.0) {
            self.coming.push_back(Coming {
                action: action.clone(),
                kind,
                since_s: 0.0,
            });
            status
        } else {
            self.carry_out(kind, action)
        };
        self.instant(action, status);
    }

    /// What an instant action of `kind` that came `since_s` ago waits in; `None` when
    /// it is to take effect.
    fn phase(&self, kind: ActionKind, since_s: f64) -> Option<ActionStatus> {
        let phases = self.config.instant_action_phases;
        let running_s = if catalogue::runs(kind) {
            phases.running_s
        } else {
            0.0
        };
        let mut ends = 0.0;
        [
            (ActionStatus::Waiting, phases.waiting_s),
            (ActionStatus::Initializing, phases.initializing_s),
            (ActionStatus::Running, running_s),
        ]
        .into_iter()
        .find_map(|(status, lasts)| {
            ends += lasts;
            (since_s + 1e-9 < ends).then_some(status)
        })
    }

    /// Moves the instant actions that came before on, and has those whose time it is
    /// take effect.
    fn bring_on(&mut self, dt: f64) {
        for mut coming in std::mem::take(&mut self.coming) {
            coming.since_s += dt;
            let id = coming.action.action_id.clone();
            let status = if let Some(status) = self.phase(coming.kind, coming.since_s) {
                self.coming.push_back(coming);
                status
            } else {
                self.carry_out(coming.kind, &coming.action)
            };
            set(&mut self.instant_action_states, &id, status);
        }
    }

    /// Reports `action` as one the robot cannot execute, and the status that has.
    fn refuse(&mut self, action: &Action, why: impl Into<String>) -> ActionStatus {
        self.report(error(
            INVALID_INSTANT_ACTION,
            ErrorLevel::Warning,
            why,
            &[("actionId", &action.action_id)],
        ));
        ActionStatus::Failed
    }

    /// Has an instant action take effect, and returns the status it has then.
    fn carry_out(&mut self, kind: ActionKind, action: &Action) -> ActionStatus {
        if let Some(left) = self.refusals.get_mut(&action.action_type)
            && *left > 0
        {
            *left -= 1;
            return self.refuse(action, "the robot could not do it");
        }
        match kind {
            ActionKind::CancelOrder => self.cancel(action),
            ActionKind::StartPause => {
                if self.paused {
                    ActionStatus::Finished
                } else {
                    self.pausing.push(action.action_id.clone());
                    ActionStatus::Running
                }
            }
            ActionKind::StopPause => {
                if self.panel_holds && !self.config.panel.yields {
                    return self.refuse(action, "the pause was begun at the robot's panel");
                }
                self.resume();
                ActionStatus::Finished
            }
            ActionKind::StartCharging | ActionKind::StopCharging => self.charge_by(kind, action),
            ActionKind::StateRequest => {
                self.state_wanted = true;
                ActionStatus::Finished
            }
            ActionKind::FactsheetRequest => {
                self.factsheet_wanted = true;
                ActionStatus::Finished
            }
            ActionKind::ClearInstantActions => {
                self.instant_action_states
                    .retain(|s| !s.action_status.ended());
                ActionStatus::Finished
            }
            ActionKind::InitializePosition => match self.find_itself(action) {
                Ok(()) => ActionStatus::Finished,
                Err(why) => self.refuse(action, why),
            },
            ActionKind::Pick | ActionKind::Drop => ActionStatus::Failed,
        }
    }

    /// Checks the place an `initializePosition` gives against what the robot sees from
    /// where it stands. A place near enough has it localized. It says where it measures
    /// itself then, which is the place given to within what a person can point.
    ///
    /// # Errors
    /// Why it does not take the place. A lost robot stays lost.
    fn find_itself(&mut self, action: &Action) -> Result<(), String> {
        let number = |key: &str| {
            action
                .parameter(key)
                .and_then(Value::as_f64)
                .unwrap_or(f64::NAN)
        };
        let text = |key: &str| {
            action
                .parameter(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
        };
        if text("mapId") != self.config.start.map {
            return Err(format!("the robot is not on map {}", text("mapId")));
        }
        if !self.stands() {
            return Err("the robot is moving".to_owned());
        }
        let off = (number("x") - self.x).hypot(number("y") - self.y);
        let turned = normalize_angle(number("theta") - self.theta).abs();
        let near = off <= self.config.finds_itself_within_m && turned <= FINDS_ITSELF_WITHIN_RAD;
        if !near {
            return Err(if self.lost {
                "the robot does not recognize the place".to_owned()
            } else {
                format!("the robot is {off:.2} m from there, turned {turned:.2} rad off")
            });
        }
        self.lost = false;
        self.clear_error(NOT_LOCALIZED);
        // Under an order only the nodes traversed change it.
        if self.idle() {
            text("lastNodeId").clone_into(&mut self.last_node_id);
            self.last_node_sequence_id = 0;
            self.since_last_node = 0.0;
            self.reached_at = [self.x, self.y];
        }
        Ok(())
    }

    fn instant(&mut self, action: &Action, status: ActionStatus) {
        self.instant_action_states.push(reported(action, status));
    }

    /// Ends the pause, or the way to one, whoever began it: the robot has only one.
    fn resume(&mut self) {
        if self.paused || self.stopping_for_pause() {
            self.pause_changed_s = 0.0;
        }
        self.paused = false;
        self.panel_pausing = false;
        self.panel_holds = false;
        for id in std::mem::take(&mut self.pausing) {
            set(&mut self.instant_action_states, &id, ActionStatus::Failed);
        }
    }

    /// Presses the button on the robot when it is time to.
    fn work_panel(&mut self, dt: f64) {
        self.pause_changed_s += dt;
        let due = |after: Option<f64>| after.is_some_and(|s| self.pause_changed_s + 1e-9 >= s);
        if self.paused {
            if due(self.config.panel.resumes_after_s) {
                self.resume();
            }
        } else if !self.stopping_for_pause() && due(self.config.panel.pauses_after_s) {
            self.panel_pausing = true;
            self.panel_holds = true;
        }
    }

    fn stopping_for_pause(&self) -> bool {
        self.panel_pausing || !self.pausing.is_empty()
    }

    /// Starts to cancel the order; the robot is done with it in [`Self::settle`].
    fn cancel(&mut self, action: &Action) -> ActionStatus {
        let named = action.parameter("orderId").and_then(Value::as_str);
        if self.idle() || named.is_some_and(|id| id != self.order_id) {
            self.report(error(
                "NO_ORDER_TO_CANCEL",
                ErrorLevel::Warning,
                "the robot has no such order under way",
                &[("actionId", &action.action_id)],
            ));
            return ActionStatus::Failed;
        }
        self.canceled = true;
        self.canceling.push(action.action_id.clone());
        for state in &mut self.action_states {
            if matches!(
                state.action_status,
                ActionStatus::Waiting | ActionStatus::Paused
            ) {
                state.action_status = ActionStatus::Failed;
            }
        }
        self.drop_ended_jobs();
        if self.config.cancels_at_node {
            let ahead = self.nodes_to_a_stop();
            self.plans.truncate(ahead);
            self.nodes.truncate(ahead);
            self.edges.truncate(ahead);
        }
        ActionStatus::Running
    }

    /// How many nodes ahead the first one is that the robot can stand on by braking:
    /// 0 where it stands on one.
    fn nodes_to_a_stop(&self) -> usize {
        if self.since_last_node <= 0.0 {
            return 0;
        }
        let braking = self.v * self.v / (2.0 * self.config.acceleration);
        let mut distance = 0.0;
        self.plans
            .iter()
            .position(|p| {
                distance += p.left();
                distance >= braking
            })
            .map_or(self.plans.len(), |i| i + 1)
    }

    // --- Time --------------------------------------------------------------

    /// Lets `dt` seconds pass.
    pub fn tick(&mut self, dt: f64) {
        if self.charging {
            self.charge += self.config.charge_per_second * dt;
            if self.charge >= 100.0 {
                self.charge = 100.0;
                self.charging = false;
            }
        }
        self.bring_on(dt);
        self.work_panel(dt);
        self.work_person(dt);
        self.work(dt);
        self.drive(dt);
        self.settle();
        self.settle_mode();
        self.watch_battery();
    }

    /// Ends a pause and a cancel that wait for the robot to stand.
    fn settle(&mut self) {
        let stands = self.stands();
        if self.stopping_for_pause() && stands {
            self.paused = true;
            self.panel_pausing = false;
            self.pause_changed_s = 0.0;
            for id in std::mem::take(&mut self.pausing) {
                set(&mut self.instant_action_states, &id, ActionStatus::Finished);
            }
        }
        // One that does not drive by its order comes to no further node.
        let where_it_ends =
            !self.config.cancels_at_node || self.nodes.is_empty() || !self.runs_orders();
        if !self.canceling.is_empty() && stands && self.jobs.is_empty() && where_it_ends {
            self.nodes.clear();
            self.edges.clear();
            self.plans.clear();
            for id in std::mem::take(&mut self.canceling) {
                set(&mut self.instant_action_states, &id, ActionStatus::Finished);
            }
        }
    }

    fn watch_battery(&mut self) {
        for (name, level, on) in [
            (BATTERY_EMPTY, ErrorLevel::Critical, self.charge <= 0.0),
            (BATTERY_LOW, ErrorLevel::Urgent, self.charge < LOW_CHARGE),
        ] {
            let there = self.errors.iter().any(|e| e.error_type == name);
            if on && !there {
                self.report(error(name, level, "the battery needs charging", &[]));
            } else if there && !on {
                self.clear_error(name);
            }
        }
    }

    /// Whether anything but its way keeps the robot from its order: it is paused or
    /// about to be, in a mode that runs none, or stopped by an error of its own.
    fn held(&self) -> bool {
        self.paused
            || self.lost
            || self.stopping_for_pause()
            || !self.runs_orders()
            || self
                .errors
                .iter()
                .any(|e| matches!(e.error_type, TRANSFER_FAILED | BATTERY_EMPTY))
    }

    // --- Actions -----------------------------------------------------------

    /// Runs the actions of the nodes traversed, by the standard's Figure 11: in the
    /// order of their lists, side by side but for those that run alone.
    fn work(&mut self, dt: f64) {
        // Whoever intervenes has the load handling device too. An order being cleared
        // waits for what runs of it, so nothing holds that up.
        let pause = self.leaving_for.is_none()
            && (self.paused || self.stopping_for_pause() || !self.mode.runs_orders());
        for i in 0..self.jobs.len() {
            let job = &mut self.jobs[i];
            let id = job.action.action_id.clone();
            match status(&self.action_states, &id) {
                Some(ActionStatus::Running) if pause && catalogue::pause_allowed(job.kind) => {
                    set(&mut self.action_states, &id, ActionStatus::Paused);
                }
                Some(ActionStatus::Paused) if !pause => {
                    set(&mut self.action_states, &id, ActionStatus::Running);
                }
                Some(ActionStatus::Running) => {
                    job.left_s -= dt;
                    if job.left_s <= 0.0 {
                        self.finish(i);
                    }
                }
                _ => {}
            }
        }
        self.drop_ended_jobs();
        if self.held() {
            return;
        }
        for i in 0..self.jobs.len() {
            let job = &self.jobs[i];
            let blocking = job.action.blocking_type;
            if (blocking.stops_driving() && self.v > 0.0) || (blocking.runs_alone() && i > 0) {
                break;
            }
            let id = job.action.action_id.clone();
            let done_at_once = job.left_s <= 0.0;
            if status(&self.action_states, &id) == Some(ActionStatus::Waiting) {
                set(&mut self.action_states, &id, ActionStatus::Running);
                if done_at_once {
                    self.finish(i);
                }
            }
            if blocking.runs_alone() {
                break;
            }
        }
        self.drop_ended_jobs();
    }

    fn drop_ended_jobs(&mut self) {
        let states = &self.action_states;
        self.jobs
            .retain(|j| status(states, &j.action.action_id).is_some_and(|s| !s.ended()));
    }

    /// Ends the action of job `i` with what it does to the robot.
    fn finish(&mut self, i: usize) {
        let Job { action, kind, .. } = self.jobs[i].clone();
        let text = |key: &str| {
            action
                .parameter(key)
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        let ended = match kind {
            ActionKind::Pick if self.loads.is_empty() => {
                self.loads.push(Load {
                    load_id: text("loadId"),
                    load_type: text("loadType"),
                    load_position: catalogue::LOAD_POSITION.to_owned(),
                });
                ActionStatus::Finished
            }
            ActionKind::Drop if !self.loads.is_empty() => {
                self.loads.clear();
                ActionStatus::Finished
            }
            ActionKind::StartCharging | ActionKind::StopCharging => self.charge_by(kind, &action),
            _ => {
                self.report(error(
                    TRANSFER_FAILED,
                    ErrorLevel::Critical,
                    if self.loads.is_empty() {
                        "a drop with no load"
                    } else {
                        "a pick with a load on the robot"
                    },
                    &[
                        ("actionId", &action.action_id),
                        ("nodeId", &self.last_node_id.clone()),
                    ],
                ));
                ActionStatus::Failed
            }
        };
        set(&mut self.action_states, &action.action_id, ended);
    }

    fn charge_by(&mut self, kind: ActionKind, action: &Action) -> ActionStatus {
        let start = kind == ActionKind::StartCharging;
        if start && (self.v > 0.0 || self.omega.abs() > 0.0) {
            self.report(error(
                CHARGING_FAILED,
                ErrorLevel::Warning,
                "the robot charges standing",
                &[("actionId", &action.action_id)],
            ));
            return ActionStatus::Failed;
        }
        // 'FINISHED' would say that it charges now (Table 5).
        if start && self.charge >= 100.0 {
            self.report(error(
                CHARGING_FAILED,
                ErrorLevel::Warning,
                "the battery is full",
                &[("actionId", &action.action_id)],
            ));
            return ActionStatus::Failed;
        }
        self.clear_error(CHARGING_FAILED);
        self.charging = start;
        ActionStatus::Finished
    }

    fn await_actions(&mut self, node: &Node) {
        self.action_states.extend(
            node.actions
                .iter()
                .map(|a| reported(a, ActionStatus::Waiting)),
        );
    }

    // --- Driving -----------------------------------------------------------

    /// Counts `node` as traversed and hands its actions over to be run.
    fn reach(&mut self, node: &Node) {
        self.last_node_id.clone_from(&node.node_id);
        self.last_node_sequence_id = node.sequence_id;
        self.since_last_node = 0.0;
        self.reached_at = [self.x, self.y];
        for action in &node.actions {
            // A canceled order's actions have failed already.
            if status(&self.action_states, &action.action_id) == Some(ActionStatus::Waiting)
                && let Ok(kind) = catalogue::usable(action, Scope::Node, &self.config)
            {
                let takes = matches!(kind, ActionKind::Pick | ActionKind::Drop);
                self.jobs.push_back(Job {
                    action: action.clone(),
                    kind,
                    left_s: if takes { self.config.transfer_s } else { 0.0 },
                });
            }
        }
    }

    fn drive(&mut self, dt: f64) {
        if let Some(to) = self.hand_to {
            self.drive_by_hand(to, dt);
            return;
        }
        self.omega = 0.0;
        let halt = self.held()
            || self
                .jobs
                .iter()
                .any(|j| j.action.blocking_type.stops_driving())
            || (!self.canceling.is_empty() && !self.config.cancels_at_node);
        if self.plans.is_empty() || (halt && self.v <= 0.0) {
            self.v = 0.0;
            return;
        }
        // It leaves the charger it stands on.
        self.charging = false;

        let (limit, to_stop) = self.speed_ahead(dt);
        let plan = &mut self.plans[0];
        if let Some(leg) = plan.legs.front() {
            let ahead = leg.at(plan.s);
            let off = normalize_angle(plan.facing(ahead.heading) - self.theta);
            if self.v <= 0.0 && off.abs() > FACING_RAD {
                let speed = plan.angular_speed;
                self.turn(off, speed, dt);
                return;
            }
            let change = self.config.acceleration * dt;
            self.v = if halt {
                (self.v - change).max(0.0)
            } else {
                (self.v + change).min(limit)
            };
            let step = (self.v * dt).min(leg.length() - plan.s);
            plan.s += step;
            let now = leg.at(plan.s);
            let facing = plan.facing(now.heading);
            self.omega = normalize_angle(facing - self.theta) / dt;
            (self.x, self.y, self.theta) = (now.x, now.y, facing);
            self.since_last_node += step;
            self.charge = (self.charge - step * self.config.drain_per_metre).max(0.0);
            if step >= to_stop - 1e-9 {
                self.v = 0.0;
            }
            if plan.s < leg.length() - 1e-9 {
                return;
            }
            plan.legs.pop_front();
            plan.s = 0.0;
            if !plan.legs.is_empty() {
                return;
            }
        }

        if let Some(off) = self.nodes[0]
            .node_position
            .as_ref()
            .and_then(|p| off_heading(p, self.theta))
        {
            self.v = 0.0;
            if !halt {
                let speed = self.plans[0].angular_speed;
                self.turn(off, speed, dt);
            }
            return;
        }
        self.traverse();
    }

    /// Leaves the edge ahead and the node it leads to behind.
    fn traverse(&mut self) {
        self.plans.pop_front();
        self.edges.pop_front();
        if let Some(node) = self.nodes.pop_front() {
            self.reach(&node);
        }
    }

    fn turn(&mut self, off: f64, speed: f64, dt: f64) {
        let step = off.clamp(-speed * dt, speed * dt);
        self.theta = normalize_angle(self.theta + step);
        self.omega = step / dt;
    }

    /// The fastest the robot may drive for the next `dt` s so that it can keep every speed ahead of
    /// it, m/s, and how far it is to where it must stand, m: the end of its base, a
    /// node with an action that stops it, or a place it turns on the spot.
    fn speed_ahead(&self, dt: f64) -> (f64, f64) {
        let braking = self.config.acceleration;
        let mut limit = f64::INFINITY;
        let mut distance = 0.0;
        let mut facing: Option<f64> = None;
        for (i, (plan, node)) in self.plans.iter().zip(&self.nodes).enumerate() {
            for (j, leg) in plan.legs.iter().enumerate() {
                let turns = facing.is_some_and(|f| {
                    normalize_angle(plan.facing(leg.start().heading) - f).abs() > SMOOTH_RAD
                });
                if turns {
                    return (
                        limit
                            .min(slowing(0.0, braking, distance, dt))
                            .max(CREEP_MPS),
                        distance,
                    );
                }
                let cap = plan.speed_on(leg);
                limit = limit.min(slowing(cap, braking, distance, dt));
                distance += leg.length() - if i == 0 && j == 0 { plan.s } else { 0.0 };
                facing = Some(plan.facing(leg.end().heading));
            }
            let works = node.actions.iter().any(|a| {
                a.blocking_type.stops_driving()
                    && status(&self.action_states, &a.action_id).is_some_and(|s| !s.ended())
            });
            let turns = node
                .node_position
                .as_ref()
                .is_some_and(|p| off_heading(p, facing.unwrap_or(self.theta)).is_some());
            if works || turns {
                break;
            }
        }
        (
            limit
                .min(slowing(0.0, braking, distance, dt))
                .max(CREEP_MPS),
            distance,
        )
    }

    // --- What it reports ---------------------------------------------------

    /// Adds `error`, in place of an earlier one of its type.
    fn report(&mut self, error: Error) {
        self.clear_error(error.error_type);
        self.errors.push(error);
    }

    fn clear_error(&mut self, error_type: &str) {
        self.errors.retain(|e| e.error_type != error_type);
    }

    /// The part of the state whose changes are each a reason to send it.
    #[must_use]
    pub fn events(&self) -> Events {
        let base: f64 = self.plans.iter().map(Plan::left).sum();
        Events {
            maps: self
                .config
                .maps
                .iter()
                .map(super::roster::HeldMap::reported)
                .collect(),
            order_id: self.order_id.clone(),
            order_update_id: self.order_update_id,
            last_node_id: self.last_node_id.clone(),
            last_node_sequence_id: self.last_node_sequence_id,
            node_states: self
                .nodes
                .iter()
                .map(|n| NodeState {
                    node_id: n.node_id.clone(),
                    sequence_id: n.sequence_id,
                    node_descriptor: n.node_descriptor.clone(),
                    released: n.released,
                    node_position: n.node_position.clone(),
                })
                .collect(),
            edge_states: self
                .edges
                .iter()
                .map(|e| EdgeState {
                    edge_id: e.edge_id.clone(),
                    sequence_id: e.sequence_id,
                    edge_descriptor: e.edge_descriptor.clone(),
                    released: e.released,
                    trajectory: e.trajectory.clone(),
                })
                .collect(),
            loads: self.loads.clone(),
            driving: self.v > 0.0 || self.omega.abs() > 0.0,
            paused: self.paused,
            new_base_request: self.nodes.len() > self.plans.len()
                && self.canceling.is_empty()
                && base < NEW_BASE_M,
            action_states: self.action_states.clone(),
            instant_action_states: self.instant_action_states.clone(),
            operating_mode: self.mode,
            errors: self.errors.clone(),
            safety_state: SafetyState {
                active_emergency_stop: EmergencyStop::None,
                field_violation: false,
            },
            charging: self.charging,
        }
    }

    /// The state message that carries `events`, read off the robot just now.
    #[must_use]
    pub fn state(&self, header: Header, events: Events) -> State {
        // One that is lost says some place, which nobody may trust.
        let (x, y, theta) = if self.lost {
            (0.0, 0.0, 0.0)
        } else {
            (self.x, self.y, self.theta)
        };
        let backwards = self.hand_to.is_none() && self.plans.front().is_some_and(|p| p.backwards);
        State {
            header,
            power_supply: PowerSupply {
                state_of_charge: (!self.config.hide_charge).then_some(self.charge),
                charging: events.charging,
            },
            events,
            mobile_robot_position: MobileRobotPosition {
                x,
                y,
                theta,
                map_id: self.config.start.map.clone(),
                localized: !self.lost,
            },
            velocity: Velocity {
                vx: if backwards { -self.v } else { self.v },
                vy: 0.0,
                omega: self.omega,
            },
            distance_since_last_node: self.since_last_node,
        }
    }
}

/// The fastest a robot that brakes by `braking` may drive for `dt` s and still be down
/// to `to` after `distance` m: it brakes only from the end of those seconds on.
fn slowing(to: f64, braking: f64, distance: f64, dt: f64) -> f64 {
    if distance <= 0.0 {
        return to;
    }
    let lag = braking * dt;
    (lag * lag + to * to + 2.0 * braking * distance).sqrt() - lag
}

/// How far `facing` is from the heading `at` asks for; `None` where it asks for none
/// or is content.
fn off_heading(at: &NodePosition, facing: f64) -> Option<f64> {
    let off = normalize_angle(at.theta? - facing);
    let allowed = at.allowed_deviation_theta.unwrap_or(0.0).max(FACING_RAD);
    (off.abs() > allowed).then_some(off)
}

fn not_localized() -> Error {
    error(
        NOT_LOCALIZED,
        ErrorLevel::Fatal,
        "the robot does not know where it is",
        &[],
    )
}

fn reported(action: &Action, action_status: ActionStatus) -> ActionState {
    ActionState {
        action_id: action.action_id.clone(),
        action_type: action.action_type.clone(),
        action_descriptor: action.action_descriptor.clone(),
        action_status,
    }
}

fn status(states: &[ActionState], id: &str) -> Option<ActionStatus> {
    states
        .iter()
        .find(|s| s.action_id == id)
        .map(|s| s.action_status)
}

fn set(states: &mut [ActionState], id: &str, to: ActionStatus) {
    if let Some(state) = states.iter_mut().find(|s| s.action_id == id) {
        state.action_status = to;
    }
}

#[cfg(test)]
mod tests;
