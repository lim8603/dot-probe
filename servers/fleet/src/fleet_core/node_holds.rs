//! Node holds: the nodes and lanes a robot holds and asks for, and how far its
//! release may reach along its route.

use super::{
    Arc, BTreeMap, BTreeSet, Cow, DoorSpan, HashMap, HashSet, Held, Lanes, LinkKey, LinkShape,
    NodeHolds, Place, ReleaseStep, RobotInput, RouteGraph, RouteNode, RouteProgress, RouteRelease,
    RouteSent, Shadows, Spot, TaskSpec, TrafficTurn, UNLIMITED_LINK_SPEED_MPS, Uuid, WaitKind,
    WaitedFor, WorldContext, ZONE_BOX_SLACK_M, Zone, ZoneBox, ZoneOccupancy, distance, door_spans,
    keep_out_of_doors, node_constraint, robot_outline, standing_on, stopping_way,
};
/// How close two zone entries along a robot's way are taken as one crossing,
/// in metres: edges drawn to meet, apart only by rounding.
const SAME_ENTRY_M: f64 = 1e-6;

/// The zones of `entries` (see [`WorldContext::route_entries`]) a robot stands on
/// a route node from `from` up to short of `to` to stay out of, each once.
fn zones_between(entries: &[(usize, Vec<String>)], from: usize, to: usize) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for zone in entries
        .iter()
        .filter(|(stop, _)| (from..to).contains(stop))
        .flat_map(|(_, zones)| zones)
    {
        if !all.contains(zone) {
            all.push(zone.clone());
        }
    }
    all
}

impl WorldContext {
    /// The zones a robot at `(x, y)`, standing in `current`, would enter next
    /// driving the rest of `route`; empty if it enters none. Usually one: more
    /// only where zone edges meet at the point it crosses, so it enters them
    /// together.
    ///
    /// The way is walked as the robot drives it, each link along its shape (a
    /// curve where it is one, ADR-096 D6), and a zone counts where that line
    /// first meets it. A robot drives to the route's first node first, straight
    /// from wherever it stands, then link after link; once past it, from where
    /// it stands along the rest of its link. Which of the two it is doing only
    /// the robot knows (`progress`). Where it does not say and has not been
    /// seen past the first node, the zones of both ways are asked for: asking
    /// for one too many holds it back, missing the one ahead lets it on.
    ///
    /// Judged from its position alone, the link a robot is on is the one whose
    /// line passes nearest it, not the one leaving its nearest node: a curve can
    /// bend back behind the heading it leaves its node with, and its robot then
    /// stands nearer that node and behind it while far along the link. A zone a
    /// link runs through stands in the way though neither end of the link is in
    /// it. Every zone the robot already stands in is left out: one of them is not
    /// ahead, and asking for it would hide the zone that is.
    pub(super) fn next_hop_zones(
        &self,
        route: &[String],
        x: f64,
        y: f64,
        current: &[&str],
        progress: RouteProgress,
    ) -> Vec<String> {
        let nodes: Vec<&RouteNode> = route
            .iter()
            .filter_map(|id| self.drawn().get_node(id))
            .collect();
        let point = |n: &RouteNode| [n.position.x, n.position.y];
        let here = [x, y];
        // A pair of route nodes the graph holds no link for is driven straight.
        let leg = |i: usize| {
            let (from, to) = (nodes.get(i)?, nodes.get(i + 1)?);
            Some(self.drawn().shape(&from.id, &to.id).map_or_else(
                || {
                    Cow::Owned(LinkShape {
                        points: vec![point(from), point(to)],
                        length: distance(&point(from), &point(to)),
                    })
                },
                Cow::Borrowed,
            ))
        };
        let legs = nodes.len().saturating_sub(1);
        let links_from = |first: usize, way: &mut Vec<[f64; 2]>| {
            for i in first..legs {
                if let Some(shape) = leg(i) {
                    way.extend(shape.points.iter().skip(1));
                }
            }
        };
        let approach = || {
            let mut way = vec![here];
            way.extend(nodes.first().copied().map(point));
            links_from(0, &mut way);
            way
        };
        let along = |i: usize| {
            let mut way = vec![here];
            if let Some(shape) = leg(i) {
                way.extend(shape.ahead_of(x, y).into_iter().skip(1));
            }
            links_from(i + 1, &mut way);
            way
        };
        // Where two lines pass as near, the earlier: a robot on a node ends one
        // link and starts the next. None for a route of one node.
        let nearest = || {
            (0..legs)
                .filter_map(|i| Some((i, leg(i)?.distance_to(x, y))))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| i)
        };
        let by_position = || nearest().map_or_else(&approach, &along);

        // An index counts only where every route node is known to the graph.
        let ways = match progress {
            RouteProgress::Next(0) if nodes.len() == route.len() => vec![approach()],
            RouteProgress::Next(k) if nodes.len() == route.len() => {
                if k < nodes.len() {
                    vec![along(k - 1)]
                } else {
                    Vec::new()
                }
            }
            RouteProgress::Unsaid { approaching: true } => {
                let mut ways = vec![approach()];
                ways.extend(nearest().map(&along));
                ways
            }
            RouteProgress::Next(_) | RouteProgress::Unsaid { approaching: false } => {
                vec![by_position()]
            }
        };
        let mut ahead: Vec<String> = Vec::new();
        for way in &ways {
            for zone in self.first_entered(way, current) {
                if !ahead.contains(&zone) {
                    ahead.push(zone);
                }
            }
        }
        ahead
    }

    /// The zones `way` enters first, leaving out those in `current`: usually
    /// one, more where zone edges meet at the point it crosses.
    ///
    /// The way is read piece by piece, each zone's entry measured as
    /// [`Polygon::entry_along_path`](probe_world::Polygon::entry_along_path)
    /// measures it, and no further than the piece that starts past the first
    /// entry by more than [`SAME_ENTRY_M`]: a zone first entered there or
    /// later is not among the first. A route runs on for a hundred links and
    /// more past the zone it enters first, and each robot on one is read each
    /// tick.
    fn first_entered(&self, way: &[[f64; 2]], current: &[&str]) -> Vec<String> {
        let zones: Vec<(&Zone, &ZoneBox)> = self
            .traffic_zones_boxed()
            .filter(|(z, _)| !current.contains(&z.id.as_str()))
            .collect();
        let mut entries: Vec<Option<f64>> = vec![None; zones.len()];
        if way.len() < 2 {
            for (entry, (zone, _)) in entries.iter_mut().zip(&zones) {
                *entry = zone.polygon.entry_along_path(way);
            }
        }
        let mut first: Option<f64> = None;
        let mut before = 0.0;
        for w in way.windows(2) {
            if first.is_some_and(|first| before - first > SAME_ENTRY_M) {
                break;
            }
            let length = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
            for (entry, (zone, around)) in entries.iter_mut().zip(&zones) {
                if entry.is_none()
                    && around.meets(w)
                    && let Some(t) = zone.polygon.entry_along(w[0], w[1])
                {
                    let m = t.mul_add(length, before);
                    *entry = Some(m);
                    first = Some(first.map_or(m, |first: f64| first.min(m)));
                }
            }
            before += length;
        }
        let Some(first) = entries.iter().flatten().copied().min_by(f64::total_cmp) else {
            return Vec::new();
        };
        entries
            .iter()
            .zip(&zones)
            .filter(|(m, _)| m.is_some_and(|m| m - first <= SAME_ENTRY_M))
            .map(|(_, (zone, _))| zone.id.clone())
            .collect()
    }

    /// The zones `route` enters ahead of a robot at `(x, y)` that drives to the
    /// route node at index `next` (0 = it heads for the first, straight from
    /// where it stands), each with the route node it stands on to stay out of
    /// them: the start of the link on which the route first meets them. Zones
    /// in `current` are left out and each zone is listed once, where the route
    /// first enters it; zones first met on one link go together. A zone met on
    /// the way to `next` is listed at `next - 1` (0 on the way to the first
    /// node): the robot is past that node already and cannot stop short of it.
    ///
    /// Zones whose node to stand on lies inside the zones listed before them go
    /// with those: with no node outside both to wait on, a robot let into the
    /// first would wait inside it for the next, and two robots crossing such a
    /// pair from either side would each hold the zone the other waits for. See
    /// ADR-103.
    ///
    /// Empty where a route node is unknown to the graph: no link of such a
    /// route can be laid out.
    ///
    /// The route is read no further than the first zones listed at a node at
    /// or past index `stop_by`. Every listing at a node short of it is the one
    /// the whole route gives, as zones are only ever added to the last one
    /// listed; the listing at or past it may lack zones the rest of the route
    /// would add to it. A caller that reads only the zones listed short of a
    /// node passes that node; a route runs on for a hundred links and more
    /// past it, and each robot on one is read each tick.
    pub(super) fn route_entries(
        &self,
        route: &[String],
        x: f64,
        y: f64,
        current: &[&str],
        next: usize,
        stop_by: usize,
    ) -> Vec<(usize, Vec<String>)> {
        if !self.knows(route) {
            return Vec::new();
        }
        self.known_route_entries(route, x, y, current, next, stop_by)
    }

    /// The zones a robot at `(x, y)` enters on its way to the node it first
    /// drives to on `route`, the one at index `first`: straight to the route's
    /// first node, or along the rest of the link it joins to its second. Those in
    /// `current` are left out. Nothing holds a robot short of that node once it is
    /// sent, so these zones are its own from then on.
    pub(super) fn zones_on_way_in(
        &self,
        route: &[String],
        first: usize,
        (x, y): (f64, f64),
        current: &[&str],
    ) -> Vec<String> {
        let way_in = route.get(..=first).unwrap_or(route);
        self.route_entries(way_in, x, y, current, first, first)
            .into_iter()
            .flat_map(|(_, zones)| zones)
            .collect()
    }

    /// Whether the network holds every node of `route`, switched on or not.
    pub(super) fn knows(&self, route: &[String]) -> bool {
        route.iter().all(|id| self.drawn().get_node(id).is_some())
    }

    /// [`Self::route_entries`] of a route the graph holds every node of
    /// ([`Self::knows`]), which the caller has seen to: only the nodes of the
    /// links the walk reaches are looked up, where a route runs on for a
    /// hundred nodes and more and each robot on one is read each tick.
    fn known_route_entries(
        &self,
        route: &[String],
        x: f64,
        y: f64,
        current: &[&str],
        next: usize,
        stop_by: usize,
    ) -> Vec<(usize, Vec<String>)> {
        // A link starts at the node the link before it ended at, looked up once.
        let last = std::cell::Cell::new(None::<(usize, &RouteNode)>);
        let node = |i: usize| {
            if let Some((at, node)) = last.get()
                && at == i
            {
                return Some(node);
            }
            let node = self.drawn().get_node(route.get(i)?)?;
            last.set(Some((i, node)));
            Some(node)
        };
        let point = |n: &RouteNode| [n.position.x, n.position.y];
        let leg = |i: usize| -> Option<Cow<'_, LinkShape>> {
            let (from, to) = (node(i)?, node(i + 1)?);
            Some(self.drawn().shape(&from.id, &to.id).map_or_else(
                || {
                    Cow::Owned(LinkShape {
                        points: vec![point(from), point(to)],
                        length: distance(&point(from), &point(to)),
                    })
                },
                Cow::Borrowed,
            ))
        };
        let here = [x, y];
        let first: Option<(usize, Cow<'_, [[f64; 2]]>)> = if next == 0 {
            node(0).map(|first| (0, Cow::Owned(vec![here, point(first)])))
        } else {
            leg(next - 1).map(|shape| {
                let mut way = vec![here];
                way.extend(shape.ahead_of(x, y).into_iter().skip(1));
                (next - 1, Cow::Owned(way))
            })
        };
        // Each link is laid out only once the walk reaches it.
        let rest = (next..route.len().saturating_sub(1)).filter_map(|i| {
            leg(i).map(|shape| {
                let points = match shape {
                    Cow::Borrowed(shape) => Cow::Borrowed(shape.points.as_slice()),
                    Cow::Owned(shape) => Cow::Owned(shape.points),
                };
                (i, points)
            })
        });
        let mut seen: Vec<&str> = current.to_vec();
        let mut entries: Vec<(usize, Vec<String>)> = Vec::new();
        for (stop, way) in first.into_iter().chain(rest) {
            let met: Vec<&Zone> = self
                .zones_meeting(&way)
                .into_iter()
                .filter(|z| !seen.contains(&z.id.as_str()))
                .filter(|z| z.polygon.entry_along_path(&way).is_some())
                .collect();
            if met.is_empty() {
                continue;
            }
            // The node is the start of the link just laid out.
            let Some(at) = node(stop).map(point) else {
                continue;
            };
            seen.extend(met.iter().map(|z| z.id.as_str()));
            let met = met.iter().map(|z| z.id.clone());
            match entries.last_mut() {
                Some((_, before)) if self.any_contains(before, at) => before.extend(met),
                _ => {
                    entries.push((stop, met.collect()));
                    if stop >= stop_by {
                        break;
                    }
                }
            }
        }
        entries
    }

    /// Whether any of the zones `ids` contains `point`.
    pub(super) fn any_contains(&self, ids: &[String], point: [f64; 2]) -> bool {
        self.traffic_zones()
            .filter(|z| ids.contains(&z.id))
            .any(|z| z.polygon.contains_point(point[0], point[1]))
    }

    /// Whether a robot driving `route` is clear of the zones `ids` at the
    /// route node at index `i`: the node lies outside them and the link on from
    /// it does not enter them. A node on a zone's edge can read as outside, so
    /// the node where a route first touches a zone is no way out of it.
    pub(super) fn clear_of(&self, route: &[String], i: usize, ids: &[String]) -> bool {
        let Some(node) = self.drawn().get_node(&route[i]) else {
            return false;
        };
        if self.any_contains(ids, [node.position.x, node.position.y]) {
            return false;
        }
        let Some(to) = route.get(i + 1).and_then(|id| self.drawn().get_node(id)) else {
            return true;
        };
        let straight = [
            [node.position.x, node.position.y],
            [to.position.x, to.position.y],
        ];
        let way: &[[f64; 2]] = self
            .drawn()
            .shape(&node.id, &to.id)
            .map_or(&straight, |shape| &shape.points);
        !self
            .traffic_zones()
            .filter(|z| ids.contains(&z.id))
            .any(|z| z.polygon.entry_along_path(way).is_some())
    }

    /// The last route index a robot driving to `next` is let drive to where no
    /// zone stops it: `nodes` nodes from `next` on ([`SitePolicy::release_nodes`]), or further
    /// while the way from `next` is shorter than the robot needs to stop from
    /// the top speed of the links it drives, a release arriving late. See
    /// ADR-103.
    ///
    /// Policy TP-02.
    pub(super) fn release_window(&self, route: &[String], next: usize, nodes: usize) -> usize {
        let last = route.len().saturating_sub(1);
        let by_nodes = (next + nodes.max(1) - 1).min(last);
        let (mut covered, mut need) = (0.0_f64, 0.0_f64);
        let mut reach = next.min(last);
        while reach < last && covered < need.max(f64::MIN_POSITIVE) {
            let (from, to) = (&route[reach], &route[reach + 1]);
            need = need.max(stopping_way(self.link_speed(from, to)));
            covered += self.hop_m(from, to);
            reach += 1;
        }
        by_nodes.max(reach)
    }

    /// `end` pulled back to where a robot let drive `route` that far may stand:
    /// never inside a door pass, and never on a node robots only pass, which
    /// the interference table counts no robot standing on (ADR-105). The
    /// route's last node is left as it is, and nothing goes below `floor`.
    pub(super) fn release_end(
        &self,
        route: &[String],
        end: usize,
        floor: usize,
        doors: &[(usize, usize)],
    ) -> usize {
        let last = route.len().saturating_sub(1);
        let mut end = end;
        loop {
            let mut back = keep_out_of_doors(end, doors);
            while back > floor
                && back < last
                && self
                    .drawn()
                    .get_node(&route[back])
                    .is_some_and(|n| n.has_constraint(node_constraint::NO_STOP))
            {
                back -= 1;
            }
            if back == end {
                return end.max(floor);
            }
            end = back;
        }
    }

    /// The way ahead of `input`'s robot, at `at`, this tick, as it drives `route` by
    /// `release`: the zones the release already reaches into, which are the
    /// robot's (a release is never taken back, so no other robot may be let in), the window it may
    /// have where nothing stops it, and the zones ahead in that window it asks
    /// for next, with every zone its way out of them enters. `known`: whether the
    /// graph holds every node of the route ([`Self::knows`]); a route it does not
    /// enters no zone.
    ///
    /// Robots only pass some nodes (see [`Self::release_end`]) and robots on
    /// their chargers keep others clear (see [`NodeHolds::take_charging`]). Where
    /// the window holds none the robot may stand on, it reaches on to the first
    /// past it that it may, clear of every zone on the way there, and all of
    /// those are asked for as one: a row of such nodes longer than the window
    /// would otherwise pull every release back to where it stands, for as long
    /// as the row lasts. See ADR-103.
    #[expect(clippy::too_many_arguments, reason = "one robot's step reads them all")]
    pub(super) fn release_step(
        &self,
        input: &RobotInput,
        at: (f64, f64),
        route: &[String],
        known: bool,
        release: &RouteRelease,
        progress: RouteProgress,
        current: &[&str],
        holds: &NodeHolds,
        nodes: usize,
    ) -> ReleaseStep {
        let (x, y) = at;
        let next = match progress {
            RouteProgress::Next(next) => next,
            RouteProgress::Unsaid { .. } => release.floor,
        };
        let last = route.len().saturating_sub(1);
        let until = release.until;
        // On its way to the route's first node, which every release reaches.
        let way_in = if next == 0 {
            self.zones_on_way_in(route, 0, at, current)
        } else {
            Vec::new()
        };
        let its_own: Vec<&str> = current
            .iter()
            .copied()
            .chain(way_in.iter().map(String::as_str))
            .collect();
        let read = |stop_by: usize| {
            if known {
                self.known_route_entries(route, x, y, &its_own, next, stop_by)
            } else {
                Vec::new()
            }
        };
        let stands = |i: &usize| {
            self.release_end(route, *i, 0, &release.doors) == *i
                && holds.keepers_of(&route[*i], input.robot_id).is_empty()
        };
        let mut window = self.release_window(route, next, nodes).max(until);
        let mut entries = read(window);
        let mut row = false;
        if window > until && !(until + 1..=window).any(|i| stands(&i)) {
            let mut past = (window + 1..=last).find(stands);
            while let Some(end) = past {
                let to_end = read(end);
                let zones = zones_between(&to_end, until, end);
                if end == last || zones.is_empty() || self.clear_of(route, end, &zones) {
                    (window, entries, row) = (end, to_end, true);
                    break;
                }
                past = (end + 1..=last).find(stands);
            }
        }
        let held = entries
            .iter()
            .filter(|(stop, _)| *stop < until)
            .flat_map(|(_, zones)| zones.iter().cloned())
            .chain(way_in.iter().cloned())
            .collect();
        let mut first = entries
            .iter()
            .find(|(stop, _)| (until..window).contains(stop))
            .cloned();
        let (mut exit, mut beyond) = (0, None);
        if let Some((stop, zones)) = &mut first {
            if row {
                *zones = zones_between(&entries, until, window);
                exit = window;
            } else {
                let clear = |from: usize, zones: &[String]| {
                    (from..=last)
                        .find(|&i| self.clear_of(route, i, zones))
                        .unwrap_or(last)
                };
                exit = clear(*stop + 1, zones);
                // Let in, the robot is let drive as far as the way out: a zone
                // that way enters is asked for with the first, or it would be
                // driven into unasked.
                loop {
                    if exit > window {
                        entries = read(exit);
                    }
                    let mut all = zones_between(&entries, *stop, exit);
                    all.retain(|zone| !zones.contains(zone));
                    if all.is_empty() {
                        break;
                    }
                    zones.extend(all);
                    exit = clear(exit, zones);
                }
                beyond = entries
                    .iter()
                    .map(|(stop, _)| *stop)
                    .find(|stop| (exit..window).contains(stop));
            }
        }
        ReleaseStep {
            robot: input.robot_id,
            stays: input.placing.unsure.is_some(),
            held,
            window,
            row,
            first,
            exit,
            beyond,
        }
    }

    /// What a drive to `input`'s robot, at `from`, lets it drive of `route` at first:
    /// as far as no zone stops it, traffic not having judged the zones ahead yet, short
    /// of the nodes other robots hold and of the links it would pass too close to
    /// them on (see [`Shadows::first_held`]), and only where it may stand (see
    /// [`Self::release_end`]). No further than the route's first node while nothing tells
    /// what it would meet (see [`FleetCore::shadow_judges`]). See ADR-103.
    #[expect(
        clippy::too_many_arguments,
        reason = "one robot's first release reads them all"
    )]
    pub(super) fn first_release(
        &self,
        input: &RobotInput,
        from: (f64, f64),
        spec: &TaskSpec,
        route: &[String],
        holds: &NodeHolds,
        shadows: Shadows<'_>,
        nodes: usize,
    ) -> RouteRelease {
        let floor = usize::from(spec.starts_on_link);
        let doors = door_spans(route, &spec.doors);
        let (x, y) = from;
        let current = self.zones_of(x, y);
        let window = self.release_window(route, floor, nodes);
        let entries = self.route_entries(route, x, y, &current, floor, window);
        let end = entries
            .first()
            .map_or(window, |(stop, _)| (*stop).min(window));
        // Pulled back off a node robots only pass, the end may fall on one kept
        // clear, and the other way round.
        let judged = self.shadow.judges(robot_outline(input).as_ref());
        let mut end = if judged { end } else { floor };
        loop {
            let mut short = holds.short_of_others(route, floor, end, input.robot_id, self);
            if let Some(held) = shadows.first_held(self, input.robot_id, route, (floor, short)) {
                short = held.index - 1;
            }
            end = self.release_end(route, short, floor, &doors);
            if end == short {
                break;
            }
        }
        RouteRelease {
            task: spec.task_id,
            attempt: spec.attempt,
            until: end,
            revision: 0,
            floor,
            doors,
            short_since: None,
            route_hash: RouteSent::of(spec).hash(route),
        }
    }

    /// `under` and every link within `depth` links on from the nodes `starts`,
    /// each once: what a robot standing on `under`, or at `starts`, could
    /// drive within as many nodes.
    pub(super) fn reach(
        &self,
        under: Vec<LinkKey>,
        starts: &[String],
        depth: usize,
    ) -> Vec<LinkKey> {
        let mut links = under;
        let mut frontier: Vec<String> = starts.to_vec();
        let mut seen: BTreeSet<String> = frontier.iter().cloned().collect();
        for _ in 0..depth {
            let mut next = Vec::new();
            for from in &frontier {
                for link in self.drawn().links().iter().filter(|l| l.from == *from) {
                    let key = (link.from.clone(), link.to.clone());
                    if !links.contains(&key) {
                        links.push(key);
                    }
                    if seen.insert(link.to.clone()) {
                        next.push(link.to.clone());
                    }
                }
            }
            frontier = next;
        }
        links
    }

    /// The zones the links `links` lie in or enter, each once, leaving out
    /// those in `current`. A link is read along its shape, or straight where
    /// the graph holds none for it.
    pub(super) fn zones_along(&self, links: &[LinkKey], current: &[&str]) -> Vec<String> {
        let mut zones: Vec<String> = Vec::new();
        for (from, to) in links {
            let (Some(a), Some(b)) = (self.drawn().get_node(from), self.drawn().get_node(to))
            else {
                continue;
            };
            let straight = [[a.position.x, a.position.y], [b.position.x, b.position.y]];
            let way: &[[f64; 2]] = self
                .drawn()
                .shape(from, to)
                .map_or(&straight, |shape| &shape.points);
            for zone in self.zones_meeting(way) {
                if !current.contains(&zone.id.as_str())
                    && !zones.contains(&zone.id)
                    && zone.polygon.entry_along_path(way).is_some()
                {
                    zones.push(zone.id.clone());
                }
            }
        }
        zones
    }

    /// The top speed (m/s) of the link from `from` to `to`; links with none,
    /// and pairs the graph has no link for, are taken at
    /// [`UNLIMITED_LINK_SPEED_MPS`].
    pub(super) fn link_speed(&self, from: &str, to: &str) -> f64 {
        self.link_speeds
            .get(from)
            .and_then(|by_to| by_to.get(to))
            .copied()
            .unwrap_or(UNLIMITED_LINK_SPEED_MPS)
    }

    /// Whether the graph in force still has a link from `from` to `to`: one
    /// switched off, or with an end node switched off, is gone from it.
    pub(super) fn drives(&self, from: &str, to: &str) -> bool {
        self.link_speeds
            .get(from)
            .is_some_and(|by_to| by_to.contains_key(to))
    }

    /// The length (m) of the way from `from` to `to`: along the link's shape,
    /// else straight; 0 between nodes the graph does not hold.
    pub(super) fn hop_m(&self, from: &str, to: &str) -> f64 {
        self.drawn().shape(from, to).map_or_else(
            || match (self.drawn().get_node(from), self.drawn().get_node(to)) {
                (Some(a), Some(b)) => {
                    (a.position.x - b.position.x).hypot(a.position.y - b.position.y)
                }
                _ => 0.0,
            },
            |shape| shape.length,
        )
    }
}

impl ZoneBox {
    /// The zone of each of `doors` on `graph`, and the box around each zone
    /// traffic arbitrates: those of `zones` first, then the doors'.
    pub(super) fn door_zones_and_all(
        doors: &[DoorSpan],
        graph: &RouteGraph,
        zones: &[Zone],
    ) -> (Vec<Zone>, Vec<Self>) {
        let door_zones: Vec<Zone> = doors.iter().filter_map(|d| d.zone(graph)).collect();
        let boxes = zones
            .iter()
            .chain(&door_zones)
            .map(|z| Self::around(&z.polygon))
            .collect();
        (door_zones, boxes)
    }

    fn around(polygon: &probe_world::Polygon) -> Self {
        let (mut min, mut max) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for v in &polygon.vertices {
            min = [min[0].min(v[0]), min[1].min(v[1])];
            max = [max[0].max(v[0]), max[1].max(v[1])];
        }
        Self {
            min: [min[0] - ZONE_BOX_SLACK_M, min[1] - ZONE_BOX_SLACK_M],
            max: [max[0] + ZONE_BOX_SLACK_M, max[1] + ZONE_BOX_SLACK_M],
        }
    }

    /// Whether the box around `points` overlaps this one. Where it does not,
    /// no piece of the path through them, nor a lone point, is in the zone.
    pub(super) fn meets(&self, points: &[[f64; 2]]) -> bool {
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in points {
            lo = [lo[0].min(p[0]), lo[1].min(p[1])];
            hi = [hi[0].max(p[0]), hi[1].max(p[1])];
        }
        lo[0] <= self.max[0] && hi[0] >= self.min[0] && lo[1] <= self.max[1] && hi[1] >= self.min[1]
    }
}

impl ReleaseStep {
    /// The zones the robot holds by its release, as traffic reads occupancy.
    pub(super) fn holds(&self) -> impl Iterator<Item = ZoneOccupancy> + '_ {
        self.held.iter().map(|zone_id| ZoneOccupancy {
            zone_id: zone_id.clone(),
            robot_id: self.robot,
        })
    }

    /// Where another robot first holds the way from `until`, the end of the
    /// robot's release, through the first zones ahead to the node it leaves
    /// them by; `None` with no zones ahead. The one judgement of whether the
    /// robot may go into them, both to ask for them and to be let in. See
    /// ADR-103.
    pub(super) fn way_out(
        &self,
        route: &[String],
        until: usize,
        holds: &NodeHolds,
        world: &WorldContext,
    ) -> Option<Held> {
        self.first.as_ref()?;
        holds.first_held(route, until, self.exit, self.robot, world)
    }

    /// The zones ahead the robot asks for this tick: none while its way out of
    /// them is held (`way_out`, see [`Self::way_out`]). Granted, it would hold
    /// them while it could not go in, and so keep out a robot that could: one
    /// behind another at a zone's edge, or one whose way out another robot
    /// stands on or was just let drive to.
    pub(super) fn asks(&self, way_out: Option<&Held>) -> Vec<String> {
        match (&self.first, way_out) {
            (Some((_, zones)), None) => zones.clone(),
            _ => Vec::new(),
        }
    }
}

impl TrafficTurn {
    pub(super) fn robot(&self) -> Uuid {
        match self {
            Self::Release(step) => step.robot,
            Self::Hop(robot, _) | Self::SetOff(robot, _) => *robot,
        }
    }
}

impl NodeHolds {
    /// No holds yet, with the node pairs `world` holds together for the robots
    /// of `inputs`.
    pub(super) fn of(world: &WorldContext, inputs: &[RobotInput]) -> Self {
        Self {
            partners: world.node_pairs.table(),
            link_partners: world.node_pairs.links(),
            outlines: inputs
                .iter()
                .filter_map(|input| {
                    let outline = robot_outline(input)?;
                    Some((input.robot_id, world.node_pairs.index_of(&outline)?))
                })
                .collect(),
            ..Self::default()
        }
    }

    /// `robot` holds `node`, and the nodes that interfere with it against the
    /// robots it would interfere with there.
    pub(super) fn take(&mut self, node: &str, robot: Uuid) {
        let holders = self.nodes.entry(node.to_owned()).or_default();
        if !holders.contains(&robot) {
            holders.push(robot);
        }
        let partners = Arc::clone(&self.partners);
        for partner in partners.get(node).into_iter().flatten() {
            let beside = self.beside.entry(partner.node.clone()).or_default();
            if !beside.iter().any(|(r, from)| *r == robot && from == node) {
                beside.push((robot, node.to_owned()));
            }
        }
    }

    /// Lets go what the robots `gone` hold, but the links they have stopped on.
    pub(super) fn without(&mut self, gone: &HashSet<Uuid>) {
        let stays = |robot: &Uuid| !gone.contains(robot);
        for holders in self.nodes.values_mut().chain(self.kept_clear.values_mut()) {
            holders.retain(stays);
        }
        for holders in self.beside.values_mut() {
            holders.retain(|(robot, _)| stays(robot));
        }
        for holders in self.beside_links.values_mut() {
            holders.retain(|(robot, _)| stays(robot));
        }
        for holders in self.lanes.values_mut() {
            holders.retain(|(robot, _)| stays(robot));
        }
    }

    /// Lets go the lanes held both ways, by robots that stand with no way on to read: what
    /// is left holds a lane for a robot that drives it.
    pub(super) fn only_lanes_driven(&mut self) {
        for holders in self.lanes.values_mut() {
            holders.retain(|(_, way)| way.is_some());
        }
    }

    /// The robots other than `robot` that hold `node` against it: on it, or
    /// beside it where the two would interfere.
    pub(super) fn holders_of(&self, node: &str, robot: Uuid) -> Vec<Uuid> {
        let own = self.outlines.get(&robot).copied();
        let mut holders: Vec<Uuid> = self
            .nodes
            .get(node)
            .into_iter()
            .flatten()
            .copied()
            .filter(|r| *r != robot)
            .collect();
        for (other, from) in self.beside.get(node).into_iter().flatten() {
            let interferes = self
                .partners
                .get(from)
                .into_iter()
                .flatten()
                .find(|p| p.node == node)
                .is_some_and(|p| p.between(self.outlines.get(other).copied(), own));
            if *other != robot && interferes && !holders.contains(other) {
                holders.push(*other);
            }
        }
        for (other, link) in self.beside_links.get(node).into_iter().flatten() {
            let interferes = self
                .link_partners
                .get(link)
                .into_iter()
                .flatten()
                .find(|p| p.node == node)
                .is_some_and(|p| p.between(self.outlines.get(other).copied(), own));
            if *other != robot && interferes && !holders.contains(other) {
                holders.push(*other);
            }
        }
        holders
    }

    /// `robot` holds the link `from` → `to`, which it drives, and the nodes off
    /// it its way reaches, against the robots it would interfere with there.
    fn take_link(&mut self, from: &str, to: &str, robot: Uuid) {
        self.take_beside(&(from.to_owned(), to.to_owned()), robot, |_| true);
    }

    /// `robot` holds the nodes off `link` that `reached` says its way reaches.
    fn take_beside(
        &mut self,
        link: &LinkKey,
        robot: Uuid,
        reached: impl Fn(&crate::node_pairs::LinkPartner) -> bool,
    ) {
        let partners = Arc::clone(&self.link_partners);
        let partners = partners.get(link).into_iter().flatten();
        for partner in partners.filter(|partner| reached(partner)) {
            let beside = self.beside_links.entry(partner.node.clone()).or_default();
            if !beside.iter().any(|(r, l)| *r == robot && l == link) {
                beside.push((robot, link.clone()));
            }
        }
    }

    /// Takes for `robot` the nodes off the link of `way` that it reaches on `way`, the rest of
    /// that link it drives to its route's first node: one it has passed is not in its way.
    /// The lane of that link needs no taking, as the robot holds the node it leaves it by.
    pub(super) fn take_way_onto(&mut self, way: &Place, robot: Uuid) {
        let own = self.outlines.get(&robot).copied();
        let along_m = (way.from_m, way.to_m);
        self.take_beside(&way.link, robot, |partner| {
            partner.within(own, None, along_m)
        });
    }

    /// The robots other than `robot` on the nodes off the link `from` → `to`
    /// that its way reaches with its centre within `along_m` of the link (m
    /// from `from`), where the two would interfere: on such a node or let
    /// drive to it, a robot stands in the way of one driving that stretch. One
    /// it has passed no longer does. So does one that has stopped on that stretch of the link.
    pub(super) fn across_link(
        &self,
        from: &str,
        to: &str,
        robot: Uuid,
        along_m: (f64, f64),
    ) -> Vec<Uuid> {
        let own = self.outlines.get(&robot).copied();
        let mut holders = Vec::new();
        let link = (from.to_owned(), to.to_owned());
        for partner in self.link_partners.get(&link).into_iter().flatten() {
            for other in self.nodes.get(&partner.node).into_iter().flatten() {
                if *other != robot
                    && partner.within(own, self.outlines.get(other).copied(), along_m)
                    && !holders.contains(other)
                {
                    holders.push(*other);
                }
            }
        }
        for (other, at) in self.stopped_on.get(&link).into_iter().flatten() {
            let ahead = along_m.0 <= at.to_m && at.from_m <= along_m.1;
            if *other != robot && ahead && !holders.contains(other) {
                holders.push(*other);
            }
        }
        holders
    }

    /// The robots other than `robot` that have stopped on a link that ends at `node`, whether
    /// they hold it or not.
    pub(super) fn stopped_by(&self, node: &str, robot: Uuid) -> impl Iterator<Item = Uuid> {
        let links = self.stopped_on.iter();
        links
            .filter(move |((from, to), _)| from == node || to == node)
            .flat_map(|(_, stopped)| stopped.iter().map(|(other, _)| *other))
            .filter(move |other| *other != robot)
    }

    /// The robots other than `robot` that hold the node at the end of the link of `place`,
    /// or a node off that link the way over `place` reaches (see [`Self::across_link`]).
    pub(super) fn on_link(&self, place: &Place, robot: Uuid) -> Vec<Uuid> {
        let (from, to) = &place.link;
        let mut holders = self.holders_of(to, robot);
        for other in self.across_link(from, to, robot, (place.from_m, place.to_m)) {
            if !holders.contains(&other) {
                holders.push(other);
            }
        }
        holders
    }

    /// `robot` holds `lane` its way (`Some(true)` = the lane's own way), or
    /// both ways with `None`.
    fn take_lane(&mut self, lane: usize, robot: Uuid, way: Option<bool>) {
        let holders = self.lanes.entry(lane).or_default();
        if !holders.contains(&(robot, way)) {
            holders.push((robot, way));
        }
    }

    /// Takes for `robot`, standing at `spot` off every node, both ends of each
    /// link it is on ([`WorldContext::links_under`]) and the lanes of those links
    /// both ways: stopped there or still stopping, it may yet drive to either end.
    pub(super) fn take_links_under(&mut self, spot: &Spot, robot: Uuid, world: &WorldContext) {
        for (from, to) in &world.links_under(spot) {
            self.take(from, robot);
            self.take(to, robot);
            self.take_link(from, to, robot);
            if let Some((lane, _)) = world.lanes.link(from, to) {
                self.take_lane(lane, robot, None);
            }
        }
    }

    /// Takes for `robot`, stopped at `spot` on a link for a person to see to, what its body
    /// keeps others from: the link where it stands, each end of it nearer than `clear_m`, the
    /// nodes beside it there, and the lanes of its links both ways, which it bars. The ends it
    /// stands clear of are free: it sets off for one only once nobody holds it.
    pub(super) fn take_where_it_stopped(
        &mut self,
        spot: &Spot,
        clear_m: f64,
        robot: Uuid,
        world: &WorldContext,
    ) {
        let (x, y) = spot.position;
        let own = self.outlines.get(&robot).copied();
        for link in &world.links_under(spot) {
            let (from, to) = link;
            for end in [from, to] {
                let clear = world
                    .drawn()
                    .get_node(end)
                    .is_some_and(|node| (x - node.position.x).hypot(y - node.position.y) > clear_m);
                if !clear {
                    self.take(end, robot);
                }
            }
            let at = standing_on(world.drawn(), link, x, y).unwrap_or_else(|| Place {
                link: link.clone(),
                from_m: f64::NEG_INFINITY,
                to_m: f64::INFINITY,
            });
            let along_m = (at.from_m, at.to_m);
            self.take_beside(link, robot, |partner| partner.within(own, None, along_m));
            let stopped = self.stopped_on.entry(link.clone()).or_default();
            stopped.push((robot, at));
            if let Some((lane, _)) = world.lanes.link(from, to) {
                self.take_lane(lane, robot, None);
            }
        }
    }

    /// Notes that `robot`, standing at `spot` on a link with no route, holds the lanes of the
    /// links it is on only for standing there.
    pub(super) fn stands_in_lanes_of(&mut self, spot: &Spot, robot: Uuid, world: &WorldContext) {
        self.stood_on.insert(robot, world.links_under(spot));
    }

    /// Reads `robot` as one that gives way (see [`Self::leads_away`]).
    pub(super) fn gives_way(&mut self, robot: Uuid) {
        self.giving_way.insert(robot);
    }

    /// Notes that `robot` waits at the first node of `way`, the rest of its route, let drive no
    /// further: where a lane starts there, it has not come into it.
    pub(super) fn waits_at_start(&mut self, way: &[String], robot: Uuid, lanes: &Lanes) {
        if let [node, next, ..] = way
            && let Some((lane, _)) = lanes.link(node, next)
            && !lanes.inner.contains_key(node)
        {
            self.at_start_of.insert(robot, lane);
        }
    }

    /// Takes the places of the robots that wait, in the order they began to, from `turns`.
    pub(super) fn take_turns_from(&mut self, turns: &HashMap<Uuid, (WaitedFor, u64)>) {
        let places = turns.iter().map(|(robot, (_, place))| (*robot, *place));
        self.turns = places.collect();
    }

    /// Whether `other`, which holds `lane`, only waits at its start and began to wait after
    /// `robot` did. Each time such a robot came back to the lane it would take the node the
    /// lane ends at before the one that has waited for it all along.
    fn comes_after(&self, other: Uuid, lane: usize, robot: Uuid) -> bool {
        let place = |robot| self.turns.get(&robot);
        self.at_start_of.get(&other) == Some(&lane)
            && place(robot).is_some_and(|mine| place(other).is_none_or(|its| mine < its))
    }

    /// Takes for `robot` the links `reach`, the nodes they end at, and their
    /// lanes both ways: what a robot may drive whose way the fleet does not
    /// know (see [`FleetCore::unheld_reach`]), taken whole so that none of it
    /// is given to another. Which way it drives a lane is not known either.
    pub(super) fn take_reach(&mut self, reach: &[LinkKey], robot: Uuid, world: &WorldContext) {
        for (from, to) in reach {
            self.take(to, robot);
            self.take_link(from, to, robot);
            if let Some((lane, _)) = world.lanes.link(from, to) {
                self.take_lane(lane, robot, None);
            }
        }
    }

    /// Takes for `robot` the link it may be on from `from` to `to`, and its lane the way it
    /// drives there. Not `from`: the robot set off past it.
    pub(super) fn take_link_onto(&mut self, from: &str, to: &str, robot: Uuid, lanes: &Lanes) {
        self.take_link(from, to, robot);
        if let Some((lane, way)) = lanes.link(from, to) {
            self.take_lane(lane, robot, Some(way));
        }
    }

    /// Takes for `robot` the nodes of `route` from `from` to `to`, the links
    /// between them, and the lanes their links lead onto.
    pub(super) fn take_route(
        &mut self,
        route: &[String],
        from: usize,
        to: usize,
        robot: Uuid,
        lanes: &Lanes,
    ) {
        let to = to.min(route.len().saturating_sub(1));
        if from < to {
            self.at_start_of.remove(&robot);
        }
        for i in from..=to {
            self.take(&route[i], robot);
            if i < to {
                self.take_link(&route[i], &route[i + 1], robot);
            }
            if let Some((lane, way)) = route
                .get(i + 1)
                .and_then(|next| lanes.link(&route[i], next))
            {
                self.take_lane(lane, robot, Some(way));
            }
        }
    }

    /// Takes for `robot`, standing at `node` with no way on to read or let
    /// drive to it at the end of its route, every lane it is in or at the end
    /// of, both ways: which way it goes next is not known, and it may come back
    /// through any of them.
    ///
    /// Policy TP-04.
    fn take_around(&mut self, node: &str, robot: Uuid, lanes: &Lanes) {
        for lane in lanes.around(node) {
            self.take_lane(lane, robot, None);
        }
    }

    /// Takes for `robot`, to stand at `node` with no way on, what it holds
    /// there (see [`Self::take_around`]). A robot let into a dock comes back
    /// out to its entry node, where its work ends, and stands there with no
    /// way on: it holds the node from then, and through its way back out.
    pub(super) fn take_standing(&mut self, node: &str, robot: Uuid, world: &WorldContext) {
        self.take_around(node, robot, &world.lanes);
        if let Some(entry) = world.dock_entry(node) {
            self.take(entry, robot);
            self.take_around(entry, robot, &world.lanes);
        }
    }

    /// Takes for `robot`, charging at the contact node `node` of a charger's
    /// dock, what it holds there: the lanes at the contact node, and the dock's
    /// entry node kept clear rather than held. A charge lasts many minutes and
    /// a charger's entry node may lie on a way others drive; held, it would
    /// close that way for the whole charge. The fleet takes the entry node
    /// before it ends the charge (see [`FleetCore::may_back_out`]). See
    /// ADR-103.
    ///
    /// Policy TP-14.
    pub(super) fn take_charging(&mut self, node: &str, robot: Uuid, world: &WorldContext) {
        self.take_around(node, robot, &world.lanes);
        if let Some(entry) = world.dock_entry(node) {
            let keepers = self.kept_clear.entry(entry.to_owned()).or_default();
            if !keepers.contains(&robot) {
                keepers.push(robot);
            }
        }
    }

    /// `end` pulled back, never below `floor`, while the route node there is
    /// one another robot keeps clear (see [`Self::take_charging`]).
    fn off_kept_clear(&self, route: &[String], end: usize, robot: Uuid, floor: usize) -> usize {
        let mut end = end;
        while end > floor && !self.keepers_of(&route[end], robot).is_empty() {
            end -= 1;
        }
        end
    }

    /// `end` pulled back to where `robot`, driving `route` by `release`, may
    /// stand: off the nodes beside a lane `short_of` is held the other way (see
    /// [`Self::clear_of_lane`]), off nodes kept clear (see
    /// [`Self::short_of_kept_clear`]), off nodes robots only pass and out of
    /// doors (see [`WorldContext::release_end`]). Pulled back by one of them,
    /// the end may fall where another does not let it stand, so they are asked
    /// until none moves it. A robot pulled back only for a node kept clear waits
    /// for the robots keeping it.
    pub(super) fn where_to_stand(
        &self,
        route: &[String],
        end: usize,
        robot: Uuid,
        release: &RouteRelease,
        world: &WorldContext,
        short_of: &mut Option<Held>,
    ) -> usize {
        let floor = release.until;
        let mut end = end;
        loop {
            let off_lane = short_of
                .as_ref()
                .map_or(end, |held| self.clear_of_lane(route, end, held, floor));
            let (stood, kept) = self.short_of_kept_clear(route, off_lane, robot, floor);
            if short_of.is_none() {
                *short_of = kept;
            }
            end = world.release_end(route, stood, release.floor, &release.doors);
            if end == stood {
                return end;
            }
        }
    }

    /// `end` pulled back off nodes kept clear (see [`Self::off_kept_clear`]),
    /// with what the robot then waits for when it was pulled back: the robots
    /// keeping the node past the new end clear, which the drive-stall alarm
    /// names.
    pub(super) fn short_of_kept_clear(
        &self,
        route: &[String],
        end: usize,
        robot: Uuid,
        floor: usize,
    ) -> (usize, Option<Held>) {
        let kept = self.off_kept_clear(route, end, robot, floor);
        let held = (kept < end).then(|| Held {
            index: kept + 1,
            holders: self.keepers_of(&route[kept + 1], robot),
            kind: WaitKind::Node,
        });
        (kept, held)
    }

    /// The robots other than `robot` that keep `node` clear.
    fn keepers_of(&self, node: &str, robot: Uuid) -> Vec<Uuid> {
        self.kept_clear
            .get(node)
            .into_iter()
            .flatten()
            .copied()
            .filter(|r| *r != robot)
            .collect()
    }

    /// `end` pulled back to short of where `route` past `from`, up to `end`, is
    /// first held by another robot (see [`Self::first_held`]), and off the
    /// nodes beside a lane held the other way there (see
    /// [`Self::clear_of_lane`]), and off a node another robot keeps clear (see
    /// [`Self::off_kept_clear`]). Never below `from`: a robot is not let go less
    /// than it already may drive.
    pub(super) fn short_of_others(
        &self,
        route: &[String],
        from: usize,
        end: usize,
        robot: Uuid,
        world: &WorldContext,
    ) -> usize {
        let end = self
            .first_held(route, from, end, robot, world)
            .map_or(end, |held| {
                self.clear_of_lane(route, held.index - 1, &held, from)
            });
        self.off_kept_clear(route, end, robot, from)
    }

    /// `end` pulled back, never below `floor`, while the route node there
    /// interferes with the node a lane `held` the other way starts at. No
    /// robot holds that node as its own, so stood beside it the robot would
    /// be the one holding the node it waits for, and the robot coming out of
    /// the lane by it would wait for this one as this one waits for it. Held
    /// short of a node another robot holds, it is not: that robot holds it.
    /// See ADR-105.
    fn clear_of_lane(&self, route: &[String], end: usize, held: &Held, floor: usize) -> usize {
        let Some(waited) = route.get(held.index).filter(|_| held.kind.lane()) else {
            return end;
        };
        let mut end = end;
        while end > floor
            && self
                .partners
                .get(&route[end])
                .is_some_and(|partners| partners.iter().any(|p| p.node == *waited))
        {
            end -= 1;
        }
        end
    }

    /// The first route index past `from`, up to `end`, that `robot` may not be
    /// let drive to: a node another robot holds, the end of a link whose way
    /// reaches a node another robot stands on or is let drive to (see
    /// [`Self::across_link`]), the node a lane starts at
    /// that another robot holds the other way, as a robot let stand there with
    /// the lane next holds it, or a node the robot is to stand at with no way
    /// on (the route's last node, or the entry node of the dock the route ends
    /// in) where another robot holds a lane the way toward it. A robot let
    /// drive to such a node holds the lanes there both ways, and the other
    /// robot would wait for its node with its way on through the lane, while
    /// this one's next way may come back through it. A lane starting at `from`
    /// itself stops the robot where it is, unless it gives way and the lane leads it away from
    /// the robot in it (see [`Self::leads_away`]).
    ///
    /// The entry node is judged when the window first reaches it, not once it
    /// reaches the contact node: by then the release is past the entry node,
    /// and a release is never taken back.
    pub(super) fn first_held(
        &self,
        route: &[String],
        from: usize,
        end: usize,
        robot: Uuid,
        world: &WorldContext,
    ) -> Option<Held> {
        let last = end.min(route.len().saturating_sub(1));
        let entry = world.dock_entry_index(route);
        for i in from..=last {
            if i > from {
                let mut others = self.holders_of(&route[i], robot);
                let whole = (f64::NEG_INFINITY, f64::INFINITY);
                for other in self.across_link(&route[i - 1], &route[i], robot, whole) {
                    if !others.contains(&other) {
                        others.push(other);
                    }
                }
                if !others.is_empty() {
                    return Some(Held {
                        index: i,
                        holders: others,
                        kind: WaitKind::Node,
                    });
                }
                // A robot on its way into a dock is held short of the entry
                // node, not at it, as there it would hold the node the other
                // robot waits for while waiting for it. One already at the
                // entry node (`from`) is not held.
                if i + 1 == route.len() || entry == Some(i) {
                    let others = self.driving_toward(&route[i], robot, &world.lanes);
                    if !others.is_empty() {
                        return Some(Held {
                            index: i,
                            holders: others,
                            kind: WaitKind::Lane,
                        });
                    }
                }
            }
            let Some(next) = route.get(i + 1) else {
                continue;
            };
            let Some((lane, way)) = world.lanes.link(&route[i], next) else {
                continue;
            };
            let mut against: Vec<Uuid> = self
                .lanes
                .get(&lane)
                .into_iter()
                .flatten()
                .filter(|(r, held)| *r != robot && *held != Some(way))
                .filter(|(r, held)| {
                    held.is_some() || !self.leads_away(*r, robot, (&route[i], next), &world.lanes)
                })
                .map(|(r, _)| *r)
                .collect();
            against.dedup();
            if !against.is_empty() {
                return Some(Held {
                    index: i.max(from + 1),
                    holders: against,
                    kind: WaitKind::Lane,
                });
            }
        }
        None
    }

    /// Whether `robot`, giving way, may set off from `from` to `to` along a lane `other` holds
    /// both ways: `other` only stands on a link of it with no route, and the lane does not lead
    /// on to that link from here. It comes on no sooner than `robot` has left the node between
    /// them, and behind it. Kept from leaving, `robot` would wait for the one it gives way to.
    fn leads_away(
        &self,
        other: Uuid,
        robot: Uuid,
        (from, to): (&str, &str),
        lanes: &Lanes,
    ) -> bool {
        let Some(stood_on) = self.stood_on.get(&other) else {
            return false;
        };
        self.giving_way.contains(&robot)
            && !lanes.on_from(from, to).any(|(a, b)| {
                let is = |(from, to): &LinkKey| (from == a && to == b) || (from == b && to == a);
                stood_on.iter().any(is)
            })
    }

    /// The robots that drive on ahead of `robot` along the lane it would turn back in at the
    /// node of `route` at index `first`, the one it sets off for from the link before it. Come
    /// to that node, it holds the lane the other way, and one of them let drive no further than
    /// inside it would not be let out. One held to that way behind `robot` is not ahead of it.
    pub(super) fn ahead_where_it_turns_back(
        &self,
        route: &[String],
        first: usize,
        robot: Uuid,
        lanes: &Lanes,
    ) -> Vec<Uuid> {
        let onto = first.checked_sub(1).and_then(|behind| route.get(behind..));
        let Some([behind, at, next, ..]) = onto else {
            return Vec::new();
        };
        let Some((lane, way)) = lanes.link(behind, at) else {
            return Vec::new();
        };
        if lanes.link(at, next) != Some((lane, !way)) {
            return Vec::new();
        }
        let further_on = |other: &Uuid| {
            let mut links = lanes.on_from(behind, at).skip(1);
            links.any(|(_, to)| self.nodes.get(to).is_some_and(|by| by.contains(other)))
        };
        let held = self.lanes.get(&lane).into_iter().flatten();
        held.filter(|(other, held)| *other != robot && *held == Some(way))
            .map(|(other, _)| *other)
            .filter(further_on)
            .collect()
    }

    /// The robots other than `robot` that hold a lane the way toward `node`,
    /// as each drives on through it; one holding a lane both ways stands with
    /// no way on and is not counted, nor is one that waits at the lane's start and
    /// comes after `robot` (see [`Self::comes_after`]).
    fn driving_toward(&self, node: &str, robot: Uuid, lanes: &Lanes) -> Vec<Uuid> {
        let mut others: Vec<Uuid> = lanes
            .toward(node)
            .flat_map(|(lane, toward)| {
                self.lanes
                    .get(&lane)
                    .into_iter()
                    .flatten()
                    .filter(move |(_, held)| {
                        held.is_some_and(|way| toward.is_none_or(|t| t == way))
                    })
                    .map(move |(other, _)| (*other, lane))
            })
            .filter(|(other, lane)| *other != robot && !self.comes_after(*other, *lane, robot))
            .map(|(other, _)| other)
            .collect();
        others.sort_unstable();
        others.dedup();
        others
    }
}

impl Lanes {
    pub(super) fn of(graph: &RouteGraph) -> Self {
        fn edge<'a>(a: &'a str, b: &'a str) -> (&'a str, &'a str) {
            if a < b { (a, b) } else { (b, a) }
        }
        let mut out: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        let mut near: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for link in graph.links() {
            out.entry(&link.from).or_default().insert(&link.to);
            near.entry(&link.from).or_default().insert(&link.to);
            near.entry(&link.to).or_default().insert(&link.from);
        }
        let one_way = |a: &str, b: &str| out.get(a).is_some_and(|to| to.contains(b));
        let two_way = |a: &str, b: &str| one_way(a, b) && one_way(b, a);
        let inner = |n: &str| {
            near.get(n)
                .is_some_and(|ns| ns.len() == 2 && ns.iter().all(|m| two_way(n, m)))
        };
        let mut lanes = Self::default();
        let mut count = 0;
        let mut walked: BTreeSet<(&str, &str)> = BTreeSet::new();
        // Lanes run from a node that is not inner; a ring of inner nodes is
        // walked from any of them after.
        let starts: Vec<&str> = near
            .keys()
            .copied()
            .filter(|n| !inner(n))
            .chain(near.keys().copied().filter(|n| inner(n)))
            .collect();
        for start in starts {
            for &first in near.get(start).into_iter().flatten() {
                if !two_way(start, first) || walked.contains(&edge(start, first)) {
                    continue;
                }
                let mut run = vec![start, first];
                walked.insert(edge(start, first));
                while let &[.., before, last] = run.as_slice()
                    && inner(last)
                {
                    let Some(&next) = near[last].iter().find(|m| **m != before) else {
                        break;
                    };
                    if !walked.insert(edge(last, next)) {
                        break;
                    }
                    run.push(next);
                }
                let id = count;
                count += 1;
                for pair in run.windows(2) {
                    let (a, b) = (pair[0].to_owned(), pair[1].to_owned());
                    lanes
                        .links
                        .entry(a.clone())
                        .or_default()
                        .insert(b.clone(), (id, true));
                    lanes.links.entry(b).or_default().insert(a, (id, false));
                }
                for node in &run[1..run.len() - 1] {
                    lanes.inner.insert((*node).to_owned(), id);
                }
                for (end, toward) in [(run[0], false), (run[run.len() - 1], true)] {
                    if !inner(end) {
                        lanes
                            .ends
                            .entry(end.to_owned())
                            .or_default()
                            .push((id, toward));
                    }
                }
            }
        }
        lanes
    }

    /// The lane the link from `from` to `to` runs on, and whether it runs the
    /// lane's own way; `None` off every lane.
    pub(super) fn link(&self, from: &str, to: &str) -> Option<(usize, bool)> {
        self.links.get(from)?.get(to).copied()
    }

    /// The links a lane leads over from `from` on by way of `to`, a link of it, to its end; all
    /// round for a lane that has none.
    fn on_from<'a>(
        &'a self,
        from: &'a str,
        to: &'a str,
    ) -> impl Iterator<Item = (&'a str, &'a str)> + 'a {
        std::iter::successors(Some((from, to)), move |&(before, at)| {
            if at == from || !self.inner.contains_key(at) {
                return None;
            }
            let mut on = self.links.get(at)?.keys().map(String::as_str);
            Some((at, on.find(|next| *next != before)?))
        })
    }

    /// The lanes a robot standing at `node` could drive next: the lane it is
    /// inside, or every lane that ends there.
    fn around<'a>(&'a self, node: &str) -> impl Iterator<Item = usize> + 'a {
        self.inner.get(node).copied().into_iter().chain(
            self.ends
                .get(node)
                .into_iter()
                .flatten()
                .map(|(lane, _)| *lane),
        )
    }

    /// The lanes a robot driving on could come to `node` through, each with
    /// the way that runs toward it: either way into a lane's inner node
    /// (`None`), or the one way toward a lane's end.
    fn toward<'a>(&'a self, node: &str) -> impl Iterator<Item = (usize, Option<bool>)> + 'a {
        self.inner
            .get(node)
            .map(|lane| (*lane, None))
            .into_iter()
            .chain(
                self.ends
                    .get(node)
                    .into_iter()
                    .flatten()
                    .map(|(lane, toward)| (*lane, Some(*toward))),
            )
    }
}

#[cfg(test)]
mod tests;
