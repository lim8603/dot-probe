//! The drive shadow: where each robot stands between nodes, and pausing a robot
//! before it meets another head on.

use super::traffic::said_next_for;
use super::{
    AlarmGrade, Along, BTreeMap, BTreeSet, FleetCore, HashMap, Held, Interrupt, InterruptIntent,
    Lap, NodeHolds, NodeWait, Phase, Place, RELEASE_DECEL_MPS2, RELEASE_LATENCY_MS, RobotInput,
    RouteProgress, SHADOW_HEAD_ON_CODE, Spot, TrafficTurn, Uuid, WaitKind, WorldContext,
    alarm_params, drives_by_release, index_places, on_the_way, places, robot_outline,
    speaks_another_contract, standing_off_route, standing_on, stands_still, touching, whole_link,
};
use crate::drive_shadow::{LinkIndex, LinkKey, LinkSpans, RobotPlaces, shut_from, whole_way};
use std::sync::Arc;

/// What the robots are and were let on, for a robot about to be let on: the one
/// judgement of whether a way would take it too close to another, for the way its
/// work goes out with as for every piece of it after.
#[derive(Clone, Copy)]
pub(super) struct Shadows<'a> {
    places: &'a HashMap<Uuid, RobotPlaces>,
    /// The robots' bodies and the ways they were let on, by link.
    held: &'a LinkIndex<Uuid>,
    /// The robots the drive shadow holds paused, each with those it waits for.
    paused: &'a BTreeMap<Uuid, Vec<Uuid>>,
}

impl<'a> Shadows<'a> {
    pub(super) fn of(
        places: &'a HashMap<Uuid, RobotPlaces>,
        held: &'a LinkIndex<Uuid>,
        paused: &'a BTreeMap<Uuid, Vec<Uuid>>,
    ) -> Self {
        Self {
            places,
            held,
            paused,
        }
    }

    /// The robots `robot` would pass too close to on `way`: to their bodies, or to
    /// the ways they were let on. What was let on to another is that one's: a robot
    /// let on first is never passed beside on its way.
    ///
    /// One that stands for `robot` counts by its body alone (see [`Self::stands_for`]).
    ///
    /// None before the world's link stretch table is in, which says nothing: until then no
    /// robot is let on (see [`FleetCore::shadow_judges`]).
    pub(super) fn near(&self, world: &WorldContext, robot: Uuid, way: &[Place]) -> Vec<Uuid> {
        let Some(mine) = self.places.get(&robot).filter(|_| world.shadow.ready()) else {
            return Vec::new();
        };
        let spans = world.shadow.spans();
        let me = (robot, mine.outline);
        let mut near = touching(&spans, way, me, self.held);
        near.retain(|other| {
            !self.stands_for(*other, robot)
                || self.places.get(other).is_some_and(|at| {
                    let body = index_places([(*other, at.outline, at.body.as_slice())]);
                    !touching(&spans, way, me, &body).is_empty()
                })
        });
        near
    }

    /// Whether `other` stands paused for `robot`. It drives on only once `robot` has gone,
    /// so kept from going by the way `other` was let on, neither would. Until it says that it
    /// holds the pause it may not have heard it: it slows on that way, or sets off on it.
    pub(super) fn stands_for(&self, other: Uuid, robot: Uuid) -> bool {
        self.paused.get(&other).is_some_and(|n| n.contains(&robot))
            && self.places.get(&other).is_some_and(|at| at.stands)
    }

    /// The first link of `route` past `route[from]` up to `route[end]` that `robot`
    /// may not be let on yet, and the robots it would pass too close to there (see
    /// [`Self::near`]).
    pub(super) fn first_held(
        &self,
        world: &WorldContext,
        robot: Uuid,
        route: &[String],
        (from, end): (usize, usize),
    ) -> Option<Held> {
        self.first_held_by(world, robot, route, (from, end), |_| true)
    }

    /// [`Self::first_held`] with none but the robots `whom` picks to keep `robot` off.
    pub(super) fn first_held_by(
        &self,
        world: &WorldContext,
        robot: Uuid,
        route: &[String],
        (from, end): (usize, usize),
        whom: impl Fn(Uuid) -> bool,
    ) -> Option<Held> {
        let last = end.min(route.len().saturating_sub(1));
        (from + 1..=last).find_map(|index| {
            let link = whole_link(world.drawn(), route, index)?;
            let mut holders = self.near(world, robot, std::slice::from_ref(&link));
            holders.retain(|holder| whom(*holder));
            (!holders.is_empty()).then_some(Held {
                index,
                holders,
                kind: WaitKind::Shadow(link.link),
            })
        })
    }
}

/// What stands on the network this tick, for a way to be judged against: the robots'
/// bodies on links and those at nodes. The one judgement of what stands on a way, for a
/// robot about to be sent along it as for one that drives it.
pub(super) struct Standing<'a> {
    world: &'a WorldContext,
    places: &'a HashMap<Uuid, RobotPlaces>,
    spans: Arc<LinkSpans>,
    bodies: LinkIndex<Uuid>,
    at_nodes: NodeHolds,
    /// How far (m) each robot's body reaches ahead of its centre, fields and all, and
    /// behind it; not here for one of no known outline.
    lengths: HashMap<Uuid, (f64, f64)>,
    /// How far (m) the longest of them reaches ahead, for one of no known outline.
    longest: f64,
}

impl Standing<'_> {
    /// The robots other than `robot` whose bodies stand on `way` or too close beside it.
    pub(super) fn bodies_on(&self, robot: Uuid, way: &[Place]) -> Vec<Uuid> {
        let outline = self.places.get(&robot).and_then(|at| at.outline);
        let mut near = touching(&self.spans, way, (robot, outline), &self.bodies);
        let mine = self.lengths.get(&robot).map_or(self.longest, |l| l.0);
        let reach = |k| mine + self.lengths.get(&k).map_or(self.longest, |l| l.1);
        for other in on_the_way(self.world.drawn(), way, robot, &self.bodies, reach) {
            if !near.contains(&other) {
                near.push(other);
            }
        }
        near
    }

    /// The robots other than `robot` that stand at the ends of `way`, or at nodes beside it.
    pub(super) fn at_nodes_on(&self, robot: Uuid, way: &[Place]) -> Vec<Uuid> {
        let mut near = Vec::new();
        for place in way {
            for other in self.at_nodes.on_link(place, robot) {
                if !near.contains(&other) {
                    near.push(other);
                }
            }
        }
        near
    }

    pub(super) fn at_nodes(&self) -> &NodeHolds {
        &self.at_nodes
    }
}

/// The way a robot may be driving: the route held for it, or the way kept for one whose
/// work ended with no word from it.
#[derive(Clone, Copy)]
struct Ahead<'a> {
    route: &'a [String],
    /// The node of `route` it drives to next: by its own word, or else as its place shows,
    /// from the first where that does not tell.
    next: usize,
    /// The last node of `route` it was let drive to.
    until: usize,
}

impl FleetCore {
    pub(super) fn standing<'a>(
        &'a self,
        world: &'a WorldContext,
        inputs: &[RobotInput],
    ) -> Standing<'a> {
        let lengths: HashMap<Uuid, (f64, f64)> = inputs
            .iter()
            .filter_map(|i| {
                let f = i.footprint?;
                let back = 0.5 * f.length_m;
                Some((i.robot_id, (back + f.field_front_margin_m, back)))
            })
            .collect();
        Standing {
            world,
            places: &self.robot_places,
            spans: world.shadow.spans(),
            bodies: index_places(
                self.robot_places
                    .iter()
                    .map(|(robot, at)| (*robot, at.outline, at.body.as_slice())),
            ),
            at_nodes: self.standing_at_nodes(world, inputs),
            longest: lengths.values().map(|l| l.0).fold(0.0, f64::max),
            lengths,
        }
    }

    /// Whether it can be told what `input`'s robot would meet on its way: the world's link
    /// stretch table is for its outline and for those of all robots on the floor (see
    /// [`ShadowTable::judges`]). Until then it is let on nowhere, or it would be let across
    /// another as if that one were not there.
    ///
    /// [`ShadowTable::judges`]: crate::drive_shadow::ShadowTable::judges
    pub(super) fn shadow_judges(&self, input: &RobotInput) -> bool {
        let world = self.world.as_ref();
        world.is_none_or(|world| world.shadow.judges(robot_outline(input).as_ref()))
    }

    /// Has the link stretch table of the world in force be worked out again for as long as
    /// what is returned is kept.
    #[cfg(test)]
    pub(crate) fn link_stretches_worked_out_again(&mut self) -> impl Sized + use<> {
        let world = self.world.as_mut().expect("a world");
        world.shadow.work_out_again()
    }

    /// The links the body of `other` keeps `robot` off: the one it stands on and each it stands
    /// too close beside, the way back of its own among them. See ADR-103.
    pub(super) fn links_shut_by_body(&self, other: Uuid, robot: Uuid) -> Vec<LinkKey> {
        let (Some(world), Some(at)) = (self.world.as_ref(), self.robot_places.get(&other)) else {
            return Vec::new();
        };
        let me = self.robot_places.get(&robot).and_then(|at| at.outline);
        let spans = world.shadow.spans();
        let mut links: Vec<LinkKey> = shut_from(&spans, &at.body, at.outline, me)
            .cloned()
            .collect();
        links.extend(at.body.iter().map(|place| place.link.clone()));
        links
    }

    pub(super) fn shadows(&self) -> Shadows<'_> {
        Shadows::of(&self.robot_places, &self.shadow_held, &self.shadow_paused)
    }

    /// Reads where each robot is on the network this tick, for the drive
    /// shadow: its body, the way it was let on, the way it covers
    /// before it stands, and the links it may yet drive that no route says
    /// how far along it is on (see [`Self::may_reach`]). None until the
    /// world's link stretch table is in.
    ///
    /// A robot gone silent, or no longer localized, is placed where it last said
    /// it stood: losing word of it is no word that it moved, and dropping its
    /// body would read the way it stands on as clear. One that never said has no
    /// body. One that says a place the fleet does not believe has a body there as
    /// well: it may stand at either. See ADR-103.
    pub(super) fn place_robots(
        &mut self,
        inputs: &[RobotInput],
        progress: &HashMap<Uuid, RouteProgress>,
    ) {
        let lap = Lap::start(self.tick_times.as_ref());
        let mut placed = HashMap::new();
        if let Some(world) = self.world.as_ref().filter(|world| world.shadow.ready()) {
            for input in inputs {
                let robot = input.robot_id;
                let released = drives_by_release(input);
                // Sent along its whole route, a robot was let on all of it.
                let let_on = released || speaks_another_contract(input);
                let spot = self.spot_of(input, world);
                let onto_first = spot
                    .as_deref()
                    .and_then(|spot| self.way_onto_first(input, progress.get(&robot), world, spot));
                let ahead = self.ahead_of(input, progress.get(&robot), world, spot.as_deref());
                // One that drives to its route's first node along a link is read as
                // driving that link as its route's first.
                let from_the_link: Option<Vec<String>> = onto_first
                    .as_ref()
                    .map(|on| on.link.0.as_str())
                    .or_else(|| self.link_set_off_on(input).map(|(from, _)| from))
                    .zip(ahead.filter(|ahead| ahead.next == 0))
                    .map(|(from, ahead)| {
                        std::iter::once(from.to_owned())
                            .chain(ahead.route.iter().cloned())
                            .collect()
                    });
                let past = usize::from(from_the_link.is_some());
                let along = ahead.map(|ahead| Along {
                    route: from_the_link.as_deref().unwrap_or(ahead.route),
                    next: ahead.next + past,
                    until: ahead.until + past,
                    released: let_on,
                });
                let reach = input.drive.reach_m(RELEASE_DECEL_MPS2, late_s());
                let mut here = RobotPlaces::default();
                if let Some(spot) = &spot {
                    here = places(
                        world.drawn(),
                        spot.position,
                        spot.node.is_some(),
                        || standing_off_route(&world.links_of(spot)),
                        along,
                        reach,
                    );
                    if let Some(node) = spot.node.as_deref() {
                        here.body = world
                            .standing_short_of(node, spot.position)
                            .into_iter()
                            .collect();
                    }
                } else if let Some(along) = along {
                    here.let_on = whole_way(world.drawn(), along);
                }
                here.stands = stands_still(input) && input.paused;
                here.body
                    .extend(input.placing.unsure.and_then(|at| world.standing_at(at)));
                if input.place_now().is_none() {
                    here.shadow.clone_from(&here.let_on);
                }
                here.outline = robot_outline(input).and_then(|o| world.shadow.index_of(&o));
                here.may_reach = self
                    .may_reach(input, world)
                    .into_iter()
                    .filter_map(|link| {
                        let to_m = world.drawn().shape(&link.0, &link.1)?.length;
                        Some(Place {
                            link,
                            from_m: 0.0,
                            to_m,
                        })
                    })
                    .chain(onto_first)
                    .collect();
                // A robot let on that does not say how far along it is keeps
                // its release from the route's start, as node holds read it:
                // the links behind it are not told from those ahead.
                if let (Some(route), Some(RouteProgress::Unsaid { .. })) =
                    (self.routes.get(&robot), progress.get(&robot))
                {
                    let until = match self.releases.get(&robot).filter(|_| released) {
                        Some(release) => release.until,
                        None if !released && let_on => route.len().saturating_sub(1),
                        None => 0,
                    };
                    here.may_reach
                        .extend((1..=until).filter_map(|i| whole_link(world.drawn(), route, i)));
                }
                placed.insert(robot, here);
            }
        }
        self.shadow_held = index_places(placed.iter().flat_map(|(robot, at)| {
            [
                (*robot, at.outline, at.body.as_slice()),
                (*robot, at.outline, at.let_on.as_slice()),
                (*robot, at.outline, at.may_reach.as_slice()),
            ]
        }));
        self.robot_places = placed;
        lap.end(Phase::Shadow);
    }

    /// The rest of the link `input`'s robot, at `spot`, may still drive on to the first
    /// node of its route, or of the way kept for it where its work ended unheard: no
    /// link of that route is the one it is on. `None` once it is past that node.
    pub(super) fn way_onto_first(
        &self,
        input: &RobotInput,
        progress: Option<&RouteProgress>,
        world: &WorldContext,
        spot: &Spot,
    ) -> Option<Place> {
        let first = match (self.routes.get(&input.robot_id), progress) {
            (
                Some(route),
                Some(RouteProgress::Next(0) | RouteProgress::Unsaid { approaching: true }),
            ) => route.first().cloned(),
            _ => self.unheard_entry(input),
        }?;
        world.link_onto(spot, &first)
    }

    /// The way `input`'s robot, at `spot`, may be driving and how far along it is; `None`
    /// for one with no route held and no way kept for it. One that does not say how far it
    /// has come is read on the first link of that way it stands on, or past the first node
    /// it stands at.
    fn ahead_of<'a>(
        &'a self,
        input: &RobotInput,
        progress: Option<&RouteProgress>,
        world: &WorldContext,
        spot: Option<&Spot>,
    ) -> Option<Ahead<'a>> {
        let robot = input.robot_id;
        let (route, until, said) = if let Some(route) = self.routes.get(&robot) {
            let said = match progress? {
                RouteProgress::Next(next) => Some(*next),
                RouteProgress::Unsaid { .. } => None,
            };
            let last = route.len().saturating_sub(1);
            let until = if drives_by_release(input) {
                self.releases
                    .get(&robot)
                    .map(|release| release.until)
                    .or(input.released_until())
                    .or(said)
                    .unwrap_or(0)
            } else {
                last
            };
            (route, until, said)
        } else {
            let way = self.unheard_ways.get(&robot)?;
            (&way.route, way.until, said_next_for(input, way.task))
        };
        let by_place = || {
            let spot = spot?;
            if let Some(node) = spot.node.as_deref() {
                return route.iter().position(|n| n == node).map(|at| at + 1);
            }
            let (x, y) = spot.position;
            (1..=until.min(route.len().saturating_sub(1))).find(|&i| {
                let link = (route[i - 1].clone(), route[i].clone());
                standing_on(world.drawn(), &link, x, y).is_some()
            })
        };
        Some(Ahead {
            route,
            next: said.or_else(by_place).unwrap_or(0),
            until,
        })
    }

    /// Whether a Resume for a hold that ends may go out to `robot`: not while
    /// the drive shadow holds it paused, as the robot would set off into the
    /// body on its way. The shadow resumes it once that way is clear and no
    /// other hold stands (see [`Self::pause_shadowed`]).
    pub(super) fn shadow_lets_go(&self, robot: &Uuid) -> bool {
        !self.shadow_paused.contains_key(robot)
    }

    /// The nodes the robots standing at nodes hold, and those beside them, for
    /// the drive shadow to find such a robot on a way already let on.
    ///
    /// A robot at a node has no body on a link (see
    /// [`crate::drive_shadow::places`]): node holds keep a way from being let
    /// on past it. One come to stand there after the way was let on, put there
    /// or come off the network, is in its way all the same; read from these
    /// holds, it is found on the way as the holds would have found it then.
    /// One gone silent, or no longer localized, stands where it last said it did,
    /// as node holds read it, and one that is not believed where it says it does too.
    fn standing_at_nodes(&self, world: &WorldContext, inputs: &[RobotInput]) -> NodeHolds {
        let mut standing = NodeHolds::of(world, inputs);
        for input in inputs {
            let spot = self.spot_of(input, world);
            let node = spot.as_ref().and_then(|spot| spot.node.as_deref());
            let unsure = input.placing.unsure;
            let said = unsure.and_then(|(x, y)| world.spot(x, y, false).node);
            for node in node.into_iter().chain(said.as_deref()) {
                standing.take(node, input.robot_id);
            }
        }
        standing
    }

    /// Pauses each robot driving by releases whose shadow, the way it covers
    /// before it can stand, reaches another robot's body on the way it was let
    /// on: one stopped there, or come onto it off the network. Holds keep
    /// robots off what another was let on, so this is for what they cannot
    /// see coming. The robot waits short of its next node for those robots, as
    /// a shadow wait, and is resumed once no body stands on the way it was let
    /// on, not once its shadow is clear: paused, it has almost none, and would
    /// set off into the body again. Two paused for each other stand under
    /// [`SHADOW_HEAD_ON_CODE`]. A robot gone silent is not judged: the pause
    /// it holds stands as it was, neither sent again nor let go, until it is
    /// heard. So it is for every robot while no link stretch table is in for all robots on
    /// the floor (see [`ShadowTable::is_for_all`]): nothing tells that its way is clear.
    /// With one in for some of them, a robot is paused all the same for what that one tells.
    ///
    /// A robot whose work was taken away is judged by the way kept for it, as long as it
    /// may drive it. One called off partway through a turn on a node is let finish the turn
    /// whatever stands ahead: it answers the cancel only then, and drives nowhere on it.
    /// See ADR-103.
    ///
    /// [`ShadowTable::is_for_all`]: crate::drive_shadow::ShadowTable::is_for_all
    pub(super) fn pause_shadowed(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        let mut hit: BTreeMap<Uuid, Vec<Uuid>> = BTreeMap::new();
        if let Some(world) = self.world.as_ref() {
            let judges = world.shadow.ready();
            let tells_of_all = world.shadow.is_for_all();
            let standing = self.standing(world, inputs);
            for input in inputs.iter().filter(|i| drives_by_release(i)) {
                let robot = input.robot_id;
                let paused_for = self.shadow_paused.get(&robot);
                if input.silent || !judges || (!tells_of_all && paused_for.is_some()) {
                    if let Some(near) = paused_for {
                        hit.insert(robot, near.clone());
                    }
                    continue;
                }
                let Some(at) = self.robot_places.get(&robot) else {
                    continue;
                };
                if self.no_longer_drives(robot) && world.turning_on_a_node(input) {
                    continue;
                }
                let ahead = if paused_for.is_some() {
                    &at.let_on
                } else {
                    &at.shadow
                };
                let mut near = standing.bodies_on(robot, ahead);
                for other in standing.at_nodes_on(robot, ahead) {
                    if !near.contains(&other) {
                        near.push(other);
                    }
                }
                if !near.is_empty() {
                    hit.insert(robot, near);
                }
            }
        }
        self.hold_shadowed(hit, inputs)
    }

    /// Whether what `robot` drives was called off: its work was taken away, or a cancel is
    /// out on it.
    fn no_longer_drives(&self, robot: Uuid) -> bool {
        let head = self.route_heads.get(&robot);
        head.is_none_or(|head| self.cancel_out(head.task))
    }

    /// Pauses each robot of `hit` for the robots it was paused for, records
    /// that it waits for them short of its next node, and resumes each robot
    /// the shadow paused that `hit` no longer holds, unless a zone holds it.
    /// A silent robot is sent nothing: its pause stands as it was.
    fn hold_shadowed(
        &mut self,
        hit: BTreeMap<Uuid, Vec<Uuid>>,
        inputs: &[RobotInput],
    ) -> Vec<InterruptIntent> {
        let mut out = Vec::new();
        for (robot, near) in &hit {
            let Some(input) = inputs.iter().find(|i| i.robot_id == *robot) else {
                continue;
            };
            if !input.silent && (!self.shadow_paused.contains_key(robot) || !input.paused) {
                out.push(InterruptIntent {
                    robot_id: *robot,
                    interrupt: Interrupt::Pause,
                });
            }
            let next = self.said_next(input).filter(|next| *next > 0);
            let link = next
                .and_then(|next| {
                    let route = self.routes.get(robot)?;
                    Some((route.get(next - 1)?.clone(), route.get(next)?.clone()))
                })
                .or_else(|| Some(self.robot_places.get(robot)?.let_on.first()?.link.clone()));
            let wait = link.map(|link| NodeWait {
                node: link.1.clone(),
                holders: near.clone(),
                kind: WaitKind::Shadow(link),
            });
            // Where nothing tells its way now, it waits where it did.
            let wait = wait.or_else(|| self.node_waits_before.get(robot).cloned());
            if let Some(wait) = wait {
                self.node_waits.insert(*robot, wait);
            }
        }
        let resumed: Vec<Uuid> = self
            .shadow_paused
            .keys()
            .copied()
            .filter(|robot| !hit.contains_key(robot))
            .collect();
        for robot in resumed {
            self.shadow_paused.remove(&robot);
            if !self.paused.contains(&robot) {
                out.push(InterruptIntent {
                    robot_id: robot,
                    interrupt: Interrupt::Resume,
                });
            }
        }
        self.stand_head_on(&hit, inputs);
        self.shadow_paused = hit;
        out
    }

    /// Raises [`SHADOW_HEAD_ON_CODE`] on each robot of `hit` paused for a robot
    /// paused for it in turn, naming the robots it was paused for by serial
    /// number, and clears it on those no longer so.
    fn stand_head_on(&mut self, hit: &BTreeMap<Uuid, Vec<Uuid>>, inputs: &[RobotInput]) {
        let name = |id: &Uuid| {
            inputs
                .iter()
                .find(|i| i.robot_id == *id)
                .and_then(|i| i.serial_number.clone())
                .unwrap_or_else(|| id.to_string())
        };
        let head_on: BTreeSet<Uuid> = hit
            .iter()
            .filter(|(robot, near)| {
                near.iter()
                    .any(|other| hit.get(other).is_some_and(|back| back.contains(robot)))
            })
            .map(|(robot, _)| *robot)
            .collect();
        for robot in self
            .shadow_head_on
            .difference(&head_on)
            .copied()
            .collect::<Vec<_>>()
        {
            self.stand_robot_alarm(SHADOW_HEAD_ON_CODE, robot, AlarmGrade::Warning, None);
        }
        for robot in head_on
            .difference(&self.shadow_head_on)
            .copied()
            .collect::<Vec<_>>()
        {
            let others: Vec<String> = hit[&robot].iter().map(name).collect();
            self.stand_robot_alarm(
                SHADOW_HEAD_ON_CODE,
                robot,
                AlarmGrade::Warning,
                Some((
                    "the robot and another each stand on the way the other was let on, so traffic paused both — check them".to_owned(),
                    alarm_params([("holders", others.join(", "))]),
                )),
            );
        }
        self.shadow_head_on = head_on;
    }

    /// Resumes each robot stepped by its release this tick that traffic still
    /// counts as paused. A robot that drives by releases stands at the end of
    /// its release, and traffic never pauses it; one left paused from before it
    /// had a release (held for want of a route while lost, or a Resume that
    /// never landed) would otherwise be let go by no other edge. One the drive
    /// shadow holds is left to it (see [`Self::shadow_lets_go`]). See ADR-103.
    pub(super) fn resume_release_drivers(&mut self, turns: &[TrafficTurn]) -> Vec<InterruptIntent> {
        turns
            .iter()
            .filter_map(|turn| match turn {
                TrafficTurn::Release(step) => Some(step.robot),
                TrafficTurn::Hop(..) | TrafficTurn::SetOff(..) => None,
            })
            .filter(|robot| self.paused.remove(robot) && self.shadow_lets_go(robot))
            .map(|robot_id| InterruptIntent {
                robot_id,
                interrupt: Interrupt::Resume,
            })
            .collect()
    }

    /// Resumes the robots whose route ended while traffic held them, except
    /// those this tick's traffic or the drive shadow holds again.
    pub(super) fn release_ended_pauses(&mut self) -> Vec<InterruptIntent> {
        std::mem::take(&mut self.released)
            .into_iter()
            .filter(|robot| !self.paused.contains(robot) && self.shadow_lets_go(robot))
            .map(|robot_id| InterruptIntent {
                robot_id,
                interrupt: Interrupt::Resume,
            })
            .collect()
    }
}

/// How far (m) a robot at `speed` (m/s) drives before it stands, a release
/// arriving [`RELEASE_LATENCY_MS`] late.
pub(super) fn stopping_way(speed: f64) -> f64 {
    stopping_way_by(speed, RELEASE_DECEL_MPS2)
}

/// How far (m) a robot at `speed` (m/s) runs on before it stands, braking by
/// `decel` (m/s²) once a word [`RELEASE_LATENCY_MS`] late reaches it.
pub(super) fn stopping_way_by(speed: f64, decel: f64) -> f64 {
    speed * speed / (2.0 * decel) + speed * late_s()
}

/// [`RELEASE_LATENCY_MS`] in seconds.
#[allow(
    clippy::cast_precision_loss,
    reason = "a latency of a few hundred ms is exact in f64"
)]
fn late_s() -> f64 {
    RELEASE_LATENCY_MS as f64 / 1_000.0
}

#[cfg(test)]
mod tests;
