//! The drive shadow: where each robot stands between nodes, and pausing a robot
//! before it meets another head on.

use super::{
    AlarmGrade, Along, BTreeMap, BTreeSet, FleetCore, HashMap, Held, Interrupt, InterruptIntent,
    Lap, NodeHolds, NodeWait, Phase, Place, RELEASE_DECEL_MPS2, RELEASE_LATENCY_MS, RobotInput,
    RouteProgress, SHADOW_HEAD_ON_CODE, Spot, TrafficTurn, Uuid, WaitKind, WorldContext,
    alarm_params, drives_by_release, index_places, on_the_way, places, robot_outline,
    speaks_another_contract, standing_off_route, touching, whole_link,
};
use crate::drive_shadow::{LinkIndex, RobotPlaces};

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
    /// One paused for `robot` counts by its body alone. It drives on only once
    /// `robot` has gone, so kept from going by the way it was let on, neither would.
    ///
    /// None before the world's link stretch table is in.
    pub(super) fn near(&self, world: &WorldContext, robot: Uuid, way: &[Place]) -> Vec<Uuid> {
        let Some(mine) = self.places.get(&robot).filter(|_| world.shadow.ready()) else {
            return Vec::new();
        };
        let spans = world.shadow.spans();
        let me = (robot, mine.outline);
        let mut near = touching(&spans, way, me, self.held);
        near.retain(|other| {
            let waits_for_me = self.paused.get(other).is_some_and(|n| n.contains(&robot));
            !waits_for_me
                || self.places.get(other).is_some_and(|at| {
                    let body = index_places([(*other, at.outline, at.body.as_slice())]);
                    !touching(&spans, way, me, &body).is_empty()
                })
        });
        near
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
        let last = end.min(route.len().saturating_sub(1));
        (from + 1..=last).find_map(|index| {
            let link = whole_link(&world.graph, route, index)?;
            let holders = self.near(world, robot, std::slice::from_ref(&link));
            (!holders.is_empty()).then_some(Held {
                index,
                holders,
                kind: WaitKind::Shadow(link.link),
            })
        })
    }
}

impl FleetCore {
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
            #[allow(
                clippy::cast_precision_loss,
                reason = "a latency of a few hundred ms is exact in f64"
            )]
            let late_s = RELEASE_LATENCY_MS as f64 / 1_000.0;
            for input in inputs {
                let robot = input.robot_id;
                let route = self.routes.get(&robot);
                let released = drives_by_release(input);
                // Sent along its whole route, a robot was let on all of it.
                let let_on = released || speaks_another_contract(input);
                let spot = self.spot_of(input, world);
                let onto_first = spot
                    .as_deref()
                    .and_then(|spot| self.way_onto_first(input, progress.get(&robot), world, spot));
                // One that drives to its route's first node along a link is read as
                // driving that link as its route's first.
                let from_the_link: Option<Vec<String>> = match progress.get(&robot) {
                    Some(RouteProgress::Next(0)) => onto_first.as_ref().zip(route),
                    _ => None,
                }
                .map(|(on, route)| std::iter::once(&on.link.0).chain(route).cloned().collect());
                let past = usize::from(from_the_link.is_some());
                let along = match (route, progress.get(&robot)) {
                    (Some(route), Some(RouteProgress::Next(next))) => Some(Along {
                        route: from_the_link.as_ref().unwrap_or(route),
                        next: *next + past,
                        until: past
                            + if released {
                                self.releases
                                    .get(&robot)
                                    .map(|release| release.until)
                                    .or(input.released_until())
                                    .unwrap_or(*next)
                            } else {
                                route.len().saturating_sub(1)
                            },
                        released: let_on,
                    }),
                    _ => None,
                };
                let reach = input.drive.reach_m(RELEASE_DECEL_MPS2, late_s);
                let mut here = RobotPlaces::default();
                if let Some(spot) = &spot {
                    here = places(
                        &world.graph,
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
                }
                here.body
                    .extend(input.placing.unsure.and_then(|at| world.standing_at(at)));
                here.outline = robot_outline(input).and_then(|o| world.shadow.index_of(&o));
                here.may_reach = self
                    .may_reach(input, world)
                    .into_iter()
                    .filter_map(|link| {
                        let to_m = world.graph.shape(&link.0, &link.1)?.length;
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
                    (route, progress.get(&robot))
                {
                    let until = match self.releases.get(&robot).filter(|_| released) {
                        Some(release) => release.until,
                        None if !released && let_on => route.len().saturating_sub(1),
                        None => 0,
                    };
                    here.may_reach
                        .extend((1..=until).filter_map(|i| whole_link(&world.graph, route, i)));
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
    fn way_onto_first(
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
            let said = unsure.and_then(|(x, y)| world.node_at(x, y));
            for node in node.into_iter().chain(said) {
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
    /// heard. With no link stretch table every robot this paused is resumed:
    /// nothing judges it. See ADR-103.
    pub(super) fn pause_shadowed(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        let mut hit: BTreeMap<Uuid, Vec<Uuid>> = BTreeMap::new();
        if let Some(world) = self.world.as_ref().filter(|world| world.shadow.ready()) {
            let spans = world.shadow.spans();
            let bodies = index_places(
                self.robot_places
                    .iter()
                    .map(|(robot, at)| (*robot, at.outline, at.body.as_slice())),
            );
            // How far a robot's body reaches ahead of its centre, fields and
            // all, and behind it: a robot of no known outline as far as the
            // longest that is known.
            let front = |i: &RobotInput| {
                i.footprint
                    .map(|f| 0.5 * f.length_m + f.field_front_margin_m)
            };
            let back = |i: &RobotInput| i.footprint.map(|f| 0.5 * f.length_m);
            let longest = inputs.iter().filter_map(front).fold(0.0, f64::max);
            let standing = self.standing_at_nodes(world, inputs);
            let back_of = |robot: Uuid| {
                inputs
                    .iter()
                    .find(|i| i.robot_id == robot)
                    .and_then(back)
                    .unwrap_or(longest)
            };
            for input in inputs.iter().filter(|i| drives_by_release(i)) {
                let robot = input.robot_id;
                if input.silent {
                    if let Some(near) = self.shadow_paused.get(&robot) {
                        hit.insert(robot, near.clone());
                    }
                    continue;
                }
                let Some(at) = self.robot_places.get(&robot) else {
                    continue;
                };
                let ahead = if self.shadow_paused.contains_key(&robot) {
                    &at.let_on
                } else {
                    &at.shadow
                };
                let mut near = touching(&spans, ahead, (robot, at.outline), &bodies);
                let mine = front(input).unwrap_or(longest);
                let at_nodes = ahead.iter().flat_map(|place| {
                    let (from, to) = &place.link;
                    standing
                        .holders_of(to, robot)
                        .into_iter()
                        .chain(standing.across_link(from, to, robot, (place.from_m, place.to_m)))
                });
                for other in on_the_way(&world.graph, ahead, robot, &bodies, |k| mine + back_of(k))
                    .into_iter()
                    .chain(at_nodes)
                {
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
            let route = self.routes.get(robot);
            let wait = self.said_next(input).and_then(|next| {
                let route = route?;
                let link = if let Some(last) = next.checked_sub(1) {
                    (route.get(last)?.clone(), route.get(next)?.clone())
                } else {
                    let ahead = self.robot_places.get(robot)?.let_on.first()?;
                    ahead.link.clone()
                };
                Some(NodeWait {
                    node: link.1.clone(),
                    holders: near.clone(),
                    kind: WaitKind::Shadow(link),
                })
            });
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
    #[allow(
        clippy::cast_precision_loss,
        reason = "a latency of a few hundred ms is exact in f64"
    )]
    let late_s = RELEASE_LATENCY_MS as f64 / 1_000.0;
    speed * speed / (2.0 * decel) + speed * late_s
}

#[cfg(test)]
mod tests;
