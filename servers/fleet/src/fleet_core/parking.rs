//! Parking: sending idle and charged robots to wait nodes, and robots stuck behind
//! an idle one.

use super::dispatch::Unsent;
use super::keep_off::{KeepOff, off_nodes, sets_off_clear};
use super::{
    Alarm, AlarmCode, AlarmGrade, AlarmOrigin, AlarmRecovery, BTreeMap, BehindIdle, Bound,
    ChargeDone, DispatchIntent, FleetCore, GiveWayTo, HashMap, HashSet, Interrupt, InterruptIntent,
    ORDER_BEHIND_IDLE_CODE, ParkMove, Reach, RobotInput, RouteNode, TaskBinding, TaskSpec, Uuid,
    WAIT_RETRY_MS, WaitTier, WorkDone, WorldContext, alarm_params, may_be_sent, node_constraint,
};

/// Whether a robot sent to wait or to step aside may reach its place past
/// the node another robot's route ends at.
///
/// A place past such an end, or one only that end leads to, has the robot
/// hold the very node the other drives to, and once the other stands there,
/// shuts it in, to be let out only by moving the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OthersEnds {
    /// Keep those ends off: the place is reached without passing any.
    KeepOff,
    /// Take the place however it is reached.
    Pass,
}

/// How far (m) a node's least possible route cost must pass the best cost found
/// before the search for a wait node stops: the two are sums rounded apart, and
/// a node they put level must still be costed, as the lesser id wins a tie.
const COST_FLOOR_SLACK: f64 = 1e-6;

impl FleetCore {
    /// Move idle robots onto the new route network before a reserved swap
    /// (ADR-039 Amendment 4). A robot within its tolerance of the new network
    /// stays. One farther off drives, on the current world, to the nearest node
    /// that stands on the new network, when that route is within the park limit;
    /// the swap waits for it. A robot beyond the limit is left for the off-graph
    /// check after the swap. A move the robot answered for and did not take is
    /// re-emitted.
    pub(super) fn park_for_swap(&mut self, inputs: &[RobotInput]) -> Vec<DispatchIntent> {
        self.park_moves.retain(|robot, _| {
            inputs
                .iter()
                .find(|i| i.robot_id == *robot)
                .is_none_or(|i| !i.tripped)
        });
        let mut resend: Vec<(Uuid, ParkMove)> = self
            .park_moves
            .iter()
            .filter(|(robot, park)| {
                !park.accepted && self.may_send_own_move(**robot, park.task, inputs)
            })
            .map(|(robot, park)| (*robot, park.clone()))
            .collect();
        resend.sort_unstable_by_key(|(robot, _)| *robot);
        if self.reserved_world.is_some() {
            let busy = self.busy_robots();
            for input in inputs {
                if !Self::park_candidate(input, &busy) {
                    continue;
                }
                if let Some(node) = self.park_node_for(input) {
                    let park = ParkMove {
                        task: Uuid::new_v4(),
                        node,
                        accepted: false,
                        keeps_off_ends: false,
                        aside: false,
                    };
                    self.park_moves.insert(input.robot_id, park.clone());
                    resend.push((input.robot_id, park));
                }
            }
        }
        resend
            .into_iter()
            .filter_map(|(robot, park)| {
                let spec = self.park_spec(&park);
                Some(DispatchIntent {
                    robot_id: robot,
                    task_uuid: park.task,
                    spec: self.plan_and_attach_route(robot, spec, inputs)?,
                })
            })
            .collect()
    }

    /// Robots with work, a charge cycle, a park move, a move to a wait node or
    /// a rejoin: not free to be moved.
    pub(super) fn busy_robots(&self) -> HashSet<Uuid> {
        let mut busy = self.robots_sent_out();
        busy.extend(self.mission_robot.values());
        busy
    }

    /// The [busy robots](Self::busy_robots) but for those bound only to work that
    /// waits for their charge: free to be moved out of the way.
    pub(super) fn busy_in_the_way(&self, inputs: &[RobotInput]) -> HashSet<Uuid> {
        let bound: HashSet<Uuid> = self.mission_robot.values().copied().collect();
        let mut busy = self.robots_sent_out();
        busy.extend(&bound - &self.waiting_on_charge(inputs));
        busy
    }

    /// Robots that have or may have work (see [`Self::robots_with_work_out`]), those on a
    /// charge cycle or a move of the fleet's, and those that moved with no order, which a
    /// person may be driving.
    pub(super) fn robots_sent_out(&self) -> HashSet<Uuid> {
        self.charge_assignments
            .keys()
            .chain(self.park_moves.keys())
            .chain(self.wait_moves.keys())
            .chain(self.rejoin_moves.keys())
            .chain(self.uncommanded.keys().filter(|r| self.is_stray(**r)))
            .copied()
            .chain(self.robots_with_work_out())
            .collect()
    }

    /// Whether a robot is idle and free to be moved before a swap.
    pub(super) fn park_candidate(input: &RobotInput, busy: &HashSet<Uuid>) -> bool {
        input.available && !input.tripped && may_be_sent(input) && !busy.contains(&input.robot_id)
    }

    /// Whether some idle robot must first be moved onto the new network.
    pub(super) fn needs_parking(&self, inputs: &[RobotInput]) -> bool {
        let busy = self.busy_robots();
        inputs
            .iter()
            .any(|input| Self::park_candidate(input, &busy) && self.park_node_for(input).is_some())
    }

    /// The node an idle robot should be moved to before the swap, if any: the
    /// nearest (by route on the current world) node that stands on the new
    /// network, within the park limit, and is not inside a dock. `None` when the
    /// robot is already on the new network, has not localized, or no such node is
    /// near enough.
    ///
    /// A contact node is left out: a robot parked there stands in the equipment
    /// with no handshake under way. See ADR-094. So is a node a move may not end
    /// on, and one inside a zone routes keep out of.
    fn park_node_for(&self, input: &RobotInput) -> Option<String> {
        let (x, y) = input.place_now()?;
        let next = &self.reserved_world.as_ref()?.world.graph;
        let world = self.world.as_ref()?;
        let current = &world.graph;
        let tolerance = self.off_graph_tolerance(input);
        if next.distance_to_network(x, y)? <= tolerance {
            return None;
        }
        let starts = world.starts(input);
        current
            .nodes()
            .filter(|n| n.ends_moves() && !n.has_constraint(node_constraint::DOCK))
            .filter(|n| !world.kept_out(&n.id, false))
            .filter(|n| {
                next.distance_to_network(n.position.x, n.position.y)
                    .is_some_and(|d| d <= tolerance)
            })
            .filter_map(|n| {
                let length = starts
                    .iter()
                    .filter_map(|(start, lead)| {
                        let route = if *start == n.id {
                            0.0
                        } else {
                            world
                                .route_for(start, &n.id, &Reach::of(input))
                                .ok()?
                                .total_cost
                        };
                        Some(lead + route)
                    })
                    .min_by(f64::total_cmp)?;
                Some((length, n.id.clone()))
            })
            .filter(|(length, _)| *length <= self.park_limit_m)
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
            .map(|(_, id)| id)
    }

    /// The navigate spec of a park move or a wait move, with no route yet.
    fn park_spec(&self, park: &ParkMove) -> TaskSpec {
        let position = self
            .world
            .as_ref()
            .and_then(|w| w.graph.get_node(&park.node))
            .map(|n| (n.position.x, n.position.y));
        let mut spec =
            TaskSpec::new(park.task, "navigate").with_target(TaskBinding::node(park.node.clone()));
        if let Some((x, y)) = position {
            spec = spec
                .with_param("target_x", serde_json::json!(x))
                .with_param("target_y", serde_json::json!(y));
        }
        spec
    }

    /// Sends each robot that stands on a charger with no work, and no cycle of
    /// the fleet's, to the nearest free wait node, when the site says so
    /// (ADR-095). A move the robot answered for and did not take is re-emitted. A
    /// robot with no free wait node stays where it is and is tried again next
    /// tick, and no alarm stands for it while nobody needs its charger. Once a
    /// robot waits for a charger it stands on (see [`Self::waits_for_place_of`]),
    /// it goes to a plain node it may be left at, off that robot's way (see
    /// [`Self::resting_place`]); with none, the waiting robot's alarm names it (see
    /// [`CHARGE_WAITING_CODE`]). As many leave as robots wait. A move, whatever
    /// made it, that cannot go out yet, or whose node no route reaches any more, is
    /// let go and chosen again next tick. One that gives way (see [`Self::give_way`])
    /// is let go only for want of a route: the work its robot let go for it waits
    /// until it has ended, and let go sooner, would go out where the robots face each
    /// other. See ADR-103.
    ///
    /// [`CHARGE_WAITING_CODE`]: crate::fleet_core::CHARGE_WAITING_CODE
    ///
    /// None starts while a swap is reserved, the fleet stops or a hand-over is
    /// awaited, as with charge cycles, nor for a robot `given` work this tick.
    pub(super) fn send_charged_to_wait(
        &mut self,
        inputs: &[RobotInput],
        given: &HashSet<Uuid>,
    ) -> Vec<DispatchIntent> {
        self.wait_moves.retain(|robot, _| {
            inputs
                .iter()
                .find(|i| i.robot_id == *robot)
                .is_none_or(|i| !i.tripped)
        });
        let mut resend: Vec<(Uuid, ParkMove)> = self
            .wait_moves
            .iter()
            .filter(|(robot, wait)| {
                !wait.accepted && self.may_send_own_move(**robot, wait.task, inputs)
            })
            .map(|(robot, wait)| (*robot, wait.clone()))
            .collect();
        resend.sort_unstable_by_key(|(robot, _)| *robot);
        if self.site.charge_done == ChargeDone::WaitNode
            && self.reserved_world.is_none()
            && !self.stopping
            && !self.awaiting_handover
        {
            let busy = self.busy_robots();
            let mut sorted: Vec<&RobotInput> = inputs.iter().collect();
            sorted.sort_unstable_by_key(|i| i.robot_id);
            // The robots a charger is being cleared for already.
            let mut served = HashSet::new();
            for input in &sorted {
                if self.wait_moves.contains_key(&input.robot_id) && self.on_a_charger(input) {
                    served.extend(self.waits_for_place_of(input, inputs, &served));
                }
            }
            for input in sorted {
                if !Self::park_candidate(input, &busy)
                    || given.contains(&input.robot_id)
                    || !self.on_a_charger(input)
                {
                    continue;
                }
                let node = self.free_wait_node(input, inputs).or_else(|| {
                    let waiting = self.waits_for_place_of(input, inputs, &served)?;
                    let way = self.way_to_place_of(input, waiting, inputs);
                    let node = self.resting_place(input, inputs, &way)?;
                    tracing::info!(robot = %input.robot_id, %node, r#for = %waiting, "sending a charged robot off the charger another waits for to a plain node: no wait node is free");
                    served.insert(waiting);
                    Some(node)
                });
                if let Some(node) = node {
                    let wait = self.wait_move_keeping_off_ends(input, node);
                    self.wait_moves.insert(input.robot_id, wait.clone());
                    resend.push((input.robot_id, wait));
                }
            }
        }
        resend
            .into_iter()
            .filter_map(|(robot, wait)| {
                if wait.keeps_off_ends
                    && let Some(input) = inputs.iter().find(|i| i.robot_id == robot)
                {
                    self.keep_off_ends_now(input, wait.task);
                }
                let spec = self.park_spec(&wait);
                let (spec, unsent) = self.try_plan_route(robot, spec, inputs);
                match unsent {
                    None => {}
                    Some(Unsent::NotYet) if wait.aside => return None,
                    Some(Unsent::Refused) => return None,
                    Some(_) => {
                        // Kept, the move would keep the robot from work that sets off
                        // the other way, and from a node it can reach.
                        self.wait_moves.remove(&robot);
                        self.reroutes.remove(&wait.task);
                        return None;
                    }
                }
                Some(DispatchIntent {
                    robot_id: robot,
                    task_uuid: wait.task,
                    spec,
                })
            })
            .collect()
    }

    /// A robot that needs charging, is sent to no charger and could charge where
    /// `input`'s robot stands, with no other charger free for it, by the time it
    /// has waited; none of `served`. The one waiting longest, of two the lesser id.
    fn waits_for_place_of(
        &self,
        input: &RobotInput,
        inputs: &[RobotInput],
        served: &HashSet<Uuid>,
    ) -> Option<Uuid> {
        let mut waiting: Vec<(u64, &RobotInput)> = inputs
            .iter()
            .filter(|other| other.robot_id != input.robot_id && !served.contains(&other.robot_id))
            .filter_map(|other| Some((*self.charge_waiting_since.get(&other.robot_id)?, other)))
            .collect();
        waiting.sort_unstable_by_key(|(since, other)| (*since, other.robot_id));
        waiting
            .into_iter()
            .map(|(_, other)| other)
            .find(|other| {
                self.stands_where_charges(input, other)
                    && self.pick_free_charger(other, inputs).is_none()
            })
            .map(|other| other.robot_id)
    }

    /// The nodes `waiting` drives by from where it stands to where `input`'s robot
    /// stands, as its trip to that charger would.
    fn way_to_place_of(
        &self,
        input: &RobotInput,
        waiting: Uuid,
        inputs: &[RobotInput],
    ) -> Vec<String> {
        self.world
            .as_ref()
            .zip(inputs.iter().find(|i| i.robot_id == waiting))
            .and_then(|(world, waiting)| {
                let (x, y) = input.place()?;
                let place = world.node_at(x, y)?;
                let (from, _) = world.start_toward(waiting, place)?;
                world
                    .quickest_route_for(&from, place, &Reach::of(waiting))
                    .ok()
            })
            .map(|route| route.node_ids)
            .unwrap_or_default()
    }

    /// Adds the route ends other robots hold now to what `task`'s move keeps
    /// off. A move not taken goes out again ticks after it was chosen, and
    /// routes that came since may end on its way. What it kept off before stays
    /// kept off. Only for a move whose node was chosen keeping off route ends
    /// ([`ParkMove::keeps_off_ends`]). See ADR-103 D5.
    fn keep_off_ends_now(&mut self, input: &RobotInput, task: Uuid) {
        let ends = self.off_past_ends(input, &KeepOff::new());
        if !ends.is_empty() {
            self.reroutes.entry(task).or_default().extend(ends);
        }
    }

    /// A wait move for `input`'s robot to `node`, a node chosen as one reached
    /// without passing another robot's route end
    /// ([`OthersEnds::KeepOff`]): its route keeps off those ends too, as a way
    /// round does, and goes through them only where no way keeps off them.
    /// See ADR-103 D5.
    pub(super) fn wait_move_keeping_off_ends(
        &mut self,
        input: &RobotInput,
        node: String,
    ) -> ParkMove {
        let task = Uuid::new_v4();
        let off = self.off_past_ends(input, &KeepOff::new());
        if !off.is_empty() {
            self.reroutes.insert(task, off);
        }
        ParkMove {
            task,
            node,
            accepted: false,
            keeps_off_ends: true,
            aside: false,
        }
    }

    /// Where `robot` drives as `task`: the target of its work, of its park or
    /// wait move, or the node by the charger of its charge trip. `None` for a
    /// drive the fleet does not route.
    pub(super) fn drive_target(&self, robot: Uuid, task: Uuid) -> Option<String> {
        self.driving_task(task)
            .map(|(target, _)| target)
            .or_else(|| self.own_move(robot, task).map(|park| park.node.clone()))
            .or_else(|| self.charge_trip_to(robot, task))
    }

    /// The wait node nearest `input`'s robot by route that its model may wait on
    /// and no other robot stands on or is being sent to, nor any node that
    /// interferes with it (see [`NodePairs`](crate::node_pairs::NodePairs)), if
    /// any. A node set
    /// aside for its model comes before one any model may use, however much
    /// nearer that one is, so a robot waits by the work of its kind (see
    /// [`WaitTier`] and ADR-104). A charger's own place is never one: the move
    /// is there to clear the charger. Another robot is being sent to a node
    /// when its route, of whatever work, ends there; nor is one reached past
    /// such an end (see [`OthersEnds::KeepOff`]): a robot not in the way
    /// looks again later rather than be shut in.
    pub(super) fn free_wait_node(
        &self,
        input: &RobotInput,
        inputs: &[RobotInput],
    ) -> Option<String> {
        self.free_wait_node_where(
            input,
            inputs,
            &KeepOff::new(),
            OthersEnds::KeepOff,
            |_, _| true,
        )
    }

    /// [`Self::free_wait_node`] among the wait nodes `allowed` lets through,
    /// reached keeping off the nodes `off`, and the other robots' route ends
    /// as `ends` says.
    fn free_wait_node_where(
        &self,
        input: &RobotInput,
        inputs: &[RobotInput],
        off: &KeepOff,
        ends: OthersEnds,
        allowed: impl Fn(&WorldContext, &RouteNode) -> bool,
    ) -> Option<String> {
        self.free_place_where(input, inputs, off, false, ends, allowed)
    }

    /// `off` and, beyond that, the node each other robot's route ends at, but
    /// one `input`'s robot starts from: what a move keeps off so as not to
    /// pass another robot's route end. See [`OthersEnds`].
    fn off_past_ends(&self, input: &RobotInput, off: &KeepOff) -> KeepOff {
        let starts = self
            .world
            .as_ref()
            .map(|world| world.starts(input))
            .unwrap_or_default();
        let mut kept = off.clone();
        let ends = self
            .routes
            .iter()
            .filter(|(robot, _)| **robot != input.robot_id)
            .filter_map(|(_, route)| route.last())
            .filter(|end| !starts.iter().any(|(start, _)| start == *end));
        kept.extend(off_nodes(ends.cloned()));
        kept
    }

    /// Where `input`'s robot could be moved aside to now, were it in the way of another; `None`
    /// where it has nowhere to go or is not to be moved, as one of `busy`.
    pub(super) fn could_move_aside_to(
        &self,
        input: &RobotInput,
        inputs: &[RobotInput],
        busy: &HashSet<Uuid>,
    ) -> Option<String> {
        let (x, y) = input
            .place()
            .filter(|_| Self::park_candidate(input, busy))?;
        let at = self.world.as_ref()?.node_at(x, y);
        let elsewhere = |_: &WorldContext, node: &RouteNode| at != Some(node.id.as_str());
        let place = self.aside_place(input, inputs, &KeepOff::new(), elsewhere);
        place.map(|(node, _)| node)
    }

    /// Where `input`'s robot, in other robots' way, steps aside, with the nodes
    /// its move keeps off: a free wait node `allowed` lets through, then, on a
    /// site that lets robots step aside to plain nodes
    /// ([`GiveWayTo::FreeNode`]), a plain node, each first among the places
    /// reached without passing another robot's route end and only then among
    /// the rest. A robot shut in behind one that got through beats one left in
    /// the way. `None` where it has nowhere to go.
    pub(super) fn aside_place(
        &self,
        input: &RobotInput,
        inputs: &[RobotInput],
        off: &KeepOff,
        allowed: impl Fn(&WorldContext, &RouteNode) -> bool + Copy,
    ) -> Option<(String, KeepOff)> {
        [OthersEnds::KeepOff, OthersEnds::Pass]
            .into_iter()
            .find_map(|ends| {
                let node = self
                    .free_wait_node_where(input, inputs, off, ends, allowed)
                    .or_else(|| {
                        (self.site.give_way_to == GiveWayTo::FreeNode)
                            .then(|| self.free_place_where(input, inputs, off, true, ends, allowed))
                            .flatten()
                    })?;
                let off = match ends {
                    OthersEnds::KeepOff => self.off_past_ends(input, off),
                    OthersEnds::Pass => off.clone(),
                };
                Some((node, off))
            })
    }

    /// As [`Self::free_wait_node_where`], among the wait nodes or, with
    /// `plain`, among [`WorldContext::yield_nodes`], which any model may stand
    /// on.
    fn free_place_where(
        &self,
        input: &RobotInput,
        inputs: &[RobotInput],
        off: &KeepOff,
        plain: bool,
        ends: OthersEnds,
        allowed: impl Fn(&WorldContext, &RouteNode) -> bool,
    ) -> Option<String> {
        let world = self.world.as_ref()?;
        let starts = world.exits(input, Bound::Outside);
        if starts.is_empty() {
            return None;
        }
        let chargers: Vec<&str> = self
            .charger_stands
            .iter()
            .filter_map(|(node, _)| node.as_deref())
            .collect();
        let usable = |n: &&RouteNode| !chargers.contains(&n.id.as_str()) && allowed(world, n);
        let candidates: Vec<(WaitTier, &RouteNode)> = if plain {
            world
                .yield_nodes()
                .into_iter()
                .filter(usable)
                .map(|n| (WaitTier::Open, n))
                .collect()
        } else {
            world
                .wait_nodes()
                .into_iter()
                .filter(usable)
                .filter_map(|n| {
                    world
                        .wait_tier(n, input.model_id.as_deref())
                        .map(|tier| (tier, n))
                })
                .collect()
        };
        // Where the robot's model may wait nowhere, the robots that keep nodes
        // need not be read: each is a lookup, for each robot judged.
        if candidates.is_empty() {
            return None;
        }
        // The nodes other robots keep, each found once for all candidates.
        let kept: HashSet<&str> = inputs
            .iter()
            .filter(|other| other.robot_id != input.robot_id)
            .flat_map(|other| self.nodes_kept_by(other, world))
            .collect();
        // A park or a rejoin holds no route before it goes out.
        let to_go = |id: &str| {
            let moves = self.park_moves.iter().chain(&self.rejoin_moves);
            moves
                .filter(|(robot, _)| **robot != input.robot_id)
                .any(|(_, to)| to.node == id)
        };
        let taken = |id: &str| {
            kept.contains(id)
                || to_go(id)
                || self.wait_moves.values().any(|wait| wait.node == id)
                || self.routes.iter().any(|(robot, route)| {
                    *robot != input.robot_id && route.last().is_some_and(|last| last == id)
                })
        };
        // A node beside a taken one is no freer: the robot would stand short of
        // it for as long as the other stays. See ADR-105.
        let partners = world.node_pairs.partners();
        let free: Vec<(WaitTier, &RouteNode)> = candidates
            .into_iter()
            .filter(|(_, n)| {
                !taken(&n.id)
                    && !partners
                        .get(&n.id)
                        .into_iter()
                        .flatten()
                        .any(|partner| taken(partner))
            })
            .collect();
        let kept;
        let off = match ends {
            OthersEnds::KeepOff => {
                kept = self.off_past_ends(input, off);
                &kept
            }
            OthersEnds::Pass => off,
        };
        let starts: Vec<(&String, f64)> = starts
            .iter()
            .filter(|(start, _, from)| sets_off_clear(start, from.as_deref(), off))
            .map(|(start, lead, _)| (start, *lead))
            .collect();
        let off = &world.closed_by(off);
        // Routes are costed one tier at a time: a robot with a free node of its
        // own never pays for routes to the open ones.
        [WaitTier::Own, WaitTier::Open]
            .into_iter()
            .find_map(|tier| {
                let nodes = free.iter().filter(|(t, _)| *t == tier).map(|(_, n)| *n);
                Self::cheapest_by_route(world, input, &starts, off, nodes)
            })
    }

    /// Of `nodes`, the one `input`'s robot reaches at least cost from `starts`
    /// (each with the metres it drives to reach it), keeping off `off` (see
    /// [`WorldContext::closed_by`]); of two
    /// at one cost, the lesser id. None where it reaches none.
    ///
    /// The nodes are costed least possible cost first, and once that passes the
    /// best cost found no node left can be cheaper, so they are not costed: the
    /// node is the one costing every node would pick, at a route search for
    /// each. A node's least possible cost is the straight run from each start
    /// at [`cost_floor`], which no route can beat.
    fn cheapest_by_route<'w>(
        world: &WorldContext,
        input: &RobotInput,
        starts: &[(&String, f64)],
        off: &(Vec<String>, Vec<String>),
        nodes: impl Iterator<Item = &'w RouteNode>,
    ) -> Option<String> {
        let floor = |n: &RouteNode| {
            starts
                .iter()
                .filter_map(|(start, lead)| {
                    let at = &world.graph.get_node(start)?.position;
                    Some(lead + at.distance_to(&n.position) * world.cost_floor)
                })
                .min_by(f64::total_cmp)
        };
        let cost = |n: &RouteNode| {
            starts
                .iter()
                .filter_map(|(start, lead)| {
                    let route = if **start == n.id {
                        0.0
                    } else {
                        world
                            .route_keeping_off(start, &n.id, &Reach::of(input), off)
                            .ok()?
                            .total_cost
                    };
                    Some(lead + route)
                })
                .min_by(f64::total_cmp)
        };
        let mut ahead: Vec<(f64, &RouteNode)> =
            nodes.filter_map(|n| Some((floor(n)?, n))).collect();
        ahead.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.id.cmp(&b.1.id)));
        let mut best: Option<(f64, &str)> = None;
        for (least, n) in ahead {
            if best.is_some_and(|(cost, _)| least - COST_FLOOR_SLACK > cost) {
                break;
            }
            let Some(cost) = cost(n) else {
                continue;
            };
            if best.is_none_or(|(b, id)| {
                cost.total_cmp(&b)
                    .then_with(|| n.id.as_str().cmp(id))
                    .is_lt()
            }) {
                best = Some((cost, &n.id));
            }
        }
        best.map(|(_, id)| id.to_owned())
    }

    /// Sends each idle robot that stands where its model may not wait (a dock
    /// entry, a lane's end, wherever its work ended) to the nearest free wait
    /// node it may use, when the site says so, so it is not left in the way of
    /// the next robot. The move is the wait move a charged robot makes: it is
    /// called back at once when work comes on its way.
    ///
    /// Left where they are: a robot `given` work this tick, one that says it still
    /// runs a task, as one clearing a door for work called off, one on a charger
    /// (what follows a charge is the charge option's), one carrying a payload
    /// (the payload hold decides where it goes), one already on a wait node its
    /// model may use, and one not localized. With no free node the robot frees
    /// one where a robot of another model can wait elsewhere
    /// ([`Self::make_room`]); with none to free it goes to a plain node it may be
    /// left at ([`Self::resting_place`]), unless it stands on one, which ends the
    /// moves; and it looks again after [`WAIT_RETRY_MS`].
    ///
    /// None is moved while a swap is reserved, the fleet stops or a hand-over
    /// is awaited, as with the wait move after a charge. See ADR-104.
    ///
    /// The robots held with a payload that nobody has said a place for are sent first,
    /// whatever the site says of idle ones ([`Self::send_held_to_wait`]).
    ///
    /// Policy TP-11.
    pub(super) fn send_idle_to_wait(&mut self, inputs: &[RobotInput], given: &HashSet<Uuid>) {
        self.send_held_to_wait(inputs, given);
        if self.site.work_done != WorkDone::WaitNode
            || self.reserved_world.is_some()
            || self.stopping
            || self.awaiting_handover
        {
            return;
        }
        let now = self.clock.sim_time_ms();
        self.wait_retry.retain(|_, at| now < *at);
        let retry = &self.wait_retry;
        self.may_step_aside
            .retain(|robot| retry.contains_key(robot));
        let mut sorted: Vec<&RobotInput> = inputs.iter().collect();
        sorted.sort_unstable_by_key(|i| i.robot_id);
        let mut busy = self.busy_robots();
        for input in sorted {
            if !Self::park_candidate(input, &busy)
                || given.contains(&input.robot_id)
                || !input.localized
                || input.reported_executing.is_some()
                || input.reported_load == Some(true)
                || self.remembers_payload(input.robot_id)
                || self.wait_retry.contains_key(&input.robot_id)
                || self.on_a_charger(input)
                || self.on_a_wait_node(input)
            {
                continue;
            }
            let Some(node) = self.free_wait_node(input, inputs) else {
                let freed = self.make_room(input, inputs, given, &busy);
                self.wait_retry.insert(input.robot_id, now + WAIT_RETRY_MS);
                if self.may_be_moved_aside(input, inputs) {
                    self.may_step_aside.insert(input.robot_id);
                }
                if freed.is_none()
                    && !self.rests(input)
                    && let Some(node) = self.resting_place(input, inputs, &[])
                {
                    if !self.waits_to_set_off(input.robot_id) {
                        tracing::info!(robot = %input.robot_id, node = %node, "sending a robot done with its work to a plain node: no wait node is free");
                    }
                    let wait = self.wait_move_keeping_off_ends(input, node);
                    self.wait_moves.insert(input.robot_id, wait);
                    busy.insert(input.robot_id);
                }
                busy.extend(freed);
                continue;
            };
            if !self.waits_to_set_off(input.robot_id) {
                tracing::info!(robot = %input.robot_id, node = %node, "sending a robot done with its work to a wait node");
            }
            let wait = self.wait_move_keeping_off_ends(input, node);
            self.wait_moves.insert(input.robot_id, wait);
            busy.insert(input.robot_id);
        }
    }

    /// The plain node `input`'s robot, with no wait node to go to, may be left at
    /// with nothing to do: the nearest free one that [rests a
    /// robot](WorldContext::rests_a_robot), on no other robot's route nor among
    /// `off`, and reached without passing the end of a route. `None` where there is
    /// none, or the site sends robots to wait nodes only
    /// ([`GiveWayTo::WaitNode`]). See ADR-104.
    fn resting_place(
        &self,
        input: &RobotInput,
        inputs: &[RobotInput],
        off: &[String],
    ) -> Option<String> {
        if self.site.give_way_to != GiveWayTo::FreeNode {
            return None;
        }
        let on_a_way = |node: &str| {
            self.routes.iter().any(|(robot, route)| {
                *robot != input.robot_id && route.iter().any(|on_it| on_it == node)
            })
        };
        self.free_place_where(
            input,
            inputs,
            &KeepOff::new(),
            true,
            OthersEnds::KeepOff,
            |world, n| world.rests_a_robot(n) && !off.contains(&n.id) && !on_a_way(&n.id),
        )
    }

    /// Whether `input`'s robot stands on a plain node it may be left at.
    fn rests(&self, input: &RobotInput) -> bool {
        let world = self.world.as_ref().zip(input.place_now());
        world.is_some_and(|(world, (x, y))| {
            world
                .node_at(x, y)
                .and_then(|at| world.graph.get_node(at))
                .is_some_and(|n| {
                    world.rests_a_robot(n) && world.yield_nodes().iter().any(|y| y.id == n.id)
                })
        })
    }

    /// Whether a held robot would have `input`'s robot moved aside, to whatever
    /// node its way leaves (see [`Self::push_idle_blockers`]).
    fn may_be_moved_aside(&self, input: &RobotInput, inputs: &[RobotInput]) -> bool {
        let Some((x, y)) = input.place_now() else {
            return false;
        };
        self.site.give_way_to == GiveWayTo::FreeNode
            && self
                .aside_place(input, inputs, &KeepOff::new(), |world, n| {
                    world.node_at(x, y) != Some(n.id.as_str())
                })
                .is_some()
    }

    /// Frees a wait node for `input`'s robot, which finds none: of the idle
    /// robots of other models standing on wait nodes its model may wait on, the
    /// one nearest it that has another free wait node of its own to go to is
    /// sent there, and the robot takes the node it leaves once it looks again.
    ///
    /// A wait node listed for several models goes to whichever robot reaches it
    /// first, so a model that may wait anywhere — a robot moved aside into
    /// another kind's wait zone stays there — would otherwise keep the nodes of
    /// one that may wait only there, and leave a robot of that kind standing
    /// where its work ended, in the way of the next. The robot with somewhere
    /// else to go gives way. One of the same model is never moved: it would
    /// only take a node of the same kind. With none to move the robot stays.
    /// See ADR-104.
    ///
    /// `busy` = the robots not free to be moved (see [`Self::busy_robots`]).
    /// Returns the robot moved, busy from now on.
    fn make_room(
        &mut self,
        input: &RobotInput,
        inputs: &[RobotInput],
        given: &HashSet<Uuid>,
        busy: &HashSet<Uuid>,
    ) -> Option<Uuid> {
        let world = self.world.as_ref()?;
        let from = input.place_now()?;
        let mut standing: Vec<(f64, Uuid, String)> = inputs
            .iter()
            .filter(|other| {
                other.robot_id != input.robot_id
                    && other.model_id != input.model_id
                    && Self::park_candidate(other, busy)
                    && !given.contains(&other.robot_id)
                    && other.reported_load != Some(true)
                    && !self.remembers_payload(other.robot_id)
            })
            .filter_map(|other| {
                let (x, y) = other.place_now()?;
                let at = world.node_at(x, y)?;
                let node = world.graph.get_node(at)?;
                let waits_there = world
                    .wait_nodes
                    .binary_search_by(|id| id.as_str().cmp(at))
                    .is_ok()
                    && world.wait_tier(node, input.model_id.as_deref()).is_some();
                waits_there.then(|| {
                    let away = (node.position.x - from.0).hypot(node.position.y - from.1);
                    (away, other.robot_id, at.to_owned())
                })
            })
            .collect();
        standing.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        for (_, robot, at) in standing {
            let Some(other) = inputs.iter().find(|i| i.robot_id == robot) else {
                continue;
            };
            let Some(node) = self.free_wait_node_where(
                other,
                inputs,
                &KeepOff::new(),
                OthersEnds::KeepOff,
                |_, n| n.id != at,
            ) else {
                continue;
            };
            tracing::info!(robot = %robot, node = %node, freed = %at, r#for = %input.robot_id, "moving an idle robot to another wait node to free one for a robot with none");
            let wait = self.wait_move_keeping_off_ends(other, node);
            self.wait_moves.insert(robot, wait);
            return Some(robot);
        }
        None
    }

    /// Whether `input`'s robot stands on a wait node its model may wait on.
    pub(super) fn on_a_wait_node(&self, input: &RobotInput) -> bool {
        let Some((world, (x, y))) = self.world.as_ref().zip(input.place_now()) else {
            return false;
        };
        // Standing on a node is having reached it, and a robot has reached only
        // the node it stands at.
        world
            .node_at(x, y)
            .filter(|at| {
                world
                    .wait_nodes
                    .binary_search_by(|id| id.as_str().cmp(at))
                    .is_ok()
            })
            .and_then(|at| world.graph.get_node(at))
            .is_some_and(|n| world.wait_tier(n, input.model_id.as_deref()).is_some())
    }

    /// Keeps the drives held back behind idle robots with no wait node to go
    /// to (see [`Self::plan_route_round_idle`]), logging each once when it
    /// starts waiting, and raises [`ORDER_BEHIND_IDLE_CODE`], naming those
    /// robots, once one has waited past the drive-stall limit.
    ///
    /// Held, the drive waits where its robot is, free for other work, rather
    /// than drive up to them and stand in the way of others. The wait mostly
    /// ends on its own: one of them takes work, or a wait node frees and it
    /// goes there. The alarm is for a person only where it does not, and
    /// clears itself once no drive waits so long.
    pub(super) fn judge_behind_idle(
        &mut self,
        held: &[(Uuid, Vec<Uuid>)],
        planned: &HashSet<Uuid>,
        inputs: &[RobotInput],
    ) {
        let now_ms = self.clock.sim_time_ms();
        let mut kept: HashMap<Uuid, BehindIdle> = HashMap::new();
        for (task, robots) in held {
            let since_ms = if let Some(before) = self.behind_idle.get(task) {
                before.since_ms
            } else {
                tracing::info!(%task, ?robots, "drive held: every route to its target runs through idle robots with no wait node to go to; it goes once one moves");
                now_ms
            };
            kept.insert(
                *task,
                BehindIdle {
                    since_ms,
                    robots: robots.clone(),
                    retry_ms: now_ms + WAIT_RETRY_MS,
                },
            );
        }
        for (task, before) in &self.behind_idle {
            if !kept.contains_key(task) && !planned.contains(task) && self.waits_to_start(*task) {
                kept.insert(*task, before.clone());
            }
        }
        self.behind_idle = kept;

        let code = AlarmCode::new(ORDER_BEHIND_IDLE_CODE);
        let mut overdue: Vec<(&Uuid, &BehindIdle)> = self
            .behind_idle
            .iter()
            .filter(|(_, b)| now_ms.saturating_sub(b.since_ms) >= self.drive_stall_timeout_ms)
            .collect();
        let transition = if overdue.is_empty() {
            self.alarms.clear(&code, "fleet", now_ms)
        } else {
            overdue.sort_unstable_by_key(|(_, b)| b.since_ms);
            let robots = overdue.iter().flat_map(|(_, b)| b.robots.clone());
            let mut robots: Vec<Uuid> = robots.collect();
            robots.sort_unstable();
            robots.dedup();
            let names: Vec<String> = robots
                .iter()
                .map(|robot| {
                    inputs
                        .iter()
                        .find(|i| i.robot_id == *robot)
                        .and_then(|i| i.serial_number.clone())
                        .unwrap_or_else(|| robot.to_string())
                })
                .collect();
            let mut params = self.orders_held_back(overdue.iter().map(|(task, _)| **task));
            params.extend(alarm_params([
                ("limit_s", (self.drive_stall_timeout_ms / 1000).to_string()),
                ("holders", names.join(", ")),
            ]));
            self.alarms.raise(
                Alarm::new(
                    ORDER_BEHIND_IDLE_CODE,
                    AlarmGrade::Warning,
                    "a drive has waited past the drive-stall limit: every route to its target runs \
                     through idle robots with no wait node to go to — it goes once one of them \
                     takes work or a wait node frees; if none does, move them or free a wait node \
                     they may use",
                    "fleet",
                    now_ms,
                )
                .with_params(params)
                .with_recovery(AlarmRecovery::Auto)
                .with_origin(AlarmOrigin::Control),
            )
        };
        if let Some(t) = transition {
            self.emit_alarm_transition(t);
        }
    }

    /// Whether `task` is a drive held back behind idle robots with no wait node
    /// to go to that is left out of allocation this tick: every one of them
    /// still stands so (`idle`), and it is not yet due to be offered again.
    /// Offered every tick, it would keep a robot it is given to from other work
    /// while it waits; offered again now and then, a robot freed elsewhere since
    /// may find a way round them.
    pub(super) fn still_behind_idle(
        &self,
        task: Uuid,
        idle: &BTreeMap<String, Uuid>,
        now_ms: u64,
    ) -> bool {
        self.behind_idle.get(&task).is_some_and(|held| {
            now_ms < held.retry_ms
                && held
                    .robots
                    .iter()
                    .all(|robot| idle.values().any(|r| r == robot))
        })
    }

    /// The nodes idle robots with no wait node to go to stand on, each with its
    /// robot, and the nodes beside them, which they hold as well: a robot that
    /// found no free wait node when its work ended, unless it would step aside to
    /// a plain node for a held robot, one in a held robot's way
    /// that no node clears it for (see [`Self::push_idle_blockers`]), and
    /// one a drive was taken back from behind (see
    /// [`Self::take_back_behind_idle`]).
    /// Nothing moves them until one takes work or a wait node frees, so a drive
    /// sent through them would only stand behind them, in the way of others.
    /// See ADR-104.
    pub(super) fn idle_with_nowhere(&self, inputs: &[RobotInput]) -> BTreeMap<String, Uuid> {
        let Some(world) = self.world.as_ref() else {
            return BTreeMap::new();
        };
        let busy = self.busy_robots();
        let partners = world.node_pairs.partners();
        let mut idle = BTreeMap::new();
        let mut sorted: Vec<&RobotInput> = inputs.iter().collect();
        sorted.sort_unstable_by_key(|i| i.robot_id);
        for input in sorted {
            let robot = input.robot_id;
            let at = input.place_now().and_then(|(x, y)| world.node_at(x, y));
            let nowhere = self.unpushed.contains(&robot)
                || (self.wait_retry.contains_key(&robot)
                    && !self.may_step_aside.contains(&robot)
                    && !self.on_a_wait_node(input))
                || self
                    .stood_in_the_way
                    .get(&robot)
                    .is_some_and(|node| at == Some(node.as_str()));
            if !nowhere || !Self::park_candidate(input, &busy) {
                continue;
            }
            let Some(at) = at else {
                continue;
            };
            for node in std::iter::once(at)
                .chain(partners.get(at).into_iter().flatten().map(String::as_str))
            {
                idle.entry(node.to_owned()).or_insert(robot);
            }
        }
        idle
    }

    /// Takes back the drive of each robot held behind idle robots with nowhere
    /// to go (see [`Self::idle_with_nowhere`]) that it can neither go round
    /// (see [`Self::reroute_blocked`]) nor wait out: the idle robots would
    /// move once they take work, and the work they would take may be this very
    /// drive. Taken back once it has waited past the drive-stall limit, where
    /// it may change course (see [`Self::where_course_changes`]), it is offered
    /// again, and as the idle robots now count as having nowhere to go, no robot
    /// behind them is given it but they are (see [`Self::plan_route_round_idle`]).
    ///
    /// Only a drive whose mission has done none of its work and was not named
    /// for its robot is taken back, and only when one of the idle robots can do
    /// it now, one that broke it off itself once it has waited (ADR-116): a robot carrying the
    /// payload, or named, is the only one that can,
    /// and taken back with no robot to take it on, it would only go back to the
    /// robot it came from. See ADR-104.
    pub(super) fn take_back_behind_idle(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        let busy = self.busy_robots();
        let still: HashSet<Uuid> = self.world.as_ref().map_or_else(HashSet::new, |world| {
            inputs
                .iter()
                .filter(|i| Self::park_candidate(i, &busy))
                .filter(|i| {
                    self.stood_in_the_way.get(&i.robot_id).is_some_and(|node| {
                        i.place()
                            .is_some_and(|(x, y)| world.node_at(x, y) == Some(node.as_str()))
                    })
                })
                .map(|i| i.robot_id)
                .collect()
        });
        self.stood_in_the_way
            .retain(|robot, _| still.contains(robot));
        if self.no_way_round.is_empty() {
            return Vec::new();
        }
        let now = self.clock.sim_time_ms();
        let nowhere: HashSet<Uuid> = self.idle_with_nowhere(inputs).into_values().collect();
        let views = self.robot_views(inputs, false);
        let mut held: Vec<Uuid> = self.no_way_round.iter().copied().collect();
        held.sort_unstable();
        let mut cancels = Vec::new();
        for robot in held {
            let Some(wait) = self.node_waits.get(&robot) else {
                continue;
            };
            let holders = wait.holders.clone();
            let waited = self
                .node_wait_since
                .get(&robot)
                .map_or(0, |(_, since)| now.saturating_sub(*since));
            let (Some(task), Some(input)) = (
                self.route_heads.get(&robot).map(|head| head.task),
                inputs.iter().find(|i| i.robot_id == robot),
            ) else {
                continue;
            };
            if holders.is_empty()
                || !holders.iter().all(|h| nowhere.contains(h))
                || waited < self.drive_stall_timeout_ms
                || self.cancel_out(task)
                || self.remembers_payload(robot)
                || input.reported_load == Some(true)
            {
                continue;
            }
            let Some(needs) = self.unstarted_needs(task) else {
                continue;
            };
            let can = |h: &Uuid| {
                !self.waits_for_work_again(task, *h)
                    && views.iter().any(|v| {
                        v.robot_id == *h && needs.iter().all(|cap| v.capabilities.has(cap.as_str()))
                    })
            };
            if !holders.iter().any(can)
                || !self.may_change_course(input, true)
                || self.where_course_changes(input, task) != Some(true)
            {
                continue;
            }
            tracing::info!(%robot, %task, ?holders, "a drive held behind idle robots with nowhere to go is taken back, to be offered again");
            let world = self.world.as_ref();
            for holder in &holders {
                let at = inputs
                    .iter()
                    .find(|i| i.robot_id == *holder)
                    .and_then(RobotInput::place)
                    .and_then(|(x, y)| world?.node_at(x, y));
                if let Some(at) = at {
                    self.stood_in_the_way.insert(*holder, at.to_owned());
                }
            }
            self.take_backs.insert(task, robot);
            self.note_course_change(input, Some(task));
            cancels.push(InterruptIntent {
                robot_id: robot,
                interrupt: Interrupt::CancelTask { task_id: task },
            });
        }
        cancels
    }
}

#[cfg(test)]
mod tests;
