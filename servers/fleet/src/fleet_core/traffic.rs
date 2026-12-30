//! Traffic: whose turn it is at a zone or a node, how far each robot's release
//! grows, and resending what a robot did not hear.

use super::congestion::STANDING_MPS;
use super::keep_off::{KeepOff, off_links, off_nodes};
use super::{
    BTreeSet, ChargeStage, Cow, FirstLeg, FleetCore, HOLD_RESEND_EVERY_MS, HashMap, HashSet, Held,
    Interrupt, InterruptIntent, Lap, LinkKey, LinkShape, MissionId, NodeHolds, NodeWait, Phase,
    Place, ProbeEvent, ReleaseStep, RobotAnnounce, RobotInput, RouteHead, RouteProgress,
    RouteRelease, RouteSent, Shadows, Spot, Task, TrafficContext, TrafficDecision, TrafficTurn,
    UnheardWay, Uuid, WaitKind, WaitedFor, WorldContext, ZoneOccupancy, ZoneRequest, ZoneState,
    ZoneWait, clear_apart, distance, door_spans, hold_let_on, robot_outline, standing_on,
    whole_link,
};
use crate::place_check::PlaceMotion;

/// What a tick's traffic turns came to: the zones each robot asked for, those
/// granted, and the releases that grew.
#[derive(Debug, Default)]
struct TurnsTaken {
    asked: Vec<(Uuid, Vec<String>)>,
    granted: HashMap<Uuid, Vec<String>>,
    releases: Vec<InterruptIntent>,
}

/// How far off the straight way to a route's first node a robot that does not
/// say how far it has got may stand and still be driving to that node, in
/// metres: a robot heading for a point keeps within a few centimetres of the
/// line to it, so a quarter of a metre off it, it has left that node behind.
const APPROACH_SLACK_M: f64 = 0.25;

impl FleetCore {
    /// Zone occupancy and reservation per configured zone, for the fanout.
    ///
    /// `positions` = the robots with where each is known to stand; one that never
    /// said is not among them. Occupant = that is inside the polygon. Reserved =
    /// traffic granted the robot entry (`last_grant`) but it has not crossed in
    /// yet. Zones with neither are omitted — "empty" is the reader's default, so the frame
    /// scales with activity rather than layout size. No world → empty.
    #[must_use]
    pub fn zone_states(&self, positions: &[(Uuid, f64, f64)]) -> Vec<ZoneState> {
        let Some(world) = self.world.as_ref() else {
            return Vec::new();
        };
        let mut states: Vec<ZoneState> = Vec::new();
        let mut push = |zone_id: &str, robot_id: Uuid, reserved: bool| {
            let index = states
                .iter()
                .position(|s| s.zone_id == zone_id)
                .unwrap_or_else(|| {
                    states.push(ZoneState {
                        zone_id: zone_id.to_string(),
                        occupants: Vec::new(),
                        reserved: Vec::new(),
                        polygon: None,
                    });
                    states.len() - 1
                });
            let state = &mut states[index];
            if reserved {
                state.reserved.push(robot_id);
            } else {
                state.occupants.push(robot_id);
            }
        };
        for &(robot_id, x, y) in positions {
            let current = world.zones_of(x, y);
            for zone_id in &current {
                push(zone_id, robot_id, false);
            }
            for granted in self.last_grant.get(&robot_id).into_iter().flatten() {
                if !current.contains(&granted.as_str()) {
                    push(granted, robot_id, true);
                }
            }
        }
        for state in &mut states {
            state.polygon = world
                .door_zones
                .iter()
                .find(|z| z.id == state.zone_id)
                .map(|z| z.polygon.vertices.clone());
        }
        states
    }

    /// Arbitrate zone entry via the held traffic plugin.
    pub fn evaluate_traffic(&mut self, ctx: &TrafficContext) -> Vec<TrafficDecision> {
        self.traffic.evaluate(ctx)
    }

    /// Per-hop traffic gating (ADR-015, only when a world is configured):
    /// each robot occupies the zone under its pose and requests the next zone
    /// along its route. The traffic plugin arbitrates; a `Wait`/`Deny` `Pause`s
    /// the robot at the boundary, a `Grant` `Resume`s a previously-paused one.
    ///
    /// Only a robot that does not drive by releases is stopped so; one that does
    /// stands at the end of its release. A Pause is all that keeps out of a zone a
    /// robot on another contract, which still drives what it must (see
    /// [`speaks_another_contract`]), and one of a kind that names no boot and never
    /// says what it speaks.
    ///
    /// A held robot whose route asks for no zone this tick has nothing left to
    /// wait for and is resumed (ADR-051 Am.3), however it came to be held.
    /// This tick's traffic interrupts: the gate's verdicts, and the hold sent
    /// again to a robot that does not hold still as traffic holds it.
    pub(super) fn traffic(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        let mut interrupts = self.gate_traffic(inputs);
        let lap = Lap::start(self.tick_times.as_ref());
        // Let go by a release that grows or a Resume, a robot stands a moment
        // longer before it sets off; one sent again what it was already let
        // is not let go anew.
        let let_go: Vec<Uuid> = interrupts
            .iter()
            .filter(|i| matches!(i.interrupt, Interrupt::Release { .. } | Interrupt::Resume))
            .map(|i| i.robot_id)
            .collect();
        let again = self.reassert_holds(inputs, &interrupts);
        interrupts.extend(again);
        let resent = self.resend_releases(inputs, &interrupts);
        interrupts.extend(resent);
        lap.end(Phase::TrafficReassert);
        let lap = Lap::start(self.tick_times.as_ref());
        self.find_wait_rings(inputs);
        lap.end(Phase::TrafficRings);
        let lap = Lap::start(self.tick_times.as_ref());
        self.watch_drive_stalls(inputs, &let_go);
        lap.end(Phase::TrafficStalls);
        interrupts
    }

    /// Send the hold again to a robot whose report disagrees with it (ADR-088
    /// D5): a Pause to one traffic holds that is not holding still, a Resume to
    /// one traffic let go that still is. A Pause or Resume goes out only when
    /// the hold changes, so one lost on the way, or a late copy of a handover
    /// that carried another, would leave the robot driving into a zone it is
    /// kept out of, or standing for good. It is sent once the robot has
    /// disagreed for [`HOLD_RESEND_EVERY_MS`], and again at that pace, so the
    /// frame that may still precede a hold just sent is not taken for a
    /// refusal. A silent robot is left to the offline path: it cannot hear. A
    /// robot that drives by releases is only resumed again: traffic stops it
    /// at the end of its release, never by a Pause, and one that still holds
    /// still once let go stands on a Pause of the fleet's own that did not
    /// lift. A robot whose pause stands (see [`Self::pause_stands`]) is not
    /// resumed for holding it. See ADR-103.
    fn reassert_holds(
        &mut self,
        inputs: &[RobotInput],
        sent: &[InterruptIntent],
    ) -> Vec<InterruptIntent> {
        let now_ms = self.clock.sim_time_ms();
        self.hold_mismatch_since
            .retain(|robot, _| inputs.iter().any(|i| i.robot_id == *robot));
        let mut again = Vec::new();
        for input in inputs {
            let robot = input.robot_id;
            let held = self.paused.contains(&robot);
            let changing = self.released.contains(&robot)
                || sent.iter().any(|i| {
                    i.robot_id == robot
                        && matches!(i.interrupt, Interrupt::Pause | Interrupt::Resume)
                });
            // The drive shadow keeps its own pauses: it pauses again each tick
            // a robot it holds is not holding still, and resumes the robot
            // once the way is clear (see `pause_shadowed`). Read here, such a
            // robot holding still would look let go and be resumed.
            if held == input.paused
                || input.silent
                || changing
                || (held && drives_by_release(input))
                || self.shadow_paused.contains_key(&robot)
            {
                self.hold_mismatch_since.remove(&robot);
                continue;
            }
            match self.hold_mismatch_since.get(&robot) {
                None => {
                    self.hold_mismatch_since.insert(robot, now_ms);
                }
                Some(since) if now_ms.saturating_sub(*since) >= HOLD_RESEND_EVERY_MS => {
                    self.hold_mismatch_since.insert(robot, now_ms);
                    if !held && self.pause_stands(input) {
                        tracing::debug!(%robot, "a robot holds a pause the fleet does not, and is not resumed while its pause stands");
                        continue;
                    }
                    let interrupt = if held {
                        Interrupt::Pause
                    } else {
                        Interrupt::Resume
                    };
                    tracing::warn!(%robot, ?interrupt, "a robot does not hold still as traffic holds it: sent again");
                    again.push(InterruptIntent {
                        robot_id: robot,
                        interrupt,
                    });
                }
                Some(_) => {}
            }
        }
        again
    }

    /// Whether a pause `input`'s robot holds is not to be lifted now: let go,
    /// it would drive a route the fleet does not hold. That is a robot whose
    /// route is asked for, one that says its route before the solution's
    /// handover is in, and one with no route held whose task has a cancel
    /// out, as a restored drive called off. The route taken back, or the
    /// answer to the cancel, lets it go. So does the pause of a robot held for
    /// a software update stand, until the hold ends: nothing is to set it
    /// moving while it is installed. And so does that of one that moved with no
    /// order of the fleet's, until a person has it (see [`Self::is_stray`]), and
    /// of one on work the fleet does not hold or another robot has, which it would
    /// drive on: a person sees to that, or the robot is off it.
    ///
    /// A cancel out on a route the fleet holds does not make a pause stand:
    /// what traffic grants on that route is still good, and a robot stopped
    /// partway through a turn ends the cancelled task only once it is let
    /// finish the turn, so kept paused it would never answer.
    pub(super) fn work_keeps_paused(&self, input: &RobotInput) -> bool {
        let called_off = !self.routes.contains_key(&input.robot_id)
            && [input.reported_executing, input.reported_task]
                .into_iter()
                .flatten()
                .any(|task| self.cancel_out(task));
        called_off
            || self.awaits_route_word(input)
            || self.route_word_waits_for_handover(input)
            || self.update_hold_of(input.robot_id).is_some()
            || self.is_stray(input.robot_id)
            || input.reported_executing.is_some_and(|task| {
                let what = self.reported_task_variant(input.robot_id, task);
                matches!(what, Some("unknown" | "taken"))
            })
    }

    /// Drops from `interrupts` each Resume to a robot whose pause stands (see
    /// [`Self::pause_stands`]). Every Resume of a tick passes here, so that no
    /// one judgement of traffic lets such a robot go, whichever of them the
    /// Resume came from. One dropped is not owed: a robot still holding a
    /// pause once its pause no longer stands is resumed by
    /// [`Self::reassert_holds`].
    ///
    /// Puts every cancel ahead of the rest too: a robot let go before it is told that its
    /// work is called off sets off on it.
    pub(super) fn keep_standing_pauses(
        &self,
        inputs: &[RobotInput],
        interrupts: &mut Vec<InterruptIntent>,
    ) {
        interrupts.retain(|intent| {
            intent.interrupt != Interrupt::Resume
                || !inputs
                    .iter()
                    .any(|input| input.robot_id == intent.robot_id && self.pause_stands(input))
        });
        interrupts.sort_by_key(|i| !matches!(i.interrupt, Interrupt::CancelTask { .. }));
    }

    /// Forgets what traffic held each robot for last tick, zones and nodes
    /// alike: each tick keeps only its own.
    fn clear_traffic_waits(&mut self) {
        self.traffic_waits.clear();
        self.node_waits.clear();
    }

    /// Takes the first legs last tick held moves back for (see
    /// [`Self::first_leg_held`]) as this tick's waits. One held only for zones asks for
    /// them in its turn among the robots on their routes: asking once those had theirs,
    /// it would wait for as long as they stream through. One held for a node too would
    /// only keep the zones from robots that can go.
    fn wait_to_set_off(&mut self) {
        for (robot, FirstLeg { node, zones }) in std::mem::take(&mut self.first_legs) {
            if self.routes.contains_key(&robot) {
                continue;
            }
            if !zones.is_empty() {
                if node.is_none() {
                    let asked = zones.iter().map(|wait| wait.zone.clone()).collect();
                    self.set_off_asks.insert(robot, asked);
                }
                self.traffic_waits.insert(robot, zones);
            }
            if let Some(wait) = node {
                self.node_waits.insert(robot, wait);
            }
        }
    }

    /// The turns of the robots that ask to be let into zones to set off, in the order
    /// of their ids.
    fn set_off_turns(&mut self) -> Vec<TrafficTurn> {
        let mut asks: Vec<(Uuid, Vec<String>)> = std::mem::take(&mut self.set_off_asks)
            .into_iter()
            .filter(|(robot, _)| !self.routes.contains_key(robot))
            .collect();
        asks.sort_unstable();
        asks.into_iter()
            .map(|(robot, zones)| TrafficTurn::SetOff(robot, zones))
            .collect()
    }

    /// Lets `robot`, off every node, into `zones` for the move that takes it off later
    /// this tick. It waits for no robot meanwhile.
    fn let_set_off(&mut self, robot: Uuid, zones: Vec<String>) {
        for wait in self.traffic_waits.get_mut(&robot).into_iter().flatten() {
            wait.standing.clear();
            wait.granted.clear();
        }
        self.set_off_grants.insert(robot, zones);
    }

    /// Whether a move is held back from `robot` while its first leg is held: it
    /// waits in traffic with no route. So does one whose work was taken away and that the
    /// drive shadow holds short of a body on its way: no more than the other is it to be sent
    /// round, and it stands in the way of others where it is.
    pub(super) fn waits_to_set_off(&self, robot: Uuid) -> bool {
        !self.routes.contains_key(&robot)
            && (self.node_waits.contains_key(&robot) || self.traffic_waits.contains_key(&robot))
    }

    /// What `input`'s robot, off every node, would drive into on its way to the
    /// node of `route` at index `first`, the one it first drives to: the robots at
    /// that node or let drive to it, or beside it, and the zones on the way kept
    /// from it; or those still ahead of it in a lane it would turn back in there (see
    /// [`NodeHolds::ahead_where_it_turns_back`]); or the robots it would pass too close to
    /// on the rest of the link it stands on (see [`Shadows::near`]). `None` where the way is
    /// free, for a robot at that node already, and for one that does not drive by releases,
    /// which traffic stops where it is. One that is to drive onto the node along a link is not
    /// at it, however near: it backs out of the dock it is to work at.
    /// For one that said it speaks another contract, the whole route is judged so,
    /// wherever it stands: nothing holds it short of a node of it.
    ///
    /// No release holds a robot short of that node: it stands on the way there and
    /// stops nowhere between. So a move whose first leg is held does not go out.
    ///
    /// The way is judged for all the drive shadow and node holds judge a robot on it for:
    /// sent out for less, the robot would only drive up to what stands on it. What a robot
    /// holds that is no bar to this one (see [`Self::no_bar_to`]) is left out, but never the
    /// place it stands at. See ADR-103.
    pub(super) fn first_leg_held(
        &mut self,
        input: &RobotInput,
        route: &[String],
        first: usize,
        inputs: &[RobotInput],
    ) -> Option<FirstLeg> {
        let robot = input.robot_id;
        if speaks_another_contract(input) {
            return self.whole_route_held(input, route, inputs);
        }
        let world = self.world.as_ref()?;
        let node = route.get(first).filter(|_| drives_by_release(input))?;
        let at = input.place()?;
        if first == 0 && world.reached(node, at.0, at.1) {
            return None;
        }
        let current = world.zones_of(at.0, at.1);
        let zones = world.zones_on_way_in(route, first, at, &current);
        let way = self.way_onto(input, route, first);
        let mut holds = self.holds_of_others(robot, inputs);
        holds.without(&self.no_bar_to(input, std::slice::from_ref(node), inputs));
        let world = self.world.as_ref()?;
        let standing = self.standing(world, inputs);
        let on_the_way_there = |holds: &NodeHolds| match &way {
            Some(way) => holds.on_link(way, robot),
            None => holds.holders_of(node, robot),
        };
        let mut holders = on_the_way_there(&holds);
        for other in on_the_way_there(standing.at_nodes()) {
            if !holders.contains(&other) {
                holders.push(other);
            }
        }
        let mut beside = self.shadows().near(world, robot, way.as_slice());
        for other in standing.bodies_on(robot, way.as_slice()) {
            if !beside.contains(&other) {
                beside.push(other);
            }
        }
        let ahead = holds.ahead_where_it_turns_back(route, first, robot, &world.lanes);
        let zones = self.zones_kept_from(input, &zones, inputs);
        let (holders, kind) = match way {
            _ if holders.is_empty() && !ahead.is_empty() => (ahead, WaitKind::Lane),
            Some(way) if holders.is_empty() => (beside, WaitKind::Shadow(way.link)),
            _ => (holders, WaitKind::Node),
        };
        if holders.is_empty() && zones.is_empty() {
            return None;
        }
        Some(FirstLeg {
            node: (!holders.is_empty()).then(|| NodeWait {
                node: node.clone(),
                holders,
                kind,
            }),
            zones,
        })
    }

    /// The robots of `inputs` whose holds are no bar to `input`'s robot on its way over
    /// `nodes`, as they are not to drive before it has gone.
    ///
    /// A robot stopped on a link holds the node at its end because it may drive there next, as
    /// this one does, or because its body reaches it. Neither would set off if each kept the
    /// other, so it is no bar while it stands clear of `nodes`, also where it says it is and is
    /// not believed; the one sent first keeps the other from them. Nor is a robot that stands
    /// paused for this one (see [`Shadows::stands_for`]). Where either stands is judged apart,
    /// by its body.
    pub(super) fn no_bar_to(
        &self,
        input: &RobotInput,
        nodes: &[String],
        inputs: &[RobotInput],
    ) -> HashSet<Uuid> {
        let Some(world) = self.world.as_ref() else {
            return HashSet::new();
        };
        let shadows = self.shadows();
        let clear_of_all = |other: &RobotInput| {
            let clear = clear_apart(other, input);
            let mut places = other.place().into_iter().chain(other.placing.unsure);
            places.all(|(x, y)| {
                nodes
                    .iter()
                    .filter_map(|id| world.drawn().get_node(id))
                    .all(|n| (x - n.position.x).hypot(y - n.position.y) > clear)
            })
        };
        inputs
            .iter()
            .filter(|other| other.robot_id != input.robot_id)
            .filter(|other| {
                shadows.stands_for(other.robot_id, input.robot_id)
                    || self.only_stands_on_a_link(other) && clear_of_all(other)
            })
            .map(|other| other.robot_id)
            .collect()
    }

    /// The way `input`'s robot, off every node, drives to the node of `route` at index
    /// `first`, the one it first drives to: the rest of the link it stands on. `None`
    /// for one at a node, or on no link that ends there.
    pub(super) fn way_onto(
        &self,
        input: &RobotInput,
        route: &[String],
        first: usize,
    ) -> Option<Place> {
        let world = self.world.as_ref()?;
        let spot = self.spot_of(input, world)?;
        let node = route.get(first)?;
        match first.checked_sub(1) {
            Some(behind) => standing_on(
                world.drawn(),
                &(route.get(behind)?.clone(), node.clone()),
                spot.position.0,
                spot.position.1,
            )
            .and_then(|at| {
                let to_m = whole_link(world.drawn(), route, first)?.to_m;
                Some(Place { to_m, ..at })
            }),
            None => world.link_onto(&spot, node),
        }
    }

    /// What of `route` keeps `input`'s robot from being sent along the whole of it:
    /// the first node or lane another robot holds or stands at, or the first link it would
    /// pass too close to one on, and the zones on it kept from the robot. Nothing stops it
    /// on the way, so all of it is judged as each piece of a release is, less what is no bar
    /// to it (see [`Self::no_bar_to`]).
    fn whole_route_held(
        &mut self,
        input: &RobotInput,
        route: &[String],
        inputs: &[RobotInput],
    ) -> Option<FirstLeg> {
        let robot = input.robot_id;
        let (x, y) = input.place()?;
        let last = route.len().saturating_sub(1);
        let mut holds = self.holds_of_others(robot, inputs);
        holds.without(&self.no_bar_to(input, route, inputs));
        // A lane held both ways is held by a robot that is let into it only after this one,
        // which takes all of its route at once: what else bars this one are the nodes it holds.
        holds.only_lanes_driven();
        let world = self.world.as_ref()?;
        let standing = self.standing(world, inputs);
        let wait = |index: usize, holders: Vec<Uuid>, kind: WaitKind| NodeWait {
            node: route[index].clone(),
            holders,
            kind,
        };
        let on_its_way = |holds: &NodeHolds| {
            let at_first = holds.holders_of(route.first()?, robot);
            if !at_first.is_empty() {
                return Some((0, at_first, WaitKind::Node));
            }
            let held = holds.first_held(route, 0, last, robot, world)?;
            Some((held.index, held.holders, held.kind))
        };
        let held = [on_its_way(&holds), on_its_way(standing.at_nodes())];
        let held = held.into_iter().flatten().min_by_key(|(index, ..)| *index);
        let node = held.or_else(|| {
            (1..=last).find_map(|index| {
                let link = whole_link(world.drawn(), route, index)?;
                let way = std::slice::from_ref(&link);
                let mut near = self.shadows().near(world, robot, way);
                for other in standing.bodies_on(robot, way) {
                    if !near.contains(&other) {
                        near.push(other);
                    }
                }
                (!near.is_empty()).then_some((index, near, WaitKind::Shadow(link.link)))
            })
        });
        let node = node.map(|(index, holders, kind)| wait(index, holders, kind));
        let zones: Vec<String> = world
            .route_entries(route, x, y, &world.zones_of(x, y), 0, last)
            .into_iter()
            .flat_map(|(_, zones)| zones)
            .collect();
        let zones = self.zones_kept_from(input, &zones, inputs);
        (node.is_some() || !zones.is_empty()).then_some(FirstLeg { node, zones })
    }

    /// Whether `input`'s robot stands still off every node with nothing it may
    /// still drive: no route held, none it drives a release of, none it may not
    /// have heard end.
    fn only_stands_on_a_link(&self, input: &RobotInput) -> bool {
        !self.routes.contains_key(&input.robot_id)
            && !self.unheard_ways.contains_key(&input.robot_id)
            && !self.drives_unheld_release(input)
            && stands_still(input)
            && self
                .world
                .as_ref()
                .zip(input.place())
                .is_some_and(|(world, (x, y))| world.stood_at(x, y).is_none())
    }

    /// How far along its route each robot in `inputs` is, and what each holds
    /// as the tick begins (see [`Self::node_holds`]).
    pub(super) fn progress_and_holds(
        &mut self,
        inputs: &[RobotInput],
    ) -> (HashMap<Uuid, RouteProgress>, NodeHolds) {
        let progress: HashMap<Uuid, RouteProgress> = inputs
            .iter()
            .filter_map(|input| Some((input.robot_id, self.route_progress(input)?)))
            .collect();
        self.refresh_node_pairs(inputs);
        let holds = self.node_holds(inputs, &progress);
        (progress, holds)
    }

    /// Works out again which nodes traffic holds together, and has the drive
    /// shadow's link stretch table worked out again off the tick, if the robots
    /// in `inputs` or the world changed since (see [`robot_outline`]). Traffic takes that
    /// table in as it begins a tick, before it reads where the robots are by it.
    pub(super) fn refresh_node_pairs(&mut self, inputs: &[RobotInput]) {
        let Some(world) = self.world.as_mut() else {
            return;
        };
        let outlines: Vec<_> = inputs.iter().filter_map(robot_outline).collect();
        world.shadow.ask(&world.design.graph, outlines.clone());
        world.node_pairs.every_size_known = outlines.len() == inputs.len();
        world.node_pairs.refresh(&world.design.graph, outlines);
    }

    /// What traffic is asked this tick, read on the world: the zones each
    /// robot stands in, with what a robot driving by releases holds and what
    /// one the fleet reads from no route may yet drive (see
    /// [`Self::may_reach`]); the turn
    /// each robot on a route takes, its release step or the zones of its next
    /// hop; and the robots on a route that ask for no zone ahead. One that never
    /// said where it stands takes no turn: it is let no further until it does.
    /// `holds`: what robots hold as the tick begins. `None` with no world.
    pub(super) fn traffic_requests(
        &self,
        inputs: &[RobotInput],
        progress: &HashMap<Uuid, RouteProgress>,
        holds: &NodeHolds,
    ) -> Option<(Vec<ZoneOccupancy>, Vec<TrafficTurn>, Vec<Uuid>)> {
        let world = self.world.as_ref()?;
        let mut occupancy = Vec::new();
        let mut turns = Vec::new();
        let mut clear_ahead = Vec::new();
        for input in inputs {
            let place = input.place();
            let current = place.map_or_else(Vec::new, |(x, y)| world.zones_of(x, y));
            let unsure = input.placing.unsure;
            let unsure = unsure.map_or_else(Vec::new, |(x, y)| world.zones_of(x, y));
            let stands_in = current.iter().chain(&unsure);
            occupancy.extend(stands_in.map(|zone_id| ZoneOccupancy {
                zone_id: (*zone_id).to_string(),
                robot_id: input.robot_id,
            }));
            // A release is never taken back, so the zones a robot may yet
            // drive into on a way the fleet reads from no route are its own,
            // as those a known release reaches into are.
            let reach = self.may_reach(input, world);
            let mut may_enter = world.zones_along(&reach, &current);
            // With no place it may be at any node of its way: a zone around the first of
            // them is entered by no link of that way.
            for node in self.way_left(input).iter().filter(|_| place.is_none()) {
                let node = world.drawn().get_node(node);
                let around = node.map(|n| world.zones_of(n.position.x, n.position.y));
                for zone in around.into_iter().flatten() {
                    if !may_enter.iter().any(|known| known == zone) {
                        may_enter.push(zone.to_owned());
                    }
                }
            }
            if let Some(at) = place
                && let Some(entry) = self
                    .unheld_entry(input, world)
                    .or_else(|| self.unheard_entry(input))
            {
                for zone in world.zones_on_way_in(&[entry], 0, at, &current) {
                    if !may_enter.contains(&zone) {
                        may_enter.push(zone);
                    }
                }
            }
            occupancy.extend(may_enter.into_iter().map(|zone_id| ZoneOccupancy {
                zone_id,
                robot_id: input.robot_id,
            }));
            let Some((x, y)) = place else {
                continue;
            };
            if let (Some(route), Some(&progress), Some(release)) = (
                self.routes.get(&input.robot_id),
                progress.get(&input.robot_id),
                self.releases
                    .get(&input.robot_id)
                    .filter(|_| drives_by_release(input)),
            ) {
                let known = self
                    .route_known
                    .get(&input.robot_id)
                    .copied()
                    .unwrap_or_else(|| world.knows(route));
                let mut step = world.release_step(
                    input,
                    (x, y),
                    route,
                    known,
                    release,
                    progress,
                    &current,
                    holds,
                    self.site.release_nodes,
                );
                step.stays |= self.is_stopped(input.robot_id)
                    || !self.shadow_judges(input)
                    || self.calling_back.contains_key(&input.robot_id)
                    || self.cancel_out(release.task);
                occupancy.extend(step.holds());
                turns.push(TrafficTurn::Release(step));
                continue;
            }
            if let (Some(route), Some(&progress)) = (
                self.routes.get(&input.robot_id),
                progress.get(&input.robot_id),
            ) {
                let ahead = world.next_hop_zones(route, x, y, &current, progress);
                if ahead.is_empty() {
                    clear_ahead.push(input.robot_id);
                } else {
                    turns.push(TrafficTurn::Hop(input.robot_id, ahead));
                }
            }
        }
        Some((occupancy, turns, clear_ahead))
    }

    pub(super) fn gate_traffic(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        self.node_waits_before = std::mem::take(&mut self.node_waits);
        let held_short: HashMap<Uuid, String> = self
            .node_waits_before
            .iter()
            .map(|(robot, wait)| (*robot, wait.node.clone()))
            .collect();
        self.clear_traffic_waits();
        self.wait_to_set_off();
        let set_off = self.set_off_turns();
        let lap = Lap::start(self.tick_times.as_ref());
        self.recover_releases(inputs);
        if let Some(world) = self.world.as_mut() {
            world.shadow.poll();
        }
        let (progress, mut holds) = self.progress_and_holds(inputs);
        lap.end(Phase::TrafficProgress);
        self.place_robots(inputs, &progress);
        let lap = Lap::start(self.tick_times.as_ref());
        // Phase 1 — build occupancy + per-hop requests.
        let Some((occupancy, mut turns, clear_ahead)) =
            self.traffic_requests(inputs, &progress, &holds)
        else {
            lap.end(Phase::TrafficRequests);
            // The parts a tick with no world skips are timed as runs that did
            // nothing: a tick report times every part of every pass.
            for part in [
                Phase::TrafficTurns,
                Phase::TrafficVerdicts,
                Phase::TrafficShadowPause,
                Phase::SpeedCap,
            ] {
                Lap::start(self.tick_times.as_ref()).end(part);
            }
            return Vec::new();
        };
        turns.extend(set_off);
        let turns = self.by_wait(turns, &held_short);
        // Those of this tick: a robot may have come from another queue since the last.
        holds.take_turns_from(&self.turn_wait_since);

        let mut interrupts = self.resume_release_drivers(&turns);
        // A tick with no requests at all is the one where the last held robot
        // runs out of zones: its resume goes out all the same.
        interrupts.extend(self.resume_clear_ahead(clear_ahead));
        lap.end(Phase::TrafficRequests);

        // Phase 2 — take each robot in turn, then turn verdicts into
        // Pause/Resume edges + events. A robot about to cross into several
        // zones at one point (their edges meet where it crosses) asks for each
        // and goes once all are granted.
        let lap = Lap::start(self.tick_times.as_ref());
        let TurnsTaken {
            asked,
            granted,
            releases,
        } = self.take_turns(&turns, &occupancy, holds, &progress);
        lap.end(Phase::TrafficTurns);
        let lap = Lap::start(self.tick_times.as_ref());
        let mut held = Vec::new();
        // Fail-closed floor: motion needs no grant — only a Pause stops a
        // robot — so a robot goes only when every zone it asked for was
        // granted. A Wait, a Deny, an unknown verdict or no answer at all
        // holds it, and it asks again every tick, so a later Grant resumes it.
        for (robot_id, zones) in asked {
            let all_granted = granted
                .get(&robot_id)
                .is_some_and(|got| zones.iter().all(|zone| got.contains(zone)));
            // A robot that drives by releases stands at the end of its release
            // instead, and one yet to set off has no move to stop: traffic neither
            // pauses nor resumes them.
            let turn = turns.iter().find(|turn| turn.robot() == robot_id);
            let by_pause = matches!(turn, Some(TrafficTurn::Hop(..)));
            let sets_off = matches!(turn, Some(TrafficTurn::SetOff(..)));
            if !all_granted {
                if sets_off && !self.traffic_waits.contains_key(&robot_id) {
                    // One to be brought back onto the network waits under its own
                    // alarm.
                    continue;
                }
                if by_pause && self.paused.insert(robot_id) {
                    interrupts.push(InterruptIntent {
                        robot_id,
                        interrupt: Interrupt::Pause,
                    });
                }
                held.push((robot_id, zones));
                continue;
            }
            if sets_off {
                self.let_set_off(robot_id, zones);
                continue;
            }
            // Record each grant once per new zone entry: the robot asks for the
            // same zones every tick until it physically crosses.
            let before = self.last_grant.get(&robot_id).cloned().unwrap_or_default();
            if before != zones {
                for zone_id in zones.iter().filter(|zone| !before.contains(zone)) {
                    let envelope = self.envelope();
                    self.append(ProbeEvent::ZoneEntryGranted {
                        envelope,
                        robot_id: robot_id.to_string(),
                        zone_id: zone_id.clone(),
                    });
                }
                self.last_grant.insert(robot_id, zones);
            }
            if by_pause && self.paused.remove(&robot_id) {
                interrupts.push(InterruptIntent {
                    robot_id,
                    interrupt: Interrupt::Resume,
                });
            }
        }
        interrupts.extend(releases);
        self.record_traffic_waits(&occupancy, &granted, &held);
        lap.end(Phase::TrafficVerdicts);
        let lap = Lap::start(self.tick_times.as_ref());
        interrupts.extend(self.pause_shadowed(inputs));
        lap.end(Phase::TrafficShadowPause);
        let lap = Lap::start(self.tick_times.as_ref());
        interrupts.extend(self.cap_speeds(inputs));
        lap.end(Phase::SpeedCap);
        interrupts
    }

    /// Puts this tick's traffic turns in the order they are taken: the robots
    /// that wait, for zones ahead or for the node they were held short of last
    /// tick (`held_short`), come first, those that have waited longest first; the rest follow
    /// in the order they came. A zone or a node two robots would take in one
    /// tick goes to the one taken first, so taken as they came alone, a robot
    /// late in that order loses every such tick, and one that meets a steady
    /// stream of robots from another way at a zone or a merging node waits for
    /// as long as the stream lasts. A robot let drive on with no wait goes
    /// after those that wait, or it would take the node first again and again.
    /// A robot keeps its place for a node until it is let drive past it or its
    /// route no longer runs there, through a tick it is not judged waiting, as
    /// when its report lags: one tick missed would send it to the back of the
    /// queue it has waited longest in. See ADR-103.
    fn by_wait(
        &mut self,
        turns: Vec<TrafficTurn>,
        held_short: &HashMap<Uuid, String>,
    ) -> Vec<TrafficTurn> {
        let waiting: Vec<(Uuid, WaitedFor)> = turns
            .iter()
            .filter_map(|turn| match turn {
                TrafficTurn::Release(step) => step
                    .first
                    .as_ref()
                    .map(|(_, zones)| WaitedFor::Zones(zones.clone()))
                    .or_else(|| {
                        held_short
                            .get(&step.robot)
                            .map(|node| WaitedFor::Node(node.clone()))
                    })
                    .map(|waited| (step.robot, waited)),
                TrafficTurn::Hop(robot, zones) | TrafficTurn::SetOff(robot, zones) => {
                    Some((*robot, WaitedFor::Zones(zones.clone())))
                }
            })
            .collect();
        let (routes, releases) = (&self.routes, &self.releases);
        self.turn_wait_since.retain(|robot, (waited, _)| {
            match waiting.iter().find(|(other, _)| other == robot) {
                // The other zones of a bundle may come and go with what stands
                // past them; the robot waits for this one all the while.
                Some((_, now)) => {
                    let still = match (now, &*waited) {
                        (WaitedFor::Zones(now), WaitedFor::Zones(waited)) => {
                            now.iter().any(|zone| waited.contains(zone))
                        }
                        _ => now == waited,
                    };
                    waited.clone_from(now);
                    still
                }
                None => match waited {
                    WaitedFor::Node(node) => routes
                        .get(robot)
                        .zip(releases.get(robot))
                        .is_some_and(|(route, release)| {
                            route.iter().skip(release.until + 1).any(|n| n == node)
                        }),
                    WaitedFor::Zones(_) => false,
                },
            }
        });
        for (robot, waited) in waiting {
            if !self.turn_wait_since.contains_key(&robot) {
                self.turn_wait_since
                    .insert(robot, (waited, self.turn_wait_next));
                self.turn_wait_next += 1;
            }
        }
        let since = &self.turn_wait_since;
        let place = |turn: &TrafficTurn| since.get(&turn.robot()).map(|(_, place)| *place);
        let (mut waiters, rest): (Vec<_>, Vec<_>) =
            turns.into_iter().partition(|turn| place(turn).is_some());
        waiters.sort_by_key(|turn| place(turn));
        waiters.extend(rest);
        waiters
    }

    /// Takes the robots of this tick's traffic one at a time, in the order
    /// [`Self::by_wait`] puts them (see [`TrafficTurn`]). A robot that
    /// drives by releases has its way out of the zones ahead judged once (see
    /// [`ReleaseStep::way_out`]), against what the robots taken before it were
    /// let drive to this tick, and asks for the zones only where it is clear;
    /// the zones a robot asks for are judged as one bundle with those of the
    /// robots before it (see [`Self::arbitrate_bundle`]); and a release then
    /// grows as far as that allows, holding what it is let drive to for the
    /// robots after it.
    fn take_turns(
        &mut self,
        turns: &[TrafficTurn],
        occupancy: &[ZoneOccupancy],
        mut holds: NodeHolds,
        progress: &HashMap<Uuid, RouteProgress>,
    ) -> TurnsTaken {
        let mut taken = Vec::new();
        let TurnsTaken {
            mut asked,
            mut granted,
            mut releases,
        } = TurnsTaken::default();
        for turn in turns {
            let (robot, zones, way_out) = match turn {
                TrafficTurn::Release(step) => {
                    let way_out = self
                        .way_out(step, &holds, progress)
                        .or_else(|| self.shadowed_out(step));
                    // Let no further, it asks for nothing (see `grow_release`).
                    let asks = if step.stays {
                        Vec::new()
                    } else {
                        step.asks(way_out.as_ref())
                    };
                    (step.robot, asks, way_out)
                }
                TrafficTurn::Hop(robot, zones) | TrafficTurn::SetOff(robot, zones) => {
                    (*robot, zones.clone(), None)
                }
            };
            if !zones.is_empty() {
                if let Some(got) = self.arbitrate_bundle(occupancy, &mut taken, robot, &zones) {
                    granted.insert(robot, got);
                }
                asked.push((robot, zones));
            }
            if let TrafficTurn::Release(step) = turn {
                releases.extend(self.grow_release(step, granted.get(&robot), way_out, &mut holds));
            }
        }
        TurnsTaken {
            asked,
            granted,
            releases,
        }
    }

    /// `step`'s way out of the zones ahead as `holds` stand (see
    /// [`ReleaseStep::way_out`]); `None` for a robot with no route or release.
    ///
    /// A way out held, past the zones' first node, only by robots that drive on
    /// past the node clear of the zones (see [`Self::drives_on_clear`]) and
    /// can go on from it (see [`Self::goes_on`]) is no bar: let in, the robot
    /// waits inside, short of the node, for robots that need nothing it holds.
    /// Kept out, it would stand where it is, as on the node such a robot waits
    /// for. Past a row it may stand nowhere on (see [`ReleaseStep::row`]) it could
    /// not wait inside, so there it is a bar. A robot that may stay on the node or turn into the zones still
    /// bars it, as it may wait for the zones the robot would hold. So does one
    /// that stands there behind other robots: the robot would stand inside
    /// the zones for as long as that queue stood, across the way of every
    /// robot that crosses them and needs nothing of the queue's. So does any
    /// robot on the way to the zones or on their first node: the robot would
    /// wait for it short of the zones, holding them against a robot at their
    /// edge.
    ///
    /// Policy TP-05.
    fn way_out(
        &self,
        step: &ReleaseStep,
        holds: &NodeHolds,
        progress: &HashMap<Uuid, RouteProgress>,
    ) -> Option<Held> {
        let route = self.routes.get(&step.robot)?;
        let release = self.releases.get(&step.robot)?;
        let world = self.world.as_ref()?;
        let held = step.way_out(route, release.until, holds, world)?;
        let (short, zones) = step.first.as_ref()?;
        let node = &route[held.index];
        let leaving = !step.row
            && held.index > short + 1
            && held.holders.iter().all(|holder| {
                self.drives_on_clear(*holder, node, zones, progress, world)
                    && self.goes_on(*holder, node, step.robot, progress)
            });
        (!leaving).then_some(held)
    }

    /// What the drive shadow holds `step`'s robot short of the zones ahead for, as
    /// robots are let on so far this tick: on its way up to them and into the
    /// first, and all the way out where it may stand nowhere on it (see
    /// [`ReleaseStep::row`]). Granted zones it would not drive into, it would only
    /// keep others out of them.
    ///
    /// Policy TP-09.
    fn shadowed_out(&self, step: &ReleaseStep) -> Option<Held> {
        let (before, _) = step.first.as_ref()?;
        let route = self.routes.get(&step.robot)?;
        let release = self.releases.get(&step.robot)?;
        let world = self.world.as_ref()?;
        let end = if step.row { step.exit } else { before + 1 };
        self.shadows()
            .first_held(world, step.robot, route, (release.until, end))
    }

    /// Whether `holder` can go on from `node` once `robot` has moved: it was
    /// let drive past the node already, or it stood held short as the tick
    /// began with every robot it waited for being `robot`, or waiting in turn
    /// only for `robot`. One that waits for any other robot stands in a queue
    /// that `robot` moving does not free, and one neither let on nor held
    /// short waits for something else: zones, a door, its own work.
    fn goes_on(
        &self,
        holder: Uuid,
        node: &str,
        robot: Uuid,
        progress: &HashMap<Uuid, RouteProgress>,
    ) -> bool {
        let let_past = || {
            let route = self.routes.get(&holder)?;
            let release = self.releases.get(&holder)?;
            let Some(RouteProgress::Next(next)) = progress.get(&holder) else {
                return None;
            };
            let from = next.saturating_sub(1);
            let at = from + route.get(from..)?.iter().position(|n| n == node)?;
            Some(release.until > at)
        };
        if let_past() == Some(true) {
            return true;
        }
        self.freed_by(holder, robot, &mut HashMap::new())
    }

    /// Whether every wait `one` stands in, as the tick began, ends at `robot`.
    ///
    /// `walked` holds each robot's answer once known, and `false` while its
    /// own waits are being walked: a wait that comes back to a robot still
    /// being walked is a ring `robot` is not in, which `robot` moving does not
    /// break. A robot two waits meet at is answered once for both.
    fn freed_by(&self, one: Uuid, robot: Uuid, walked: &mut HashMap<Uuid, bool>) -> bool {
        if let Some(&known) = walked.get(&one) {
            return known;
        }
        walked.insert(one, false);
        let freed = self.node_waits_before.get(&one).is_some_and(|wait| {
            !wait.holders.is_empty()
                && wait
                    .holders
                    .iter()
                    .all(|other| *other == robot || self.freed_by(*other, robot, walked))
        });
        walked.insert(one, freed);
        freed
    }

    /// Whether `robot` drives on from `node` clear of the zones `zones`: it does
    /// not stand there once done (at the end of its route, or at the entry node
    /// of the dock it ends in), and nothing of the rest of its route lies in or
    /// enters those zones. A robot with no route, or that does not say how far
    /// along it is, may stay or turn into them.
    pub(super) fn drives_on_clear(
        &self,
        robot: Uuid,
        node: &str,
        zones: &[String],
        progress: &HashMap<Uuid, RouteProgress>,
        world: &WorldContext,
    ) -> bool {
        let (Some(route), Some(RouteProgress::Next(next))) =
            (self.routes.get(&robot), progress.get(&robot))
        else {
            return false;
        };
        let ahead = route.get(next.saturating_sub(1)..).unwrap_or_default();
        let Some(last) = ahead.last() else {
            return false;
        };
        let stands = world.dock_entry(last).unwrap_or(last);
        stands != node && (0..ahead.len()).all(|i| world.clear_of(ahead, i, zones))
    }

    /// What each robot in `inputs` holds now (see [`NodeHolds`]). A robot that
    /// drives by releases and does not say how far it is holds its release
    /// from the route's start: the nodes behind it are not told from those
    /// ahead, and a release is never taken back.
    ///
    /// Policy TP-03.
    pub(super) fn node_holds(
        &self,
        inputs: &[RobotInput],
        progress: &HashMap<Uuid, RouteProgress>,
    ) -> NodeHolds {
        let Some(world) = self.world.as_ref() else {
            return NodeHolds::default();
        };
        let mut holds = NodeHolds::of(world, inputs);
        for (robot, _) in self.wait_moves.iter().filter(|(_, to)| to.aside) {
            holds.gives_way(*robot);
        }
        holds.take_turns_from(&self.turn_wait_since);
        for input in inputs {
            let robot = input.robot_id;
            let spot = self.spot_of(input, world);
            let at = spot.as_ref().and_then(|spot| spot.node.as_deref());
            if let Some(node) = at {
                holds.take(node, robot);
            }
            let route = self.routes.get(&robot);
            let last = route.map_or(0, |route| route.len().saturating_sub(1));
            let released = self
                .releases
                .get(&robot)
                .filter(|_| drives_by_release(input))
                .map(|release| release.until.min(last));
            // A robot that drives by releases stands at the end of its release
            // while it says it drives to the node past it.
            let range = match (route.and(progress.get(&robot)), released) {
                (Some(RouteProgress::Next(next)), Some(until)) => {
                    let left = next.saturating_sub(1);
                    Some((left, until.max(left)))
                }
                (Some(RouteProgress::Next(next)), None) if speaks_another_contract(input) => {
                    Some((next.saturating_sub(1), last))
                }
                (Some(RouteProgress::Unsaid { .. }), None) if speaks_another_contract(input) => {
                    Some((0, last))
                }
                (Some(RouteProgress::Next(next)), None) => {
                    Some((next.saturating_sub(1), (*next).min(last)))
                }
                (Some(RouteProgress::Unsaid { .. }), Some(until)) => Some((0, until)),
                _ => None,
            };
            // A robot let drive to the end of its route, or to the entry node
            // of the dock it ends in, will stand there with no way on, so it
            // holds the lanes there from then, not once it arrives: let wait at
            // a lane's other end in the meantime, another robot would hold the
            // lane the way this one may next come back.
            let no_way_on = match (route, range) {
                (Some(route), Some((from, to))) => {
                    holds.take_route(route, from, to, robot, &world.lanes);
                    if at == Some(route[to].as_str()) && self.is_let_no_further(input, to) {
                        holds.waits_at_start(&route[to..], robot, &world.lanes);
                    }
                    let end = route.last().map(String::as_str);
                    if end == at {
                        end
                    } else {
                        world.standing_ahead(route, to)
                    }
                }
                _ => at,
            };
            // A robot at a dock's contact node with no route and no task, one
            // kept on its charger or stopped there, drives out only on the
            // fleet's next move, which takes the entry node by its release.
            let docked_idle = route.is_none()
                && at.is_some_and(|at| world.dock_entry(at).is_some())
                && input.reported_executing.is_none();
            if let Some(node) = no_way_on {
                if self.charging_at(robot, node) || docked_idle {
                    holds.take_charging(node, robot, world);
                } else {
                    holds.take_standing(node, robot, world);
                }
            }
            // A robot not heard from whose route ended meanwhile may drive on
            // to the end of what it was let drive.
            if let Some(way) = route
                .is_none()
                .then(|| self.unheard_ways.get(&robot))
                .flatten()
            {
                let from = said_next_for(input, way.task)
                    .map_or(0, |next| next.saturating_sub(1))
                    .min(way.until);
                holds.take_route(&way.route, from, way.until, robot, &world.lanes);
                if let Some(node) = world.standing_ahead(&way.route, way.until) {
                    holds.take_standing(node, robot, world);
                }
            }
            self.hold_way_onto_first(&mut holds, input, progress.get(&robot), world);
            // With no route to read, a robot at no node is on a link: one stopped
            // there, or one whose task was taken back mid-link and still drives
            // on to stop. Holding nothing, it would be driven through.
            if range.is_none()
                && at.is_none()
                && let Some(spot) = &spot
            {
                self.hold_on_its_links(&mut holds, input, spot, world);
            }
            hold_where_it_may_be(&mut holds, input, world);
            holds.take_reach(&self.unheld_reach(input, world), robot, world);
            if let Some(entry) = self.unheld_entry(input, world) {
                holds.take(&entry, robot);
                holds.take_standing(&entry, robot, world);
            }
        }
        holds
    }

    /// Takes in `holds` what `input`'s robot keeps at `spot`, on a link with no route: both
    /// ends of the link, which it may yet drive to, or for one that has stopped there only
    /// what its body reaches (see [`Self::stays_where_it_stopped`]). The drive shadow judges
    /// its body for those who pass; it cannot while the size of one of them is not known, and
    /// then it keeps both.
    fn hold_on_its_links(
        &self,
        holds: &mut NodeHolds,
        input: &RobotInput,
        spot: &Spot,
        world: &WorldContext,
    ) {
        let robot = input.robot_id;
        let body = input
            .footprint
            .filter(|_| world.node_pairs.every_size_known);
        if let Some(body) = body.filter(|_| self.stays_where_it_stopped(input)) {
            let clear_m = world.node_pairs.clear_of(&body);
            holds.take_where_it_stopped(spot, clear_m, robot, world);
        } else {
            holds.take_links_under(spot, robot, world);
        }
        if self.stands_with_no_way(input) {
            holds.stands_in_lanes_of(spot, robot, world);
        }
    }

    /// Whether `input`'s robot is heard to stand still on a link where it says, with nothing it
    /// may still drive (see [`Self::only_stands_on_a_link`]): it drives nowhere before the fleet
    /// sends it. One not heard since a restart, or not sure of its place, may be anywhere.
    fn stands_with_no_way(&self, input: &RobotInput) -> bool {
        self.only_stands_on_a_link(input) && self.is_sure_to_stand(input)
    }

    /// Whether `input`'s robot has stopped on a link where it cannot drive on by itself (see
    /// [`Self::has_stopped`]), and nothing but the fleet can have it leave: it says it has no
    /// work, the fleet's or another's, which it might take up again once it is let go, no
    /// person drives it or pushes it, and it was not found moving with no order.
    fn stays_where_it_stopped(&self, input: &RobotInput) -> bool {
        self.has_stopped(input.robot_id)
            && self.stands_with_no_way(input)
            && input.reported_executing.is_none()
            && !input.work_left
            && input.automatic
            && input.placing.motion == PlaceMotion::Stands
            && !self.is_stray(input.robot_id)
    }

    /// Whether `input`'s robot surely stands and says that it holds no release past the node of
    /// its route at index `until`, nor part of the way on from it: what a fleet started anew
    /// knows of it may be less.
    fn is_let_no_further(&self, input: &RobotInput, until: usize) -> bool {
        let no_further = |until: u32| {
            let said = input.release;
            said.is_some_and(|said| said.reach() <= (until, 0))
        };
        self.is_sure_to_stand(input) && u32::try_from(until).is_ok_and(no_further)
    }

    /// Whether `input`'s robot is heard to stand, where it says it does.
    fn is_sure_to_stand(&self, input: &RobotInput) -> bool {
        input.heard
            && !input.silent
            && input.place_now().is_some()
            && input.placing.unsure.is_none()
            && !self.moves(input)
    }

    /// The lanes robots other than `robot` stand in with no route, on a link of theirs. Such a
    /// robot has still to come out by one end of its lane or the other, or never will, and keeps
    /// all of it until then.
    pub(super) fn lanes_stood_in(&self, robot: Uuid, inputs: &[RobotInput]) -> HashSet<usize> {
        let Some(world) = self.world.as_ref() else {
            return HashSet::new();
        };
        inputs
            .iter()
            .filter(|i| i.robot_id != robot && !self.routes.contains_key(&i.robot_id))
            .filter_map(|input| self.spot_of(input, world))
            .filter(|spot| spot.node.is_none())
            .flat_map(|spot| world.links_under(&spot))
            .filter_map(|(from, to)| Some(world.lanes.link(&from, &to)?.0))
            .collect()
    }

    /// Takes in `holds` for `input`'s robot the link it drives to the first node of its way,
    /// which is no link of that way: the rest of it where its place shows it, and else all of
    /// the one it set off on.
    fn hold_way_onto_first(
        &self,
        holds: &mut NodeHolds,
        input: &RobotInput,
        progress: Option<&RouteProgress>,
        world: &WorldContext,
    ) {
        if let Some((from, to)) = self.link_set_off_on(input) {
            holds.take_link_onto(from, to, input.robot_id, &world.lanes);
        } else if let Some(spot) = self.spot_of(input, world)
            && let Some(way) = self.way_onto_first(input, progress, world, &spot)
        {
            holds.take_way_onto(&way, input.robot_id);
        }
    }

    /// The links `input`'s robot may yet drive on a release of a route the
    /// fleet does not hold (see [`Self::drives_unheld_release`]); none for
    /// any other robot, and none once it stands at the end of that release.
    ///
    /// Such a robot drives on to the end of its release before it stands.
    /// Which links those are only the robot knows; it says how many nodes it
    /// holds, so every link it could reach within as many, and the link it is
    /// on, are taken as its way. Node holds, zones, lanes and the drive shadow
    /// all read this one reach, so that none of it is given to another robot
    /// by any of them. See ADR-051.
    pub(super) fn unheld_reach(&self, input: &RobotInput, world: &WorldContext) -> Vec<LinkKey> {
        if !self.drives_unheld_release(input) {
            return Vec::new();
        }
        let (Some(next), Some(until)) = (input.route_next, input.released_until()) else {
            return Vec::new();
        };
        if until < next {
            return Vec::new();
        }
        let Some(spot) = self.spot_of(input, world) else {
            return Vec::new();
        };
        if let Some(node) = spot.node.as_deref() {
            return world.reach(Vec::new(), &[node.to_owned()], until - next + 1);
        }
        let under = world.links_under(&spot);
        let mut ends: Vec<String> = Vec::new();
        for end in under.iter().flat_map(|(from, to)| [from, to]) {
            if !ends.contains(end) {
                ends.push(end.clone());
            }
        }
        ends.extend(self.unheld_entry(input, world));
        world.reach(under, &ends, until - next)
    }

    /// The node `input`'s robot comes onto the network at, while it drives a
    /// release of a route the fleet does not hold (see
    /// [`Self::drives_unheld_release`]) off every node and link; `None` for
    /// any other robot, and once it stands at the end of that release.
    ///
    /// Such a robot is on no link to read its way from, so nothing of where
    /// it stands says what it drives onto: a rejoin drives straight to its
    /// route's one node from off the network. The node of the rejoin the
    /// fleet sent it is that node; for any other drive the node nearest it is
    /// taken. Node holds take it as the robot's, to stand at, and zones the
    /// straight way to it. See ADR-107.
    pub(super) fn unheld_entry(&self, input: &RobotInput, world: &WorldContext) -> Option<String> {
        if !self.drives_unheld_release(input) {
            return None;
        }
        let (next, until) = input.route_next.zip(input.released_until())?;
        let spot = self.spot_of(input, world)?;
        if until < next || spot.node.is_some() || !world.links_under(&spot).is_empty() {
            return None;
        }
        let (x, y) = input.place()?;
        self.rejoin_moves
            .get(&input.robot_id)
            .filter(|rejoin| input.reported_executing == Some(rejoin.task))
            .map(|rejoin| rejoin.node.clone())
            .or_else(|| world.nearest_node_id(x, y).map(str::to_owned))
    }

    /// The node `input`'s robot, not heard from when its task ended, may still
    /// drive straight to: the first of the way kept for it (see [`UnheardWay`]),
    /// unless it said it drives to a later one.
    pub(super) fn unheard_entry(&self, input: &RobotInput) -> Option<String> {
        if self.routes.contains_key(&input.robot_id) {
            return None;
        }
        let way = self.unheard_ways.get(&input.robot_id)?;
        let past_first = said_next_for(input, way.task).is_some_and(|next| next > 0);
        way.route.first().filter(|_| !past_first).cloned()
    }

    /// The link `input`'s robot set off on to the first node of its way, where it may still be
    /// on it and no place tells (see [`RouteHead::behind`]). `None` once it says that it
    /// drives to a later node, and for one with a place, which shows the link it is on.
    pub(super) fn link_set_off_on(&self, input: &RobotInput) -> Option<(&str, &str)> {
        if input.place().is_some() {
            return None;
        }
        let robot = input.robot_id;
        let (behind, route, next) = if let Some(route) = self.routes.get(&robot) {
            let head = self.route_heads.get(&robot)?;
            (&head.behind, route, self.said_next(input))
        } else {
            let way = self.unheard_ways.get(&robot)?;
            (&way.behind, &way.route, said_next_for(input, way.task))
        };
        let past_first = next.is_some_and(|next| next > 0);
        let behind = behind.as_deref().filter(|_| !past_first)?;
        Some((behind, route.first()?))
    }

    /// The nodes of its way `input`'s robot may still be at or drive to: of the route held
    /// for it, or of the way kept for it (see [`UnheardWay`]), from the one before the node
    /// it says it drives to next, and from the first where it does not say.
    fn way_left(&self, input: &RobotInput) -> &[String] {
        let robot = input.robot_id;
        let (route, until, next) = if let Some(route) = self.routes.get(&robot) {
            let last = route.len().saturating_sub(1);
            let release = self
                .releases
                .get(&robot)
                .filter(|_| drives_by_release(input));
            let until = release.map_or(last, |release| release.until.min(last));
            (route, until, self.said_next(input))
        } else if let Some(way) = self.unheard_ways.get(&robot) {
            (&way.route, way.until, said_next_for(input, way.task))
        } else {
            return &[];
        };
        let from = next.map_or(0, |next| next.saturating_sub(1)).min(until);
        route.get(from..=until).unwrap_or_default()
    }

    /// The zones among `zones` that `input`'s robot may not be sent into now, each
    /// with the other robots standing in it or let into it as traffic, work and
    /// moves of this tick left them; empty where traffic lets it into all of them.
    /// One let in to set off counts though its move has not gone out yet.
    pub(super) fn zones_kept_from(
        &mut self,
        input: &RobotInput,
        zones: &[String],
        inputs: &[RobotInput],
    ) -> Vec<ZoneWait> {
        if zones.is_empty() {
            return Vec::new();
        }
        let (_, occupancy) = self.holds_and_zones(inputs);
        self.kept_out_of(input.robot_id, zones, &occupancy)
    }

    /// What the robots hold now, and the zones they stand in or were let into, as
    /// [`Self::zones_kept_from`] reads them.
    pub(super) fn holds_and_zones(
        &mut self,
        inputs: &[RobotInput],
    ) -> (NodeHolds, Vec<ZoneOccupancy>) {
        let (progress, holds) = self.progress_and_holds(inputs);
        let Some((mut occupancy, turns, _)) = self.traffic_requests(inputs, &progress, &holds)
        else {
            return (holds, Vec::new());
        };
        // A robot that does not drive by releases holds a zone it was let into
        // by no release: its last grant says so while the zone is still ahead.
        for turn in &turns {
            let TrafficTurn::Hop(robot, ahead) = turn else {
                continue;
            };
            let let_in = self.last_grant.get(robot).into_iter().flatten();
            occupancy.extend(let_in.filter(|zone| ahead.contains(zone)).map(|zone| {
                ZoneOccupancy {
                    zone_id: zone.clone(),
                    robot_id: *robot,
                }
            }));
        }
        for (robot, zones) in &self.set_off_grants {
            occupancy.extend(zones.iter().map(|zone| ZoneOccupancy {
                zone_id: zone.clone(),
                robot_id: *robot,
            }));
        }
        (holds, occupancy)
    }

    /// [`Self::zones_kept_from`] for `robot`, the zones taken as `occupancy` says.
    pub(super) fn kept_out_of(
        &mut self,
        robot: Uuid,
        zones: &[String],
        occupancy: &[ZoneOccupancy],
    ) -> Vec<ZoneWait> {
        let others = occupancy.iter().filter(|o| o.robot_id != robot);
        let occupancy: Vec<ZoneOccupancy> = others.cloned().collect();
        if self
            .arbitrate_bundle(&occupancy, &mut Vec::new(), robot, zones)
            .is_some()
        {
            return Vec::new();
        }
        let waits = |zone: &String| {
            let mut standing: Vec<Uuid> = occupancy
                .iter()
                .filter(|o| o.zone_id == *zone)
                .map(|o| o.robot_id)
                .collect();
            standing.sort_unstable();
            standing.dedup();
            ZoneWait {
                zone: zone.clone(),
                standing,
                granted: Vec::new(),
            }
        };
        let kept: Vec<ZoneWait> = zones.iter().map(waits).collect();
        // Refused for none of the robots there, it waits for all it asked for.
        if kept.iter().all(|wait| wait.standing.is_empty()) {
            return kept;
        }
        kept.into_iter()
            .filter(|wait| !wait.standing.is_empty())
            .collect()
    }

    /// The links `input`'s robot may yet drive that the fleet reads from no
    /// route it holds for it; none for a robot on a route whose place on it is
    /// known and believed. Zones and the drive shadow read them as the robot's, as node holds
    /// and lanes are taken for each case, so that no judgement gives another robot what
    /// this one may still drive:
    ///
    /// - on a release of a route the fleet does not hold, all it could reach
    ///   (see [`Self::unheld_reach`]);
    /// - not heard from when its task ended, the rest of the way it was let
    ///   drive (see [`UnheardWay`]), and the link it set off on to come onto that way
    ///   (see [`Self::link_set_off_on`]);
    /// - still moving on a link, as one whose task was taken back mid-link
    ///   and that drives on to stop, that link. Once it stands it holds only
    ///   where it is: a robot left standing on a link for long would
    ///   otherwise close every zone the link enters;
    /// - moving where it says it is and is not believed, on a route or not, the link it
    ///   says it is on;
    /// - on a route and never yet heard to say where it stands, all it was let
    ///   drive of that route, and the link it set off on.
    pub(super) fn may_reach(&self, input: &RobotInput, world: &WorldContext) -> Vec<LinkKey> {
        let moves = self.moves(input);
        let mut links = Vec::new();
        let mut drives_on_from = |spot: &Spot| {
            if spot.node.is_none() {
                links.extend(world.links_under(spot));
            }
        };
        if let Some((x, y)) = input.placing.unsure.filter(|_| moves) {
            drives_on_from(&world.spot(x, y, true));
        }
        if self.routes.contains_key(&input.robot_id) && input.place().is_some() {
            return links;
        }
        if let Some(spot) = self.spot_of(input, world).filter(|_| moves) {
            drives_on_from(&spot);
        }
        links.extend(self.unheld_reach(input, world));
        let set_off_on = self.link_set_off_on(input);
        links.extend(set_off_on.map(|(from, to)| (from.to_owned(), to.to_owned())));
        links.extend(links_along(self.way_left(input)));
        let mut seen = HashSet::new();
        links.retain(|link| seen.insert(link.clone()));
        links
    }

    /// Whether `robot` stands charging at `node`, the contact node of the
    /// charger's dock its charge cycle docked it at.
    fn charging_at(&self, robot: Uuid, node: &str) -> bool {
        self.charge_assignments.get(&robot).is_some_and(|a| {
            a.stage == ChargeStage::Charging && a.dock_node.as_deref() == Some(node)
        })
    }

    /// The entry node of the charger's dock `robot`'s charge cycle docked it
    /// at; `None` for a robot with no cycle or at a charger with no dock.
    pub(super) fn charging_dock_entry(&self, robot: Uuid) -> Option<String> {
        let node = self.charge_assignments.get(&robot)?.dock_node.as_deref()?;
        self.world.as_ref()?.dock_entry(node).map(str::to_owned)
    }

    /// Reads where each robot in `inputs` with a [place](RobotInput::place) stands
    /// on the network as the tick begins (see [`Spot`]): the links it stands by too
    /// for a robot with no route. The places are kept for the next run of the fleet
    /// too ([`Self::keep_places`]).
    pub(super) fn read_spots(&mut self, inputs: &[RobotInput]) {
        self.keep_places(inputs);
        self.spots = self.world.as_ref().map_or_else(HashMap::new, |world| {
            inputs
                .iter()
                .filter_map(|i| {
                    let (x, y) = i.place()?;
                    let routed = self.routes.contains_key(&i.robot_id);
                    Some((i.robot_id, world.spot(x, y, !routed)))
                })
                .collect()
        });
    }

    /// Where `input`'s robot stands on the network: as read as the tick began,
    /// or read now, without its links, for a robot that has moved since or was
    /// not read. `None` for one that never said where it stands: it holds nothing
    /// for standing anywhere.
    pub(super) fn spot_of<'s>(
        &'s self,
        input: &RobotInput,
        world: &WorldContext,
    ) -> Option<Cow<'s, Spot>> {
        let at = input.place()?;
        Some(match self.spots.get(&input.robot_id) {
            Some(spot) if spot.position == at => Cow::Borrowed(spot),
            _ => Cow::Owned(world.spot(at.0, at.1, false)),
        })
    }

    /// The route nodes held now (see [`NodeHolds`]), for a drive to `robot` to
    /// stop short of; `robot`'s own route is left out, as it is replaced.
    pub(super) fn holds_of_others(&mut self, robot: Uuid, inputs: &[RobotInput]) -> NodeHolds {
        let progress: HashMap<Uuid, RouteProgress> = inputs
            .iter()
            .filter(|input| input.robot_id != robot)
            .filter_map(|input| Some((input.robot_id, self.route_progress(input)?)))
            .collect();
        self.refresh_node_pairs(inputs);
        self.node_holds(inputs, &progress)
    }

    /// The nodes robots other than `robot` stand at and are not let past: the
    /// node each is at where it holds no route, or where its route or its
    /// release ends, with the nodes that interfere with it, which it holds as
    /// well. A robot driving through a node is not counted, but one is that says it is at
    /// a node and is not believed: it is let no further before it is.
    pub(super) fn standing_nodes(&self, robot: Uuid, inputs: &[RobotInput]) -> HashSet<String> {
        let Some(world) = self.world.as_ref() else {
            return HashSet::new();
        };
        let partners = world.node_pairs.partners();
        inputs
            .iter()
            .filter(|input| input.robot_id != robot)
            .flat_map(|input| {
                let at = input.place().and_then(|(x, y)| world.stood_at(x, y));
                let unsure = input.placing.unsure;
                let unsure = unsure.and_then(|(x, y)| world.stood_at(x, y));
                let stays = |at: &&str| {
                    self.routes.get(&input.robot_id).is_none_or(|route| {
                        route.last().is_some_and(|last| last == at)
                            || self
                                .releases
                                .get(&input.robot_id)
                                .filter(|_| drives_by_release(input))
                                .and_then(|release| route.get(release.until))
                                .is_some_and(|until| until == at)
                    })
                };
                at.filter(stays).into_iter().chain(unsure)
            })
            .flat_map(|at| {
                std::iter::once(at.to_owned())
                    .chain(partners.get(at).into_iter().flatten().cloned())
            })
            .collect()
    }

    /// What `input`'s robot alone holds now (see [`Self::node_holds`]).
    pub(super) fn holds_of(&self, input: &RobotInput) -> NodeHolds {
        let robot = input.robot_id;
        let progress = self.routes.contains_key(&robot).then(|| {
            let unsaid = RouteProgress::Unsaid { approaching: true };
            let said = self.said_next(input);
            (robot, said.map_or(unsaid, RouteProgress::Next))
        });
        self.node_holds(
            std::slice::from_ref(input),
            &progress.into_iter().collect::<HashMap<_, _>>(),
        )
    }

    /// What `input`'s robot holds now, as [`Self::node_holds`] has it: one
    /// answer for what others are kept from and what they are sent round. Off
    /// every node with no route and no way it may still drive, not those of the
    /// ends of the links it is on that another robot of `inputs` stands at: it
    /// may set off for either. One that has stopped on a link shuts the link, and holds
    /// neither end it stands clear of: a robot sent round it may drive by those.
    pub(super) fn held_ahead(&self, input: &RobotInput, inputs: &[RobotInput]) -> KeepOff {
        let Some(world) = self.world.as_ref() else {
            return KeepOff::new();
        };
        let robot = input.robot_id;
        let holds = self.holds_of(input);
        let mut held: BTreeSet<String> = holds.nodes.into_keys().collect();
        let only_on_a_link = !self.routes.contains_key(&robot)
            && !self.unheard_ways.contains_key(&robot)
            && !self.drives_unheld_release(input)
            && self
                .spot_of(input, world)
                .is_some_and(|spot| spot.node.is_none());
        if only_on_a_link {
            for (x, y) in inputs.iter().filter_map(RobotInput::place) {
                if let Some(at) = world.node_at(x, y) {
                    held.remove(at);
                }
            }
        }
        let shut = holds.stopped_on.into_keys().flat_map(|(from, to)| {
            // A lane is held both ways, also where its two links are drawn apart.
            let back = world.lanes.link(&to, &from);
            let back = back.map(|_| (to.clone(), from.clone()));
            [Some((from, to)), back]
        });
        &off_nodes(held) | &off_links(shut.flatten())
    }

    /// Lets `step`'s robot on as far as this tick's traffic allows: to the end
    /// of its window where no zone lies ahead in it, short of the first zones
    /// ahead until traffic grants them (`got`), and once it does, up to short
    /// of the zones after those. Let into zones, a robot is let as far as the
    /// first node past them at the least; it was let ask for them only with
    /// that way clear (`way_out`, see [`ReleaseStep::way_out`]), as one let in
    /// that could not get out would hold the zones for good, as when the node
    /// it leaves by is where a robot waits to come in. Never onto a node
    /// another robot holds, which a robot taken earlier this tick may just have
    /// been let drive to; never onto a link alongside or across which it would
    /// pass too close to another robot's body or to the way that one was let
    /// on (see [`Shadows::first_held`]); never back, never inside a door pass, never short of
    /// the least the robot may hold. A release that grows goes out with the
    /// next number, and what it lets the robot drive to joins `holds`. A robot
    /// held short of another's node is kept with that node for the stall alarm
    /// and for moving an idle holder aside. One being called back for work is
    /// let no further: it is to stop at the end of what it holds (ADR-106 D3). Nor
    /// is one whose drive is called off, one that is not believed where it says it is, until
    /// it is again, nor one that nothing tells yet what it would meet (see
    /// [`ReleaseStep::stays`]).
    /// See ADR-103.
    fn grow_release(
        &mut self,
        step: &ReleaseStep,
        got: Option<&Vec<String>>,
        way_out: Option<Held>,
        holds: &mut NodeHolds,
    ) -> Option<InterruptIntent> {
        if step.stays {
            return None;
        }
        let world = self.world.as_ref()?;
        let (Some(release), Some(route)) = (
            self.releases.get_mut(&step.robot),
            self.routes.get(&step.robot),
        ) else {
            return None;
        };
        let mut short_of = None;
        let end = match &step.first {
            None => step.window,
            Some((before, zones)) => {
                let let_in = got.is_some_and(|got| zones.iter().all(|zone| got.contains(zone)));
                match (let_in, way_out) {
                    (true, None) => step.beyond.unwrap_or(step.window).max(step.exit),
                    (_, Some(held)) => {
                        short_of = Some(held);
                        *before
                    }
                    (false, None) => *before,
                }
            }
        };
        // Never onto a link switched off since the route was planned, nor into a
        // zone switched on that closes it: no further than the node before (see
        // `steer_off_switched`).
        let starts_on_link = |head: &RouteHead| head.sent.starts_on_link;
        let first = usize::from(
            self.route_heads
                .get(&step.robot)
                .is_some_and(starts_on_link),
        );
        let at = self.spots.get(&step.robot).map(|spot| spot.position);
        let end = world.open_until(route, first, at, release.until, end);
        let end = match holds.first_held(route, release.until, end, step.robot, world) {
            Some(held) => {
                let cut = held.index - 1;
                short_of.get_or_insert(held);
                cut
            }
            None => end,
        };
        let shadowed = Shadows::of(&self.robot_places, &self.shadow_held, &self.shadow_paused)
            .first_held(world, step.robot, route, (release.until, end));
        let end = match shadowed {
            Some(held) => {
                let cut = held.index - 1;
                short_of = Some(held);
                cut
            }
            None => end,
        };
        let end = holds.where_to_stand(route, end, step.robot, release, world, &mut short_of);
        if let Some(held) = short_of {
            self.node_waits.insert(
                step.robot,
                NodeWait {
                    node: route[held.index].clone(),
                    holders: held.holders,
                    kind: held.kind.clone(),
                },
            );
        }
        if end <= release.until {
            return None;
        }
        // From where it was let on to before: the link it grows onto is its own from now
        // too, against the robots judged after it this tick that would be let beside it.
        holds.take_route(route, release.until, end, step.robot, &world.lanes);
        // What it is let on is its own from now, for the drive shadow of the
        // robots judged after it this tick as for the next.
        let grown = (release.until + 1..=end).filter_map(|i| whole_link(world.drawn(), route, i));
        hold_let_on(
            &mut self.robot_places,
            &mut self.shadow_held,
            step.robot,
            grown,
        );
        // Let drive to where it stands with no way on, it holds what it stands
        // at there from now, for the robots judged after it this tick as for
        // the next.
        if let Some(node) = world.standing_ahead(route, end) {
            holds.take_standing(node, step.robot, world);
        }
        release.until = end;
        release.revision += 1;
        release.short_since = None;
        Some(InterruptIntent {
            robot_id: step.robot,
            interrupt: release.interrupt(),
        })
    }

    /// Sends the latest release again to a robot on its task that says it
    /// holds less, once it has said so for [`HOLD_RESEND_EVERY_MS`] and at that
    /// pace after: a release rides MQTT, which may drop one, and the robot drops
    /// a repeated one. The frame that may still precede a release just sent is
    /// not taken for a loss. A silent robot is left to the offline path, and one the fleet
    /// stopped is let no further: it is sent what it holds less of once the stop is over.
    fn resend_releases(
        &mut self,
        inputs: &[RobotInput],
        sent: &[InterruptIntent],
    ) -> Vec<InterruptIntent> {
        let now_ms = self.clock.sim_time_ms();
        let mut again = Vec::new();
        for input in inputs {
            let stopped = self.is_stopped(input.robot_id);
            let Some(release) = self.releases.get_mut(&input.robot_id) else {
                continue;
            };
            let just_sent = sent.iter().any(|i| {
                i.robot_id == input.robot_id && matches!(i.interrupt, Interrupt::Release { .. })
            });
            let short = !input.silent
                && !stopped
                && release.revision > 0
                && input.reported_executing == Some(release.task)
                && input.release.is_none_or(|held| {
                    held.reach() < (u32::try_from(release.until).unwrap_or(u32::MAX), 0)
                });
            if !short || just_sent {
                release.short_since = None;
                continue;
            }
            match release.short_since {
                None => release.short_since = Some(now_ms),
                Some(since) if now_ms.saturating_sub(since) >= HOLD_RESEND_EVERY_MS => {
                    release.short_since = Some(now_ms);
                    tracing::warn!(robot = %input.robot_id, until = release.until, "a robot holds less of its route than released: sent again");
                    again.push(InterruptIntent {
                        robot_id: input.robot_id,
                        interrupt: release.interrupt(),
                    });
                }
                Some(_) => {}
            }
        }
        again
    }

    /// Takes up, for a robot that drives by releases and has a route but no
    /// release the fleet knows of, as after a fleet restart, what the robot
    /// says it holds of that route's task: a release is never taken back, so
    /// that much is the robot's. Numbering goes on from the number the robot
    /// says it holds, which it echoes with the release it took. An index past
    /// the route's last node, read off a longer route than the one taken back,
    /// is taken as the whole route: the fleet may hold more of its nodes for
    /// the robot than it drives, never less. The release names the route as its
    /// head does: the one the ledger kept, or the one the robot gave when
    /// asked. See ADR-113.
    fn recover_releases(&mut self, inputs: &[RobotInput]) {
        for input in inputs {
            if self.releases.contains_key(&input.robot_id) || !drives_by_release(input) {
                continue;
            }
            let Some((task, route_hash)) = self
                .route_heads
                .get(&input.robot_id)
                .filter(|head| head.is_the_robots(input))
                .map(|head| (head.task, head.hash.clone()))
            else {
                continue;
            };
            let Some(held) = input
                .release
                .filter(|_| input.reported_executing == Some(task))
            else {
                continue;
            };
            let held_until = usize::try_from(held.until).unwrap_or(usize::MAX);
            // A move of the fleet's own goes out as a first attempt
            // (`TaskSpec`'s own 0); work of a mission carries its task's.
            let attempt = match self.find_task(task) {
                Some(found) => found.attempt(),
                None if self.is_own_task(input.robot_id, task) => 0,
                None => continue,
            };
            let doors = match (self.routes.get(&input.robot_id), self.world.as_ref()) {
                (Some(route), Some(world)) => door_spans(route, &world.door_passes(route)),
                _ => Vec::new(),
            };
            let last = self
                .routes
                .get(&input.robot_id)
                .map_or(held_until, |route| route.len().saturating_sub(1));
            self.releases.insert(
                input.robot_id,
                RouteRelease {
                    task,
                    attempt,
                    until: held_until.min(last),
                    revision: held.revision,
                    floor: 0,
                    doors,
                    short_since: None,
                    route_hash,
                },
            );
        }
    }

    /// Keep, for each robot traffic holds this tick, the zones it waits for and
    /// the robots standing in each or let into it, for the stall alarm to name
    /// and the idle robots in the way to be moved.
    fn record_traffic_waits(
        &mut self,
        occupancy: &[ZoneOccupancy],
        granted: &HashMap<Uuid, Vec<String>>,
        held: &[(Uuid, Vec<String>)],
    ) {
        for (robot, zones) in held {
            let waits = zones
                .iter()
                .map(|zone| {
                    let mut standing: Vec<Uuid> = occupancy
                        .iter()
                        .filter(|o| o.zone_id == *zone && o.robot_id != *robot)
                        .map(|o| o.robot_id)
                        .collect();
                    standing.sort_unstable();
                    standing.dedup();
                    let mut let_in: Vec<Uuid> = granted
                        .iter()
                        .filter(|(other, got)| {
                            *other != robot && !standing.contains(other) && got.contains(zone)
                        })
                        .map(|(other, _)| *other)
                        .collect();
                    let_in.sort_unstable();
                    ZoneWait {
                        zone: zone.clone(),
                        standing,
                        granted: let_in,
                    }
                })
                .collect();
            self.traffic_waits.insert(*robot, waits);
        }
    }

    /// Judges the zones `robot` asks for as one bundle, so that no robot keeps
    /// part of one.
    ///
    /// A strategy may reserve a zone it grants for the rest of the tick. A
    /// robot short of one of its zones does not go, so a zone granted to it
    /// would sit reserved for nobody and could keep the robot standing in
    /// that zone from leaving, every tick alike. So robots are taken in
    /// input order, each judged together with the requests of those taken
    /// before it (`taken`): it is taken only when it gets all it asked for and
    /// those before it keep all theirs, and otherwise its requests are left
    /// out.
    ///
    /// Returns the zones granted to `robot` where it is taken.
    fn arbitrate_bundle(
        &mut self,
        occupancy: &[ZoneOccupancy],
        taken: &mut Vec<ZoneRequest>,
        robot: Uuid,
        zones: &[String],
    ) -> Option<Vec<String>> {
        let mut ctx = TrafficContext {
            occupancy: occupancy.to_vec(),
            requests: taken.clone(),
        };
        ctx.requests.extend(zones.iter().map(|zone_id| ZoneRequest {
            robot_id: robot,
            zone_id: zone_id.clone(),
        }));
        let decisions = self.traffic.evaluate(&ctx);
        let trial = ctx.requests;
        let mut got: HashMap<Uuid, Vec<String>> = HashMap::new();
        for decision in decisions {
            match decision {
                TrafficDecision::Grant { robot_id, zone_id } => {
                    got.entry(robot_id).or_default().push(zone_id);
                }
                // Only this robot's own: those taken before it were judged in
                // their own round.
                TrafficDecision::Deny {
                    robot_id: denied,
                    zone_id,
                    reason,
                } if denied == robot => {
                    let envelope = self.envelope();
                    self.append(ProbeEvent::ZoneEntryDenied {
                        envelope,
                        robot_id: denied.to_string(),
                        zone_id,
                        reason,
                    });
                }
                // `TrafficDecision` is `#[non_exhaustive]` (see ADR-019): a
                // `Wait`, or a verdict this server does not know, grants
                // nothing, and the floor below holds the robot.
                _ => {}
            }
        }
        let all_kept = trial.iter().all(|r| {
            got.get(&r.robot_id)
                .is_some_and(|zones| zones.contains(&r.zone_id))
        });
        if !all_kept {
            return None;
        }
        *taken = trial;
        got.remove(&robot)
    }

    /// Resumes the held robots among `robots`, whose routes ask for no zone
    /// this tick.
    fn resume_clear_ahead(&mut self, robots: Vec<Uuid>) -> Vec<InterruptIntent> {
        let mut resumes = Vec::new();
        for robot_id in robots {
            let nothing_to_wait_for = self.paused.remove(&robot_id);
            if nothing_to_wait_for && self.shadow_lets_go(&robot_id) {
                // The Resume goes out here; a release queued for it would be a second one.
                self.released.remove(&robot_id);
                resumes.push(InterruptIntent {
                    robot_id,
                    interrupt: Interrupt::Resume,
                });
            }
        }
        resumes
    }

    /// Drops a robot's route as its `task` ends, unless the route was planned
    /// for another task: then the report is a late copy of an earlier ending
    /// (MQTT delivers at least once) and the route is the newer work's.
    ///
    /// Judged by whose the route is, not by what else the robot is bound to: a
    /// binding left behind by work that never ran would otherwise keep a robot
    /// that finished holding the route it drove, and every robot behind it
    /// waiting.
    pub(super) fn end_route(&mut self, robot_id: Uuid, task: Uuid) {
        if self
            .route_heads
            .get(&robot_id)
            .is_some_and(|head| head.task != task)
        {
            return;
        }
        self.clear_route(robot_id);
    }

    /// Drops the route `robot_id` drives for `mission`, whichever name its drive went out by,
    /// and none it drives for other work or for the fleet itself.
    pub(super) fn end_route_of(&mut self, robot_id: Uuid, mission: MissionId) {
        let head = self.route_heads.get(&robot_id);
        if head.is_none_or(|head| self.is_or_was_of(mission, head.task)) {
            self.clear_route(robot_id);
        }
    }

    /// The index in its route of the node `input`'s robot drives to next, by
    /// its own word (see [`said_next_for`]); `None` for a robot with no route.
    pub(super) fn said_next(&self, input: &RobotInput) -> Option<usize> {
        let head = self.route_heads.get(&input.robot_id)?;
        said_next_for(input, head.task).filter(|_| head.is_the_robots(input))
    }

    /// Whether `input`'s robot drives a release on a route the fleet does not hold, as a
    /// restored drive the ledger kept no route of: what it may still drive is known only
    /// by how many nodes it says it holds. So for work the fleet does not hold, or another
    /// robot has: until it stands, it drives on all the same. See ADR-051.
    pub(super) fn drives_unheld_release(&self, input: &RobotInput) -> bool {
        let robot = input.robot_id;
        let kept = self.unheard_ways.get(&robot).map(|way| way.task);
        !self.routes.contains_key(&robot)
            && input
                .reported_executing
                .is_some_and(|task| kept != Some(task) || self.on_live_work(input))
            && (drives_by_release(input) || awaits_boot_announce(input))
            && input.release.is_some()
    }

    /// Whether the task `input`'s robot says it runs is one the fleet has out with it, of an
    /// order or its own.
    pub(super) fn on_live_work(&self, input: &RobotInput) -> bool {
        let robot = input.robot_id;
        input.reported_executing.is_some_and(|task| {
            self.task_robot.get(&task) == Some(&robot) || self.is_own_task(robot, task)
        })
    }

    /// Whether `input`'s robot drives restored work on a release with no route
    /// held, and is to be held where it is until it may turn there: not while
    /// it turns on a node, as paused partway through the turn it would face no
    /// way to set off on. A robot still asked for the route it holds is not
    /// held: its answer gives the route. Nor is one that says its route before
    /// the solution's handover, when it is not judged yet. See ADR-051.
    pub(super) fn held_for_restore(&self, input: &RobotInput) -> bool {
        self.drives_unheld_release(input)
            && !self.awaits_route_word(input)
            && !self.route_word_waits_for_handover(input)
            && input
                .reported_executing
                .is_some_and(|task| self.task_robot.get(&task) == Some(&input.robot_id))
            && !self.may_turn_here(input)
            && self
                .world
                .as_ref()
                .is_none_or(|world| !world.turning_on_a_node(input))
    }

    /// Whether the drive of `input`'s robot may be called off where it is: it
    /// stands, at the end of what it was let drive or where it can set off
    /// again, not partway through a turn. See ADR-106.
    pub(super) fn may_turn_here(&self, input: &RobotInput) -> bool {
        let at_release_end = input
            .route_next
            .zip(input.released_until())
            .is_some_and(|(next, until)| next > until);
        stands_still(input)
            && (at_release_end
                || self.world.as_ref().is_none_or(|world| {
                    !world.starts(input).is_empty() && !world.turning_on_a_node(input)
                }))
    }

    /// Store `route`, planned by the fleet where `robot_id` stands, as the one
    /// it drives for `task` while it drives another it was sent: its reported
    /// index and release are not read into this one (see `RouteHead::heard`).
    pub(super) fn take_unheard_route(
        &mut self,
        robot_id: Uuid,
        task: Uuid,
        route: Vec<String>,
        from: impl Into<Option<(f64, f64)>>,
    ) {
        self.take_route(robot_id, task, route, from);
        if let Some(head) = self.route_heads.get_mut(&robot_id) {
            head.heard = false;
        }
    }

    /// Store `route` as the one `robot_id` drives for `task`, given to it where
    /// it stands at `from`: sent on the task's present try, naming no layout
    /// and starting at its first node.
    pub(super) fn take_route(
        &mut self,
        robot_id: Uuid,
        task: Uuid,
        route: Vec<String>,
        from: impl Into<Option<(f64, f64)>>,
    ) {
        let attempt = self.attempt_of(task);
        self.take_sent_route(robot_id, task, route, from, attempt, RouteSent::default());
    }

    /// The try the fleet holds `task` on: a mission task's own, 0 for a move of
    /// the fleet's own, which goes out as `TaskSpec`'s first.
    pub(super) fn attempt_of(&self, task: Uuid) -> u32 {
        self.find_task(task).map_or(0, Task::attempt)
    }

    /// Store `route` as the one `robot_id` drives for `task`, given to it where
    /// it stands at `from`, `None` where it never said, sent on try `attempt` with
    /// `sent`: the route's head keeps the name those give it.
    pub(super) fn take_sent_route(
        &mut self,
        robot_id: Uuid,
        task: Uuid,
        route: Vec<String>,
        from: impl Into<Option<(f64, f64)>>,
        attempt: u32,
        sent: RouteSent,
    ) {
        let hash = sent.hash(&route);
        let kept = self.unheard_ways.remove(&robot_id);
        let same =
            |way: &UnheardWay| way.task == task && way.attempt == attempt && way.route == route;
        let behind = kept.filter(same).and_then(|way| way.behind);
        match self.world.as_ref() {
            Some(world) => self.route_known.insert(robot_id, world.knows(&route)),
            None => self.route_known.remove(&robot_id),
        };
        self.routes.insert(robot_id, route);
        self.route_heads.insert(
            robot_id,
            RouteHead {
                task,
                from: from.into().map(|(x, y)| [x, y]),
                past_first: false,
                heard: true,
                behind,
                attempt,
                sent,
                hash,
            },
        );
    }

    /// How far along its route `input`'s robot is, as far as the fleet can
    /// tell; `None` for a robot with no route.
    ///
    /// The robot's word counts where it gives it for the route's own task.
    /// Otherwise its position shows it past the route's first node once it
    /// stands at that node or off the straight way there, and that is kept for
    /// the route. A route stored without its start, as no planned one is, is
    /// read from the position alone.
    pub(super) fn route_progress(&mut self, input: &RobotInput) -> Option<RouteProgress> {
        let route = self.routes.get(&input.robot_id)?;
        let Some(head) = self.route_heads.get_mut(&input.robot_id) else {
            return Some(RouteProgress::Unsaid { approaching: false });
        };
        if let Some(next) = said_next_for(input, head.task).filter(|_| head.is_the_robots(input)) {
            return Some(RouteProgress::Next(next));
        }
        if !head.past_first
            && let Some((x, y)) = input.place()
        {
            let from = *head.from.get_or_insert([x, y]);
            let world = self.world.as_ref();
            let first = route.first().and_then(|id| world?.drawn().get_node(id));
            head.past_first = match (world, first) {
                (Some(world), Some(node)) => {
                    let to = [node.position.x, node.position.y];
                    let straight = LinkShape {
                        points: vec![from, to],
                        length: distance(&from, &to),
                    };
                    world.reached(&node.id, x, y) || straight.distance_to(x, y) > APPROACH_SLACK_M
                }
                _ => true,
            };
        }
        Some(RouteProgress::Unsaid {
            approaching: !head.past_first,
        })
    }

    /// Notes which robots are not heard from as the tick begins and which task
    /// each last said it runs, and lets go the way kept for each robot heard
    /// again that no longer runs the task the way was for (see [`UnheardWay`]).
    /// A robot heard again still on that task is told to stop it
    /// ([`Self::judge_reported_task`]) and keeps the way until it says it has.
    /// One heard again and not localized keeps it until it is: it may have
    /// driven on, and stands somewhere on that way, unless people say that it is not on this
    /// floor ([`RobotInput::carried_off`]). One whose answer to the task is
    /// still out, or never came, keeps it until that is settled
    /// ([`Self::settle_unanswered`]): what it reports may be from before. One that may be on
    /// the task and not say so keeps it as well ([`Self::may_drive_unsaid`]).
    ///
    /// A way a restart read back is kept for a robot not heard since, however long that
    /// takes, as it would be with no restart, until people take the robot off the roster
    /// ([`Self::robot_taken_off`]).
    pub(super) fn keep_unheard_ways(&mut self, inputs: &[RobotInput]) {
        let input_of = |robot: &Uuid| inputs.iter().find(|i| i.robot_id == *robot);
        self.unheard = inputs
            .iter()
            .filter(|i| i.silent)
            .map(|i| i.robot_id)
            .collect();
        self.unplaced = inputs
            .iter()
            .filter(|i| i.heard && !i.silent && i.place_now().is_none())
            .map(|i| i.robot_id)
            .collect();
        self.said_on = inputs
            .iter()
            .filter_map(|i| Some((i.robot_id, i.said_on()?)))
            .collect();
        self.taken_off.retain(|robot, reports| {
            input_of(robot).is_none_or(|i| i.handover.heard_count <= *reports)
        });
        self.unheard_since_restart
            .retain(|robot, _| input_of(robot).is_none_or(|i| !i.heard));
        let mut ways = std::mem::take(&mut self.unheard_ways);
        ways.retain(|robot, way| {
            let input = input_of(robot);
            if self.is_gone(*robot, input) {
                return false;
            }
            match input.filter(|i| i.heard) {
                Some(input) => {
                    input.silent
                        || input.said_on() == Some(way.task)
                        || input.place_now().is_none() && !input.carried_off
                        || self.sent_unanswered(way.task) == Some(*robot)
                        || self.may_drive_unsaid(way.task, self.may_work_unsaid(input))
                }
                None => self.unheard_since_restart.contains_key(robot),
            }
        });
        self.unheard_ways = ways;
    }

    /// Whether `robot`, as `input` has it, was taken off the roster and is not heard: people
    /// say it is gone, and it says nothing against that.
    pub(super) fn is_gone(&self, robot: Uuid, input: Option<&RobotInput>) -> bool {
        self.taken_off.contains_key(&robot) && input.is_none_or(|i| i.silent || !i.heard)
    }

    /// Notes that people took `robot` off the roster when it had made `reports` reports. If
    /// it is not heard any more, the way it may be driving and the work it may have taken
    /// are let go: nobody else will ever say that it is off them. One that is heard after
    /// goes on speaking for itself.
    pub fn robot_taken_off(&mut self, robot: Uuid, reports: u64) {
        self.taken_off.insert(robot, reports);
        // One still heard says it anew.
        self.places_said.remove(&robot);
    }

    /// Notes that a roster names `robot`, whatever one did before.
    pub fn robot_on_roster(&mut self, robot: Uuid) {
        self.taken_off.remove(&robot);
    }

    /// The robots a way or work is held for with no word from them, whose word a held order
    /// the upstream withdrew waits for, or that work they let go of waits for, in no order.
    pub fn robots_held_for(&self) -> impl Iterator<Item = Uuid> {
        let withdrawn_since = self.held.values().filter(|hold| hold.withdrawn);
        let withdrawn_since = withdrawn_since.map(|hold| hold.robot);
        self.robots_waited_for().chain(withdrawn_since)
    }

    /// The [robots held for](Self::robots_held_for) but by a held order.
    pub(super) fn robots_waited_for(&self) -> impl Iterator<Item = Uuid> {
        let ways = self.unheard_ways.keys().copied();
        ways.chain(self.robots_with_work_waited_for())
    }

    /// Those of them that work is held for.
    pub(super) fn robots_with_work_waited_for(&self) -> impl Iterator<Item = Uuid> {
        self.unanswered
            .values()
            .copied()
            .chain(self.robots_withdrawn_from())
            .chain(self.kept_waiting().map(|(_, robot)| robot))
    }

    /// Drop a robot's stored route and traffic-gating state when its task resolves.
    ///
    /// The way it was let drive is kept (see [`UnheardWay`]) unless the robot is heard and
    /// last said it is on no such task. Not heard, it may not know that the task ended. Last
    /// heard on it, by a report or by its answer that it takes it, however lately, it may
    /// have gone out of reach since. With its answer still to come it may have set off, and
    /// it may be on the task and not say so ([`Self::may_drive_unsaid`]). One that does not
    /// say where it is may stand anywhere on that way. A robot that drives by no release was
    /// let drive the whole route.
    ///
    /// One the drive shadow holds paused is let go by it alone while such a way is kept (see
    /// [`Self::pause_shadowed`]): resumed with the end of its work, it would set off into the
    /// body on that way.
    pub(super) fn clear_route(&mut self, robot_id: Uuid) {
        let mut shadow_held = false;
        if let (Some(route), Some(head)) =
            (self.routes.get(&robot_id), self.route_heads.get(&robot_id))
            && (self.unheard.contains(&robot_id)
                || self.unplaced.contains(&robot_id)
                || self.said_on.get(&robot_id) == Some(&head.task)
                || self.sent_unanswered(head.task) == Some(robot_id)
                || self.may_drive_unsaid(head.task, self.drove_unsaid(robot_id)))
        {
            let last = route.len().saturating_sub(1);
            let release = self.releases.get(&robot_id);
            let way = UnheardWay {
                task: head.task,
                behind: head.behind.clone(),
                route: route.clone(),
                until: release.map_or(last, |release| release.until.min(last)),
                attempt: head.attempt,
                sent: head.sent.clone(),
            };
            self.unheard_ways.insert(robot_id, way);
            shadow_held = self.shadow_paused.contains_key(&robot_id);
        }
        self.routes.remove(&robot_id);
        self.route_heads.remove(&robot_id);
        self.route_known.remove(&robot_id);
        self.releases.remove(&robot_id);
        let let_go = !shadow_held && self.shadow_paused.remove(&robot_id).is_some();
        if self.paused.remove(&robot_id) || let_go {
            self.released.insert(robot_id);
        }
        self.last_grant.remove(&robot_id);
    }
}

/// The links between the nodes of `way`, in order.
fn links_along(way: &[String]) -> Vec<LinkKey> {
    way.windows(2)
        .map(|hop| (hop[0].clone(), hop[1].clone()))
        .collect()
}

/// The index of the node `input`'s robot says it drives to next, in the route
/// of `task`. Its word counts only while it reports `task`: a robot still
/// reporting another task gives an index into that task's route, and read
/// into this one it would point anywhere.
pub(super) fn said_next_for(input: &RobotInput, task: Uuid) -> Option<usize> {
    input
        .route_next
        .filter(|_| input.reported_executing == Some(task))
}

/// Takes in `holds` for `input`'s robot where it says it is and is not believed: it may be there
/// as well as where it was last believed to be.
fn hold_where_it_may_be(holds: &mut NodeHolds, input: &RobotInput, world: &WorldContext) {
    let Some((x, y)) = input.placing.unsure else {
        return;
    };
    let (robot, spot) = (input.robot_id, world.spot(x, y, true));
    if let Some(node) = spot.node.as_deref() {
        holds.take(node, robot);
        holds.take_standing(node, robot, world);
    } else {
        holds.take_links_under(&spot, robot, world);
    }
}

/// Whether `input`'s robot stands still: slower than [`STANDING_MPS`].
pub(super) fn stands_still(input: &RobotInput) -> bool {
    input.drive.speed.abs() < STANDING_MPS
}

/// How fast (m/s) `input`'s robot says it goes; `None` for one that moves and does not
/// say, whose [`RobotInput::drive`] may hold the most it can instead.
pub(super) fn said_speed(input: &RobotInput) -> Option<f64> {
    (input.placing.motion != PlaceMotion::MovesUnsaid).then(|| input.drive.speed.abs())
}

/// Whether `input`'s robot speaks the contract: it drives a route only as far as
/// released, takes a speed cap and reads the doors on its route. One that has
/// not announced itself, or announced another version, is taken to do none of
/// them.
pub(super) fn drives_by_release(input: &RobotInput) -> bool {
    input
        .handover
        .announce
        .as_ref()
        .is_some_and(RobotAnnounce::speaks_contract)
}

/// Whether the fleet may send `input`'s robot on a drive: not while it names a
/// boot it has not announced. Not known to drive by releases, it would be let go
/// to the end of its route at once, past every node another robot holds; the
/// alarm for an announcement that does not come names it. See ADR-088.
pub(super) fn may_be_sent(input: &RobotInput) -> bool {
    !awaits_boot_announce(input)
}

/// Whether `input`'s robot said it speaks another contract. It gets no new work,
/// and drives what it must, a mission under way, an update, a charge, by whole
/// routes: only a Pause stops it, short of a zone.
pub(super) fn speaks_another_contract(input: &RobotInput) -> bool {
    input.handover.announce.is_some() && !drives_by_release(input)
}

/// Whether `input`'s robot carries a boot id and has not announced that boot:
/// what it speaks is not known yet, so nothing of what it restored is judged
/// until the announcement comes. See ADR-051.
pub(super) fn awaits_boot_announce(input: &RobotInput) -> bool {
    input.handover.awaits_announce()
}

impl WaitKind {
    pub(super) fn lane(&self) -> bool {
        matches!(self, Self::Lane)
    }
}

#[cfg(test)]
mod lane_start_tests;
#[cfg(test)]
pub(super) mod tests;
