//! What stands in the way of a route right now: the time the fleet adds to a
//! route for the robots standing on it, driving it and bound for it, so that
//! routes costed by time spread over the network instead of all taking the
//! way that is quickest when empty. See ADR-109.
//!
//! The reading is taken every few seconds, not every tick, and is used only
//! when a robot is given work: to estimate how soon it gets there and to plan
//! its route. A robot under way keeps its route. Both hold the fleet from
//! swinging every robot onto whichever way looked empty a moment ago.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use probe_orchestration::Busy;
use probe_world::Congestion;
use uuid::Uuid;

use super::{FleetCore, GradeTimes, RobotInput, WorldContext};

/// What a route's time is costed by: how robots of each drive grade spend
/// time, and what stands in the way right now. Not the site's design nor its
/// live layer: a rebuild of the world keeps it.
#[derive(Debug, Clone, Default)]
pub(super) struct Costing {
    pub(super) times: GradeTimes,
    pub(super) busy: Arc<Busyness>,
}

/// One reading of what stands in the way, as a plan request carries it and as
/// the route graph reads it: the same values, so a route costed here is the one
/// the planner finds.
#[derive(Debug, Default)]
pub(super) struct Busyness {
    pub(super) ms: Busy,
    pub(super) seconds: Congestion,
}

/// What each thing in the way of a route adds to it, ms. See ADR-109.
///
/// The values are a site's to tune: what a standing robot costs depends on how
/// long robots stand there, and what a busy aisle costs on how wide the site's
/// other ways round are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BusyWeights {
    /// How long one reading is used before the next is taken.
    pub every_ms: u32,
    /// The least a robot standing on a node or a link adds to it, and to the
    /// nodes traffic holds with that node. One that has stood longer adds the
    /// time it has stood: a robot that has waited long is likely to wait as
    /// long again. One charging adds instead the time its charge has still to
    /// go, past [`cap_ms`](Self::cap_ms), as that is known rather than guessed.
    pub standing_ms: u32,
    /// What a robot driving a link adds to it for one that follows.
    pub following_ms: u32,
    /// What a robot driving or standing on a link adds to the link back the
    /// other way; one standing longer adds the time it has stood.
    pub opposing_ms: u32,
    /// What each robot adds to a node its route has yet to pass.
    pub bound_ms: u32,
    /// What each robot holding or waiting for a zone adds to a way into it.
    pub zone_turn_ms: u32,
    /// The most any one node or link adds.
    pub cap_ms: u32,
}

impl Default for BusyWeights {
    fn default() -> Self {
        Self {
            every_ms: 3_000,
            standing_ms: 5_000,
            following_ms: 1_000,
            opposing_ms: 20_000,
            bound_ms: 500,
            zone_turn_ms: 8_000,
            cap_ms: 60_000,
        }
    }
}

/// The weights in force and when the reading in force was taken.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct BusyReader {
    pub(super) weights: BusyWeights,
    /// Sim time of the last reading, ms; `None` before the first.
    read_ms: Option<u64>,
}

/// A speed (m/s) below which a robot counts as standing.
pub(crate) const STANDING_MPS: f64 = 0.05;

/// Milliseconds a place adds, summed as robots are read and capped at the end.
#[derive(Default)]
struct Tally {
    nodes: HashMap<String, u32>,
    links: HashMap<String, u32>,
    /// What robots known to stand on add to nodes, beyond the cap: the cap
    /// bounds a guess, and the time a charge has still to go is not one.
    known_nodes: HashMap<String, u32>,
}

impl Tally {
    fn node(&mut self, id: &str, ms: u32) {
        let at = self.nodes.entry(id.to_owned()).or_default();
        *at = at.saturating_add(ms);
    }

    fn known_node(&mut self, id: &str, ms: u32) {
        let at = self.known_nodes.entry(id.to_owned()).or_default();
        *at = at.saturating_add(ms);
    }

    fn link(&mut self, id: &str, ms: u32) {
        let at = self.links.entry(id.to_owned()).or_default();
        *at = at.saturating_add(ms);
    }

    fn capped(self, cap_ms: u32) -> Busyness {
        let sorted = |places: HashMap<String, u32>, known: HashMap<String, u32>| {
            let mut summed: HashMap<String, u32> = places
                .into_iter()
                .map(|(id, ms)| (id, ms.min(cap_ms)))
                .collect();
            for (id, ms) in known {
                let at = summed.entry(id).or_default();
                *at = at.saturating_add(ms);
            }
            let mut places: Vec<(String, u32)> =
                summed.into_iter().filter(|(_, ms)| *ms > 0).collect();
            places.sort();
            places
        };
        let ms = Busy {
            nodes: sorted(self.nodes, self.known_nodes),
            links: sorted(self.links, HashMap::new()),
        };
        let seconds = |places: &[(String, u32)]| {
            places
                .iter()
                .map(|(id, ms)| (id.clone(), f64::from(*ms) / 1000.0))
                .collect()
        };
        Busyness {
            seconds: Congestion {
                nodes: seconds(&ms.nodes),
                links: seconds(&ms.links),
            },
            ms,
        }
    }
}

impl FleetCore {
    /// What each thing in the way of a route adds to it, from the next reading
    /// on. See ADR-109.
    pub fn set_busy_weights(&mut self, weights: BusyWeights) {
        self.busy.weights = weights;
        self.busy.read_ms = None;
    }

    /// See [`set_busy_weights`](Self::set_busy_weights).
    #[must_use]
    pub fn busy_weights(&self) -> BusyWeights {
        self.busy.weights
    }

    /// Takes a new reading of what stands in the way once the one in force is
    /// [`BusyWeights::every_ms`] old, for a world whose routes are costed by
    /// time. The estimates read off the old one are worked out again as they
    /// are next asked for.
    pub(super) fn weigh_the_way(&mut self, inputs: &[RobotInput]) {
        let now = self.clock.sim_time_ms();
        let due = self
            .busy
            .read_ms
            .is_none_or(|at| now.saturating_sub(at) >= u64::from(self.busy.weights.every_ms));
        let Some(world) = self.world.as_ref().filter(|w| w.costing.times.by_time) else {
            return;
        };
        if !due {
            return;
        }
        let reading = Arc::new(self.read_the_way(world, inputs, now));
        self.busy.read_ms = Some(now);
        if let Some(world) = self.world.as_mut() {
            world.costing.busy = reading;
        }
    }

    /// One reading: every robot not gone silent adds to where it stands or drives
    /// and to the nodes its route has yet to pass, and every zone robots wait
    /// for adds to the ways into it.
    fn read_the_way(&self, world: &WorldContext, inputs: &[RobotInput], now: u64) -> Busyness {
        let weights = self.busy.weights;
        let link_ids: HashMap<(&str, &str), &str> = world
            .graph
            .links()
            .iter()
            .map(|l| ((l.from.as_str(), l.to.as_str()), l.id.as_str()))
            .collect();
        let mut tally = Tally::default();
        let partners = world.node_pairs.partners();

        for input in inputs.iter().filter(|i| !i.silent) {
            let robot = input.robot_id;
            let node = self.spots.get(&robot).and_then(|spot| spot.node.as_deref());
            let on_links = self
                .robot_places
                .get(&robot)
                .map(|places| places.body.as_slice())
                .unwrap_or_default();
            let standing = input.drive.speed.abs() < STANDING_MPS;
            if standing {
                // Stood this long, it is likely to stand as long again.
                let stood = self
                    .drive_watch
                    .get(&robot)
                    .map_or(0, |watch| now.saturating_sub(watch.since_ms));
                let ms = u32::try_from(stood)
                    .unwrap_or(u32::MAX)
                    .max(weights.standing_ms);
                let charge_left = self
                    .charge_left_ms(robot, input.battery, now)
                    .map(|left| u32::try_from(left).unwrap_or(u32::MAX));
                match node {
                    // The nodes traffic holds with the one it stands on are
                    // in the way as much: a robot charging off an aisle closes
                    // the aisle to whoever passes it.
                    Some(node) => {
                        for place in std::iter::once(node)
                            .chain(partners.get(node).into_iter().flatten().map(String::as_str))
                        {
                            match charge_left {
                                Some(left) => tally.known_node(place, left),
                                None => tally.node(place, ms),
                            }
                        }
                    }
                    None => {
                        for place in on_links {
                            let (from, to) = (place.link.0.as_str(), place.link.1.as_str());
                            if let Some(id) = link_ids.get(&(from, to)) {
                                tally.link(id, ms);
                            }
                            // A two-way lane is one lane: standing in it, the
                            // robot is in the way back too, and faces whoever
                            // comes along it.
                            if let Some(id) = link_ids.get(&(to, from)) {
                                tally.link(id, ms.max(weights.opposing_ms));
                            }
                        }
                    }
                }
            } else {
                for place in on_links {
                    let (from, to) = (place.link.0.as_str(), place.link.1.as_str());
                    if let Some(id) = link_ids.get(&(from, to)) {
                        tally.link(id, weights.following_ms);
                    }
                    if let Some(id) = link_ids.get(&(to, from)) {
                        tally.link(id, weights.opposing_ms);
                    }
                }
            }
            // The nodes it has yet to reach: the one it drives to and on. Where
            // its word does not say, from the node of the route it stands at,
            // or the whole route. One standing on the node it drives from
            // already adds to it; one moving through it adds nothing there.
            if let Some(route) = self.routes.get(&robot) {
                let next = self.said_next(input).unwrap_or_else(|| {
                    node.and_then(|at| route.iter().position(|n| n == at))
                        .unwrap_or(0)
                });
                let here = usize::from(
                    standing && node.is_some() && route.get(next).map(String::as_str) == node,
                );
                for node in route.iter().skip(next + here) {
                    tally.node(node, weights.bound_ms);
                }
            }
        }

        for (zone, turns) in self.zone_turns() {
            let ms = weights
                .zone_turn_ms
                .saturating_mul(u32::try_from(turns).unwrap_or(u32::MAX));
            for link in ways_into(world, &zone) {
                tally.link(link, ms);
            }
        }
        tally.capped(weights.cap_ms)
    }

    /// How long (sim ms) `robot`, at `soc`, has still to charge to its cycle's
    /// target: at the rate this charge has gone at, or early in it at the rate
    /// the robot last charged at. `None` for a robot not charging, or one
    /// whose charge, or rate, is not known.
    fn charge_left_ms(&self, robot: Uuid, soc: f64, now: u64) -> Option<u64> {
        if !soc.is_finite() {
            return None;
        }
        let cycle = self
            .charge_assignments
            .get(&robot)
            .filter(|c| c.stage == super::ChargeStage::Charging)?;
        let rate = cycle
            .charging_from
            .and_then(|from| super::charge_rate(from, now, soc))
            .or_else(|| self.charge_rates.get(&robot).copied())?;
        let left = (cycle.target_soc - soc).max(0.0) / rate;
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "non-negative and finite, from a positive rate"
        )]
        Some(left.round() as u64)
    }

    /// How many robots hold or wait for each zone that some robot waits for,
    /// sorted by zone: a robot let into such a zone goes in after them all.
    fn zone_turns(&self) -> Vec<(String, usize)> {
        let mut robots: HashMap<&str, HashSet<Uuid>> = HashMap::new();
        for (waiting, waits) in &self.traffic_waits {
            for wait in waits {
                let turns = robots.entry(wait.zone.as_str()).or_default();
                turns.insert(*waiting);
                turns.extend(wait.standing.iter().chain(&wait.granted));
            }
        }
        let mut turns: Vec<(String, usize)> = robots
            .into_iter()
            .map(|(zone, robots)| (zone.to_owned(), robots.len()))
            .collect();
        turns.sort();
        turns
    }
}

/// The links that lead into `zone` from outside it, by id: those that end on a
/// node inside the zone and start on one outside. Empty for a zone the world
/// does not have.
fn ways_into<'w>(world: &'w WorldContext, zone: &str) -> Vec<&'w str> {
    let Some(zone) = world
        .zones
        .iter()
        .chain(&world.door_zones)
        .find(|z| z.id == zone)
    else {
        return Vec::new();
    };
    let inside: HashSet<&str> = world
        .graph
        .nodes()
        .filter(|n| zone.polygon.contains_point(n.position.x, n.position.y))
        .map(|n| n.id.as_str())
        .collect();
    world
        .graph
        .links()
        .iter()
        .filter(|l| inside.contains(l.to.as_str()) && !inside.contains(l.from.as_str()))
        .map(|l| l.id.as_str())
        .collect()
}

#[cfg(test)]
mod tests {
    use probe_router_astar::AstarRouter;
    use probe_scheduler_greedy::GreedyScheduler;
    use probe_traffic_basic::BasicTrafficManager;
    use probe_world::RouteGraph;

    use super::super::tests::{input, link, nav_mission_to, node};
    use super::*;

    /// `A` (0, 0) → `M` (10, 0) → `B` (20, 0) straight, and a way round it with
    /// two right-angle corners, `A` → `U` (0, 5) → `V` (20, 5) → `B`; routes
    /// costed by time, so the straight way is the quicker by far.
    fn core_with_a_way_round() -> FleetCore {
        let nodes = vec![
            node("A", 0.0, 0.0),
            node("M", 10.0, 0.0),
            node("B", 20.0, 0.0),
            node("U", 0.0, 5.0),
            node("V", 20.0, 5.0),
        ];
        let links = [
            link("AM", "A", "M"),
            link("MB", "M", "B"),
            link("AU", "A", "U"),
            link("UV", "U", "V"),
            link("VB", "V", "B"),
        ];
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, vec![]);
        core.set_drive_times(GradeTimes {
            by_time: true,
            ..GradeTimes::default()
        });
        core
    }

    /// The route a drive to `B` is sent along for a robot at `A`, with `others`
    /// on the site and not free to take it.
    fn route_to_b(core: &mut FleetCore, others: &[RobotInput]) -> serde_json::Value {
        let (mission, _) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let mut inputs = vec![input(Uuid::new_v4(), 0.0, 0.0, true)];
        inputs.extend_from_slice(others);
        let decision = core.begin_tick(&inputs);
        assert_eq!(decision.dispatches.len(), 1, "{decision:?}");
        decision.dispatches[0].spec.parameters["route"].clone()
    }

    fn busy_ms(core: &FleetCore) -> &Busy {
        &core.world.as_ref().expect("a world").costing.busy.ms
    }

    /// A robot standing on the quick way costs a route through it the time it
    /// is taken to stand: where that passes what the way round costs, the drive
    /// goes round. See ADR-109.
    #[test]
    fn a_drive_goes_round_a_robot_standing_on_the_quick_way() {
        let standing = input(Uuid::new_v4(), 10.0, 0.0, false);
        let mut core = core_with_a_way_round();
        assert_eq!(
            route_to_b(&mut core, &[]),
            serde_json::json!(["A", "M", "B"]),
            "nothing in the way"
        );

        let mut core = core_with_a_way_round();
        assert_eq!(
            route_to_b(&mut core, std::slice::from_ref(&standing)),
            serde_json::json!(["A", "M", "B"]),
            "a short stand costs less than the corners round it"
        );
        assert_eq!(
            busy_ms(&core).nodes,
            [("A".to_owned(), 5_000), ("M".to_owned(), 5_000)],
            "the robot given the drive stands at A, which its own route does not enter"
        );

        let mut core = core_with_a_way_round();
        core.set_busy_weights(BusyWeights {
            standing_ms: 30_000,
            ..BusyWeights::default()
        });
        assert_eq!(
            route_to_b(&mut core, &[standing]),
            serde_json::json!(["A", "U", "V", "B"])
        );
    }

    /// A robot standing at `C`, a spur 2.5 m off `M` on the quick way, closes
    /// `M` as much: traffic holds the two together. Charging there, it costs
    /// both the time its charge has still to go, past the cap; otherwise the
    /// capped guess its stand gives.
    #[test]
    fn a_robot_charging_beside_the_way_costs_it_the_charge_left() {
        let reading = |charging: bool| {
            let graph = RouteGraph::from_nodes_and_links(
                vec![
                    node("A", 0.0, 0.0),
                    node("M", 10.0, 0.0),
                    node("B", 20.0, 0.0),
                    node("C", 10.0, -2.5),
                ],
                &[
                    link("AM", "A", "M"),
                    link("MB", "M", "B"),
                    link("MC", "M", "C"),
                    link("CM", "C", "M"),
                ],
            );
            let mut core = FleetCore::new(
                Box::new(GreedyScheduler::new()),
                Box::new(AstarRouter::new(graph.clone())),
                Box::new(BasicTrafficManager::new()),
            )
            .with_world(graph, vec![]);
            let robot = Uuid::new_v4();
            let mut at_c = input(robot, 10.0, -2.5, false);
            at_c.battery = 0.3;
            at_c.footprint = Some(crate::node_pairs::Footprint {
                length_m: 2.0,
                width_m: 1.2,
                field_side_margin_m: 0.3,
                field_front_margin_m: 0.5,
            });
            if charging {
                core.charge_assignments.insert(
                    robot,
                    super::super::ChargeAssignment {
                        charger: probe_charger::ChargerId("CHG".to_owned()),
                        stage: super::super::ChargeStage::Charging,
                        nav_task: Uuid::new_v4(),
                        charge_task: Uuid::new_v4(),
                        target_soc: 0.9,
                        dock_node: Some("C".to_owned()),
                        dock_xy: (10.0, -2.5),
                        step: None,
                        releasing_since_ms: None,
                        docked_at: None,
                        charging_from: None,
                        for_work: false,
                        rise_from: None,
                        jump_from: None,
                        jumped: false,
                        trip: super::super::TripWatch::default(),
                    },
                );
                // 0.1 % a second: 0.6 to go takes ten minutes.
                core.charge_rates.insert(robot, 0.000_001);
            }
            let inputs = [at_c];
            core.refresh_node_pairs(&inputs);
            core.read_spots(&inputs);
            let world = core.world.as_ref().expect("a world");
            core.read_the_way(world, &inputs, 0).ms.nodes
        };
        assert_eq!(
            reading(true),
            [("C".to_owned(), 600_000), ("M".to_owned(), 600_000)]
        );
        assert_eq!(
            reading(false),
            [("C".to_owned(), 5_000), ("M".to_owned(), 5_000)]
        );
    }

    /// A robot that charges and does not say how full it is has not finished: how long it
    /// still takes is not known.
    #[test]
    fn a_charging_robot_of_unknown_charge_has_no_time_left_told() {
        let robot = Uuid::new_v4();
        let mut core = super::super::tests::charging_core(robot);
        core.charge_rates.insert(robot, 0.000_001);
        assert!(core.charge_left_ms(robot, 0.3, 0).is_some_and(|ms| ms > 0));
        assert_eq!(core.charge_left_ms(robot, f64::NAN, 0), None);
    }

    /// A robot on the link `A` (0, 0) → `B` (10, 0), facing along it, turns at
    /// `B` onto its route: up to `C` (10, 8) and on to `G` (20, 9) is a little
    /// shorter, but turns at `B`, where right to `D` (20, 0) and up goes
    /// straight on. Its route is the one that goes straight on.
    #[test]
    fn a_robot_on_a_link_is_routed_by_the_turn_at_the_node_ahead() {
        let nodes = vec![
            node("A", 0.0, 0.0),
            node("B", 10.0, 0.0),
            node("C", 10.0, 8.0),
            node("D", 20.0, 0.0),
            node("G", 20.0, 9.0),
        ];
        let links = [
            link("AB", "A", "B"),
            link("BC", "B", "C"),
            link("CG", "C", "G"),
            link("BD", "B", "D"),
            link("DG", "D", "G"),
        ];
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, vec![]);
        core.set_drive_times(GradeTimes {
            by_time: true,
            ..GradeTimes::default()
        });
        let (mission, _) = nav_mission_to("G");
        core.submit_mission(mission).unwrap();

        let decision = core.begin_tick(&[input(Uuid::new_v4(), 5.0, 0.0, true)]);
        assert_eq!(decision.dispatches.len(), 1, "{decision:?}");
        assert_eq!(
            decision.dispatches[0].spec.parameters["route"],
            serde_json::json!(["B", "D", "G"])
        );
    }

    /// A robot standing at `A` on a task routed `A` -> `M` -> `B`, reporting
    /// that task.
    fn bound_on_a_m_b(core: &mut FleetCore, robot: Uuid) -> RobotInput {
        let task = Uuid::new_v4();
        let route = ["A", "M", "B"].map(str::to_owned).to_vec();
        core.take_route(robot, task, route, (0.0, 0.0));
        RobotInput {
            reported_executing: Some(task),
            ..input(robot, 0.0, 0.0, false)
        }
    }

    /// A robot still reporting another task than its route's is bound for the
    /// whole route: the index it gives points into that other task's route.
    #[test]
    fn a_robot_reporting_another_task_is_bound_for_its_whole_route() {
        let mut core = core_with_a_way_round();
        let mut bound = bound_on_a_m_b(&mut core, Uuid::new_v4());
        bound.reported_executing = Some(Uuid::new_v4());
        bound.route_next = Some(2);
        bound.drive.speed = 1.0;
        let world = core.world.as_ref().expect("a world");
        let reading = core.read_the_way(world, std::slice::from_ref(&bound), 0);
        let nodes: Vec<&str> = reading.ms.nodes.iter().map(|(n, _)| n.as_str()).collect();
        assert!(nodes.contains(&"M"), "{nodes:?}");
    }

    /// A robot on its route that does not say how far along it is, standing
    /// at a node of it, is bound for the nodes after that one: not for the
    /// node it stands on, which it already adds to as standing, nor for those
    /// behind it.
    #[test]
    fn a_robot_that_does_not_say_how_far_it_is_is_bound_from_where_it_stands() {
        let at_m = |core: &mut FleetCore, robot: Uuid| {
            core.spots.insert(
                robot,
                crate::fleet_core::Spot {
                    position: (10.0, 0.0),
                    node: Some("M".to_owned()),
                    by: None,
                },
            );
            RobotInput {
                position: (10.0, 0.0),
                ..input(robot, 10.0, 0.0, false)
            }
        };
        let robot = Uuid::new_v4();
        let mut core = core_with_a_way_round();
        let mut routed = bound_on_a_m_b(&mut core, robot);
        routed.position = at_m(&mut core, robot).position;
        let world = core.world.as_ref().expect("a world");
        let reading = core.read_the_way(world, std::slice::from_ref(&routed), 0);
        let bound: Vec<&str> = reading.ms.nodes.iter().map(|(n, _)| n.as_str()).collect();
        assert!(!bound.contains(&"A"), "{bound:?}");
        assert!(bound.contains(&"B"), "{bound:?}");

        let mut alone = core_with_a_way_round();
        let standing = at_m(&mut alone, robot);
        let world = alone.world.as_ref().expect("a world");
        let at = |nodes: &[(String, u32)]| nodes.iter().find(|(n, _)| n == "M").map(|(_, ms)| *ms);
        assert_eq!(
            at(&reading.ms.nodes),
            at(&alone
                .read_the_way(world, std::slice::from_ref(&standing), 0)
                .ms
                .nodes),
            "M counted once, as standing"
        );

        // Moving through M, it adds nothing standing there: M is a node it is
        // bound for like the rest.
        let mut moving = routed.clone();
        moving.drive.speed = 1.0;
        let world = core.world.as_ref().expect("a world");
        let reading = core.read_the_way(world, std::slice::from_ref(&moving), 0);
        let bound: Vec<&str> = reading.ms.nodes.iter().map(|(n, _)| n.as_str()).collect();
        assert!(!bound.contains(&"A"), "{bound:?}");
        assert!(bound.contains(&"M"), "{bound:?}");
        assert!(bound.contains(&"B"), "{bound:?}");
    }

    /// A robot that stands still and no longer knows where it is is in the way
    /// where it stands as any other is.
    #[test]
    fn a_reading_counts_a_robot_no_longer_localized() {
        let mut core = core_with_a_way_round();
        let robot = input(Uuid::new_v4(), 10.0, 0.0, false);
        let lost = RobotInput {
            position: (0.0, 0.0),
            localized: false,
            last_place: robot.place(),
            ..robot.clone()
        };
        let mut read = |robot: &RobotInput| {
            core.read_spots(std::slice::from_ref(robot));
            let world = core.world.as_ref().expect("a world");
            core.read_the_way(world, std::slice::from_ref(robot), 0)
                .ms
                .nodes
        };
        let nodes = read(&robot);
        assert!(!nodes.is_empty());
        assert_eq!(read(&lost), nodes);
    }

    /// Each robot adds to the nodes its route has yet to pass, and no place
    /// adds more than the cap.
    #[test]
    fn a_reading_adds_up_the_robots_bound_for_a_place() {
        let mut core = core_with_a_way_round();
        let mut bound: Vec<RobotInput> = (0..3)
            .map(|_| {
                let mut robot = bound_on_a_m_b(&mut core, Uuid::new_v4());
                robot.route_next = Some(1);
                robot.drive.speed = 1.0;
                robot
            })
            .collect();
        let world = core.world.as_ref().expect("a world");
        let reading = core.read_the_way(world, &bound, 0);
        assert_eq!(
            reading.ms.nodes,
            [("B".to_owned(), 1_500), ("M".to_owned(), 1_500)],
            "three robots bound for each"
        );

        core.set_busy_weights(BusyWeights {
            cap_ms: 1_000,
            ..BusyWeights::default()
        });
        bound[0].drive.speed = 0.0;
        let world = core.world.as_ref().expect("a world");
        let reading = core.read_the_way(world, &bound, 0);
        assert!(
            reading.ms.nodes.iter().all(|(_, ms)| *ms <= 1_000),
            "{:?}",
            reading.ms.nodes
        );
    }

    /// A robot yet to set off from its route's first node adds to that node
    /// once, as the robot standing there, and not again as bound for it.
    #[test]
    fn a_robot_yet_to_set_off_is_not_also_bound_for_the_node_it_stands_on() {
        let mut core = core_with_a_way_round();
        let mut setting_off = bound_on_a_m_b(&mut core, Uuid::new_v4());
        setting_off.route_next = Some(0);
        core.spots.insert(
            setting_off.robot_id,
            crate::fleet_core::Spot {
                position: (0.0, 0.0),
                node: Some("A".to_owned()),
                by: None,
            },
        );
        let world = core.world.as_ref().expect("a world");
        let reading = core.read_the_way(world, std::slice::from_ref(&setting_off), 0);
        assert_eq!(
            reading.ms.nodes,
            [
                ("A".to_owned(), 5_000),
                ("B".to_owned(), 500),
                ("M".to_owned(), 500)
            ]
        );
    }

    /// A robot driving a link adds a little to it for one that follows and
    /// much to the link back the other way; each robot holding or waiting for
    /// a zone adds a turn to the links into it.
    #[test]
    fn a_reading_weighs_a_driven_link_and_the_way_into_a_zone_waited_for() {
        let nodes = vec![
            node("A", 0.0, 0.0),
            node("M", 10.0, 0.0),
            node("B", 20.0, 0.0),
        ];
        let links = [
            link("AM", "A", "M"),
            link("MA", "M", "A"),
            link("MB", "M", "B"),
        ];
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let around_m = super::super::tests::square_zone("Z", 8.0, 12.0);
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, vec![around_m]);

        let mut driving = input(Uuid::new_v4(), 5.0, 0.0, false);
        driving.drive.speed = 1.0;
        core.robot_places.insert(
            driving.robot_id,
            crate::drive_shadow::RobotPlaces {
                body: vec![crate::drive_shadow::Place {
                    link: ("A".to_owned(), "M".to_owned()),
                    from_m: 5.0,
                    to_m: 5.0,
                }],
                ..Default::default()
            },
        );
        let world = core.world.as_ref().expect("a world");
        let reading = core.read_the_way(world, std::slice::from_ref(&driving), 0);
        assert_eq!(
            reading.ms.links,
            [("AM".to_owned(), 1_000), ("MA".to_owned(), 20_000)]
        );

        driving.drive.speed = 0.0;
        let reading = core.read_the_way(world, std::slice::from_ref(&driving), 0);
        assert_eq!(
            reading.ms.links,
            [("AM".to_owned(), 5_000), ("MA".to_owned(), 20_000)],
            "a robot standing on a two-way lane blocks the way back as well"
        );

        let (waiting, holding) = (Uuid::new_v4(), Uuid::new_v4());
        core.traffic_waits.insert(
            waiting,
            vec![super::super::ZoneWait {
                zone: "Z".to_owned(),
                standing: vec![holding],
                granted: Vec::new(),
            }],
        );
        let world = core.world.as_ref().expect("a world");
        let reading = core.read_the_way(world, &[], 0);
        assert_eq!(
            reading.ms.links,
            [("AM".to_owned(), 16_000)],
            "two turns before a robot let in by the one link into the zone"
        );
    }

    /// One reading stands until it is `every_ms` old, and a world whose routes
    /// are costed by metres is not read at all.
    #[test]
    fn the_way_is_read_again_only_once_the_reading_is_old() {
        let standing = input(Uuid::new_v4(), 10.0, 0.0, false);
        let mut core = core_with_a_way_round();
        core.begin_tick(std::slice::from_ref(&standing));
        let first = Arc::clone(&core.world.as_ref().expect("a world").costing.busy);
        assert_eq!(first.ms.nodes.len(), 1);

        core.clock.advance(1_000).unwrap();
        core.begin_tick(&[]);
        let held = &core.world.as_ref().expect("a world").costing.busy;
        assert!(Arc::ptr_eq(&first, held), "a second old");

        core.clock.advance(2_000).unwrap();
        core.begin_tick(&[]);
        let read = &core.world.as_ref().expect("a world").costing.busy;
        assert!(read.ms.nodes.is_empty(), "read again with nobody there");

        let mut by_metres = core_with_a_way_round();
        by_metres.set_drive_times(GradeTimes {
            by_time: false,
            ..GradeTimes::default()
        });
        by_metres.begin_tick(&[standing]);
        assert!(busy_ms(&by_metres).nodes.is_empty());
    }
}
