//! One task as a VDA 5050 order: what to send, and what the robot's reports say
//! became of it. No I/O and no clock: the caller sends, waits and sends again.
//!
//! The fleet releases a route piece by piece (ADR-103); the standard calls the
//! released part the base and the rest the horizon, and grows the base by order
//! updates. Orders travel at most once (level 0 in MQTT), so any may be lost. Hence:
//!
//! - An update starts at the last node of the base before it, so a robot that
//!   missed one can take none after it. The next update is made only once the
//!   robot reports holding the last.
//! - Until it does, the same message goes out again. A robot that has it already
//!   ignores the copy, as long as its content is the same.
//! - What the robot may drive is what it says it holds, never what was sent.

use probe_fleet_interface::CHARGE_ENDED;
use uuid::Uuid;

use crate::messages::{
    Action, ActionParameter, ActionState, ActionStatus, BlockingType, Edge, Header, Node,
    NodePosition, Order, OrientationType, PowerSupply, RobotError, State, Trajectory,
};
use crate::work::{CANCEL_ORDER, ORDER_ID, START_CHARGING, STOP_CHARGING, instant};

/// A node of the route, as the layout has it.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteNode {
    pub id: String,
    pub x: f64,
    pub y: f64,
    /// The heading the robot must stand in; `None` leaves it to the robot.
    pub theta: Option<f64>,
}

/// How the robot is turned while it drives a link.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Heading {
    /// To the map, rad: for a robot that moves in any direction.
    Map(f64),
    /// To the path, rad: 0 forward, pi backward.
    Path(f64),
}

/// The link from one route node to the next.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RouteLink {
    pub id: String,
    /// m/s.
    pub max_speed: Option<f64>,
    pub heading: Option<Heading>,
    /// `None` on a straight link.
    pub curve: Option<Trajectory>,
}

/// The way a task drives, every node and link of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    /// The map the coordinates are on, by the name the robot knows it.
    pub map_id: String,
    /// The first node is the place the robot stands on, off every node, and the
    /// first link the straight way from there: the fleet's route starts at the
    /// second. The standard has a robot refuse an order whose first node it does not
    /// stand on.
    pub lead_in: bool,
    pub nodes: Vec<RouteNode>,
    /// One fewer than the nodes.
    pub links: Vec<RouteLink>,
}

/// Why a route makes no order.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RouteError {
    #[error("the route has no node")]
    Empty,
    #[error("the route has {nodes} nodes and {links} links between them")]
    Links { nodes: usize, links: usize },
    #[error("the route is too long to number")]
    TooLong,
}

/// What a report says became of the order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing: the robot has not said it holds the order.
    Unheard,
    /// The robot refused the message sent last, for the reason it names.
    Refused(String),
    /// The robot carries the order out.
    UnderWay,
    /// Every node is traversed and every action finished.
    Done,
    /// An action failed, for the reason the robot gives.
    Failed(String),
    /// The robot gave the order up as told to.
    Cancelled,
    /// The robot no longer holds the order, and nobody told it to give it up: a
    /// person took it over, or it restarted.
    Dropped,
}

/// The error types by which a robot refuses an order or an update of one.
const REFUSALS: [&str; 14] = [
    "VALIDATION_FAILURE",
    "UNSUPPORTED_PARAMETER",
    "INVALID_ORDER_ACTION",
    "OUTDATED_ORDER_UPDATE",
    "SAME_ORDER_UPDATE_ID",
    "ORDER_UPDATE_FOLLOWING_CANCEL",
    "INSUFFICIENT_MEMORY",
    "OTHER_ORDER_ACTIVE",
    "START_NODE_OUT_OF_RANGE",
    "NO_ROUTE_TO_TARGET",
    "MOBILE_ROBOT_NOT_AVAILABLE",
    "UNKNOWN_MAP_ID",
    "ORIENTATION_UNREACHABLE",
    "NODE_UNREACHABLE",
];

/// The message sent last: which update it is and which stretch it releases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Sent {
    update: u32,
    /// The route index it starts at: the end of the base before it.
    from: u32,
    /// The route index of the last node it releases.
    until: u32,
}

/// What the order id of a route with a [lead-in](Route::lead_in) ends in: a
/// restarted fleet reads from it which node its own route starts at.
const LEAD_IN: &str = ".in";

/// Percent: a robot that ends its charge with as much did so for being full.
const FULL_PERCENT: f64 = 95.0;

/// The most nodes an order taken up from a robot's report may have. A route is
/// tens of nodes; a number read off a broken report must not size a list.
const MOST_NODES: u32 = 10_000;

/// The fewest nodes a message can have and still take the robot on: the one it was
/// released to, the next, and one not released.
pub const LEAST_NODES: u32 = 3;

/// What the id of the action that has the robot charge ends in: the report may leave out
/// what type an action is.
const CHARGING: &str = ".charging";

/// The charge an order asks for, which goes on once nothing is left of the order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Charge {
    /// The order asks for none.
    None,
    Asked,
    /// The robot charges.
    On,
}

/// The instant action that gives the order up.
#[derive(Debug, Clone)]
struct Cancel {
    id: String,
    /// It ends the charge that the order has begun, not the order.
    ends_charge: bool,
    /// How many went before it that the robot refused, or that named no order.
    before: u32,
    /// The robot refused it too, and goes on with the order.
    refused: bool,
    /// The robot is at it or one before it. Read only once one named no order.
    at_it: bool,
}

/// Asks for the order's end of which one named no order, and may still be on its way.
///
/// MQTT keeps the order of messages on one topic alone, and the standard does not have a robot
/// ignore an instant action it gets twice: a copy that comes after the robot's next order ends
/// that. So each ask has an id of its own from there on. Once the robot is through with the
/// last and at none before it, those have come, or never will.
#[derive(Debug, Clone)]
struct Loose {
    /// The ask sent last.
    id: String,
    /// How many were sent.
    sent: u32,
}

/// A task under way as an order.
///
/// Route indices going in and coming out count the fleet's own route, without a
/// lead-in.
#[derive(Debug, Clone)]
pub struct OrderBook {
    id: String,
    route: Route,
    /// How many nodes come before the fleet's route: 1 with a lead-in.
    lead: u32,
    /// Whether the route past the base is known well enough to release more of it:
    /// not on an order taken up from a report, until [`Self::learn`].
    known: bool,
    /// Done on the route's last node, in this order.
    actions: Vec<Action>,
    last: u32,
    sent: Sent,
    /// Whether the robot has reported holding `sent`.
    held: bool,
    /// Whether it ever reported holding the order.
    taken: bool,
    /// How far the fleet has released, which may be past `sent`.
    released: u32,
    /// The route index of the last node the robot traversed.
    reached: Option<u32>,
    /// The id of the instant action that told the robot to give the order up.
    cancel: Option<Cancel>,
    /// The asks for the order's end that could end the robot's next one instead.
    loose: Option<Loose>,
    charge: Charge,
    /// The most nodes a message may have.
    most: u32,
    /// The most nodes the robot may hold.
    limit: u32,
    /// The first number to ask for the order's end by, and the charge's: a fleet run before
    /// has used those below, and a robot ignores one it has refused.
    ask_from: (u32, u32),
}

/// The order id of a task's `attempt`: each try is an order of its own, so a
/// late report of an earlier one is told apart.
///
/// It says the index of the order's last node too, and a mark of the node itself. A
/// robot keeps the id once nothing is left of the order, and a fleet that starts then
/// has only this to tell one driven to its end from one given up: see
/// [`finished_in`]. The mark is short, for a robot may limit how long an id is.
#[must_use]
pub fn order_id(task: Uuid, attempt: u32, last: u32, end: &str) -> String {
    format!("{task}.{attempt}.{last}.{:08x}", mark(end))
}

/// FNV-1a, 32 bits: the same in every version of the fleet, as the ids outlive it.
fn mark(node_id: &str) -> u32 {
    node_id.bytes().fold(0x811c_9dc5, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}

/// What an [`order_id`] says.
struct Named {
    task: Uuid,
    attempt: u32,
    last: u32,
    end: u32,
}

/// Reads an [`order_id`]; `None` for another fleet's order.
fn named(order_id: &str) -> Option<Named> {
    let own = order_id.strip_suffix(LEAD_IN).unwrap_or(order_id);
    let mut parts = own.split('.');
    let named = Named {
        task: Uuid::parse_str(parts.next()?).ok()?,
        attempt: parts.next()?.parse().ok()?,
        last: parts.next()?.parse().ok()?,
        end: u32::from_str_radix(parts.next()?, 16).ok()?,
    };
    parts.next().is_none().then_some(named)
}

/// The task and the try an [`order_id`] names; `None` for another fleet's order.
#[must_use]
pub fn task_of(order_id: &str) -> Option<(Uuid, u32)> {
    named(order_id).map(|named| (named.task, named.attempt))
}

/// The task whose order `state`'s robot has carried out to its end, read from the
/// report alone; `None` while something is left of it, or when it ended otherwise.
#[must_use]
pub fn finished_in(state: &State) -> Option<Uuid> {
    let named = named(&state.order_id)?;
    let ours = format!("{}.", state.order_id);
    // Until the robot traverses a node of the order, its last node is still one of the
    // order before, which may have the same number.
    let mut actions = state.action_states.iter();
    let did_any = actions.any(|a| a.action_id.starts_with(&ours));
    let arrived = moved_from_its_work(state, did_any)
        || mark(&state.last_node_id) == named.end
            && (named.last == 0 || named.last.checked_mul(2) == Some(state.last_node_sequence_id));
    // A charge begun is not done: the fleet ends it, unless the battery is full.
    let done = match charge_of(state) {
        Some(charge) => {
            let over = matches!(charge, ActionStatus::Finished | ActionStatus::Failed);
            over && state
                .power_supply
                .is_some_and(|p| !p.charging && is_full(p))
        }
        None => state
            .action_states
            .iter()
            .filter(|a| a.action_id.starts_with(&ours))
            .all(|a| a.action_status == ActionStatus::Finished),
    };
    let left = !state.node_states.is_empty() || !state.edge_states.is_empty();
    (arrived && done && !left).then_some(named.task)
}

/// Whether `state`'s robot, which `did_any` actions of the order, is one a person drove away
/// from where it did them: it names no last node any more. What it says of the actions still
/// tells how they went. With none of them nothing tells that it was there.
const fn moved_from_its_work(state: &State, did_any: bool) -> bool {
    did_any && state.last_node_id.is_empty()
}

/// What the ids of the instant actions that end an order and a charge have after its id.
const CANCEL: &str = "cancel";
const UNCHARGE: &str = "uncharge";

/// The id of the ask for the end of `order` that has `before` others before it.
fn ask_id(order: &str, what: &str, before: u32) -> String {
    if before == 0 {
        format!("{order}.{what}")
    } else {
        format!("{order}.{what}.{before}")
    }
}

/// The first number `state`'s robot can still be asked by for the end of its order.
fn unasked(state: &State, what: &str) -> u32 {
    let first = ask_id(&state.order_id, what, 0);
    let listed = state.instant_action_states.iter().filter_map(|a| {
        let number = match a.action_id.strip_prefix(&first)? {
            "" => 0,
            rest => rest.strip_prefix('.')?.parse::<u32>().ok()?,
        };
        let refused = a.action_status == ActionStatus::Failed;
        Some(number.saturating_add(u32::from(refused)))
    });
    listed.max().unwrap_or(0)
}

/// What `state`'s robot lists of each ask by `what` for the end of `order`.
fn asks<'a>(
    state: &'a State,
    order: &str,
    what: &str,
) -> impl Iterator<Item = ActionStatus> + use<'a> {
    let first = ask_id(order, what, 0);
    let listed = state.instant_action_states.iter().filter(move |a| {
        let rest = a.action_id.strip_prefix(&first);
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    });
    listed.map(|a| a.action_status)
}

/// Whether a robot is through with an action, carried out or not.
const fn over(status: ActionStatus) -> bool {
    matches!(status, ActionStatus::Finished | ActionStatus::Failed)
}

/// Whether `state`'s robot is through with what a fleet run asked of it by `what` for the
/// end of `order`, carried out or refused; `None` when it lists no such ask.
fn through_with(state: &State, order: &str, what: &str) -> Option<bool> {
    asks(state, order, what)
        .map(|status| matches!(status, ActionStatus::Finished | ActionStatus::Failed))
        .reduce(|all, this| all && this)
}

/// Whether `state`'s robot is still at a fleet run's ask to give its order up.
#[must_use]
pub fn at_cancel_in(state: &State) -> bool {
    through_with(state, &state.order_id, CANCEL) == Some(false)
}

/// A cancel `state`'s robot lists and is not through with, whichever order it was sent for and
/// whoever sent it.
#[must_use]
pub fn open_cancel_in(state: &State) -> Option<&ActionState> {
    state.instant_action_states.iter().find(|a| {
        // The type may be left out of the list.
        let cancels =
            a.action_type.as_deref() == Some(CANCEL_ORDER) || cancelled_by(&a.action_id).is_some();
        cancels && !over(a.action_status)
    })
}

/// The task whose order the cancel of this id was sent for; `None` for one of others.
#[must_use]
pub fn cancelled_by(action_id: &str) -> Option<Uuid> {
    let (order, _) = action_id.split_once(&format!(".{CANCEL}"))?;
    task_of(order).map(|(task, _)| task)
}

/// Whether a fleet run asked `state`'s robot to give its order up, whatever became of it.
#[must_use]
pub fn called_off_in(state: &State) -> bool {
    through_with(state, &state.order_id, CANCEL).is_some()
}

/// Whether a fleet run asked `state`'s robot to give its order up, or to end the charge it
/// is on for it, and the robot did not refuse: the order is to end, whoever asked.
#[must_use]
pub fn gives_up_in(state: &State) -> bool {
    [CANCEL, UNCHARGE].iter().any(|what| {
        let mut asked = asks(state, &state.order_id, what);
        asked.any(|status| status != ActionStatus::Failed)
    })
}

/// How an order ended that its robot did not carry out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CutShort {
    /// A fleet run told the robot to give it up, or to end its charge.
    Told,
    /// The robot let it go, with no word of why.
    LetGo,
    /// Its charge ended with nobody asking for that, or never began, for this reason.
    Charge(String),
}

/// The task and try of this fleet's order that `state`'s robot no longer holds and did not
/// carry out, with how it ended; `None` when that cannot be told from the report, or not
/// yet. Told only of an order that ended short of its last node, where nothing of its work
/// is done, and of a charge, which leaves no payload anywhere. A charge nobody tells the end
/// of goes on for the fleet: the robot gets no work, wherever it stands by now, and no other
/// gets its charger.
#[must_use]
pub fn cut_short_in(state: &State) -> Option<(Uuid, u32, CutShort)> {
    cut_short_once_still(state).filter(|_| !state.driving)
}

/// What [`cut_short_in`] will tell of `state`'s robot once that stands.
#[must_use]
pub fn cut_short_once_still(state: &State) -> Option<(Uuid, u32, CutShort)> {
    let named = named(&state.order_id)?;
    let ours = format!("{}.", state.order_id);
    let mut actions = state.action_states.iter();
    let begun =
        actions.any(|a| a.action_id.starts_with(&ours) && a.action_status != ActionStatus::Failed);
    if !state.node_states.is_empty() || !state.edge_states.is_empty() {
        return None;
    }
    let through = |what| through_with(state, &state.order_id, what);
    let charge = charge_action(state);
    let charges = state.power_supply.is_none_or(|p| p.charging);
    if charge.is_some_and(|a| a.action_status == ActionStatus::Finished) {
        let told = through(UNCHARGE).or_else(|| through(CANCEL));
        let over = !charges && told != Some(false);
        let how = match told {
            Some(_) => CutShort::Told,
            None => CutShort::Charge(CHARGE_ENDED.to_owned()),
        };
        return over.then_some((named.task, named.attempt, how));
    }
    // Refused, it was not what ended the work that failed.
    let failed = !begun
        && state
            .action_states
            .iter()
            .any(|a| a.action_id.starts_with(&ours));
    let cancelled = asks(state, &state.order_id, CANCEL).any(|s| s == ActionStatus::Finished);
    let told = through(CANCEL).filter(|_| cancelled || !failed);
    // Moved by hand it may name no last node. The number of that stays (6.6.7), unless it is
    // none of this order's: then nothing tells whether the work that failed was under way.
    let unnamed = state.last_node_id.is_empty() && failed;
    let at_end = mark(&state.last_node_id) == named.end
        || unnamed && state.last_node_sequence_id == 2 * named.last;
    let unplaced = unnamed && !numbers_a_node(state.last_node_sequence_id, named.last);
    if begun || told == Some(false) || unplaced {
        return None;
    }
    let how = match (at_end, told) {
        (false, Some(_)) => CutShort::Told,
        (false, None) => CutShort::LetGo,
        // At its end nothing tells how far a pick or a drop got. A charge got nowhere.
        (true, Some(_)) if charge.is_some() && !charges => CutShort::Told,
        (true, Some(_)) => return None,
        (true, None) => CutShort::Charge(why_failed(charge.filter(|_| failed && !charges)?)),
    };
    Some((named.task, named.attempt, how))
}

/// Whether `number` can be that of a node of an order whose last node is `last`. The number of
/// a node the robot does not name may be anything, by the standard's table of the state.
const fn numbers_a_node(number: u32, last: u32) -> bool {
    number.is_multiple_of(2) && number / 2 <= last
}

/// What the robot says of the action by which this fleet's order has it charge.
fn charge_of(state: &State) -> Option<ActionStatus> {
    charge_action(state).map(|a| a.action_status)
}

/// The action by which this fleet's order has the robot charge, as it lists it.
fn charge_action(state: &State) -> Option<&ActionState> {
    let id = format!("{}{CHARGING}", state.order_id);
    state.action_states.iter().find(|a| a.action_id == id)
}

/// Why the robot says `action`, which failed, did.
fn why_failed(action: &ActionState) -> String {
    let why = action.action_result.clone().filter(|why| !why.is_empty());
    why.unwrap_or_else(|| "the robot gives no reason".to_owned())
}

fn is_full(power: PowerSupply) -> bool {
    power.state_of_charge.is_some_and(|c| c >= FULL_PERCENT)
}

/// Whether the robot charges as an order of this fleet's asked it to.
#[must_use]
pub fn charges_for_order(state: &State) -> bool {
    charge_of(state).is_some() && state.power_supply.is_some_and(|p| p.charging)
}

impl OrderBook {
    /// Whether an action of `action_type` is done on the order's last node.
    #[must_use]
    pub fn does(&self, action_type: &str) -> bool {
        self.actions.iter().any(|a| a.action_type == action_type)
    }

    /// The order for `task`, released up to the route node at `released`; `actions`
    /// are done on the last node. Each is given the id the robot reports it by.
    ///
    /// # Errors
    ///
    /// [`RouteError`] when the route is not one a robot could drive.
    pub fn new(
        task: Uuid,
        attempt: u32,
        route: Route,
        mut actions: Vec<Action>,
        released: u32,
    ) -> Result<Self, RouteError> {
        if route.nodes.is_empty() {
            return Err(RouteError::Empty);
        }
        if route.links.len() + 1 != route.nodes.len() {
            return Err(RouteError::Links {
                nodes: route.nodes.len(),
                links: route.links.len(),
            });
        }
        let last = u32::try_from(route.nodes.len() - 1)
            .ok()
            .filter(|last| last.checked_mul(2).is_some())
            .ok_or(RouteError::TooLong)?;
        let mut id = order_id(task, attempt, last, &route.nodes[last as usize].id);
        if route.lead_in {
            id.push_str(LEAD_IN);
        }
        let lead = u32::from(route.lead_in);
        let mut charge = Charge::None;
        for (i, action) in actions.iter_mut().enumerate() {
            action.action_id = format!("{id}.{i}");
            if action.action_type == START_CHARGING {
                action.action_id = format!("{id}{CHARGING}");
                charge = Charge::Asked;
            }
        }
        let until = released.saturating_add(lead).min(last);
        Ok(Self {
            id,
            route,
            lead,
            known: true,
            actions,
            last,
            sent: Sent {
                update: 0,
                from: 0,
                until,
            },
            held: false,
            taken: false,
            released: until,
            reached: None,
            cancel: None,
            loose: None,
            charge,
            most: u32::MAX,
            limit: u32::MAX,
            ask_from: (0, 0),
        })
    }

    /// Keeps each message to a robot that takes `most` nodes of an order within half of
    /// that: it may count what it still holds beside what it is sent. The rest of the
    /// route goes out as it drives. A fleet that restarts meanwhile does not find the
    /// whole way in the robot's report, and has to give the order up and out again.
    pub fn limit_nodes(&mut self, most: Option<u32>) {
        self.most = most.map_or(u32::MAX, |most| (most / 2).max(LEAST_NODES));
        self.limit = most.map_or(u32::MAX, |most| most.max(LEAST_NODES));
        if !self.taken && self.sent.update == 0 {
            self.sent.until = self.sent.until.min(self.furthest_released_from(0));
        }
    }

    /// The last node a message that starts at `from` may release. One not released is left
    /// after it where the route goes on: with nothing ahead, the robot would be done.
    fn furthest_released_from(&self, from: u32) -> u32 {
        let end = self.furthest_from(from);
        if end < self.last { end - 1 } else { end }
    }

    /// The last node of a message that starts at `from`.
    fn furthest_from(&self, from: u32) -> u32 {
        from.saturating_add(self.most - 1).min(self.last)
    }

    /// The order `state`'s robot carries, taken up from its report alone, as after a
    /// fleet restart; `None` when it is not an order of this fleet's.
    ///
    /// The report names the nodes ahead but not where they are, so the order can be
    /// followed and cancelled at once and released further only after
    /// [`Self::learn`]. Its end is read from its id: a robot told to give it up may
    /// report only the nodes to where it stops, and arriving there is not the end.
    #[must_use]
    pub fn resumed(state: &State) -> Option<Self> {
        let Named { last, end, .. } = named(&state.order_id)?;
        let left = || state.node_states.iter().map(|n| n.sequence_id / 2);
        let next = left().min();
        if last > MOST_NODES || left().max().is_some_and(|furthest| furthest > last) {
            return None;
        }
        // A number past the end is one of the order before: it traversed none of this one.
        let at = state.last_node_sequence_id / 2;
        let at = if at > last { 0 } else { at };
        let traversed = next.map_or(at, |next| next.saturating_sub(1));
        let until = state
            .node_states
            .iter()
            .filter(|n| n.released)
            .map(|n| n.sequence_id / 2)
            .max()
            .unwrap_or(traversed);
        let blank = RouteNode {
            id: String::new(),
            x: 0.0,
            y: 0.0,
            theta: None,
        };
        let mut nodes = vec![blank; last as usize + 1];
        // Before it traverses a node of this order, its last one is of the order before.
        if traversed < last || mark(&state.last_node_id) == end {
            nodes[traversed as usize].id.clone_from(&state.last_node_id);
        }
        for node in &state.node_states {
            nodes[(node.sequence_id / 2) as usize]
                .id
                .clone_from(&node.node_id);
        }
        let ours = format!("{}.", state.order_id);
        let actions = state
            .action_states
            .iter()
            .filter(|a| a.action_id.starts_with(&ours))
            .map(|a| Action {
                action_type: a.action_type.clone().unwrap_or_default(),
                action_id: a.action_id.clone(),
                blocking_type: BlockingType::Hard,
                action_parameters: Vec::new(),
            })
            .collect();
        let lead_in = state.order_id.ends_with(LEAD_IN);
        let charge = charge_of(state).map_or(Charge::None, |_| Charge::Asked);
        Some(Self {
            id: state.order_id.clone(),
            route: Route {
                map_id: String::new(),
                lead_in,
                links: vec![RouteLink::default(); last as usize],
                nodes,
            },
            lead: u32::from(lead_in),
            known: until == last,
            actions,
            last,
            sent: Sent {
                update: state.order_update_id,
                from: until,
                until,
            },
            held: true,
            taken: true,
            released: until,
            reached: None,
            cancel: None,
            loose: None,
            charge,
            most: u32::MAX,
            limit: u32::MAX,
            ask_from: (unasked(state, CANCEL), unasked(state, UNCHARGE)),
        })
    }

    /// The nodes from the end of the base to the order's end, by id: what
    /// [`Self::learn`] needs the places of. `None` when nothing is missing, or what
    /// is cannot be had: an action still in the horizon goes out again with every
    /// update, and the report does not say its parameters.
    #[must_use]
    pub fn unknown_ahead(&self) -> Option<Vec<String>> {
        (!self.known && self.actions.is_empty()).then(|| {
            self.route.nodes[self.sent.until as usize..]
                .iter()
                .map(|n| n.id.clone())
                .collect()
        })
    }

    /// Takes the places of the nodes [`Self::unknown_ahead`] named, and the links
    /// between them. A route of another length is left.
    pub fn learn(&mut self, ahead: Route) {
        let from = self.sent.until as usize;
        if self.known || ahead.nodes.len() != self.route.nodes.len() - from {
            return;
        }
        self.route.map_id = ahead.map_id;
        self.route.nodes.splice(from.., ahead.nodes);
        self.route.links.splice(from.., ahead.links);
        self.known = true;
    }

    /// Whether the fleet has released more than the robot can be told.
    #[must_use]
    pub const fn cannot_grow(&self) -> bool {
        !self.known && self.released > self.sent.until
    }

    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Whether the robot has ever said it holds the order.
    #[must_use]
    pub const fn taken(&self) -> bool {
        self.taken
    }

    /// Whether the robot has been told to give the order up.
    #[must_use]
    pub const fn cancelling(&self) -> bool {
        self.cancel.is_some()
    }

    /// Whether the robot has yet to report holding the message sent last, so the
    /// caller sends it again.
    #[must_use]
    pub const fn awaits_word(&self) -> bool {
        !self.held && self.cancel.is_none()
    }

    /// The route index of the last node the robot says it may drive to; `None`
    /// until it says it holds the order.
    #[must_use]
    pub const fn released_to_robot(&self) -> Option<u32> {
        match (self.held, self.taken) {
            (true, _) => Some(self.sent.until.saturating_sub(self.lead)),
            // It holds the update before: this one starts where that one ends.
            (false, true) => Some(self.sent.from.saturating_sub(self.lead)),
            (false, false) => None,
        }
    }

    /// The route index of the node the robot drives to next, the route's length once
    /// it traversed the last; `None` until it says it holds the order.
    #[must_use]
    pub fn next(&self) -> Option<u32> {
        let next = self.reached.map_or(0, |reached| reached + 1);
        self.taken.then(|| next.saturating_sub(self.lead))
    }

    /// Releases the route up to the node at `until`. A release never shrinks: the
    /// robot may have driven it already.
    pub fn release(&mut self, until: u32) {
        let until = until.saturating_add(self.lead).min(self.last);
        self.released = self.released.max(until);
    }

    /// Moves on to the next update if there is more to release, the robot holds the
    /// last and has room for more; says whether it did, and the caller then sends
    /// [`message`](Self::message).
    pub fn advance(&mut self) -> bool {
        let more = self.known && self.released > self.sent.until;
        if !self.held || self.cancel.is_some() || !more {
            return false;
        }
        let next = self.reached.map_or(0, |reached| reached + 1);
        let left = (self.sent.until + 1).saturating_sub(next);
        let added = self.furthest_from(self.sent.until) - self.sent.until;
        if left.saturating_add(added) > self.limit {
            return false;
        }
        self.sent = Sent {
            update: self.sent.update + 1,
            from: self.sent.until,
            until: self
                .released
                .min(self.furthest_released_from(self.sent.until)),
        };
        self.held = false;
        true
    }

    /// The message to send now. Called again before the robot answers, it gives
    /// the same content under the header given.
    #[must_use]
    pub fn message(&self, header: Header) -> Order {
        let first = self.sent.from;
        let end = self.furthest_from(first);
        let nodes = (first..=end).map(|i| self.node(i)).collect();
        let edges = (first..end).map(|i| self.edge(i)).collect();
        Order {
            header,
            order_id: self.id.clone(),
            order_update_id: self.sent.update,
            nodes,
            edges,
        }
    }

    fn node(&self, i: u32) -> Node {
        let node = &self.route.nodes[i as usize];
        Node {
            node_id: node.id.clone(),
            sequence_id: 2 * i,
            released: i <= self.sent.until,
            // Sent to a robot too that does not list it: one that finds its own way has
            // nothing else to find the node by.
            node_position: Some(NodePosition {
                x: node.x,
                y: node.y,
                theta: node.theta.map(wrapped),
                map_id: self.route.map_id.clone(),
            }),
            actions: if i == self.last {
                self.actions.clone()
            } else {
                Vec::new()
            },
        }
    }

    fn edge(&self, i: u32) -> Edge {
        let link = &self.route.links[i as usize];
        let (orientation, orientation_type) = match link.heading {
            Some(Heading::Map(rad)) => (Some(wrapped(rad)), Some(OrientationType::Global)),
            // How the standard reads a heading that names no type.
            Some(Heading::Path(rad)) => (Some(wrapped(rad)), None),
            None => (None, None),
        };
        Edge {
            edge_id: link.id.clone(),
            sequence_id: 2 * i + 1,
            // An edge is released only with the node at its end.
            released: i < self.sent.until,
            maximum_speed: link.max_speed,
            orientation,
            orientation_type,
            trajectory: link.curve.clone(),
            actions: Vec::new(),
        }
    }

    /// Whether the robot refused to give the order up, and still has it.
    #[must_use]
    pub fn cancel_refused(&self) -> bool {
        self.cancel.as_ref().is_some_and(|cancel| cancel.refused)
    }

    /// Whether an ask for the order's end that names none may still get to the robot. Until
    /// the robot is through with the last, it is to have no other order.
    #[must_use]
    pub const fn cancel_on_its_way(&self) -> bool {
        self.loose.is_some()
    }

    /// Whether the robot is at such an ask, so another would only be one more on its list.
    #[must_use]
    pub fn at_loose_cancel(&self) -> bool {
        self.cancel.as_ref().is_some_and(|cancel| cancel.at_it)
    }

    /// How many such asks were sent since the robot was last through with one.
    #[must_use]
    pub fn loose_cancels(&self) -> u32 {
        self.loose.as_ref().map_or(0, |loose| loose.sent)
    }

    /// Whether the robot charges as the order asked. The task lasts on though nothing is
    /// left of the order.
    #[must_use]
    pub fn charging(&self) -> bool {
        self.charge == Charge::On
    }

    /// The instant action that tells the robot to give the order up, or to end the charge
    /// once that is all there is of it. Asked for again, it is the same action, so one
    /// that got through is not done twice, until the robot refuses it.
    ///
    /// `names_order` says whether the robot takes the id of the order with it. Without, each
    /// ask is an action of its own: see [`Self::cancel_on_its_way`].
    pub fn cancel(&mut self, names_order: bool) -> Action {
        let ends_charge = self.charging();
        let loose = self.loose.is_some() || !ends_charge && !names_order;
        self.cancel.take_if(|c| c.ends_charge != ends_charge);
        let (what, before) = if ends_charge {
            (UNCHARGE, self.ask_from.1)
        } else {
            (CANCEL, self.ask_from.0)
        };
        let cancel = self.cancel.get_or_insert_with(|| Cancel {
            id: ask_id(&self.id, what, before),
            ends_charge,
            before,
            refused: false,
            at_it: false,
        });
        if std::mem::take(&mut cancel.refused) || loose {
            cancel.before += 1;
            cancel.id = ask_id(&self.id, what, cancel.before);
        }
        if loose {
            let sent = self.loose.as_ref().map_or(0, |loose| loose.sent);
            self.loose = Some(Loose {
                id: cancel.id.clone(),
                sent: sent + 1,
            });
        }
        if ends_charge {
            return instant(STOP_CHARGING, cancel.id.clone());
        }
        let mut action = instant(CANCEL_ORDER, cancel.id.clone());
        if names_order {
            action.action_parameters.push(ActionParameter {
                key: ORDER_ID.to_owned(),
                value: self.id.clone().into(),
            });
        }
        action
    }

    /// Reads what `state`'s robot says of the asks that may end another order than this.
    pub fn note_loose(&mut self, state: &State) {
        if self.loose.is_none() && !self.at_loose_cancel() {
            return;
        }
        if let Some(cancel) = &mut self.cancel {
            cancel.at_it = [CANCEL, UNCHARGE]
                .iter()
                .any(|what| asks(state, &self.id, what).any(|status| !over(status)));
        }
        // At one before the last, it may end the order the robot has once it is through.
        if self.at_loose_cancel() {
            return;
        }
        let mut listed = state.instant_action_states.iter();
        self.loose
            .take_if(|loose| listed.any(|a| a.action_id == loose.id && over(a.action_status)));
    }

    /// Whether `state`'s robot drives an order of this id by another way: one sent before
    /// under the same task and try, which got there after all. What is left of the two may
    /// be the same: then so is all the robot has yet to drive.
    #[must_use]
    pub fn goes_another_way_in(&self, state: &State) -> bool {
        let (nodes, links) = (&self.route.nodes, &self.route.links);
        state.order_id == self.id
            && (state.node_states.iter().any(|left| {
                let node = nodes.get((left.sequence_id / 2) as usize);
                node.is_none_or(|node| node.id != left.node_id)
            }) || state.edge_states.iter().any(|left| {
                let link = links.get((left.sequence_id / 2) as usize);
                link.is_none_or(|link| link.id != left.edge_id)
            }))
    }

    /// Reads a report and says what became of the order.
    pub fn read(&mut self, state: &State) -> Outcome {
        self.note_loose(state);
        if state.order_id != self.id {
            if self.taken {
                return if self.cancel.is_some() {
                    Outcome::Cancelled
                } else {
                    Outcome::Dropped
                };
            }
            return match self.refusal(&state.errors) {
                Some(why) => Outcome::Refused(why),
                None => self.cancelled_unheard(state),
            };
        }
        self.taken = true;
        self.take_base(state);
        self.note_progress(state);

        let cleared = state.node_states.is_empty() && state.edge_states.is_empty();
        if self.charge != Charge::None
            && let Some(outcome) = self.read_charge(state, cleared)
        {
            return outcome;
        }
        if cleared && self.arrived(state) && self.all_actions(state, ActionStatus::Finished) {
            return Outcome::Done;
        }
        let busy = state.action_states.iter().any(|a| {
            !matches!(
                a.action_status,
                ActionStatus::Finished | ActionStatus::Failed
            )
        });
        if let Some(cancel) = &mut self.cancel {
            // A robot told to give up says so by clearing the order and letting its
            // actions end, whatever becomes of the instant action itself.
            let mut listed = state.instant_action_states.iter();
            let answer = listed.find(|a| a.action_id == cancel.id);
            let at_it = asks(state, &self.id, CANCEL).any(|status| !over(status));
            if cleared && !busy && !state.driving && !at_it {
                return Outcome::Cancelled;
            }
            // Kept though the list is cleared of it.
            cancel.refused |= answer.is_some_and(|a| a.action_status == ActionStatus::Failed);
            return Outcome::UnderWay;
        }
        // Told to by the run before, while this one had taken the order up.
        if cleared
            && !self.arrived(state)
            && let Some(through) = through_with(state, &self.id, CANCEL)
        {
            let over = through && !busy && !state.driving;
            // Refused, it was not what ended the work that failed.
            let mut asked = asks(state, &self.id, CANCEL);
            if over
                && !asked.any(|status| status == ActionStatus::Finished)
                && let Some(why) = self.failure(state)
            {
                return Outcome::Failed(why);
            }
            return if over {
                Outcome::Cancelled
            } else {
                Outcome::UnderWay
            };
        }
        // Told by the run before to give the order up, a robot says that what it had yet to
        // begin failed. It is read once the robot is through with that.
        let mut asked = asks(state, &self.id, CANCEL);
        let giving_up = !cleared && asked.any(|status| status != ActionStatus::Failed);
        if !giving_up && let Some(why) = self.failure(state) {
            return Outcome::Failed(why);
        }
        if cleared && !self.arrived(state) {
            return Outcome::Dropped;
        }
        if !self.held
            && let Some(why) = self.refusal(&state.errors)
        {
            return Outcome::Refused(why);
        }
        Outcome::UnderWay
    }

    /// Reads what became of the charge once the robot is at the charger; `None` before.
    /// The robot is done with the action as soon as it charges, and the fleet with the
    /// task only once it ends the charge, or the robot does with its battery full.
    fn read_charge(&mut self, state: &State, cleared: bool) -> Option<Outcome> {
        let power = state.power_supply.filter(|_| cleared);
        if power.is_some_and(|p| p.charging) {
            self.charge = Charge::On;
            if let Some(cancel) = self.cancel.as_mut().filter(|c| c.ends_charge) {
                // Through with it and charging all the same, it needs another as well.
                let mut listed = state.instant_action_states.iter();
                cancel.refused |= listed.any(|a| {
                    let over = matches!(
                        a.action_status,
                        ActionStatus::Finished | ActionStatus::Failed
                    );
                    a.action_id == cancel.id && over
                });
            }
            return Some(Outcome::UnderWay);
        }
        if let (Charge::On, Some(power)) = (self.charge, power) {
            return Some(if self.cancel.is_some() {
                Outcome::Cancelled
            } else if is_full(power) {
                Outcome::Done
            } else {
                Outcome::Failed(CHARGE_ENDED.to_owned())
            });
        }
        // Full already, it had no charge to begin, or was through with it before a report
        // got here.
        let over = matches!(
            charge_of(state),
            Some(ActionStatus::Finished | ActionStatus::Failed)
        );
        let there = self.cancel.is_none() && self.arrived(state);
        if over && there && power.is_some_and(is_full) {
            return Some(Outcome::Done);
        }
        // Begun, by its word, with no word yet that it charges. The fleet watches the
        // battery, and calls off a charge that does not raise it.
        let begun = cleared && charge_of(state) == Some(ActionStatus::Finished);
        (begun && self.cancel.is_none()).then_some(Outcome::UnderWay)
    }

    /// Reads which update the robot holds and how far that releases it. What was sent
    /// last is held once both match. A robot that holds another base than that, as
    /// one an earlier fleet run released further, is gone on with from what it holds:
    /// an update made from anywhere else is one it cannot take.
    fn take_base(&mut self, state: &State) {
        if state.order_update_id < self.sent.update {
            return;
        }
        let numbers = |released: bool| {
            let nodes = state.node_states.iter();
            nodes
                .filter(move |n| n.released == released)
                .map(|n| n.sequence_id / 2)
        };
        // With none of the base left, it ended before the first node of the horizon, or
        // where the robot stands with none of that either.
        let ahead = numbers(false).min().map(|next| next.saturating_sub(1));
        let base = numbers(true).max().or(ahead);
        let base = base
            .unwrap_or(state.last_node_sequence_id / 2)
            .min(self.last);
        if state.order_update_id != self.sent.update || base != self.sent.until {
            self.sent = Sent {
                update: state.order_update_id,
                from: base,
                until: base,
            };
            self.released = self.released.max(base);
            self.known |= base == self.last;
        }
        self.held = true;
    }

    /// The order given up before the robot ever said it held it: done once the
    /// robot has dealt with the instant action.
    fn cancelled_unheard(&self, state: &State) -> Outcome {
        let dealt_with = self.cancel.as_ref().is_some_and(|cancel| {
            state.instant_action_states.iter().any(|a| {
                a.action_id == cancel.id
                    && matches!(
                        a.action_status,
                        ActionStatus::Finished | ActionStatus::Failed
                    )
            })
        });
        if dealt_with {
            Outcome::Cancelled
        } else {
            Outcome::Unheard
        }
    }

    /// Reads how far the robot has got from the nodes it has left. Its last node's
    /// number may still be the one of an order before this until it traverses a
    /// node of this one.
    fn note_progress(&mut self, state: &State) {
        let next = state.node_states.iter().map(|n| n.sequence_id / 2).min();
        let reached = match next {
            Some(next) => next.checked_sub(1),
            None if self.arrived(state) => Some(self.last),
            None => return,
        };
        self.reached = self.reached.max(reached.map(|i| i.min(self.last)));
    }

    fn arrived(&self, state: &State) -> bool {
        let end = &self.route.nodes[self.last as usize].id;
        // The end of an order taken up from a report may be known by its mark alone.
        let there = if end.is_empty() {
            named(&self.id).is_some_and(|named| named.end == mark(&state.last_node_id))
        } else {
            state.last_node_id == *end
        };
        let does_any = !self.actions.is_empty();
        there && (self.last == 0 || state.last_node_sequence_id == 2 * self.last)
            || moved_from_its_work(state, does_any)
                && self.all_actions(state, ActionStatus::Finished)
    }

    /// Whether the robot of `state`, which has nothing left of the order, let it go before
    /// it came to the order's last node: the actions are done there, so none of them was
    /// begun, whatever the robot says became of them. Always so with no action to do.
    ///
    /// With `gap`, a time in which it was not heard, one may have come there unseen that names
    /// no last node by now, and gives a number for it that is none of the order's.
    #[must_use]
    pub fn let_go_short(&self, state: &State, gap: bool) -> bool {
        let unseen = gap
            && state.last_node_id.is_empty()
            && !numbers_a_node(state.last_node_sequence_id, self.last);
        let came = self.reached == Some(self.last)
            || state.order_id == self.id
                && (unseen || state.last_node_sequence_id == 2 * self.last);
        let left = !state.node_states.is_empty() || !state.edge_states.is_empty();
        !left && (self.actions.is_empty() || !came)
    }

    fn all_actions(&self, state: &State, status: ActionStatus) -> bool {
        self.actions.iter().all(|sent| {
            state
                .action_states
                .iter()
                .any(|a| a.action_id == sent.action_id && a.action_status == status)
        })
    }

    /// Why an action of the order failed. One that waits to be told to try again
    /// has failed too: the fleet asks for no action to wait so.
    fn failure(&self, state: &State) -> Option<String> {
        state
            .action_states
            .iter()
            .filter(|a| {
                self.actions
                    .iter()
                    .any(|sent| sent.action_id == a.action_id)
            })
            .find(|a| {
                matches!(
                    a.action_status,
                    ActionStatus::Failed | ActionStatus::Retriable
                )
            })
            .map(why_failed)
    }

    /// Why the robot refused the message sent last. Only an error that names this
    /// order counts: one left from an order before stands until the robot takes
    /// a new one.
    fn refusal(&self, errors: &[RobotError]) -> Option<String> {
        errors
            .iter()
            .filter(|e| REFUSALS.contains(&e.error_type.as_str()))
            .find(|e| {
                let names = |key: &str| {
                    e.error_references
                        .iter()
                        .find(|r| r.reference_key == key)
                        .map(|r| r.reference_value.as_str())
                };
                names("orderId") == Some(self.id.as_str())
                    && names("orderUpdateId").is_none_or(|u| u == self.sent.update.to_string())
            })
            .map(|e| match &e.error_description {
                Some(text) if !text.is_empty() => format!("{}: {text}", e.error_type),
                _ => e.error_type.clone(),
            })
    }
}

/// `rad` within the `[-pi, pi]` the standard takes angles in.
fn wrapped(rad: f64) -> f64 {
    use std::f64::consts::{PI, TAU};
    if (-PI..=PI).contains(&rad) {
        rad
    } else {
        (rad + PI).rem_euclid(TAU) - PI
    }
}

/// A clamped NURBS with its knots spread over `[0, 1]`, as the standard has them.
/// Scaling the knots leaves the curve where it was. `None` when they span nothing.
#[must_use]
pub fn trajectory(
    degree: u32,
    knots: &[f64],
    control_points: Vec<crate::messages::ControlPoint>,
) -> Option<Trajectory> {
    let (first, last) = (*knots.first()?, *knots.last()?);
    let span = last - first;
    (span.is_finite() && span > 0.0).then(|| Trajectory {
        degree,
        knot_vector: knots
            .iter()
            .map(|k| ((k - first) / span).clamp(0.0, 1.0))
            .collect(),
        control_points,
    })
}

#[cfg(test)]
mod tests;
