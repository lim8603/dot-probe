//! Rejoining: robots off the route graph or stranded on it, and the move that
//! brings them back.

use super::{
    Alarm, AlarmCode, AlarmGrade, AlarmOrigin, AlarmRecovery, BTreeMap, BTreeSet, DispatchIntent,
    FleetCore, HashSet, Kinematics, OFF_GRAPH_CODE, ParkMove, REJOIN_AFTER_AUTO_MS,
    REJOIN_MAX_OFF_AXIS_RAD, REJOIN_REACH_M, ReportedAlarm, RobotAnnounce, RobotInput,
    RobotRunState, RobotTaskEvent, STRANDED_ON_LINK_CODE, TaskBinding, TaskSpec, Uuid,
    alarm_params, clear_apart, has_size,
};
use crate::place_check::off;

/// Where a robot off the network is brought back onto it. See ADR-107.
#[derive(Debug, Clone)]
struct RejoinTo {
    node: String,
    /// m from the robot to the node.
    distance: f64,
    /// rad the node lies off the robot's fore-and-aft axis, either way.
    off_axis: f64,
}

/// An off-graph verdict's fallback sentence and the values the console words it with.
type OffGraphText = (String, BTreeMap<String, String>);

impl FleetCore {
    /// How far a robot may stand from the route network: the model's longer side
    /// times the factor, or the default for a model with no size.
    pub(super) fn off_graph_tolerance(&self, input: &RobotInput) -> f64 {
        input
            .longer_side_m
            .map_or(self.off_graph_default_m, |side| {
                side * self.off_graph_factor
            })
    }

    /// Judge each localized robot's distance from the route network and raise or
    /// clear the `Control`-origin [`off_graph`](OFF_GRAPH_CODE) alarm. A robot off
    /// the graph is held out of assignment: a route planned from there would cut
    /// straight across the site to the nearest node. A robot that is not localized
    /// is nowhere yet (ADR-034 `PositionUnknown`), and counts as off the graph once
    /// that has lasted (see [`Self::long_not_localized`]).
    pub(super) fn detect_off_graph(&mut self, inputs: &[RobotInput]) {
        let now_ms = self.clock.sim_time_ms();
        self.note_not_localized(inputs);
        let verdicts: Vec<(Uuid, Option<OffGraphText>)> = inputs
            .iter()
            .map(|input| {
                let detail = self.world.as_ref().zip(input.place_now()).and_then(|(w, (x, y))| {
                    let tolerance = self.off_graph_tolerance(input);
                    // The network is no farther than its nearest node or a link
                    // passing near: within the tolerance of either, it is on the
                    // network, and every node and link need not be read. Only a
                    // robot off it is measured exactly, for the alarm.
                    if w.nearest_node(x, y).is_some_and(|n| {
                        (n.position.x - x).hypot(n.position.y - y) <= tolerance
                    }) || w.links_near.any_within(x, y, tolerance)
                    {
                        return None;
                    }
                    let distance = w.graph.distance_to_network(x, y)?;
                    (distance > tolerance).then(|| {
                        let nearest = w.nearest_node(x, y).map_or("-", |n| n.id.as_str());
                        (
                            format!(
                                "{distance:.1} m off the route network (allowed {tolerance:.1} m, nearest node {nearest}) — move it onto the network or localize it again"
                            ),
                            alarm_params([
                                ("distance", format!("{distance:.1}")),
                                ("tolerance", format!("{tolerance:.1}")),
                                ("nearest", nearest.to_owned()),
                            ]),
                        )
                    })
                });
                (
                    input.robot_id,
                    detail.or_else(|| self.long_not_localized(input)),
                )
            })
            .collect();
        self.off_graph.clear();
        for (robot, detail) in verdicts {
            let source = robot.to_string();
            let Some((detail, params)) = detail else {
                if let Some(t) = self
                    .alarms
                    .clear(&AlarmCode::new(OFF_GRAPH_CODE), &source, now_ms)
                {
                    self.emit_alarm_transition(t);
                }
                continue;
            };
            self.off_graph.insert(robot);
            if self.rejoining.contains(&robot) {
                if let Some(t) = self
                    .alarms
                    .clear(&AlarmCode::new(OFF_GRAPH_CODE), &source, now_ms)
                {
                    self.emit_alarm_transition(t);
                }
                continue;
            }
            let alarm = Alarm::new(OFF_GRAPH_CODE, AlarmGrade::Warning, detail, &source, now_ms)
                .with_recovery(AlarmRecovery::Auto)
                .with_origin(AlarmOrigin::Control)
                .with_params(params);
            if let Some(t) = self.alarms.raise(alarm) {
                self.emit_alarm_transition(t);
            }
        }
    }

    /// Keeps since when each robot heard has not been localized.
    fn note_not_localized(&mut self, inputs: &[RobotInput]) {
        let now_ms = self.clock.sim_time_ms();
        let lost: HashSet<Uuid> = inputs
            .iter()
            .filter(|i| i.heard && !i.silent && !i.localized)
            .map(|i| i.robot_id)
            .collect();
        self.not_localized_since
            .retain(|robot, _| lost.contains(robot));
        for robot in lost {
            self.not_localized_since.entry(robot).or_insert(now_ms);
        }
    }

    /// The time (ms) after which a robot that is not localized is taken not to find its
    /// pose by itself, where `input`'s has been so for as long: the drive-stall limit, and
    /// for one that has just started the time it is heard for before it is believed.
    pub(super) fn lost_for_long(&self, input: &RobotInput) -> Option<u64> {
        let since = self.not_localized_since.get(&input.robot_id)?;
        let starting = if input.placing.settling {
            u64::try_from(self.new_place_after.as_millis()).unwrap_or(u64::MAX)
        } else {
            0
        };
        let limit_ms = self.drive_stall_timeout_ms.saturating_add(starting);
        let lasted = self.clock.sim_time_ms().saturating_sub(*since);
        (lasted >= limit_ms).then_some(limit_ms)
    }

    /// The verdict on `input`'s robot where it has not been localized for long (see
    /// [`Self::lost_for_long`]). Left out while it is faulted or raises an alarm that
    /// refuses work, which names what stops it, as in [`Self::watch_drive_stalls`]; one
    /// not heard is named by the comms alarm.
    fn long_not_localized(&self, input: &RobotInput) -> Option<OffGraphText> {
        let limit_ms = self.lost_for_long(input)?;
        let named = !input.reported_fault.is_clear()
            || input
                .reported_alarms
                .iter()
                .any(ReportedAlarm::refuses_work);
        if named {
            return None;
        }
        let limit = (limit_ms / 1000).to_string();
        Some((
            format!(
                "the robot is not localized and has not been for over {limit} s: the fleet cannot tell where it is, so its work waits and it is given none — localize it again, or check what keeps it from finding its pose"
            ),
            alarm_params([("variant", "not_localized".to_owned()), ("limit_s", limit)]),
        ))
    }

    /// Raise or clear [`STRANDED_ON_LINK_CODE`] on each localized robot, on the
    /// network, that the fleet holds no route for and that is not working at a
    /// place: stranded where [`WorldContext::starts`] finds no node it can set off
    /// for. A robot with a route is driving it, or held on it by traffic, and is
    /// not judged; nor is one off the graph, which its own alarm names.
    pub(super) fn detect_stranded(&mut self, inputs: &[RobotInput]) {
        let now_ms = self.clock.sim_time_ms();
        let code = AlarmCode::new(STRANDED_ON_LINK_CODE);
        let verdicts: Vec<(Uuid, Option<String>)> = inputs
            .iter()
            .map(|input| {
                let judged = input.run_state != RobotRunState::Working
                    && !self.off_graph.contains(&input.robot_id)
                    && !self.routes.contains_key(&input.robot_id);
                let at = input.place_now().filter(|_| judged);
                let nearest = self.world.as_ref().zip(at).and_then(|(world, (x, y))| {
                    (!world.can_set_off(input)).then(|| {
                        world
                            .nearest_node(x, y)
                            .map_or_else(|| "-".to_owned(), |n| n.id.clone())
                    })
                });
                (input.robot_id, nearest)
            })
            .collect();
        self.stranded.clear();
        for (robot, nearest) in verdicts {
            let source = robot.to_string();
            let Some(nearest) = nearest else {
                if let Some(t) = self.alarms.clear(&code, &source, now_ms) {
                    self.emit_alarm_transition(t);
                }
                continue;
            };
            self.stranded.insert(robot);
            if self.rejoining.contains(&robot) {
                if let Some(t) = self.alarms.clear(&code, &source, now_ms) {
                    self.emit_alarm_transition(t);
                }
                continue;
            }
            let alarm = Alarm::new(
                STRANDED_ON_LINK_CODE,
                AlarmGrade::Warning,
                format!(
                    "the robot stands on a link, off any node, facing no way a link it stands on drives (nearest node {nearest}) — it does not turn mid-link; turn it or move it to a node"
                ),
                &source,
                now_ms,
            )
            .with_recovery(AlarmRecovery::Auto)
            .with_origin(AlarmOrigin::Control)
            .with_params(alarm_params([("nearest", nearest)]));
            if let Some(t) = self.alarms.raise(alarm) {
                self.emit_alarm_transition(t);
            }
        }
    }

    /// Judges which robots stand off the network: those the fleet brings back
    /// onto it first, then the off-graph and stranded alarms, which leave them
    /// out. See ADR-107. Before that, the robots whose word on where they are does not add
    /// up.
    pub(super) fn detect_off_network(&mut self, inputs: &[RobotInput]) {
        self.signal_place_doubts(inputs);
        self.judge_rejoins(inputs);
        self.detect_off_graph(inputs);
        self.detect_stranded(inputs);
    }

    /// Ends `event`'s rejoin: on its node, or not tried again, the robot left
    /// to a person and the stranded or off-graph alarm naming it. See ADR-107.
    pub(super) fn apply_rejoin_event(&mut self, event: &RobotTaskEvent) {
        let robot = event.robot_id();
        match event {
            RobotTaskEvent::TaskCompleted { .. } => {
                tracing::info!(%robot, "the robot is back on the network");
            }
            RobotTaskEvent::TaskFailed { error, .. } => {
                tracing::warn!(%robot, %error, "the robot did not get back onto the network: it is left to a person");
                // A person has it: that says nothing of whether it can get back.
                if error != probe_fleet_interface::TAKEN_OVER {
                    self.rejoin_refused.insert(robot);
                }
            }
            _ => return,
        }
        self.rejoin_moves.remove(&robot);
        self.note_ended_tasks([event.task_id()]);
        self.clear_route(robot);
    }

    /// Notes since when each robot's key has been on automatic, forgets the
    /// refused rejoins of robots that can set off again and the rejoins of
    /// robots no longer on automatic, tripped, or taken out of service before they
    /// took them, and finds the robots the
    /// fleet brings back onto the network (see [`Self::rejoin_to`]). One whose
    /// node another robot holds, or one beside it, or whose way to the node
    /// enters a zone kept from it, is not: it waits under the alarm until the way
    /// is free, for its route's one node is where it goes, not where it stands,
    /// and no release would hold it short of it. See ADR-107.
    ///
    /// A silent robot's key is not counted on automatic: its last report says
    /// nothing of what a person did meanwhile, and one turned to manual and
    /// back while unheard waits afresh once heard. A rejoin forgotten is noted
    /// ended, so a robot still holding it, as one turned to manual does, is
    /// told to stop rather than drive it on once back on automatic, onto a node
    /// the fleet no longer holds for it.
    ///
    /// One whose rejoin waits for the ledger (see [`Self::hold_for_ledger`]) stands
    /// meanwhile, and its alarm with it.
    ///
    /// Policy TP-18.
    pub(super) fn judge_rejoins(&mut self, inputs: &[RobotInput]) {
        let now = self.clock.sim_time_ms();
        let heard_on_automatic = |i: &RobotInput| i.automatic && !i.silent;
        self.automatic_since.retain(|robot, _| {
            inputs
                .iter()
                .any(|i| i.robot_id == *robot && heard_on_automatic(i))
        });
        let since = &self.automatic_since;
        self.released_at.retain(|robot, at| {
            let settled = now.saturating_sub(*at) >= REJOIN_AFTER_AUTO_MS;
            !settled && since.contains_key(robot)
        });
        for input in inputs.iter().filter(|i| heard_on_automatic(i)) {
            self.automatic_since.entry(input.robot_id).or_insert(now);
        }
        let Some(world) = self.world.as_ref() else {
            self.rejoining.clear();
            return;
        };
        self.rejoin_refused.retain(|robot| {
            inputs
                .iter()
                .any(|i| i.robot_id == *robot && !world.can_set_off(i))
        });
        let dropped: Vec<(Uuid, Uuid)> = self
            .rejoin_moves
            .iter()
            .filter(|(robot, rejoin)| {
                let kept_out = !rejoin.accepted
                    && self.sent_unanswered(rejoin.task).is_none()
                    && !self.overrides.robot_available(**robot);
                kept_out
                    || !inputs
                        .iter()
                        .any(|i| i.robot_id == **robot && i.automatic && !i.tripped)
            })
            .map(|(robot, rejoin)| (*robot, rejoin.task))
            .collect();
        for (robot, task) in dropped {
            tracing::info!(%robot, %task, "a rejoin is dropped: the robot is off automatic, tripped or out of service");
            self.withdraw_rejoin(robot, task);
        }
        let busy = self.busy_off_network();
        let waits = |robot: &Uuid| self.held_for_ledger.contains_key(robot);
        let mut rejoining: HashSet<Uuid> = self
            .rejoin_moves
            .keys()
            .filter(|robot| !waits(robot))
            .copied()
            .collect();
        let candidates: Vec<(Uuid, String)> = inputs
            .iter()
            .filter(|i| !rejoining.contains(&i.robot_id))
            .filter_map(|i| Some((i.robot_id, self.rejoin_to(i, &busy)?.node)))
            .collect();
        for (robot, node) in candidates {
            if !self.rejoin_node_free(robot, &node, inputs, &BTreeSet::new()) {
                continue;
            }
            let Some(input) = inputs.iter().find(|i| i.robot_id == robot) else {
                continue;
            };
            // Due to go, it takes its turn at the zones on its way among this tick's
            // traffic, or robots streaming through them would keep it out for good.
            let zones = self.rejoin_zones(input, &node);
            if !zones.is_empty() && self.sends_new_rejoins() && self.rejoin_settled(robot) {
                self.set_off_asks.insert(robot, zones.clone());
            }
            if self.zones_kept_from(input, &zones, inputs).is_empty() {
                rejoining.insert(robot);
            }
        }
        self.rejoining = rejoining;
    }

    /// Whether robots off the network are sent rejoins now: not while a swap is
    /// reserved, the fleet stops or a hand-over is awaited.
    fn sends_new_rejoins(&self) -> bool {
        self.reserved_world.is_none() && !self.stopping && !self.awaiting_handover
    }

    /// Whether `robot`'s key has been on automatic long enough
    /// ([`REJOIN_AFTER_AUTO_MS`]) for the fleet to bring it back onto the network, and as
    /// long has passed since a person last released it ([`Self::released_by_person`]).
    pub(crate) fn rejoin_settled(&self, robot: Uuid) -> bool {
        let now = self.clock.sim_time_ms();
        let settled = |since: &u64| now.saturating_sub(*since) >= REJOIN_AFTER_AUTO_MS;
        self.automatic_since.get(&robot).is_some_and(settled)
            && self.released_at.get(&robot).is_none_or(settled)
    }

    /// A person let go of `robot` just now from all that kept it standing until one had seen
    /// to it: its place is taken at its word again, and it may be given work.
    /// Whatever it was, they may still be by it. See ADR-107.
    pub fn released_by_person(&mut self, robot: Uuid) {
        self.trust_place(robot);
        self.let_stray_go(robot);
        self.released_at.insert(robot, self.clock.sim_time_ms());
    }

    /// The zones `input`'s robot enters on its way to `node`, where it is to be
    /// brought back onto the network.
    fn rejoin_zones(&self, input: &RobotInput, node: &str) -> Vec<String> {
        let (Some(world), Some(at)) = (self.world.as_ref(), input.place()) else {
            return Vec::new();
        };
        let current = world.zones_of(at.0, at.1);
        world.zones_on_way_in(&[node.to_owned()], 0, at, &current)
    }

    /// The robots not brought back onto the network for what they are at. Work bound to a
    /// robot that waits for it with nothing out is none: off the network the robot is not
    /// sent out on it, so it is brought back first. See ADR-018.
    fn busy_off_network(&self) -> HashSet<Uuid> {
        let mut busy = self.robots_sent_out();
        busy.extend(self.held_robots());
        busy
    }

    /// Where `input`'s robot is brought back onto the network: the node nearest
    /// it, if it is one the fleet brings back. Not one it holds a route for,
    /// that works, is `busy`, is not in service on automatic, can set off
    /// where it stands, does not speak the contract or was refused a
    /// rejoin; nor one farther from that node than [`REJOIN_REACH_M`] or than
    /// half the way to the node's nearest other node, so the node it goes to
    /// is never in doubt; nor one with the node more than
    /// [`REJOIN_MAX_OFF_AXIS_RAD`] off its fore-and-aft axis, which it would
    /// have to turn off the node to reach. A robot that drives no curve reaches
    /// only a node within its departure tolerance, on a straight leg, and refuses
    /// the rest, so none farther off is asked of it; one that says nothing of its
    /// drive is asked up to the limit and judges for itself. A mecanum robot keeps its heading
    /// whichever way it goes, so no angle stops it. See ADR-107.
    fn rejoin_to(&self, input: &RobotInput, busy: &HashSet<Uuid>) -> Option<RejoinTo> {
        let world = self.world.as_ref()?;
        let (x, y) = input.place_now()?;
        let announce = input.handover.announce.as_ref();
        let speaks = announce.is_some_and(RobotAnnounce::speaks_contract);
        if !speaks
            || !input.automatic
            || !input.available
            || input.tripped
            || input.silent
            || input.run_state == RobotRunState::Working
            || self.routes.contains_key(&input.robot_id)
            || busy.contains(&input.robot_id)
            || self.rejoin_refused.contains(&input.robot_id)
            || !self.overrides.robot_available(input.robot_id)
            || world.can_set_off(input)
        {
            return None;
        }
        let node = world.nearest_node(x, y)?;
        let (nx, ny) = (node.position.x, node.position.y);
        let distance = (nx - x).hypot(ny - y);
        let spacing = world
            .graph
            .nodes()
            .filter(|n| n.id != node.id)
            .map(|n| (n.position.x - nx).hypot(n.position.y - ny))
            .min_by(f64::total_cmp);
        if distance > REJOIN_REACH_M || spacing.is_some_and(|s| distance > s / 2.0) {
            return None;
        }
        let off_axis = off_axis(input, (x, y), (nx, ny));
        let drive = announce.and_then(|a| a.drive.as_ref());
        let mecanum = keeps_its_heading(input);
        let max_off_axis = match drive {
            Some(d) if d.follows_curves => REJOIN_MAX_OFF_AXIS_RAD,
            Some(d) => (f64::from(d.depart_mrad) / 1000.0).min(REJOIN_MAX_OFF_AXIS_RAD),
            None => REJOIN_MAX_OFF_AXIS_RAD,
        };
        if off_axis > max_off_axis && !mecanum {
            return None;
        }
        Some(RejoinTo {
            node: node.id.clone(),
            distance,
            off_axis,
        })
    }

    /// Sends each robot to be brought back onto the network (see
    /// [`Self::judge_rejoins`]) a rejoin to its node once its key has been on
    /// automatic [`REJOIN_AFTER_AUTO_MS`], and sends again the rejoins not yet
    /// taken. Traffic holds the node as the route's one node. None starts
    /// while a swap is reserved, the fleet stops or a hand-over is awaited, nor
    /// for a robot `given` work this tick. See ADR-107.
    ///
    /// Each goes out only while its node, the nodes beside it and the zones on
    /// its way there are free of other robots as this tick's traffic and work
    /// left them, and of the rejoins sent before it this tick: its release
    /// reaches the node at once, so nothing would hold it short of a robot there.
    /// One not yet taken whose way is held is withdrawn, and judged again next
    /// tick, where it waits under the alarm.
    pub(super) fn send_rejoins(
        &mut self,
        inputs: &[RobotInput],
        given: &HashSet<Uuid>,
    ) -> Vec<DispatchIntent> {
        let mut send: Vec<(Uuid, ParkMove)> = self
            .rejoin_moves
            .iter()
            .filter(|(robot, rejoin)| {
                !rejoin.accepted && self.may_send_own_move(**robot, rejoin.task, inputs)
            })
            .map(|(robot, rejoin)| (*robot, rejoin.clone()))
            .collect();
        send.sort_unstable_by_key(|(robot, _)| *robot);
        let mut claimed = BTreeSet::new();
        let mut out = Vec::new();
        for (robot, rejoin) in send {
            if !self.rejoin_way_free(robot, &rejoin.node, inputs, &claimed) {
                tracing::info!(%robot, node = %rejoin.node, "a rejoin not yet taken is withdrawn: another robot holds its node or a zone on the way there");
                self.withdraw_rejoin(robot, rejoin.task);
                continue;
            }
            out.extend(self.rejoin_dispatch(robot, &rejoin, inputs, &mut claimed));
        }
        if self.sends_new_rejoins() {
            let busy = self.busy_off_network();
            let mut robots: Vec<Uuid> = self.rejoining.iter().copied().collect();
            robots.sort_unstable();
            for robot in robots {
                if !self.rejoin_settled(robot)
                    || given.contains(&robot)
                    || self.rejoin_moves.contains_key(&robot)
                {
                    continue;
                }
                let Some(to) = inputs
                    .iter()
                    .find(|i| i.robot_id == robot)
                    .and_then(|input| self.rejoin_to(input, &busy))
                else {
                    continue;
                };
                if !self.rejoin_way_free(robot, &to.node, inputs, &claimed) {
                    continue;
                }
                tracing::info!(%robot, node = %to.node, distance_m = to.distance, off_axis_deg = to.off_axis.to_degrees(), "bringing a robot off the network back onto its nearest node");
                let rejoin = ParkMove {
                    task: Uuid::new_v4(),
                    node: to.node,
                    accepted: false,
                    keeps_off_ends: false,
                    aside: false,
                };
                self.rejoin_moves.insert(robot, rejoin.clone());
                out.extend(self.rejoin_dispatch(robot, &rejoin, inputs, &mut claimed));
            }
        }
        // These are the last moves of a tick to go out: a robot let set off holds its
        // zones by its route now, and one that did not go holds none.
        self.set_off_grants.clear();
        out
    }

    /// The dispatch of `rejoin` for `robot`, its node and the nodes beside it
    /// added to those `claimed` this tick.
    fn rejoin_dispatch(
        &mut self,
        robot: Uuid,
        rejoin: &ParkMove,
        inputs: &[RobotInput],
        claimed: &mut BTreeSet<String>,
    ) -> Option<DispatchIntent> {
        let from = inputs.iter().find(|i| i.robot_id == robot)?.place_now()?;
        claimed.insert(rejoin.node.clone());
        if let Some(world) = self.world.as_ref() {
            claimed.extend(
                world
                    .node_pairs
                    .partners()
                    .get(&rejoin.node)
                    .into_iter()
                    .flatten()
                    .cloned(),
            );
        }
        Some(DispatchIntent {
            robot_id: robot,
            task_uuid: rejoin.task,
            spec: self.rejoin_spec(rejoin, robot, from, inputs),
        })
    }

    /// Whether `robot`'s way to `node`, where it is to be brought back onto the
    /// network, is free: no other robot holds the node or a node beside it, it is
    /// not `claimed` by a rejoin sent this tick, and traffic keeps the robot out
    /// of no zone it enters on the way.
    fn rejoin_way_free(
        &mut self,
        robot: Uuid,
        node: &str,
        inputs: &[RobotInput],
        claimed: &BTreeSet<String>,
    ) -> bool {
        if !self.rejoin_node_free(robot, node, inputs, claimed) {
            return false;
        }
        let Some(input) = inputs.iter().find(|i| i.robot_id == robot) else {
            return true;
        };
        let zones = self.rejoin_zones(input, node);
        input.place().is_some() && self.zones_kept_from(input, &zones, inputs).is_empty()
    }

    /// Whether `node` is free for `robot` to be brought back onto: no other robot holds
    /// it or a node beside it, and it is not `claimed` by a rejoin sent this tick.
    ///
    /// As with the first drive of a robot on a link, one that only stands off the node is no
    /// bar, or two stranded on either side of it would keep each other from it for good. Its
    /// body is: it must be clear of all of the way there, also that of one that has stopped
    /// for good and holds the node no more. See ADR-103.
    fn rejoin_node_free(
        &mut self,
        robot: Uuid,
        node: &str,
        inputs: &[RobotInput],
        claimed: &BTreeSet<String>,
    ) -> bool {
        if claimed.contains(node) {
            return false;
        }
        let mut holds = self.holds_of_others(robot, inputs);
        if let Some(input) = inputs.iter().find(|i| i.robot_id == robot) {
            let mut no_bar = self.no_bar_to(input, std::slice::from_ref(&node.to_owned()), inputs);
            let clear = |other: &Uuid| {
                let other = inputs.iter().find(|i| i.robot_id == *other);
                other.is_some_and(|other| self.clear_of_the_way(input, node, other))
            };
            if !holds.stopped_by(node, robot).all(|other| clear(&other)) {
                return false;
            }
            no_bar.retain(clear);
            holds.without(&no_bar);
        }
        holds.holders_of(node, robot).is_empty()
    }

    /// Whether `other`, wherever it says it is or may be, stands clear of `input`'s robot all
    /// the way from where that stands to `node`: straight, or on the arc a robot swings out on
    /// that comes in from off its axis.
    fn clear_of_the_way(&self, input: &RobotInput, node: &str, other: &RobotInput) -> bool {
        let to = self.world.as_ref().and_then(|w| w.drawn().get_node(node));
        let Some((from, to)) = input.place().zip(to.map(|n| (n.position.x, n.position.y))) else {
            return false;
        };
        // One whose size is not entered may reach anywhere.
        if !has_size(other) || !has_size(input) {
            return false;
        }
        let clear = clear_apart(other, input);
        let swings_out = if keeps_its_heading(input) {
            0.0
        } else {
            let straight = (to.0 - from.0).hypot(to.1 - from.1);
            straight / 2.0 * (off_axis(input, from, to) / 2.0).tan()
        };
        let mut places = other.place().into_iter().chain(other.placing.unsure);
        other.place().is_some() && places.all(|at| off(at, from, to) > clear + swings_out)
    }

    /// Forgets `robot`'s rejoin, driven as `task`, and notes the task ended:
    /// a robot that took it and still reports it is told to stop.
    fn withdraw_rejoin(&mut self, robot: Uuid, task: Uuid) {
        self.rejoin_moves.remove(&robot);
        self.clear_route(robot);
        self.note_ended_tasks([task]);
    }

    /// The navigate spec of a rejoin: its route is the one node, driven onto
    /// from `from`, where the robot stands off it. See ADR-107.
    fn rejoin_spec(
        &mut self,
        rejoin: &ParkMove,
        robot: Uuid,
        from: (f64, f64),
        inputs: &[RobotInput],
    ) -> TaskSpec {
        let mut spec = TaskSpec::new(rejoin.task, "navigate")
            .with_target(TaskBinding::node(rejoin.node.clone()));
        if let Some(node) = self
            .world
            .as_ref()
            .and_then(|w| w.graph.get_node(&rejoin.node))
        {
            spec = spec
                .with_param("target_x", serde_json::json!(node.position.x))
                .with_param("target_y", serde_json::json!(node.position.y));
        }
        spec.rejoin = true;
        self.attach_route(
            robot,
            spec,
            std::slice::from_ref(&rejoin.node),
            from,
            inputs,
        )
    }
}

/// How far (rad) the way from `from` to `to` lies off the fore-and-aft axis of `input`'s robot.
fn off_axis(input: &RobotInput, from: (f64, f64), to: (f64, f64)) -> f64 {
    let toward = (to.1 - from.1).atan2(to.0 - from.0) - input.theta;
    let off = toward.sin().atan2(toward.cos()).abs();
    off.min(std::f64::consts::PI - off)
}

/// Whether `input`'s robot goes straight whichever way it faces.
fn keeps_its_heading(input: &RobotInput) -> bool {
    let drive = input.handover.announce.as_ref();
    let drive = drive.and_then(|announce| announce.drive.as_ref());
    drive.is_some_and(|drive| drive.kinematics == Kinematics::Mecanum)
}

#[cfg(test)]
mod tests;
