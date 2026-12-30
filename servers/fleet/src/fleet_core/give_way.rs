//! Giving way: moving an idle robot out of another's path, and robots halted by
//! their safety field.

use super::keep_off::{Barred, KeepOff, links_of, nodes_of, off_links, off_nodes};
use super::stalls::SW_PROTECTIVE_FIELD_CODE;
use super::traffic::said_speed;
use super::{
    Arc, Aside, BTreeMap, BTreeSet, BarredThen, Closers, Closes, DriveRound,
    FIELD_STOP_PUSH_AFTER_MS, FieldAhead, FleetCore, GiveWay, HashMap, HashSet, HeldBy, HeldFrom,
    HeldInTheWay, InTheWay, Interrupt, InterruptIntent, KeptBy, LadenYield, LinkKey,
    NODE_AT_SLACK_M, ParkMove, Reach, RefCell, ReportedAlarm, RobotInput, RobotTaskEvent,
    RouteNode, RouteProgress, STOPPED_AFTER_MS, Shut, TaskState, Uuid, WaitKind, WaysTried,
    WorldContext, YieldRank, alarm_params, body_reach, robot_outline, stands_in, stands_still,
};

/// How far ahead (m) of a robot stopped on its protective field a robot is
/// taken to stand in the field: past the protective range of the safety
/// scanners robots carry. Only the nearest robot there is moved, as only the
/// nearest breaches a scanner's field, so a wide reach costs no more moves.
const FIELD_REACH_M: f64 = 10.0;

/// The robot of a ring asked to give way: its report, the task it lets go,
/// where it goes and what its move keeps off.
struct Asked<'a> {
    input: &'a RobotInput,
    task: Uuid,
    node: String,
    off: KeepOff,
}

impl FleetCore {
    /// Whether `robot`'s drive as `task`, a drive of the fleet's own, may give
    /// way (see [`Self::give_way`]): a charge trip or a move to a wait node. A
    /// park move before a swap must reach the new route network, and a rejoin
    /// waits for no robot: it goes out only once its whole way is free.
    fn may_give_way_off_own_drive(&self, robot: Uuid, task: Uuid) -> bool {
        self.charge_trip_to(robot, task).is_some()
            || self.wait_moves.get(&robot).is_some_and(|m| m.task == task)
    }

    /// Moves each idle robot standing in a zone a held robot waits for, or at
    /// the node a held robot's release stops short of, to the nearest free
    /// wait node that clears the way: outside every zone the held robot asked
    /// for and off its route, reached keeping off the nodes the held robot
    /// stands at or is let drive to, and planned keeping off them too: a way
    /// aside through the held robot would hold its lane or node against it,
    /// each then waiting for the other. An idle robot only stands, so the
    /// held one would otherwise wait for good. The move is an ordinary wait
    /// move, judged by traffic like any other, so an idle robot in its way is
    /// moved in turn and a row of them clears one after another; one already
    /// on its way is not moved again, and a node another robot is sent to is
    /// never picked, so the row ends. With no such wait node free and the
    /// site's [`GiveWayTo::FreeNode`], a plain node by the same rules (see
    /// [`WorldContext::yield_nodes`]). With none the robot stays and the held
    /// one waits. See ADR-097 and ADR-103.
    ///
    /// Runs after allocation and leaves out the robots `given` work this tick:
    /// a robot that just let a move go, called back for work, stands where it
    /// stopped, often still in the way. Moved aside before allocation, it
    /// would be busy whenever work is handed out, and so be called back and
    /// moved aside again for good. The work it takes moves it as well.
    ///
    /// None is moved while a swap is reserved, the fleet stops or a hand-over
    /// is awaited, as with the wait move after a charge. Nor is one at the node
    /// where the fleet last changed its course, until it has stood there
    /// [`SAME_NODE_CHANGE_AFTER_MS`]: left idle in the way for good, it would
    /// hold the robot waiting for good (see [`Self::may_change_course`]).
    ///
    /// A robot on its way that has stood on a breached protective field for
    /// [`FIELD_STOP_PUSH_AFTER_MS`] is held as well, whatever its route: when
    /// the robot nearest ahead of it, the way it drives, is idle, that robot
    /// is moved to a wait node out of the strip ahead (see [`FieldAhead`]). It
    /// is the field, not traffic, that holds the robot, and the robot moves on
    /// once the field stays clear. A robot nearest ahead with work of its own
    /// is waited for, and nothing past it is moved: a scanner's field is
    /// breached by the nearest thing in it.
    ///
    /// Policy TP-07.
    pub(super) fn push_idle_blockers(&mut self, inputs: &[RobotInput], given: &HashSet<Uuid>) {
        let field_stopped = self.field_stopped(inputs);
        if (self.traffic_waits.is_empty() && self.node_waits.is_empty() && field_stopped.is_empty())
            || self.reserved_world.is_some()
            || self.stopping
            || self.awaiting_handover
        {
            self.unpushed.clear();
            self.in_the_way_now.clear();
            self.field_held_unmovable.clear();
            return;
        }
        let mut unpushed = HashSet::new();
        let mut field_held = HashMap::new();
        let mut busy = self.busy_in_the_way(inputs);
        let in_the_way = self.in_the_way(inputs, field_stopped);
        for (&blocker, way) in &in_the_way {
            let holds = &way.holds;
            let waited_for: Vec<&HeldBy> = holds.iter().collect();
            let Some(input) = inputs.iter().find(|i| i.robot_id == blocker) else {
                continue;
            };
            if !Self::park_candidate(input, &busy)
                || given.contains(&blocker)
                || !self.may_change_course(input, true)
            {
                continue;
            }
            let waiting: Vec<Uuid> = holds.iter().map(|h| h.waiting).collect();
            let field = holds.iter().any(|h| h.field.is_some());
            let Some((node, off)) =
                self.aside_place(input, inputs, &way.off, self.clear_of(input, &waited_for))
            else {
                if !self.unpushed.contains(&blocker) {
                    tracing::info!(robot = %blocker, ?waiting, field, "an idle robot in the way has no wait node to be moved aside to that clears it");
                }
                unpushed.insert(blocker);
                for hold in holds.iter().filter(|h| h.field.is_some()) {
                    field_held.insert(hold.waiting, self.link_ahead(hold.waiting, inputs));
                }
                continue;
            };
            // The move of a robot whose first leg is held is chosen anew each
            // tick: it is told of once.
            if !self.waits_to_set_off(blocker) {
                if field {
                    tracing::info!(robot = %blocker, ?waiting, node = %node, "moving an idle robot out of the protective field of a robot stopped on it");
                } else {
                    tracing::info!(robot = %blocker, ?waiting, node = %node, "moving an idle robot out of the way");
                }
            }
            self.note_course_change(input, None);
            let task = Uuid::new_v4();
            self.reroutes.insert(task, off);
            self.wait_moves.insert(
                blocker,
                ParkMove {
                    task,
                    node,
                    accepted: false,
                    keeps_off_ends: false,
                    aside: false,
                },
            );
            busy.insert(blocker);
        }
        self.unpushed = unpushed;
        self.in_the_way_now = in_the_way;
        self.field_held_unmovable = field_held;
    }

    /// Which nodes are clear of the way of the robots that `input`'s robot holds as `holds` say:
    /// where it is moved to, to be in the way of none of them.
    pub(super) fn clear_of<'a>(
        &'a self,
        input: &RobotInput,
        holds: &'a [&'a HeldBy],
    ) -> impl Fn(&WorldContext, &RouteNode) -> bool + Copy + 'a {
        let reach = body_reach(input);
        // The node it stands on frees nothing: still in the way there, it
        // would be sent to it again every tick.
        let standing = self
            .world
            .as_ref()
            .zip(input.place())
            .and_then(|(w, (x, y))| w.node_at(x, y));
        move |world, n| {
            let at = (n.position.x, n.position.y);
            standing != Some(n.id.as_str())
                && holds.iter().all(|h| {
                    !h.route.contains(&n.id)
                        && !world.inside_a_lane_of(&n.id, &h.route)
                        && !world
                            .zones
                            .iter()
                            .any(|z| h.zones.contains(&z.id) && stands_in(&z.polygon, at, reach))
                        && h.field.is_none_or(|f| f.ahead(at, reach).is_none())
                })
        }
    }

    /// What `holder` stands in the way of `input`'s robot by this tick, for
    /// [`BarredThen::held`].
    pub(super) fn held_now_by(
        &self,
        holder: Uuid,
        input: &RobotInput,
        inputs: &[RobotInput],
    ) -> Option<Arc<InTheWay>> {
        let way = self.in_the_way_now.get(&holder)?;
        let holds = way.holds.iter().filter(|h| h.waiting == input.robot_id);
        Some(Arc::new(InTheWay {
            holds: holds.cloned().collect(),
            off: self.held_ahead(input, inputs),
        }))
    }

    /// The link `robot` drives, by the next node it says.
    fn link_ahead(&self, robot: Uuid, inputs: &[RobotInput]) -> Option<(String, String)> {
        let next = self.said_next(inputs.iter().find(|i| i.robot_id == robot)?)?;
        let route = self.routes.get(&robot)?;
        Some((
            route.get(next.checked_sub(1)?)?.clone(),
            route.get(next)?.clone(),
        ))
    }

    /// Each robot in the way of a held one, by traffic or by a field stopped
    /// on it, with every hold it stands in: the node it is moved to has to
    /// clear them all, for moved for one it must not land in another held
    /// robot's zone, on its route or in the strip ahead of its field.
    fn in_the_way(
        &self,
        inputs: &[RobotInput],
        field_stopped: Vec<HeldInTheWay>,
    ) -> BTreeMap<Uuid, InTheWay> {
        let held = self
            .traffic_waits
            .iter()
            .map(|(waiting, waits)| HeldInTheWay {
                waiting: *waiting,
                zones: waits.iter().map(|w| w.zone.clone()).collect(),
                blockers: waits.iter().flat_map(|w| w.standing.clone()).collect(),
                field: None,
            })
            .chain(self.node_waits.iter().map(|(waiting, wait)| HeldInTheWay {
                waiting: *waiting,
                zones: Vec::new(),
                blockers: wait.holders.clone(),
                field: None,
            }))
            .chain(field_stopped);
        let mut in_the_way = BTreeMap::<Uuid, InTheWay>::new();
        for HeldInTheWay {
            waiting,
            zones,
            blockers,
            field,
        } in held
        {
            let route: Vec<String> = self.routes.get(&waiting).cloned().unwrap_or_default();
            let ahead = inputs
                .iter()
                .find(|i| i.robot_id == waiting)
                .map(|i| self.held_ahead(i, inputs))
                .unwrap_or_default();
            for blocker in blockers {
                let entry = in_the_way.entry(blocker).or_default();
                entry.off.extend(ahead.iter().cloned());
                entry.holds.push(HeldBy {
                    waiting,
                    route: route.clone(),
                    zones: zones.clone(),
                    field,
                });
            }
        }
        in_the_way
    }

    /// Each robot on its way that has stood on a breached protective field for
    /// [`FIELD_STOP_PUSH_AFTER_MS`], with the idle robot nearest ahead of it if
    /// the nearest robot there is idle, and its strip ahead; keeps since when
    /// each robot has reported its field breached.
    ///
    /// Only a robot still heard counts: a silent one's report is the last
    /// thing heard, not its present, so its time is forgotten and counts
    /// afresh once it reports again. The time runs on across a change of task,
    /// as the robot stands on its field all along. One that has lost its
    /// position moves nothing, for its strip ahead would be drawn from where
    /// it is not.
    fn field_stopped(&mut self, inputs: &[RobotInput]) -> Vec<HeldInTheWay> {
        let now = self.clock.sim_time_ms();
        let breached = |i: &RobotInput| i.field_violation && !i.silent;
        self.field_stopped_since
            .retain(|robot, _| inputs.iter().any(|i| i.robot_id == *robot && breached(i)));
        for input in inputs.iter().filter(|i| breached(i)) {
            self.field_stopped_since
                .entry(input.robot_id)
                .or_insert(now);
        }
        let breached = &self.field_stopped_since;
        self.gave_way_to_field
            .retain(|(stopped, _)| breached.contains_key(stopped));
        let busy = self.busy_in_the_way(inputs);
        let mut stopped = Vec::new();
        for input in inputs {
            let Some(since) = self.field_stopped_since.get(&input.robot_id) else {
                continue;
            };
            if now.saturating_sub(*since) < FIELD_STOP_PUSH_AFTER_MS
                || !self.routes.contains_key(&input.robot_id)
            {
                continue;
            }
            let Some(field) = self.field_ahead(input) else {
                continue;
            };
            let nearest = inputs
                .iter()
                .filter(|other| other.robot_id != input.robot_id)
                .filter_map(|other| {
                    field
                        .ahead(other.place()?, body_reach(other))
                        .map(|along| (along, other))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, other)| other)
                .filter(|other| Self::park_candidate(other, &busy));
            if let Some(idle) = nearest {
                stopped.push(HeldInTheWay {
                    waiting: input.robot_id,
                    zones: Vec::new(),
                    blockers: vec![idle.robot_id],
                    field: Some(field),
                });
            }
        }
        stopped
    }

    /// The strip ahead of `input`'s robot (see [`FieldAhead`]): the way the
    /// link to the next node of its route runs where the robot is, as its
    /// fields reach the way it drives there, along a curve too, and as it may
    /// drive backwards; else toward that node, or the way it faces when it
    /// says no next node or stands on it. `None` while it is not localized.
    ///
    /// `None` until the robot reports the task its route is for: its next
    /// node is an index into the route of the task it reports, and read into
    /// a newer route it would point the strip anywhere.
    fn field_ahead(&self, input: &RobotInput) -> Option<FieldAhead> {
        let world = self.world.as_ref()?;
        let head = self.route_heads.get(&input.robot_id)?;
        if input.reported_executing != Some(head.task) {
            return None;
        }
        let from = input.place_now()?;
        let route = self.routes.get(&input.robot_id);
        let said_next = self.said_next(input);
        let along_link = said_next
            .and_then(|next| {
                let route = route?;
                world
                    .graph
                    .shape(route.get(next.checked_sub(1)?)?, route.get(next)?)
            })
            .and_then(|shape| {
                shape
                    .ahead_of(from.0, from.1)
                    .windows(2)
                    .map(|w| (w[1][0] - w[0][0], w[1][1] - w[0][1]))
                    .find(|(dx, dy)| dx.hypot(*dy) > 1e-6)
            });
        let (dx, dy) = along_link
            .or_else(|| {
                said_next
                    .and_then(|next| route?.get(next))
                    .and_then(|id| world.graph.get_node(id))
                    .map(|n| (n.position.x - from.0, n.position.y - from.1))
                    .filter(|(dx, dy)| dx.hypot(*dy) > NODE_AT_SLACK_M)
            })
            .unwrap_or((input.theta.cos(), input.theta.sin()));
        let length = dx.hypot(dy);
        let half_width = match (input.footprint, input.longer_side_m) {
            (Some(f), _) => f.width_m / 2.0 + f.field_side_margin_m,
            (None, Some(side)) => side / 2.0 + crate::node_pairs::DEFAULT_FIELD_SIDE_MARGIN_M,
            (None, None) => crate::node_pairs::DEFAULT_FIELD_SIDE_MARGIN_M,
        };
        Some(FieldAhead {
            from,
            way: (dx / length, dy / length),
            half_width,
        })
    }

    /// Turns robots off links switched off ahead of them (see
    /// [`Self::steer_off_switched`]), sends round the robots held by robots
    /// standing in their way (see [`Self::reroute_blocked`]), then makes one
    /// robot of each ring left with no way round give way (see
    /// [`Self::give_way`]).
    pub(super) fn clear_the_way(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        self.note_stopped(inputs);
        let mut cancels = self.resend_restored_cancels(inputs);
        cancels.extend(self.steer_off_switched(inputs));
        cancels.extend(self.reroute_blocked(inputs));
        cancels.extend(self.give_way(inputs));
        cancels.extend(self.take_back_behind_idle(inputs));
        cancels
    }

    /// Keeps since when each robot has stood where it cannot drive on by itself
    /// (see [`Self::cannot_drive_on`]).
    fn note_stopped(&mut self, inputs: &[RobotInput]) {
        let now = self.clock.sim_time_ms();
        let stopped: HashSet<Uuid> = inputs
            .iter()
            .filter(|input| self.cannot_drive_on(input))
            .map(|input| input.robot_id)
            .collect();
        self.stopped_since
            .retain(|robot, _| stopped.contains(robot));
        for robot in stopped {
            self.stopped_since.entry(robot).or_insert(now);
        }
    }

    /// Whether `input`'s robot does not drive on by itself, whatever route it
    /// holds: it is not heard from, or it stands with a fault, its work stopped, its
    /// key off automatic, told to stand for a move of its own, off the network or where it
    /// can set off for no node. One
    /// standing under an alarm that refuses work counts unless traffic holds it:
    /// such an alarm may only keep it from new work. So does one standing with
    /// something in its protective field, which clears when that goes and no sooner,
    /// whatever grade it gives the stop. A robot the fleet brings
    /// back onto the network does not count.
    ///
    /// One long lost that says it drives and not how fast counts as standing: some
    /// makes say so for as long as they have an order. It is let no further while it
    /// is lost, and those behind it go round all it was let drive, so it is none the
    /// closer to them where it does drive.
    fn cannot_drive_on(&self, input: &RobotInput) -> bool {
        let robot = input.robot_id;
        if input.silent {
            return true;
        }
        let waits = self.node_waits.contains_key(&robot) || self.traffic_waits.contains_key(&robot);
        let stands = stands_still(input)
            || said_speed(input).is_none() && self.lost_for_long(input).is_some();
        stands
            && (self.stands_whatever_others_do(input)
                || !waits
                    && (input.field_violation
                        || input
                            .reported_alarms
                            .iter()
                            .any(ReportedAlarm::refuses_work)))
    }

    /// Whether nothing the other robots do has `input`'s robot, standing, drive on: it has a
    /// fault, its work stopped, its key off automatic, is told to stand for a move of its
    /// own, or is off the network and not being brought back onto it.
    fn stands_whatever_others_do(&self, input: &RobotInput) -> bool {
        let robot = input.robot_id;
        let off_network = (self.stranded.contains(&robot) || self.off_graph.contains(&robot))
            && !self.rejoining.contains(&robot);
        !input.reported_fault.is_clear()
            || input.tripped
            || !input.automatic
            || self.is_stray(robot)
            || off_network
    }

    /// Whether `robot`, stopped, stands for nothing but its protective field, with one in it
    /// that waits for the robot (see [`Self::find_wait_rings`]): it drives on once that one
    /// has gone.
    fn stands_for_its_field_alone(&self, robot: Uuid, inputs: &[RobotInput]) -> bool {
        let input = inputs.iter().find(|input| input.robot_id == robot);
        self.field_waits.contains_key(&robot)
            && input.is_some_and(|input| {
                !self.stands_whatever_others_do(input)
                    && !input
                        .reported_alarms
                        .iter()
                        .any(|a| a.code != SW_PROTECTIVE_FIELD_CODE && a.refuses_work())
            })
    }

    /// Whether `robot` has stood where it cannot drive on by itself for
    /// [`STOPPED_AFTER_MS`]: those behind it go round it where they can.
    pub(super) fn has_stopped(&self, robot: Uuid) -> bool {
        let now = self.clock.sim_time_ms();
        self.stopped_since
            .get(&robot)
            .is_some_and(|since| now.saturating_sub(*since) >= STOPPED_AFTER_MS)
    }

    /// What is to be gone round with `input`'s robot, where it has stopped or
    /// stands with no way round behind one that has: all it holds, up to the end
    /// of what it was let drive, which is never taken back, and for the second all
    /// that those it stands behind hold. `None` for any other robot.
    fn kept_by_stopped(&self, input: &RobotInput, inputs: &[RobotInput]) -> Option<KeptBy> {
        let robot = input.robot_id;
        if !self.has_stopped(robot) {
            return self.stuck_behind_stopped.get(&robot).cloned();
        }
        Some(KeptBy::from([(robot, self.held_ahead(input, inputs))]))
    }

    /// What every robot that has stopped keeps (see [`Self::kept_by_stopped`]).
    pub(super) fn kept_by_all_stopped(&self, inputs: &[RobotInput]) -> KeptBy {
        inputs
            .iter()
            .filter(|input| self.has_stopped(input.robot_id))
            .filter_map(|input| self.kept_by_stopped(input, inputs))
            .flatten()
            .collect()
    }

    /// What `robot` keeps off so as to go round the robots of `kept`: what they hold and shut,
    /// the nodes and the links beside the nodes they hold where a robot of its size and the one
    /// that holds the node would interfere, as node holds judge it (see
    /// [`super::NodeHolds::holders_of`]), and every link their bodies shut (see
    /// [`Self::links_shut_by_body`]). The one count of it, whatever `robot` waits at and whatever
    /// it is sent round for: a link left out would be the way it is sent by, up to the robot
    /// it goes round.
    pub(super) fn off_with_beside(
        &self,
        kept: &KeptBy,
        robot: Uuid,
        inputs: &[RobotInput],
    ) -> KeepOff {
        let mut off: KeepOff = kept.values().flatten().cloned().collect();
        let Some(world) = self.world.as_ref() else {
            return off;
        };
        let outline = |robot: Uuid| {
            let input = inputs.iter().find(|i| i.robot_id == robot)?;
            world.node_pairs.index_of(&robot_outline(input)?)
        };
        let (own, table) = (outline(robot), world.node_pairs.table());
        for (robot_there, held) in kept {
            let holder = outline(*robot_there);
            let beside = nodes_of(held).filter_map(|node| table.get(node)).flatten();
            let interfere = beside.filter(|partner| partner.between(holder, own));
            off.extend(off_nodes(interfere.map(|partner| partner.node.clone())));
            let pairs = &world.node_pairs;
            let links = nodes_of(held).flat_map(|node| pairs.shut_from(node, holder, own));
            off.extend(off_links(links.cloned()));
            off.extend(off_links(self.links_shut_by_body(*robot_there, robot)));
        }
        off
    }

    /// The nodes to keep off for `robot`, held for zones alone, to go round
    /// those a stopped robot keeps it out of: the nodes inside them and what that
    /// robot holds. `None` where every zone it waits for frees on its own.
    fn stopped_in_its_zones(&self, robot: Uuid, inputs: &[RobotInput]) -> Option<KeepOff> {
        let world = self.world.as_ref()?;
        let mut off = KeepOff::new();
        for wait in self.traffic_waits.get(&robot)? {
            let kept: KeptBy = wait
                .standing
                .iter()
                .filter_map(|other| inputs.iter().find(|i| i.robot_id == *other))
                .filter_map(|other| self.kept_by_stopped(other, inputs))
                .flatten()
                .collect();
            if kept.is_empty() {
                continue;
            }
            let zone = [wait.zone.clone()];
            off.extend(self.off_with_beside(&kept, robot, inputs));
            let inside = world
                .graph
                .nodes()
                .filter(|n| world.any_contains(&zone, [n.position.x, n.position.y]));
            off.extend(off_nodes(inside.map(|n| n.id.clone())));
        }
        (!off.is_empty()).then_some(off)
    }

    /// Finds the robots stuck behind stopped ones (see
    /// [`Self::stuck_behind_stopped`]): each of those with no way round that a
    /// stopped robot holds, or one stuck so itself, whatever else holds it too.
    /// The robots behind such a one go round it as they would the stopped one: it
    /// drives on no sooner.
    pub(super) fn find_stuck_behind_stopped(&mut self, inputs: &[RobotInput]) {
        let mut stuck: HashMap<Uuid, KeptBy> = HashMap::new();
        loop {
            let mut more = Vec::new();
            for robot in self.no_way_round.iter().filter(|r| !stuck.contains_key(r)) {
                let mut kept: KeptBy = self
                    .holders_of_wait(*robot)
                    .into_iter()
                    .filter_map(|holder| {
                        let input = inputs.iter().find(|i| i.robot_id == holder)?;
                        if self.has_stopped(holder) {
                            self.kept_by_stopped(input, inputs)
                        } else {
                            stuck.get(&holder).cloned()
                        }
                    })
                    .flatten()
                    .collect();
                if kept.is_empty() {
                    continue;
                }
                let input = inputs.iter().find(|i| i.robot_id == *robot);
                kept.extend(input.map(|i| (*robot, self.held_ahead(i, inputs))));
                more.push((*robot, kept));
            }
            if more.is_empty() {
                break;
            }
            stuck.extend(more);
        }
        self.stuck_behind_stopped = stuck;
    }

    /// The robots `robot` waits for in traffic: those holding the node it is held
    /// short of, else those standing in the zones it waits for.
    pub(super) fn holders_of_wait(&self, robot: Uuid) -> Vec<Uuid> {
        self.node_waits.get(&robot).map_or_else(
            || {
                self.traffic_waits
                    .get(&robot)
                    .into_iter()
                    .flatten()
                    .flat_map(|wait| wait.standing.clone())
                    .collect()
            },
            |wait| wait.holders.clone(),
        )
    }

    /// What the robots holding `robot` short of a node or lane bar: the nodes they stand on
    /// and the link they stand beside, with the entry node of a dock one of them works in, when
    /// every one of them stands with no way on (its route ends there, or it
    /// has none) or waits for `robot` in turn, through any robots between (one
    /// ring of waits), and none is on its way aside or at work; `None`
    /// otherwise. One in a ring with `robot` drives on only once `robot` has
    /// gone, so it is no robot ahead to wait behind: waiting, each in the ring
    /// would wait for the next for good. One at work at a port (see
    /// [`Self::at_port_work`]) comes out on its own once the work ends, so it
    /// is one to wait behind: a way round it is mostly longer than the work,
    /// and may run head-on into robots coming the other way. One that has stopped
    /// where it cannot drive on, or stands behind such a one with no way round,
    /// stands in the way whatever route it holds (see [`Self::kept_by_stopped`]).
    /// For a robot held for zones alone, those of the ones in them that have
    /// stopped (see [`Self::stopped_in_its_zones`]).
    pub(super) fn standing_in_the_way(
        &self,
        robot: Uuid,
        inputs: &[RobotInput],
    ) -> Option<KeepOff> {
        let world = self.world.as_ref()?;
        let Some(wait) = self.node_waits.get(&robot) else {
            return self.stopped_in_its_zones(robot, inputs);
        };
        let (mut off, mut around) = (KeepOff::new(), KeptBy::new());
        match &wait.kind {
            WaitKind::Node => drop(off.insert(Barred::Node(wait.node.clone()))),
            WaitKind::Shadow(link) => drop(off.insert(Barred::Link(link.clone()))),
            WaitKind::Lane => {}
        }
        for holder in &wait.holders {
            let input = inputs.iter().find(|input| input.robot_id == *holder)?;
            if let Some(kept) = self.kept_by_stopped(input, inputs) {
                around.extend(kept);
                continue;
            }
            if self.at_port_work(input) {
                return None;
            }
            // Beside the link it is held short of, a robot stands in the way off
            // a node too: on a link with no route, as one left there by a cancel.
            let at = input.place().and_then(|(x, y)| world.stood_at(x, y));
            let beside = matches!(wait.kind, WaitKind::Shadow(_));
            // One waiting to set off along a link holds the nodes at its ends, and
            // one not believed where it says it is the node there as well.
            let setting_off = at.is_none() && self.waits_to_set_off(*holder);
            let elsewhere = setting_off || input.placing.unsure.is_some();
            if elsewhere {
                around.insert(*holder, self.held_ahead(input, inputs));
            }
            if at.is_none() && !beside && !elsewhere {
                return None;
            }
            let no_way_on = self.routes.get(holder).is_none_or(|route| {
                at.is_some_and(|at| route.last().is_some_and(|last| last == at))
            });
            let waits_for_it = self.same_ring(*holder, robot);
            // One on its way aside that waits round a ring with `robot` cannot
            // get there: it is not moving aside.
            let moving_aside = !waits_for_it
                && (self.wait_moves.contains_key(holder) || self.park_moves.contains_key(holder));
            if !(no_way_on || waits_for_it) || moving_aside {
                return None;
            }
            // One working in a dock comes back out at the dock's entry node when
            // its work ends: a way round through that node would wait there for
            // the work to end.
            let stood_at = at.into_iter().chain(at.and_then(|at| world.dock_entry(at)));
            let held = around.entry(*holder).or_default();
            held.extend(off_nodes(stood_at.map(str::to_owned)));
        }
        off.extend(self.off_with_beside(&around, robot, inputs));
        (!off.is_empty()).then_some(off)
    }

    /// What the robots of this tick hold and where they stand, for [`Self::closed_yet`]: read
    /// once a tick, for the first robot that may be sent round. `idle` are the
    /// nodes of the idle robots with nowhere to go (see [`Self::idle_with_nowhere`]).
    pub(super) fn closers(
        &mut self,
        inputs: &[RobotInput],
        idle: &BTreeMap<String, Uuid>,
    ) -> Closers {
        let (holds, occupancy) = self.holds_and_zones(inputs);
        let mut bodies: HashMap<LinkKey, Vec<Uuid>> = HashMap::new();
        for (robot, at) in &self.robot_places {
            for place in &at.body {
                bodies.entry(place.link.clone()).or_default().push(*robot);
            }
        }
        Closers {
            bodies,
            holds,
            occupancy,
            busy: self.busy_in_the_way(inputs),
            nowhere: idle.values().copied().collect(),
            aside: RefCell::default(),
        }
    }

    /// Whether `input`'s robot could be moved aside to any node at all, worked out once a tick
    /// for each robot: a robot in the way of many, or by several ways of one, is asked about for
    /// each, and the search for a place is the dearest part of judging a way round. Nothing it
    /// reads changes while the robots of a tick are sent round.
    fn aside_now(&self, input: &RobotInput, inputs: &[RobotInput], closers: &Closers) -> Aside {
        let robot = input.robot_id;
        if let Some(known) = closers.aside.borrow().get(&robot) {
            return *known;
        }
        let aside = if !Self::park_candidate(input, &closers.busy) {
            Aside::NotIdle
        } else if self.could_move_aside(input, inputs, &closers.busy) {
            Aside::Somewhere
        } else {
            Aside::Nowhere
        };
        closers.aside.borrow_mut().insert(robot, aside);
        aside
    }

    /// Whether `input`'s robot could be moved out of the way of `robot`, were that one held by
    /// it as `held` says, by the rule idle robots are moved by (see
    /// [`Self::push_idle_blockers`]): clear of that, and of all the others it stands in the way
    /// of now.
    fn aside_for(
        &self,
        input: &RobotInput,
        (robot, held): (Uuid, &InTheWay),
        inputs: &[RobotInput],
    ) -> Aside {
        let now = self.in_the_way_now.get(&input.robot_id);
        let others = now.into_iter().flat_map(|now| &now.holds);
        let others: Vec<&HeldBy> = others.filter(|h| h.waiting != robot).collect();
        let mut off = held.off.clone();
        for other in &others {
            let other = inputs.iter().find(|i| i.robot_id == other.waiting);
            off.extend(
                other
                    .map(|i| self.held_ahead(i, inputs))
                    .into_iter()
                    .flatten(),
            );
        }
        let holds: Vec<&HeldBy> = held.holds.iter().chain(others).collect();
        if self.has_place_aside(input, inputs, &off, self.clear_of(input, &holds)) {
            Aside::Somewhere
        } else {
            Aside::Nowhere
        }
    }

    /// How `input`'s robot, which `holder`'s held as `held` says, would be held by it were it
    /// sent back to what that one bars now: on the way it would drive there from where it stands,
    /// where traffic would hold it for that one (see [`Self::held_short_for`]). That way keeps
    /// off what others of `barred` bar. `held` as it was where no such way leads past `holder`.
    ///
    /// It has gone on since it was held so, and where it waited then is free for `holder` to be
    /// moved by, unless its way back leads there again.
    fn held_going_back(
        &self,
        (input, drive): (&RobotInput, DriveRound<'_>),
        (holder, held): (&RobotInput, &InTheWay),
        barred: &[(Barred, Vec<(Uuid, Closes)>)],
    ) -> InTheWay {
        let by_another = |by: &[(Uuid, Closes)]| by.iter().any(|(id, _)| *id != holder.robot_id);
        let others = barred.iter().filter(|(_, by)| by_another(by));
        let mut off = drive.off.clone();
        off.extend(others.map(|(barred, _)| barred.clone()));
        let doors = self
            .door_detours
            .get(&drive.task)
            .cloned()
            .unwrap_or_default();
        let world = self.world.as_ref();
        let way = world.and_then(|w| w.way_round_to(input, drive.target, &doors, &off));
        let waits_at = way
            .as_ref()
            .and_then(|way| Some(way[self.held_short_for(input.robot_id, way, holder)?].clone()));
        let (Some(way), Some(waits_at)) = (way, waits_at) else {
            return held.clone();
        };
        let on_its_way = |hold: &HeldBy| HeldBy {
            route: way.clone(),
            ..hold.clone()
        };
        InTheWay {
            holds: held.holds.iter().map(on_its_way).collect(),
            off: off_nodes([waits_at]),
        }
    }

    /// The index on `way` of the node traffic would hold `robot` at for `holder`'s, were it to
    /// drive that way with nobody else on the floor: short of the nodes and the lanes that one
    /// holds and of the links it stands on or beside. `None` where it bars none of them.
    pub(super) fn held_short_for(
        &self,
        robot: Uuid,
        way: &[String],
        holder: &RobotInput,
    ) -> Option<usize> {
        let world = self.world.as_ref()?;
        let last = way.len().checked_sub(1)?;
        let by_holds = self.holds_of(holder);
        let by_holds = by_holds.first_held(way, 0, last, robot, world);
        let last = by_holds.as_ref().map_or(last, |held| held.index);
        let it = |other: Uuid| other == holder.robot_id;
        let beside = self
            .shadows()
            .first_held_by(world, robot, way, (0, last), it);
        beside.or(by_holds).map(|held| held.index - 1)
    }

    /// What of `sent`, which `input`'s robot was sent round, a robot which does not
    /// drive on (see [`Self::closes`]) still closes to it, whether for good, and the robots
    /// that do. A node, where it holds that against a robot of that size or has stopped in a
    /// zone it keeps `input`'s robot out of. A link, where it stands on it or beside it: one of
    /// `sent`, or one that leads to a node of `sent`, the one from where `input`'s robot stands
    /// or, where none does, one it was held on before (`tried`). What the robot waited at in
    /// vain counts as closed for good while the one it waited for there would bar it as it did
    /// were it sent back on its `drive` (see [`WaysTried::in_vain`]).
    pub(super) fn closed_yet(
        &mut self,
        input: &RobotInput,
        drive: DriveRound<'_>,
        sent: &KeepOff,
        tried: &WaysTried,
        inputs: &[RobotInput],
        closers: &Closers,
    ) -> BTreeMap<Barred, (Closes, HeldFrom)> {
        let zones = self.zones_closed_yet(input, sent, closers);
        let Some(world) = self.world.as_ref() else {
            return BTreeMap::new();
        };
        let robot = input.robot_id;
        let at = input.place().and_then(|(x, y)| world.node_at(x, y));
        let in_a_zone = |node: &str| {
            let node = world.graph.get_node(node);
            node.is_some_and(|n| world.any_contains(&zones, [n.position.x, n.position.y]))
        };
        let mut barred: Vec<(Barred, Vec<(Uuid, Closes)>)> = Vec::new();
        let mut judge = |what: Barred, holders: Vec<Uuid>| {
            let how = |holder: Uuid| {
                let holder = inputs.iter().find(|i| i.robot_id == holder)?;
                Some((holder.robot_id, self.closes(holder, robot, closers)?))
            };
            let by: BTreeMap<Uuid, Closes> = holders.into_iter().filter_map(how).collect();
            let bars = !by.is_empty();
            if bars {
                barred.push((what, by.into_iter().collect()));
            }
            bars
        };
        let mut links: BTreeSet<LinkKey> = links_of(sent).cloned().collect();
        for node in nodes_of(sent).filter(|node| at != Some(node.as_str())) {
            let holders = closers.holds.holders_of(node, robot);
            if judge(Barred::Node(node.clone()), holders) {
                continue;
            }
            match at.filter(|at| world.drives(at, node)) {
                Some(at) => drop(links.insert((at.to_owned(), node.clone()))),
                None => links.extend(tried.held_on.iter().filter(|l| l.1 == *node).cloned()),
            }
        }
        for link in links {
            let holders = self.shut_by(&link, robot, closers);
            judge(Barred::Link(link), holders);
        }
        // One robot mostly bars a node and links by it, all met in one wait: whether it could be
        // moved is the dearest part, and is worked out once for them.
        let mut asides: HashMap<(Uuid, Option<*const InTheWay>), Aside> = HashMap::new();
        let mut closed = BTreeMap::new();
        for (what, by) in &barred {
            let mut held_by = HeldFrom::new();
            let mut worst = Closes::ForNow;
            for (id, how) in by {
                let Some(holder) = inputs.iter().find(|i| i.robot_id == *id) else {
                    continue;
                };
                let before = tried.in_vain.get(what).and_then(|by| by.get(id));
                let held = before.and_then(|before| before.held.clone());
                let known = (*id, held.as_ref().map(Arc::as_ptr));
                let aside = *asides.entry(known).or_insert_with(|| {
                    let aside = self.aside_now(holder, inputs, closers);
                    // With no node to go to at all there is none that clears the way, and with
                    // nothing known of how it held the robot any node does.
                    let (Aside::Somewhere, Some(held)) = (aside, held.as_deref()) else {
                        return aside;
                    };
                    let held = self.held_going_back((input, drive), (holder, held), &barred);
                    self.aside_for(holder, (robot, &held), inputs)
                });
                let as_before = |b: &BarredThen| aside == b.aside || aside == Aside::Nowhere;
                let how = if before.is_some_and(as_before) {
                    Closes::ForGood
                } else {
                    *how
                };
                worst = worst.max(how);
                held_by.insert(*id, BarredThen { aside, held });
            }
            closed.insert(what.clone(), (worst, held_by));
        }
        for node in nodes_of(sent).filter(|node| at != Some(node.as_str()) && in_a_zone(node)) {
            let for_good = (Closes::ForGood, HeldFrom::new());
            closed.insert(Barred::Node(node.clone()), for_good);
        }
        closed
    }

    /// The robots that stand on `link` or too close beside it for `robot` to be let on it.
    fn shut_by(&self, link: &LinkKey, robot: Uuid, closers: &Closers) -> Vec<Uuid> {
        let Some(world) = self.world.as_ref() else {
            return Vec::new();
        };
        let whole = (f64::NEG_INFINITY, f64::INFINITY);
        let mut holders = closers.holds.across_link(&link.0, &link.1, robot, whole);
        let way = [link.0.clone(), link.1.clone()];
        let held = self.shadows().first_held(world, robot, &way, (0, 1));
        holders.extend(held.into_iter().flat_map(|held| held.holders));
        let back = (link.1.clone(), link.0.clone());
        let on_it = [link, &back].map(|way| closers.bodies.get(way));
        let on_it = on_it.into_iter().flatten().flatten().copied();
        holders.extend(on_it.filter(|other| *other != robot));
        holders
    }

    /// `off`, what stands in the way of `robot` (see [`Self::standing_in_the_way`]), with the
    /// links the robots it waits for shut in place of the node it waits at where none of them
    /// holds that: the one it is held short of, any other to the same node, and any other from
    /// where it sets off. A way round by one of those would end where it began, held by the
    /// same robots, and it would be sent off once more for each.
    pub(super) fn links_for_ends(
        &mut self,
        robot: Uuid,
        mut off: KeepOff,
        shut: &mut Shut,
        inputs: &[RobotInput],
    ) -> KeepOff {
        if !self.node_waits.contains_key(&robot) {
            return off;
        }
        let idle = shut.idle.take();
        let idle = idle.unwrap_or_else(|| self.idle_with_nowhere(inputs));
        let closers = shut.closers.take();
        let closers = closers.unwrap_or_else(|| self.closers(inputs, &idle));
        let closers = &*shut.closers.insert(closers);
        shut.idle = Some(idle);
        let (Some(world), Some(wait)) = (self.world.as_ref(), self.node_waits.get(&robot)) else {
            return off;
        };
        let waits_for = |holder: &Uuid| wait.holders.contains(holder);
        let holders = closers.holds.holders_of(&wait.node, robot);
        if holders.iter().any(waits_for) {
            return off;
        }
        let held_on = self.link_held_on(robot);
        let from = held_on.as_ref().map(|(from, _)| from.clone());
        let near = [Some(&wait.node), from.as_ref()].into_iter().flatten();
        let links = near.filter_map(|node| world.node_links.get(node)).flatten();
        let shut = off_links(
            links
                .filter(|(a, b)| *b == wait.node || Some(a) == from.as_ref())
                .filter(|(a, b)| world.drives(a, b))
                .filter(|link| self.shut_by(link, robot, closers).iter().any(waits_for))
                .cloned(),
        );
        // Held short of the node for something else, it goes by no other link to it either.
        if held_on.is_some_and(|link| shut.contains(&Barred::Link(link))) {
            off.remove(&Barred::Node(wait.node.clone()));
        }
        off.extend(shut);
        off
    }

    /// Whether `robot`, held for `waited` ms short of a node, is to wait there rather than go
    /// round: its drive leads to that node, by `target`, and none of those it waits for is one
    /// that does not go. Such a one has stopped, or is idle with nowhere to go, or waits for
    /// `robot` in turn, or has shut the way for good (see [`Self::closes`]) for as long as one
    /// stands before it counts as stopped: a robot in between two states, as one just heard
    /// again or driven by hand, reads so for a moment. Round any other the way is mostly longer
    /// than the wait.
    pub(super) fn waits_for_its_end(
        &self,
        robot: Uuid,
        (target, waited): (&str, u64),
        shut: &Shut,
        inputs: &[RobotInput],
    ) -> bool {
        let wait = self.node_waits.get(&robot);
        let (Some(wait), Some(closers), Some(world)) =
            (wait, shut.closers.as_ref(), self.world.as_ref())
        else {
            return false;
        };
        let stays = |h: &Uuid| {
            self.stuck_but_for(*h, robot)
                || closers.nowhere.contains(h)
                || self.same_ring(*h, robot)
        };
        wait.node == world.node_of(target)
            && !wait.holders.iter().any(stays)
            && !(waited >= STOPPED_AFTER_MS && self.held_for_good(robot, inputs, closers))
    }

    /// The zones with a node of `sent` in them that `input`'s robot, which is in none of them,
    /// may not be let into now for a robot that stands there for good (see
    /// [`Self::stuck_but_for`]).
    fn zones_closed_yet(
        &mut self,
        input: &RobotInput,
        sent: &KeepOff,
        closers: &Closers,
    ) -> Vec<String> {
        let Some(world) = self.world.as_ref() else {
            return Vec::new();
        };
        let robot = input.robot_id;
        let inside = (input.place()).map_or_else(Vec::new, |(x, y)| world.zones_of(x, y));
        let zones: BTreeSet<String> = nodes_of(sent)
            .filter_map(|node| world.graph.get_node(node))
            .flat_map(|n| world.zones_of(n.position.x, n.position.y))
            .filter(|zone| !inside.contains(zone))
            .map(str::to_owned)
            .collect();
        let mut closed = Vec::new();
        for zone in zones {
            let mut there = closers.occupancy.iter().filter(|o| o.zone_id == zone);
            let for_good =
                there.any(|o| o.robot_id != robot && self.stuck_but_for(o.robot_id, robot));
            let asked = std::slice::from_ref(&zone);
            if for_good && !(self.kept_out_of(robot, asked, &closers.occupancy)).is_empty() {
                closed.push(zone);
            }
        }
        closed
    }

    /// How `input`'s robot closes what it holds to `robot`: `None` while it drives on or works
    /// at a port, which it comes out of on its own. For good, where it has stopped, stands
    /// behind one that has with no way round, or is idle and cannot be moved; for now, where
    /// it waits itself, for `robot` or any other, or can be moved aside.
    fn closes(&self, input: &RobotInput, robot: Uuid, closers: &Closers) -> Option<Closes> {
        let other = input.robot_id;
        if self.stuck_but_for(other, robot) {
            return Some(Closes::ForGood);
        }
        if self.at_port_work(input) {
            return None;
        }
        if self.node_waits.contains_key(&other) || self.traffic_waits.contains_key(&other) {
            return Some(Closes::ForNow);
        }
        let at = (self.world.as_ref().zip(input.place()))
            .and_then(|(world, (x, y))| world.stood_at(x, y));
        let no_way_on = (self.routes.get(&other))
            .is_none_or(|route| at.is_some() && route.last().map(String::as_str) == at);
        if !no_way_on {
            return None;
        }
        let may_go = self.wait_moves.contains_key(&other)
            || self.park_moves.contains_key(&other)
            || Self::park_candidate(input, &closers.busy) && !closers.nowhere.contains(&other);
        Some(if may_go {
            Closes::ForNow
        } else {
            Closes::ForGood
        })
    }

    /// Whether `other` drives on no sooner for `robot` having gone: it has stopped, or stands
    /// with no way round behind one that has and is not `robot`.
    fn stuck_but_for(&self, other: Uuid, robot: Uuid) -> bool {
        let mut seen = HashSet::from([robot]);
        let mut next = vec![other];
        while let Some(one) = next.pop() {
            if !seen.insert(one) {
                continue;
            }
            if self.has_stopped(one) {
                return true;
            }
            if self.stuck_behind_stopped.contains_key(&one) {
                next.extend(self.holders_of_wait(one));
            }
        }
        false
    }

    /// Whether a robot that `robot` waits for closes its way for good (see [`Self::closes`]).
    pub(super) fn held_for_good(
        &self,
        robot: Uuid,
        inputs: &[RobotInput],
        closers: &Closers,
    ) -> bool {
        let holders = self.holders_of_wait(robot);
        let mut holders = inputs.iter().filter(|i| holders.contains(&i.robot_id));
        holders.any(|i| self.closes(i, robot, closers) == Some(Closes::ForGood))
    }

    /// The link on that `robot` is held short of, by what stands at its end or beside it.
    pub(super) fn link_held_on(&self, robot: Uuid) -> Option<LinkKey> {
        let wait = self.node_waits.get(&robot)?;
        if let WaitKind::Shadow(link) = &wait.kind {
            return Some(link.clone());
        }
        let let_on = self.releases.get(&robot).map_or(0, |release| release.until);
        let mut links = self.routes.get(&robot)?.windows(2).skip(let_on);
        links
            .find(|link| link[1] == wait.node)
            .map(|link| (link[0].clone(), link[1].clone()))
    }

    /// Makes one robot of each ring of robots facing each other give way, when
    /// every robot of the ring waits for the next with no way round (see
    /// [`Self::reroute_blocked`]): its task is cancelled, and once it lets the
    /// task go it moves to a wait node and takes the task up from there (see
    /// [`Self::give_way_answer`]). Waiting, the ring would stand for good.
    ///
    /// Of the robots doing work for an order, the one asked is the first by
    /// [`YieldRank`] with a wait node to go to; one with none is passed over
    /// for the next. A laden robot gives way only as the site says (see
    /// [`LadenYield`]). The wait node is one on none of the other robots'
    /// routes ahead (see [`Self::route_ahead`]), reached keeping off the nodes
    /// they hold, so the move frees their
    /// way without crossing it, and never the node it stands on. With no
    /// such wait node free and the site's [`GiveWayTo::FreeNode`], a plain
    /// node by the same rules (see [`WorldContext::yield_nodes`]). With none,
    /// the ring waits under the stall alarm for a person.
    ///
    /// A charge trip and a move to a wait node give way as well, ranked as work
    /// for no order: waited for instead, a laden robot on its way into a dead
    /// end that waits for one of them would stand for good. A park move before a swap must reach the new route network, so it
    /// is only sent round or waited for. A ring whose robot was sent round or asked to give way and
    /// has not answered waits for it: its robots are not noted as having no way
    /// round. Runs after [`Self::reroute_blocked`]. See ADR-103.
    ///
    /// None gives way in a ring with a robot that has stopped (see
    /// [`Self::has_stopped`]): the ring ends once that one drives on. One that stands for its
    /// protective field alone keeps nobody from being asked out of it, however long it has.
    ///
    /// In a ring a protective field closes (see [`Self::find_wait_rings`]),
    /// the one asked is the robot traffic holds inside the field, whatever way
    /// round there is: the robot stopped on its field drives on only once that
    /// one has gone. So it is in a ring with a robot the drive shadow stopped on a
    /// link: the one it was stopped for is asked (see [`Self::only_these_free`]).
    /// See ADR-105.
    ///
    /// Policy TP-01.
    pub(super) fn give_way(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        let moves = &self.wait_moves;
        self.giving_way.retain(|robot, _| moves.contains_key(robot));
        let rings: BTreeSet<Vec<Uuid>> = self.traffic_rings.values().cloned().collect();
        let now = self.clock.sim_time_ms();
        let carrying = self.carrying_robots();
        let mut cancels = Vec::new();
        let mut stood = BTreeSet::new();
        let waiting = &self.traffic_rings;
        self.yields_undelivered
            .retain(|robot, _| waiting.contains_key(robot));
        for ring in rings {
            let only = self.only_these_free(&ring, inputs);
            let stopped = ring.iter().any(|robot| {
                self.has_stopped(*robot)
                    && (only.is_empty() || !self.stands_for_its_field_alone(*robot, inputs))
            });
            if only.is_empty() || stopped {
                if !ring
                    .iter()
                    .all(|robot| self.no_way_round.contains(robot) || self.has_stopped(*robot))
                {
                    if self.shut_on_a_link(&ring, inputs) {
                        stood.insert(ring);
                    }
                    continue;
                }
                // The others would give way to a robot that does not drive on past
                // them, and come back to it; it cannot give way itself.
                if stopped {
                    stood.insert(ring);
                    continue;
                }
            } else if ring
                .iter()
                .any(|robot| self.being_sent_round(*robot, &cancels))
            {
                continue;
            }
            // One of the ring that gave way and whose move is held where it was
            // asked is not asked again: it would be sent a move held the same
            // way, round and round. Another may still free the ring.
            // One whose cancel did not reach it comes after those asked less
            // often: asked first again each tick, it would keep the ring
            // standing while another could free it.
            let mut ranked: Vec<(u32, YieldRank, Uuid)> = ring
                .iter()
                .filter(|robot| only.is_empty() || only.contains(robot))
                .filter(|robot| !self.gave_way_in_vain(**robot, inputs))
                .filter_map(|robot| {
                    let task = self.route_heads.get(robot)?.task;
                    if self.driving_task(task).is_none()
                        && !self.may_give_way_off_own_drive(*robot, task)
                    {
                        return None;
                    }
                    let laden = carrying.contains(robot);
                    if laden && self.site.laden_yield == LadenYield::Holds {
                        return None;
                    }
                    let waited_ms = self
                        .node_wait_since
                        .get(robot)
                        .map_or(0, |(_, since)| now.saturating_sub(*since));
                    let rank = YieldRank {
                        priority: self.task_priority(task),
                        laden,
                        waited_ms,
                        robot: *robot,
                    };
                    let undelivered = self.yields_undelivered.get(robot).copied();
                    Some((undelivered.unwrap_or(0), rank, task))
                })
                .collect();
            ranked.sort_unstable();
            if let Some(asked) = self.one_to_give_way(&ranked, inputs, &ring) {
                let Asked {
                    input,
                    task,
                    node,
                    off,
                } = asked;
                let robot = input.robot_id;
                if only.is_empty() {
                    tracing::warn!(%robot, %task, %node, ?ring, "robots face each other with no way round: one gives way off the others' ways");
                } else {
                    tracing::warn!(%robot, %task, %node, ?ring, "a robot traffic holds stands in the protective field, or on the way, of a robot stopped for it: it gives way off the others' ways");
                }
                let mut why = Self::why_gives_way(robot, &node, &ring, inputs);
                self.add_ring_place(&ring, &mut why);
                self.add_case(robot, &mut why);
                self.change_route(input, task, why);
                self.yield_cancels.insert(task, GiveWay { node, off });
                cancels.push(InterruptIntent {
                    robot_id: robot,
                    interrupt: Interrupt::CancelTask { task_id: task },
                });
            } else {
                stood.insert(ring);
            }
        }
        for ring in stood.difference(&self.rings_with_no_way_aside) {
            tracing::warn!(robots = ?ring, "robots wait for each other in a ring and none can give way: the ring stands for a person");
        }
        self.rings_with_no_way_aside = stood;
        cancels
    }

    /// The robots of `ring` that alone can free it: those traffic holds inside the
    /// field of one stopped on it, and those the drive shadow stopped one on a link
    /// for. The stopped one is sent nowhere from there, and it drives on only once
    /// they have gone. None where no robot of the ring is stopped so.
    ///
    /// One in the field is asked once it stands at the end of what it was let drive
    /// (see [`Self::where_course_changes`]), and there though it may just have turned
    /// for another change (see [`Self::may_change_course`]): nothing else frees the
    /// ring. One that gave way already is not while the field stands breached all along: it
    /// is not what is in it, and would be sent to and fro. See ADR-106.
    ///
    /// One the shadow stopped a robot for is asked as a robot sent round is: once it
    /// has waited as long as the site says, where its course may change (see
    /// [`Self::where_course_changes`]). Two stopped for each other are both on links,
    /// where neither can be sent off, and stand for a person.
    fn only_these_free(&self, ring: &[Uuid], inputs: &[RobotInput]) -> Vec<Uuid> {
        let now = self.clock.sim_time_ms();
        let may_be_asked = |robot: &Uuid| {
            let waited = self
                .node_wait_since
                .get(robot)
                .map_or(0, |(_, since)| now.saturating_sub(*since));
            let head = self.route_heads.get(robot);
            let input = inputs.iter().find(|input| input.robot_id == *robot);
            waited >= self.site.reroute_after_ms
                && !self.shadow_paused.contains_key(robot)
                && head.zip(input).is_some_and(|(head, input)| {
                    self.may_change_course(input, true)
                        && self.where_course_changes(input, head.task) == Some(true)
                })
        };
        let in_field = ring
            .iter()
            .filter_map(|robot| Some((*robot, self.field_waits.get(robot)?)))
            .filter(|(robot, near)| !self.gave_way_to_field.contains(&(*robot, **near)))
            .map(|(_, near)| near)
            .filter(|near| !self.short_of_its_release(**near, inputs));
        let on_the_way = ring
            .iter()
            .filter_map(|robot| self.shadow_paused.get(robot))
            .flatten()
            .filter(|near| may_be_asked(near));
        in_field
            .chain(on_the_way)
            .filter(|near| ring.contains(near))
            .copied()
            .collect()
    }

    /// Whether `robot` has a way it was let drive and does not stand at the end of it,
    /// where its course may change (see [`Self::where_course_changes`]).
    fn short_of_its_release(&self, robot: Uuid, inputs: &[RobotInput]) -> bool {
        let input = inputs.iter().find(|input| input.robot_id == robot);
        let head = self.route_heads.get(&robot);
        head.zip(input)
            .is_some_and(|(head, input)| self.where_course_changes(input, head.task) != Some(true))
    }

    /// Whether `ring` stands for good on protective fields: a robot in the field of
    /// another has stood on its own for [`FIELD_STOP_PUSH_AFTER_MS`], short of where
    /// it could be asked to give way (see [`Self::only_these_free`]).
    fn shut_on_a_link(&self, ring: &[Uuid], inputs: &[RobotInput]) -> bool {
        let now = self.clock.sim_time_ms();
        ring.iter()
            .filter_map(|robot| self.field_waits.get(robot))
            .filter(|near| ring.contains(near) && self.short_of_its_release(**near, inputs))
            .filter_map(|near| self.field_stopped_since.get(near))
            .any(|since| now.saturating_sub(*since) >= FIELD_STOP_PUSH_AFTER_MS)
    }

    /// Why `robot` gives way at `node`: to the others of `ring`, as
    /// [`ROUTE_CHANGED_CODE`](super::ROUTE_CHANGED_CODE) is worded.
    fn why_gives_way(
        robot: Uuid,
        node: &str,
        ring: &[Uuid],
        inputs: &[RobotInput],
    ) -> BTreeMap<String, String> {
        let others: Vec<Uuid> = ring.iter().copied().filter(|r| *r != robot).collect();
        alarm_params([
            ("variant", "gives_way".to_owned()),
            ("node", node.to_owned()),
            ("holders", Self::names_of(&others, inputs)),
        ])
    }

    /// The first of `ranked` with a place to give way to that its move would set
    /// off for. Where a robot's way there is held at its first link, or at once
    /// enters a zone another robot of `ring` is in, it is looked at again keeping
    /// off that link's end, until it has no other way to leave by. A way into such
    /// a zone is taken only where no robot has another: the zone may let two in on
    /// ways that do not cross, but one kept to a single robot holds the move where
    /// it stands.
    fn one_to_give_way<'a>(
        &mut self,
        ranked: &[(u32, YieldRank, Uuid)],
        inputs: &'a [RobotInput],
        ring: &[Uuid],
    ) -> Option<Asked<'a>> {
        let mut through_a_zone = None;
        for (_, rank, task) in ranked {
            let robot = rank.robot;
            let Some(input) = inputs.iter().find(|i| i.robot_id == robot) else {
                continue;
            };
            let mut shut = BTreeSet::new();
            while let Some((node, off)) = self.give_way_place(input, inputs, ring, &shut) {
                let way = self.way_aside(input, &node, &off).unwrap_or_default();
                let held = self.way_out_held_by(robot, &way, inputs, ring);
                let zone = !held && self.enters_a_zone_of(input, &way, inputs, ring);
                let asked = Asked {
                    input,
                    task: *task,
                    node,
                    off,
                };
                if !held && !zone {
                    return Some(asked);
                }
                if zone {
                    through_a_zone.get_or_insert(asked);
                } else {
                    tracing::debug!(%robot, node = %asked.node, ?ring, "a robot of a ring would give way on a move the others hold where it stands");
                }
                if !way.get(1).is_some_and(|first| shut.insert(first.clone())) {
                    break;
                }
            }
        }
        through_a_zone
    }

    /// Whether `robot` is on a move to give way (see [`Self::give_way`]) and
    /// still stands at the node where it was asked to: the move never set off.
    /// A restart forgets where that was: the robot is then judged as any other.
    fn gave_way_in_vain(&self, robot: Uuid, inputs: &[RobotInput]) -> bool {
        if self.wait_moves.get(&robot).is_none_or(|m| !m.aside) {
            return false;
        }
        let (Some(input), Some(change), Some(world)) = (
            inputs.iter().find(|i| i.robot_id == robot),
            self.changed_at.get(&robot),
            self.world.as_ref(),
        ) else {
            return false;
        };
        input
            .place()
            .is_some_and(|(x, y)| world.node_at(x, y) == Some(change.node.as_str()))
    }

    /// The way `input`'s robot would drive to `node` keeping off `off`.
    fn way_aside(&self, input: &RobotInput, node: &str, off: &KeepOff) -> Option<Vec<String>> {
        let world = self.world.as_ref()?;
        let reach = Reach::of(input);
        let off = &world.closed_by(off);
        world
            .starts(input)
            .into_iter()
            .filter(|(start, _)| start != node)
            .filter_map(|(start, lead)| {
                let path = world.route_keeping_off(&start, node, &reach, off).ok()?;
                Some((lead + path.total_cost, path.node_ids))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, route)| route)
    }

    /// Whether `input`'s robot, let drive `route`, would first have to be let into
    /// a zone where another robot of `ring` stands or is let in: one of those its
    /// first release asks for together before it leaves its node (see
    /// [`WorldContext::first_release`]).
    fn enters_a_zone_of(
        &self,
        input: &RobotInput,
        route: &[String],
        inputs: &[RobotInput],
        ring: &[Uuid],
    ) -> bool {
        let Some((world, (x, y))) = self.world.as_ref().zip(input.place()) else {
            return false;
        };
        let window = world.release_window(route, 0, self.site.release_nodes);
        let ahead = world
            .route_entries(route, x, y, &world.zones_of(x, y), 0, window)
            .into_iter()
            .find(|(stop, _)| *stop == 0)
            .map(|(_, zones)| zones)
            .unwrap_or_default();
        let in_ring = |robot: &Uuid| *robot != input.robot_id && ring.contains(robot);
        let stands_in = |zone: &str| {
            inputs
                .iter()
                .filter(|other| in_ring(&other.robot_id))
                .filter_map(RobotInput::place)
                .any(|(x, y)| world.zones_of(x, y).contains(&zone))
        };
        let let_into = |zone: &str| {
            self.traffic_waits
                .values()
                .flatten()
                .any(|wait| wait.zone == zone && wait.granted.iter().any(in_ring))
        };
        ahead.iter().any(|zone| stands_in(zone) || let_into(zone))
    }

    /// Whether `robot`, giving way along `route`, would be
    /// held where it stands by a robot of `ring`: its way there leaves by a
    /// node one of them holds, along a lane one of them holds the other way
    /// or stands in (see [`NodeHolds::first_held`]), or too close to one of them
    /// (see [`super::Shadows::first_held`]). The nodes a move aside keeps
    /// off are only the nodes they hold, not their lanes. A lane one of them stands in on a
    /// link with no route does not hold it where its way leads away from that one (see
    /// [`NodeHolds::leads_away`]). Giving way where it is held
    /// frees nothing: the move waits for the robots it gives way to, and the
    /// ring stands again with it in it.
    fn way_out_held_by(
        &mut self,
        robot: Uuid,
        route: &[String],
        inputs: &[RobotInput],
        ring: &[Uuid],
    ) -> bool {
        let mut holds = self.holds_of_others(robot, inputs);
        holds.gives_way(robot);
        let Some(world) = self.world.as_ref() else {
            return false;
        };
        let on_its_way = holds.first_held(route, 0, route.len().saturating_sub(1), robot, world);
        let beside_it = self.shadows().first_held(world, robot, route, (0, 1));
        [on_its_way, beside_it]
            .into_iter()
            .flatten()
            .any(|held| held.index == 1 && held.holders.iter().any(|holder| ring.contains(holder)))
    }

    /// Where `input`'s robot gives way to the other robots of `ring`, with what
    /// its move keeps off, what they hold ahead: the nearest free wait
    /// node on none of their routes ahead nor inside a lane those routes
    /// drive or any robot stands in on a link with no route (see
    /// [`Self::lanes_stood_in`]), reached keeping off what they hold, and never
    /// the node it stands on, which frees nothing; with none and the site's
    /// [`GiveWayTo::FreeNode`], a plain node by the same rules; each first
    /// among the places reached without passing another robot's route end (see
    /// [`Self::aside_place`]). Its move keeps off the nodes `shut` too. `None`
    /// where it has nowhere to go.
    pub(super) fn give_way_place(
        &mut self,
        input: &RobotInput,
        inputs: &[RobotInput],
        ring: &[Uuid],
        shut: &BTreeSet<String>,
    ) -> Option<(String, KeepOff)> {
        let others: Vec<&RobotInput> = inputs
            .iter()
            .filter(|i| i.robot_id != input.robot_id && ring.contains(&i.robot_id))
            .collect();
        let at = self
            .world
            .as_ref()
            .zip(input.place())
            .and_then(|(w, (x, y))| w.node_at(x, y))
            .map(str::to_owned);
        // One that drives by no release holds the node it drives to next, though this
        // one stands there and sets off from it.
        let off: KeepOff = others
            .iter()
            .flat_map(|other| self.held_ahead(other, inputs))
            .filter(|barred| at.is_none() || barred.node() != at.as_ref())
            .chain(off_nodes(shut.iter().cloned()))
            .collect();
        let ways: Vec<Vec<String>> = others.iter().map(|other| self.route_ahead(other)).collect();
        // Aside in such a lane, this one would keep it shut, and would not be let out of it
        // again: it no longer gives way there.
        let stood_in = self.lanes_stood_in(input.robot_id, inputs);
        let clear = |world: &WorldContext, n: &RouteNode| {
            at.as_deref() != Some(n.id.as_str())
                && !shut.contains(&n.id)
                && !world
                    .lanes
                    .inner
                    .get(&n.id)
                    .is_some_and(|lane| stood_in.contains(lane))
                && ways
                    .iter()
                    .all(|way| !way.contains(&n.id) && !world.inside_a_lane_of(&n.id, way))
        };
        self.aside_place(input, inputs, &off, clear)
    }

    /// The part of `input`'s robot's route still ahead of it: from the node it
    /// stands at or last left on, by its word for the route's own task. With
    /// no such word, the whole route: a node already driven past cannot be told
    /// from one still to come.
    pub(super) fn route_ahead(&mut self, input: &RobotInput) -> Vec<String> {
        let progress = self.route_progress(input);
        let Some(route) = self.routes.get(&input.robot_id) else {
            return Vec::new();
        };
        match progress {
            Some(RouteProgress::Next(next)) => route
                .get(next.saturating_sub(1)..)
                .unwrap_or_default()
                .to_vec(),
            _ => route.clone(),
        }
    }

    /// Takes `event`, a robot's answer to the cancel that makes it give way
    /// (see [`Self::give_way`]), and says whether it was: the robot moves to
    /// the node it gives way at, a wait node or a plain one, as a move to a
    /// wait node, its route kept off the nodes the robots it faced hold,
    /// and its task goes out again once the move has ended. The robot stopped
    /// short of them, so nothing of the task's work is done.
    pub(super) fn give_way_answer(&mut self, input: &RobotInput, event: &RobotTaskEvent) -> bool {
        let RobotTaskEvent::TaskFailed { task_id, error, .. } = event else {
            return false;
        };
        if error != probe_fleet_interface::CANCELLED
            || !self
                .find_task(*task_id)
                .is_some_and(|t| t.state().can_transition_to(TaskState::Failed))
        {
            return false;
        }
        let Some(GiveWay { node, off }) = self.yield_cancels.remove(task_id) else {
            return false;
        };
        self.forget_cancels(*task_id);
        tracing::info!(robot = %input.robot_id, task = %task_id, %node, "the robot let its task go to give way");
        self.goes_again(input.robot_id, *task_id);
        self.end_route(input.robot_id, *task_id);
        let aside = Uuid::new_v4();
        self.reroutes.insert(aside, off);
        self.wait_moves.insert(
            input.robot_id,
            ParkMove {
                task: aside,
                node,
                accepted: false,
                keeps_off_ends: false,
                aside: true,
            },
        );
        self.giving_way.insert(input.robot_id, *task_id);
        let of_it = self.field_waits.iter();
        let of_it = of_it.filter(|(_, near)| **near == input.robot_id);
        self.gave_way_to_field
            .extend(of_it.map(|(stopped, near)| (*stopped, *near)));
        true
    }

    /// Whether `task` is held back while its robot moves to the wait node it
    /// gives way at (see [`Self::give_way_answer`]).
    pub(super) fn held_for_giving_way(&self, task: Uuid) -> bool {
        self.giving_way
            .iter()
            .any(|(robot, held)| *held == task && self.wait_moves.contains_key(robot))
    }
}

impl FieldAhead {
    /// How far ahead (m) a body centred at `at`, reaching `reach` m from its
    /// centre, stands in the strip, if any of it does.
    fn ahead(&self, at: (f64, f64), reach: f64) -> Option<f64> {
        let (dx, dy) = (at.0 - self.from.0, at.1 - self.from.1);
        let along = dx * self.way.0 + dy * self.way.1;
        let side = (dx * self.way.1 - dy * self.way.0).abs();
        (along > 0.0 && along - reach <= FIELD_REACH_M && side - reach <= self.half_width)
            .then_some(along)
    }
}

#[cfg(test)]
mod tests;
