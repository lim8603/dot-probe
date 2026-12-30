//! The drive shadow: where on the network each robot is and is about to be,
//! read against where the others are, so traffic stops letting a robot on
//! before their bodies and fields meet.
//!
//! Holds keep two robots off one link and off nodes that interfere. What they
//! do not see is two robots on different links passing too close, side by
//! side or across, or a robot standing on a link with another passing by. A
//! robot's place is a stretch of a link its centre covers: a point where it
//! stands, and the way ahead it may still drive before it can stop, along the
//! route it was let on, while it moves. Two places meet where the world's
//! link stretch table (see [`probe_world::interfering_link_spans`]) says
//! robots of their outlines interfere.
//!
//! The table is worked out off the tick: on a site of a thousand links it
//! takes a large part of a second, and the outlines it is for grow as robots
//! join. Until one for the outline of every robot on the floor is in, nothing tells
//! what those it is not for would meet, nor what the others would meet of them, and
//! traffic lets no robot further. Coordination, not a safety device: the robots'
//! scanners keep them apart. See ADR-103.

use std::collections::HashMap;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use probe_fleet_interface::{DriveLimitsReport, LimitSource, ReportedLimit};
use probe_motion::drive_limits::Axes;
use probe_world::{RouteGraph, RouteLink, SiteLink, SiteNode, interfering_link_spans};

use crate::link_grid::LinkGrid;
use crate::node_pairs::{RobotOutline, models_of};

/// A link by its `(from, to)` nodes.
pub type LinkKey = (String, String);

/// A stretch of another link a robot on a link interferes with, and for which
/// robots: the outlines, by [`ShadowTable::index_of`], one here and the other
/// there, and how far along each link their centres are, m.
#[derive(Debug, Clone, PartialEq)]
pub struct SpanPartner {
    pub link: LinkKey,
    pub outlines: (usize, usize),
    pub here_m: (f64, f64),
    pub there_m: (f64, f64),
}

/// Link → the stretches of other links that interfere with stretches of it.
pub type LinkSpans = HashMap<LinkKey, Vec<SpanPartner>>;

/// The link stretch table, worked out off the tick for the outlines robots
/// have come with. Empty until the first one is in.
#[derive(Debug, Default)]
pub struct ShadowTable {
    built_for: Option<Vec<RobotOutline>>,
    spans: Arc<LinkSpans>,
    /// A robot was on the floor, as the table was last asked for, that it is not for.
    lacks_one: bool,
    pending: Option<Pending>,
    /// Work the table out where it is asked for, as a test does to stay
    /// deterministic.
    inline: bool,
}

/// A copy has the table as it stands; one still being worked out is asked for
/// again by the copy's next refresh.
impl Clone for ShadowTable {
    fn clone(&self) -> Self {
        Self {
            built_for: self.built_for.clone(),
            spans: Arc::clone(&self.spans),
            lacks_one: self.lacks_one,
            pending: None,
            inline: self.inline,
        }
    }
}

/// How long a table may be worked out for before the log says that robots wait for it, and
/// how often it says so from then on.
const TOLD_EVERY: Duration = Duration::from_secs(30);

/// A table being worked out on another thread, and the outlines it is for.
#[derive(Debug)]
struct Pending {
    outlines: Vec<RobotOutline>,
    done: mpsc::Receiver<LinkSpans>,
    asked: Instant,
    /// How often the log has said that robots wait for it.
    told: u32,
}

impl Pending {
    fn new(outlines: Vec<RobotOutline>, done: mpsc::Receiver<LinkSpans>) -> Self {
        Self {
            outlines,
            done,
            asked: Instant::now(),
            told: 0,
        }
    }

    /// Says in the log that robots wait for the table, as often as that is due.
    fn tell(&mut self) {
        let waited = self.asked.elapsed();
        if waited >= TOLD_EVERY * (self.told + 1) {
            self.told += 1;
            tracing::warn!(
                waited_s = waited.as_secs(),
                "the drive shadow's link stretches are still being worked out: with a robot they are for on the floor, no robot is let further, and no reserved world goes in, before they are"
            );
        }
    }
}

impl ShadowTable {
    /// A table worked out where it is asked for, never on another thread.
    #[must_use]
    pub fn inline() -> Self {
        Self {
            inline: true,
            ..Self::default()
        }
    }

    /// A table that is being worked out for as long as the sender returned with it is kept,
    /// and is asked for again where it is needed once that is dropped. One worked out on a
    /// thread may be in before a test has looked.
    #[cfg(test)]
    pub(crate) fn in_the_works() -> (Self, mpsc::Sender<LinkSpans>) {
        let mut table = Self::inline();
        let worked_out = table.work_out_again();
        (table, worked_out)
    }

    /// Has the table as it stands be worked out again for as long as the sender returned is
    /// kept, as [`Self::in_the_works`] does with none in.
    #[cfg(test)]
    pub(crate) fn work_out_again(&mut self) -> mpsc::Sender<LinkSpans> {
        let (send, done) = mpsc::channel();
        self.pending = Some(Pending::new(Vec::new(), done));
        send
    }

    /// Takes a table worked out since (see [`Self::poll`]), then asks for one for
    /// `outlines` (see [`Self::ask`]).
    pub fn refresh(&mut self, graph: &RouteGraph, outlines: Vec<RobotOutline>) {
        self.poll();
        self.ask(graph, outlines);
    }

    /// Has a table worked out on `graph` for `outlines`, those of the robots on the floor,
    /// and those it is for already, unless those cover `outlines` or one is still being
    /// worked out: the next call after it is in asks again. Robots of one outline count
    /// once; outlines only grow, so a table for fewer stays right, only no tighter, as the
    /// node pair table does.
    ///
    /// It takes no table in that was worked out on another thread. Where the robots are is
    /// read by the table in force, by the index of their outlines: another put in before
    /// they are read again would judge them by the wrong ones, or as if none were there.
    pub fn ask(&mut self, graph: &RouteGraph, outlines: Vec<RobotOutline>) {
        let built = self.built_for.as_ref();
        self.lacks_one = !built.is_some_and(|built| outlines.iter().all(|o| built.contains(o)));
        if !self.lacks_one || self.pending.is_some() {
            return;
        }
        let built = built.into_iter().flatten().copied();
        let mut outlines: Vec<RobotOutline> = built.chain(outlines).collect();
        outlines.sort_by(RobotOutline::order);
        outlines.dedup();
        // For no outline there is nothing to work out.
        if self.inline || outlines.is_empty() {
            self.spans = Arc::new(work_out(graph, &outlines));
            self.built_for = Some(outlines);
            self.lacks_one = false;
            return;
        }
        let (send, done) = mpsc::channel();
        let (graph, for_outlines) = (graph.clone(), outlines.clone());
        let spawned = std::thread::Builder::new()
            .name("drive-shadow-table".to_owned())
            .spawn(move || {
                // A receiver gone with its world has nothing left to take it.
                let _ = send.send(work_out(&graph, &for_outlines));
            });
        match spawned {
            Ok(_) => self.pending = Some(Pending::new(outlines, done)),
            Err(e) => {
                tracing::warn!(error = %e, "the drive shadow table could not be worked out; asked again next time");
            }
        }
    }

    /// Takes the table worked out on another thread, when it is in.
    pub fn poll(&mut self) {
        let Some(mut pending) = self.pending.take() else {
            return;
        };
        match pending.done.try_recv() {
            Ok(spans) => {
                self.spans = Arc::new(spans);
                self.built_for = Some(pending.outlines);
            }
            Err(mpsc::TryRecvError::Empty) => {
                pending.tell();
                self.pending = Some(pending);
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                tracing::warn!(
                    "the drive shadow's link stretches were not worked out, and are asked for again: with a robot they are for on the floor, no robot is let further before they are in"
                );
            }
        }
    }

    /// Whether a table is in: before one is, the shadow judges nothing.
    #[must_use]
    pub fn ready(&self) -> bool {
        self.built_for.is_some()
    }

    /// Whether the table is for the outline of every robot that was on the floor as it was
    /// last asked for. Of one it is not for, it does not tell how close another may pass.
    #[must_use]
    pub fn is_for_all(&self) -> bool {
        self.ready() && !self.lacks_one
    }

    /// Whether the table tells what a robot of `outline` meets on its way: it is for that
    /// outline, and for those of all the others it may meet (see [`Self::is_for_all`]). Of no
    /// known outline (`None`), a robot is taken to meet any the table has.
    #[must_use]
    pub fn judges(&self, outline: Option<&RobotOutline>) -> bool {
        let built = self.built_for.as_ref();
        self.is_for_all() && built.is_some_and(|built| outline.is_none_or(|o| built.contains(o)))
    }

    /// The index of `outline` among those the table is for, which
    /// [`SpanPartner::outlines`] name robots by.
    #[must_use]
    pub fn index_of(&self, outline: &RobotOutline) -> Option<usize> {
        self.built_for.as_ref()?.iter().position(|o| o == outline)
    }

    /// The table as it stands.
    #[must_use]
    pub fn spans(&self) -> Arc<LinkSpans> {
        Arc::clone(&self.spans)
    }
}

/// The link stretch table on `graph` for `outlines`, each pair both ways.
fn work_out(graph: &RouteGraph, outlines: &[RobotOutline]) -> LinkSpans {
    let started = Instant::now();
    let models = models_of(outlines);
    let nodes: Vec<SiteNode<'_>> = graph.nodes().map(SiteNode::of).collect();
    let links = graph.links();
    let site_links: Vec<SiteLink<'_>> = links.iter().map(SiteLink::of).collect();
    let drives = |m: usize, i: usize| links[i].trajectory.is_none() || outlines[m].follows_curves;
    let mut spans = LinkSpans::new();
    let mut count = 0;
    for pair in interfering_link_spans(&nodes, &site_links, &models, drives) {
        count += 1;
        spans.entry(pair.b.clone()).or_default().push(SpanPartner {
            link: pair.a.clone(),
            outlines: (pair.models.1, pair.models.0),
            here_m: pair.b_m,
            there_m: pair.a_m,
        });
        spans.entry(pair.a).or_default().push(SpanPartner {
            link: pair.b,
            outlines: pair.models,
            here_m: pair.a_m,
            there_m: pair.b_m,
        });
    }
    tracing::info!(
        outlines = outlines.len(),
        stretches = count,
        links = spans.len(),
        elapsed_ms = started.elapsed().as_secs_f64() * 1000.0,
        "the drive shadow's link stretches are worked out"
    );
    spans
}

/// A stretch of a link a robot's centre covers, m from the link's `from`
/// node.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub link: LinkKey,
    pub from_m: f64,
    pub to_m: f64,
}

/// How far off a link (m) a robot may stand and still be read as on it.
pub const ON_LINK_M: f64 = 0.5;

/// Where a robot at `(x, y)` stands on `link`: the point along it nearest,
/// or `None` for a link the graph does not have or one it stands farther off
/// than [`ON_LINK_M`].
#[must_use]
pub fn standing_on(graph: &RouteGraph, link: &LinkKey, x: f64, y: f64) -> Option<Place> {
    let (gap, along) = graph.shape(&link.0, &link.1)?.place(x, y);
    (gap <= ON_LINK_M).then(|| Place {
        link: link.clone(),
        from_m: along,
        to_m: along,
    })
}

/// A link a robot stands by: how far off it and how far along it from its
/// `from` node, m, and whether the link is enabled.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkBy {
    pub link: LinkKey,
    pub enabled: bool,
    pub gap: f64,
    pub along: f64,
}

/// The links of `graph` a robot at `(x, y)` stands within `reach` of (m), in
/// the graph's order. One pass over every link: [`links_by_near`] reads the
/// same off a grid.
#[must_use]
pub fn links_by(graph: &RouteGraph, x: f64, y: f64, reach: f64) -> Vec<LinkBy> {
    links_by_among(graph, graph.links().iter(), x, y, reach)
}

/// [`links_by`] read off `near`, the grid over `graph`'s links: the same links
/// in the same order, measured among the few the grid lists about the point.
#[must_use]
pub fn links_by_near(
    graph: &RouteGraph,
    near: &LinkGrid,
    x: f64,
    y: f64,
    reach: f64,
) -> Vec<LinkBy> {
    match near.near(x, y, reach) {
        Some(listed) => {
            let links = graph.links();
            links_by_among(graph, listed.iter().map(|&i| &links[i]), x, y, reach)
        }
        None => links_by(graph, x, y, reach),
    }
}

/// Those of `links` a robot at `(x, y)` stands within `reach` of (m), in their
/// order.
fn links_by_among<'a>(
    graph: &RouteGraph,
    links: impl Iterator<Item = &'a RouteLink>,
    x: f64,
    y: f64,
    reach: f64,
) -> Vec<LinkBy> {
    links
        .filter_map(|l| {
            let (gap, along) = graph.shape(&l.from, &l.to)?.place(x, y);
            (gap <= reach).then(|| LinkBy {
                link: (l.from.clone(), l.to.clone()),
                enabled: l.enabled,
                gap,
                along,
            })
        })
        .collect()
}

/// Where a robot standing by `links` (see [`links_by`]) stands when it is not
/// on a route: on the nearest within [`ON_LINK_M`], or `None` off the network.
/// A link and its way back are one lane, so the first of the two is taken.
#[must_use]
pub fn standing_off_route(links: &[LinkBy]) -> Option<Place> {
    links
        .iter()
        .filter(|l| l.gap <= ON_LINK_M)
        .min_by(|a, b| a.gap.total_cmp(&b.gap))
        .map(|l| Place {
            link: l.link.clone(),
            from_m: l.along,
            to_m: l.along,
        })
}

/// How far a robot at `speed` (m/s) covers before it stands, slowing at
/// `decel` (m/s²) after `latency_s` of going on: what its shadow reaches
/// ahead of it, m. Nothing for a speed or deceleration that is not a positive
/// number.
#[must_use]
pub fn reach_m(speed: f64, decel: f64, latency_s: f64) -> f64 {
    if !(speed.is_finite() && speed > 0.0 && decel.is_finite() && decel > 0.0) {
        return 0.0;
    }
    speed.mul_add(latency_s.max(0.0), speed * speed / (2.0 * decel))
}

/// The way a robot at `at_m` along the link from `route[next - 1]` to
/// `route[next]` may still drive before it stands: `reach` (m) along the route,
/// no farther than `route[until]`, where it was let on to. One place per link,
/// the first from where it is; none for a robot at the start of its route or
/// a route the graph does not have.
#[must_use]
pub fn shadow(
    graph: &RouteGraph,
    route: &[String],
    (next, until): (usize, usize),
    at_m: f64,
    reach: f64,
) -> Vec<Place> {
    let mut out = Vec::new();
    let mut left = reach;
    let mut from_m = at_m;
    let end = until.min(route.len().saturating_sub(1));
    let mut i = next;
    while i >= 1 && i <= end && left > 0.0 {
        let link = (route[i - 1].clone(), route[i].clone());
        let Some(shape) = graph.shape(&link.0, &link.1) else {
            break;
        };
        let to_m = (from_m + left).min(shape.length);
        left -= to_m - from_m;
        out.push(Place { link, from_m, to_m });
        from_m = 0.0;
        i += 1;
    }
    out
}

/// Whether a robot of outline `mine` at `here` and one of outline `theirs` at
/// `there` interfere by `table`. A robot whose outline the table does not know
/// interferes with any it could. Places on one link are left to holds.
#[must_use]
pub fn meets(
    table: &LinkSpans,
    (here, mine): (&[Place], Option<usize>),
    (there, theirs): (&[Place], Option<usize>),
) -> bool {
    let overlap = |a: (f64, f64), from: f64, to: f64| from <= a.1 && to >= a.0;
    here.iter().any(|h| {
        table.get(&h.link).is_some_and(|partners| {
            partners.iter().any(|p| {
                mine.is_none_or(|m| m == p.outlines.0)
                    && theirs.is_none_or(|t| t == p.outlines.1)
                    && overlap(p.here_m, h.from_m, h.to_m)
                    && there
                        .iter()
                        .any(|t| t.link == p.link && overlap(p.there_m, t.from_m, t.to_m))
            })
        })
    })
}

/// How a robot drives now, as its latest report gives it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DriveNow {
    /// Linear speed, m/s; below zero backing up.
    pub speed: f64,
    /// The deceleration it slows by, m/s²; `None` where it does not say.
    pub decel: Option<f64>,
    /// The acceleration it speeds up by, m/s²; `None` where it does not say.
    pub accel: Option<f64>,
    /// The jerk its acceleration builds up and dies away at, m/s³; `None`
    /// where it does not say.
    pub jerk: Option<f64>,
    /// The top speed it drives by now, m/s; `None` where it does not say.
    pub top: Option<f64>,
    /// `top` is held down for a while and lifts of itself: so the robot
    /// still stops inside its warning fields, until they clear, or by the
    /// fleet's own flow cap, until the way ahead clears. It says nothing of how
    /// fast the robot goes on its way.
    pub top_passing: bool,
}

impl DriveNow {
    /// A robot at `speed` driving by `limits`, the limits it reports. A limit
    /// that is not a positive number counts as not said.
    #[must_use]
    pub fn of(speed: f64, limits: Option<&DriveLimitsReport>) -> Self {
        let axis = |pick: fn(&Axes<Option<ReportedLimit>>) -> Option<&ReportedLimit>| {
            limits
                .and_then(|l| pick(&l.axes))
                .map(|l| l.value)
                .filter(|v| v.is_finite() && *v > 0.0)
        };
        Self {
            speed,
            decel: axis(|a| a.decel_mps2.as_ref()),
            accel: axis(|a| a.accel_mps2.as_ref()),
            jerk: axis(|a| a.jerk_mps3.as_ref()),
            top: axis(|a| a.speed_mps.as_ref()),
            top_passing: limits
                .and_then(|l| l.axes.speed_mps.as_ref())
                .is_some_and(|l| {
                    matches!(
                        l.source,
                        LimitSource::SlowingHeld | LimitSource::FleetTraffic
                    )
                }),
        }
    }

    /// How far the robot covers before it stands, m: going on for
    /// `latency_s`, speeding up all that while as hard as it may, up to its top
    /// where that lasts the way, then slowing at its deceleration, or at
    /// `decel` where it does not say. A top held down for a while may lift
    /// within the latency, the fleet's own cap on this very tick.
    #[must_use]
    pub fn reach_m(&self, decel: f64, latency_s: f64) -> f64 {
        let gained = self.speed.abs() + self.accel.unwrap_or(0.0) * latency_s.max(0.0);
        let speed = self
            .top
            .filter(|_| !self.top_passing)
            .map_or(gained, |top| gained.min(top.max(self.speed.abs())));
        reach_m(speed, self.decel.unwrap_or(decel), latency_s)
    }
}

/// Where one robot is on the network, read against the others by [`meets`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RobotPlaces {
    /// Its outline by [`ShadowTable::index_of`]; `None` for one the table
    /// does not know.
    pub outline: Option<usize>,
    /// Where its centre is on a link. None at a node, which the node pairs
    /// judge, or off the network. The place it says it is at while the fleet
    /// does not believe it comes after the one the fleet knows it by.
    pub body: Vec<Place>,
    /// The way ahead it was let on and has not driven: to the end of its
    /// release, or for a robot that drives no release, as far as its shadow.
    /// A release is never taken back, so this much of the way is the robot's,
    /// from the start of the link it drives where it does not stand on that link.
    pub let_on: Vec<Place>,
    /// The way it covers before it can stand, at the speed it drives; all of
    /// `let_on` where it does not stand on the link it drives or does not say where it
    /// is now, as how far along it is cannot be told.
    pub shadow: Vec<Place>,
    /// The links, each whole and in no order, it may yet drive where the
    /// fleet cannot tell how far along a way it is: on a release of a route
    /// the fleet does not hold, not heard from, still moving with no route,
    /// or not saying its place on its route. All are kept from the others as
    /// `let_on` is.
    pub may_reach: Vec<Place>,
    /// It stands and says that it holds a pause: it sets off on nothing it was let on
    /// until it is let go.
    pub stands: bool,
}

/// A robot's way along its route: `route[next]` the node it drives to next,
/// `route[until]` the last it was let on to, and whether it drives by
/// releases.
#[derive(Debug, Clone, Copy)]
pub struct Along<'a> {
    pub route: &'a [String],
    pub next: usize,
    pub until: usize,
    pub released: bool,
}

/// Where a robot at `(x, y)` is: on the link of `along` it drives, or, off a
/// route or more than [`ON_LINK_M`] off that link, where `off_route` reads it
/// (see [`standing_off_route`]), asked only then; `at_node` when it stands at a
/// node. Its shadow reaches `reach` m along its route.
///
/// A robot off the link it says it drives still drives what it was let on: it may
/// have strayed, not be localized, or be on its way to its route's first node. It
/// keeps those links whole, for the others as for its own way.
#[must_use]
pub fn places(
    graph: &RouteGraph,
    (x, y): (f64, f64),
    at_node: bool,
    off_route: impl FnOnce() -> Option<Place>,
    along: Option<Along<'_>>,
    reach: f64,
) -> RobotPlaces {
    let on_way = along.and_then(|a| {
        let link = (
            a.route.get(a.next.checked_sub(1)?)?.clone(),
            a.route.get(a.next)?.clone(),
        );
        Some((standing_on(graph, &link, x, y)?, a))
    });
    let Some((at, a)) = on_way else {
        let let_on = along.map_or_else(Vec::new, |a| whole_way(graph, a));
        return RobotPlaces {
            shadow: let_on.clone(),
            let_on,
            body: if at_node {
                Vec::new()
            } else {
                off_route().into_iter().collect()
            },
            ..RobotPlaces::default()
        };
    };
    let way = |reach| shadow(graph, a.route, (a.next, a.until), at.from_m, reach);
    let shadow = way(reach);
    RobotPlaces {
        outline: None,
        let_on: if a.released {
            way(f64::INFINITY)
        } else {
            shadow.clone()
        },
        shadow,
        body: if at_node { Vec::new() } else { vec![at] },
        ..RobotPlaces::default()
    }
}

/// The links of `along` its robot was let on and has not left behind, each whole: what it
/// may cover where it cannot be told how far along the first of them it is.
#[must_use]
pub fn whole_way(graph: &RouteGraph, along: Along<'_>) -> Vec<Place> {
    let end = if along.released {
        along.until
    } else {
        along.next
    };
    (along.next.max(1)..=end)
        .filter_map(|i| whole_link(graph, along.route, i))
        .collect()
}

/// The whole of the link from `route[i - 1]` to `route[i]`, or none for a
/// link the graph does not have.
#[must_use]
pub fn whole_link(graph: &RouteGraph, route: &[String], i: usize) -> Option<Place> {
    let (from, to) = (route.get(i.checked_sub(1)?)?, route.get(i)?);
    Some(Place {
        to_m: graph.shape(from, to)?.length,
        link: (from.clone(), to.clone()),
        from_m: 0.0,
    })
}

/// Robots' places by link: on each link, each robot's place there with its
/// outline by [`ShadowTable::index_of`]. Built once a tick, so a judgement
/// reads only the robots on the links the table pairs with its own.
pub type LinkIndex<K> = HashMap<LinkKey, Vec<(K, Place, Option<usize>)>>;

/// `places` of robots, each with its outline, by link and there by robot.
#[must_use]
pub fn index_places<'a, K: Copy + Ord + 'a>(
    places: impl IntoIterator<Item = (K, Option<usize>, &'a [Place])>,
) -> LinkIndex<K> {
    let mut index: LinkIndex<K> = HashMap::new();
    for (k, outline, at) in places {
        for place in at {
            index
                .entry(place.link.clone())
                .or_default()
                .push((k, place.clone(), outline));
        }
    }
    for on_link in index.values_mut() {
        on_link.sort_by_key(|(k, ..)| *k);
    }
    index
}

/// The robots of `index` other than `me` that a robot of `outline` at `here`
/// interferes with by `table`, as [`meets`] judges two robots. A robot whose
/// outline the table does not know interferes with any it could.
#[must_use]
pub fn touching<K: Copy + PartialEq>(
    table: &LinkSpans,
    here: &[Place],
    (me, outline): (K, Option<usize>),
    index: &LinkIndex<K>,
) -> Vec<K> {
    let overlap = |a: (f64, f64), from: f64, to: f64| from <= a.1 && to >= a.0;
    let mut near = Vec::new();
    for h in here {
        for p in table.get(&h.link).into_iter().flatten() {
            if !(outline.is_none_or(|m| m == p.outlines.0) && overlap(p.here_m, h.from_m, h.to_m)) {
                continue;
            }
            for (k, place, theirs) in index.get(&p.link).into_iter().flatten() {
                if *k != me
                    && !near.contains(k)
                    && theirs.is_none_or(|t| t == p.outlines.1)
                    && overlap(p.there_m, place.from_m, place.to_m)
                {
                    near.push(*k);
                }
            }
        }
    }
    near
}

/// The links a robot of outline `me` may not drive for one of outline `outline` at `here`, by
/// `table`: [`touching`] read from the robot in the way. An outline the table does not know
/// interferes with any it could.
pub fn shut_from<'a>(
    table: &'a LinkSpans,
    here: &'a [Place],
    outline: Option<usize>,
    me: Option<usize>,
) -> impl Iterator<Item = &'a LinkKey> {
    here.iter().flat_map(move |h| {
        let partners = table.get(&h.link).into_iter().flatten();
        partners
            .filter(move |p| {
                outline.is_none_or(|o| o == p.outlines.0)
                    && me.is_none_or(|m| m == p.outlines.1)
                    && h.from_m <= p.here_m.1
                    && h.to_m >= p.here_m.0
            })
            .map(|p| &p.link)
    })
}

/// The robots of `index` other than `me` whose body stands on the links of
/// `here` itself, or on their way back, from the start of the stretch `here`
/// covers there to `reach(k)` past its end: how far ahead of my centre a body
/// of robot `k` still meets mine. The link stretch table pairs a link only
/// with others, and holds keep a robot off a link only until another is let
/// on it, so a robot come onto a link after one was let on it is seen only
/// here.
#[must_use]
pub fn on_the_way<K: Copy + PartialEq>(
    graph: &RouteGraph,
    here: &[Place],
    me: K,
    index: &LinkIndex<K>,
    reach: impl Fn(K) -> f64,
) -> Vec<K> {
    let mut near = Vec::new();
    for h in here {
        let Some(length) = graph.shape(&h.link.0, &h.link.1).map(|s| s.length) else {
            continue;
        };
        let back = (h.link.1.clone(), h.link.0.clone());
        let along = index
            .get(&h.link)
            .into_iter()
            .flatten()
            .map(|(k, p, _)| (*k, p.from_m, p.to_m));
        let against = index
            .get(&back)
            .into_iter()
            .flatten()
            .map(|(k, p, _)| (*k, length - p.to_m, length - p.from_m));
        for (k, from, to) in along.chain(against) {
            if k != me && !near.contains(&k) && from <= h.to_m + reach(k) && to >= h.from_m {
                near.push(k);
            }
        }
    }
    near
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node_pairs::Footprint;

    /// Two 10 m lanes `A0 → A1` and `B0 → B1`, `gap` apart, and `A1 → A2`
    /// on from the first.
    fn lanes(gap: f64) -> RouteGraph {
        let nodes = serde_json::json!([
            {"id": "A0", "position": {"x": 0.0, "y": 0.0, "theta": 0.0}},
            {"id": "A1", "position": {"x": 10.0, "y": 0.0, "theta": 0.0}},
            {"id": "A2", "position": {"x": 20.0, "y": 0.0, "theta": 0.0}},
            {"id": "B0", "position": {"x": 0.0, "y": gap, "theta": 0.0}},
            {"id": "B1", "position": {"x": 10.0, "y": gap, "theta": 0.0}},
        ]);
        let links = serde_json::json!([
            {"id": "A", "from": "A0", "to": "A1"},
            {"id": "A+", "from": "A1", "to": "A2"},
            {"id": "B", "from": "B0", "to": "B1"},
        ]);
        RouteGraph::from_nodes_and_links(
            serde_json::from_value(nodes).unwrap(),
            &serde_json::from_value::<Vec<probe_world::RouteLink>>(links).unwrap(),
        )
    }

    fn carrier() -> RobotOutline {
        RobotOutline {
            footprint: Footprint {
                length_m: 2.1,
                width_m: 1.3,
                field_side_margin_m: 0.3,
                field_front_margin_m: 0.3,
            },
            turns_on_spot: true,
            follows_curves: true,
        }
    }

    fn key(from: &str, to: &str) -> LinkKey {
        (from.to_owned(), to.to_owned())
    }

    fn at(link: LinkKey, m: f64) -> Place {
        Place {
            link,
            from_m: m,
            to_m: m,
        }
    }

    /// A body on the link a robot covers, or on its way back, ahead of the
    /// stretch it covers by no more than bodies reach, is on its way; one
    /// behind it or farther ahead is not, nor is the robot itself.
    #[test]
    fn a_body_on_the_link_ahead_either_way_round_is_on_the_way() {
        let nodes = serde_json::json!([
            {"id": "A0", "position": {"x": 0.0, "y": 0.0, "theta": 0.0}},
            {"id": "A1", "position": {"x": 10.0, "y": 0.0, "theta": 0.0}},
        ]);
        let links = serde_json::json!([
            {"id": "A", "from": "A0", "to": "A1"},
            {"id": "A-", "from": "A1", "to": "A0"},
        ]);
        let graph = RouteGraph::from_nodes_and_links(
            serde_json::from_value(nodes).unwrap(),
            &serde_json::from_value::<Vec<probe_world::RouteLink>>(links).unwrap(),
        );
        let (way, back) = (key("A0", "A1"), key("A1", "A0"));
        let here = [Place {
            link: way.clone(),
            from_m: 2.0,
            to_m: 3.0,
        }];
        let bodies = [
            (0, [at(way.clone(), 2.5)]),
            (1, [at(way.clone(), 4.4)]),
            (2, [at(back.clone(), 5.8)]),
            (3, [at(way, 1.0)]),
            (4, [at(back, 2.0)]),
        ];
        let index = index_places(bodies.iter().map(|(k, p)| (*k, None, p.as_slice())));
        assert_eq!(on_the_way(&graph, &here, 0, &index, |_| 1.5), [1, 2]);
        let otherwise = bodies.iter().rev();
        let otherwise = index_places(otherwise.map(|(k, p)| (*k, None, p.as_slice())));
        assert_eq!(
            otherwise, index,
            "whichever way the robots are gone through"
        );
    }

    /// Carriers side by side 1.5 m apart meet; 1.7 m apart, or 5 m along
    /// one another, they do not. A robot of an outline the table does not
    /// know meets any it could.
    #[test]
    fn robots_on_lanes_side_by_side_meet_only_alongside() {
        for (gap, alongside) in [(1.5, true), (1.7, false)] {
            let graph = lanes(gap);
            let mut table = ShadowTable::inline();
            table.refresh(&graph, vec![carrier()]);
            assert!(table.ready());
            let spans = table.spans();
            let one = table.index_of(&carrier());
            let a = [at(key("A0", "A1"), 5.0)];
            let b = [at(key("B0", "B1"), 5.0)];
            assert_eq!(meets(&spans, (&a, one), (&b, one)), alongside, "gap {gap}");
            assert_eq!(meets(&spans, (&b, one), (&a, one)), alongside, "both ways");
            let unknown = table.index_of(&RobotOutline {
                turns_on_spot: false,
                ..carrier()
            });
            assert_eq!(unknown, None);
            assert_eq!(meets(&spans, (&a, unknown), (&b, one)), alongside);
            let behind = [at(key("B0", "B1"), 0.0)];
            let ahead = [at(key("A0", "A1"), 10.0)];
            assert!(!meets(&spans, (&ahead, one), (&behind, one)), "gap {gap}");
        }
    }

    /// Read from the robot that stands there, a link is shut to one that drives it exactly
    /// where the two meet, by the size of each: a long body reaches farther along its own way
    /// than it is wide beside another's.
    #[test]
    fn a_link_is_shut_from_beside_it_by_the_size_of_each_robot() {
        let nodes = serde_json::json!([
            {"id": "A0", "position": {"x": 0.0, "y": 0.0, "theta": 0.0}},
            {"id": "A1", "position": {"x": 20.0, "y": 0.0, "theta": 0.0}},
            {"id": "C0", "position": {"x": 10.0, "y": -10.0, "theta": 0.0}},
            {"id": "C1", "position": {"x": 10.0, "y": 10.0, "theta": 0.0}},
        ]);
        let links = serde_json::json!([
            {"id": "A", "from": "A0", "to": "A1"},
            {"id": "C", "from": "C0", "to": "C1"},
        ]);
        let graph = RouteGraph::from_nodes_and_links(
            serde_json::from_value(nodes).unwrap(),
            &serde_json::from_value::<Vec<probe_world::RouteLink>>(links).unwrap(),
        );
        let long = RobotOutline {
            footprint: Footprint {
                length_m: 4.0,
                ..carrier().footprint
            },
            ..carrier()
        };
        let mut table = ShadowTable::inline();
        table.refresh(&graph, vec![carrier(), long]);
        let spans = table.spans();
        let sizes = [carrier(), long].map(|outline| table.index_of(&outline));
        let (way, across) = (key("A0", "A1"), key("C0", "C1"));
        let whole = whole_link(&graph, &["C0".to_owned(), "C1".to_owned()], 1).unwrap();
        let mut differ = 0;
        for step in 0..=80 {
            let there = [at(way.clone(), f64::from(step) * 0.25)];
            let shuts = |stands: Option<usize>, drives: Option<usize>| {
                shut_from(&spans, &there, stands, drives).any(|link| *link == across)
            };
            for (stands, drives) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                let (stands, drives) = (sizes[stands], sizes[drives]);
                let met = meets(
                    &spans,
                    (std::slice::from_ref(&whole), drives),
                    (&there, stands),
                );
                assert_eq!(shuts(stands, drives), met, "{stands:?} {drives:?} {step}");
            }
            differ += u32::from(shuts(sizes[0], sizes[1]) != shuts(sizes[1], sizes[0]));
        }
        assert!(differ > 0, "which of the two stands there matters");
    }

    /// A shadow follows the route the robot was let on, from where it is,
    /// and ends where it was let on to or where its reach runs out.
    #[test]
    fn a_shadow_runs_along_the_route_to_where_the_robot_was_let_on() {
        let graph = lanes(1.5);
        let route: Vec<String> = ["A0", "A1", "A2"].map(str::to_owned).to_vec();
        let far = shadow(&graph, &route, (1, 2), 8.0, 5.0);
        assert_eq!(
            far,
            [
                Place {
                    link: key("A0", "A1"),
                    from_m: 8.0,
                    to_m: 10.0
                },
                Place {
                    link: key("A1", "A2"),
                    from_m: 0.0,
                    to_m: 3.0
                },
            ]
        );
        let let_on_to_a1 = shadow(&graph, &route, (1, 1), 8.0, 5.0);
        assert_eq!(let_on_to_a1.len(), 1);
        assert!((let_on_to_a1[0].to_m - 10.0).abs() < 1e-9);
        assert!(shadow(&graph, &route, (0, 2), 0.0, 5.0).is_empty());
        assert!((reach_m(1.0, 0.5, 0.4) - 1.4).abs() < 1e-9);
        assert!(reach_m(0.0, 0.5, 0.4).abs() < 1e-12);
    }

    /// A robot is read on a link it is near, and off the route on the
    /// nearest link; one off the network is on none.
    #[test]
    fn a_robot_is_read_on_the_link_it_stands_by() {
        let graph = lanes(3.0);
        let on = standing_on(&graph, &key("A0", "A1"), 4.0, 0.2).expect("on A");
        assert!((on.from_m - 4.0).abs() < 1e-9);
        assert!(standing_on(&graph, &key("A0", "A1"), 4.0, 1.0).is_none());
        let by = links_by(&graph, 6.0, 2.8, 1.0);
        assert_eq!(by.len(), 1, "{by:?}");
        assert!((by[0].gap - 0.2).abs() < 1e-9 && (by[0].along - 6.0).abs() < 1e-9);
        let off = standing_off_route(&by).expect("on B");
        assert_eq!(off.link, key("B0", "B1"));
        assert!(standing_off_route(&links_by(&graph, 6.0, 1.5, 2.0)).is_none());
    }

    /// A robot on its route has its body where it is, the way it was let on
    /// and its shadow; one that drives no release was let on as far as its
    /// shadow. Off its route or at a node it has a body on the nearest link or
    /// none.
    #[test]
    fn a_robot_is_placed_on_its_way() {
        let graph = lanes(3.0);
        let route: Vec<String> = ["A0", "A1", "A2"].map(str::to_owned).to_vec();
        let along = |released| Along {
            route: &route,
            next: 1,
            until: 2,
            released,
        };
        let off = |x: f64, y: f64| standing_off_route(&links_by(&graph, x, y, ON_LINK_M));
        let on = places(
            &graph,
            (4.0, 0.1),
            false,
            || unreachable!("a robot on its way is not read off it"),
            Some(along(true)),
            3.0,
        );
        assert_eq!(on.body, [at(key("A0", "A1"), 4.0)]);
        assert_eq!(on.let_on.len(), 2, "to the end of its release");
        assert!((on.let_on[1].to_m - 10.0).abs() < 1e-9);
        assert_eq!(on.shadow.len(), 1);
        assert!((on.shadow[0].to_m - 7.0).abs() < 1e-9);
        let unreleased = places(
            &graph,
            (4.0, 0.1),
            false,
            || off(4.0, 0.1),
            Some(along(false)),
            3.0,
        );
        assert_eq!(unreleased.let_on, unreleased.shadow);
        let at_node = places(&graph, (0.0, 0.0), true, || None, Some(along(true)), 3.0);
        assert!(at_node.body.is_empty());
        assert_eq!(at_node.let_on.len(), 2, "it drives on from the node");
        let aside = places(
            &graph,
            (6.0, 2.8),
            false,
            || off(6.0, 2.8),
            Some(along(true)),
            3.0,
        );
        assert_eq!(aside.body, [at(key("B0", "B1"), 6.0)], "off its route");
        assert_eq!(aside.let_on.len(), 2, "its links are its own all the same");
        assert!(aside.let_on.iter().all(|p| p.from_m == 0.0));
        assert_eq!(aside.shadow, aside.let_on);
        assert!(
            places(&graph, (6.0, 1.5), false, || off(6.0, 1.5), None, 3.0)
                .body
                .is_empty()
        );
    }

    /// The reach takes the robot's own limits, speeding up through the
    /// latency no faster than its top; one that says none slows as asked.
    #[test]
    fn a_robot_reaches_by_its_own_limits() {
        let limit = |value| {
            Some(ReportedLimit {
                value,
                source: LimitSource::Hardware,
            })
        };
        let mut axes = Axes::from_fn(|_| None);
        (axes.decel_mps2, axes.accel_mps2, axes.speed_mps) = (limit(1.0), limit(0.5), limit(1.2));
        let report = DriveLimitsReport {
            axes,
            ..DriveLimitsReport::default()
        };
        let drive = DriveNow::of(1.0, Some(&report));
        assert_eq!(
            (drive.decel, drive.accel, drive.top),
            (Some(1.0), Some(0.5), Some(1.2))
        );
        // 1.0 + 0.5 · 0.6 = 1.3, held to 1.2: 1.2 · 0.6 + 1.2² / 2.
        assert!((drive.reach_m(0.5, 0.6) - (0.72 + 0.72)).abs() < 1e-9);
        let unsaid = DriveNow::of(-1.0, None);
        assert!(
            (unsaid.reach_m(0.5, 0.6) - (0.6 + 1.0)).abs() < 1e-9,
            "backing up"
        );
        assert!(DriveNow::default().reach_m(0.5, 0.6).abs() < 1e-12);
    }

    /// A top speed held down for the warning fields or by the fleet's flow cap
    /// is told apart from one that lasts the way, as the battery's and an alarm
    /// grade's: an alarm may last the whole trip, and taken as passing it would
    /// promise a fuller battery at the charger.
    #[test]
    fn a_top_held_for_the_warning_fields_is_told_apart() {
        let top = |source| {
            let mut axes = Axes::from_fn(|_| None);
            axes.speed_mps = Some(ReportedLimit { value: 0.3, source });
            let report = DriveLimitsReport {
                axes,
                ..DriveLimitsReport::default()
            };
            let drive = DriveNow::of(0.0, Some(&report));
            (drive.top, drive.top_passing)
        };
        assert_eq!(top(LimitSource::SlowingHeld), (Some(0.3), true));
        assert_eq!(top(LimitSource::FleetTraffic), (Some(0.3), true));
        assert_eq!(top(LimitSource::Battery), (Some(0.3), false));
        assert_eq!(top(LimitSource::AlarmGrade), (Some(0.3), false));
        assert!(!DriveNow::of(0.0, None).top_passing);
    }

    /// A top held down for a while may lift while the robot goes on, as the
    /// fleet lifts its own cap on the tick the shadow is read for: the reach
    /// does not count on it.
    #[test]
    fn the_reach_does_not_count_on_a_top_that_lifts() {
        let mut drive = DriveNow {
            speed: 0.3,
            decel: Some(0.8),
            accel: Some(0.5),
            top: Some(0.3),
            top_passing: true,
            ..DriveNow::default()
        };
        assert!((drive.reach_m(0.5, 0.4) - reach_m(0.5, 0.8, 0.4)).abs() < 1e-9);
        drive.top_passing = false;
        assert!((drive.reach_m(0.5, 0.4) - reach_m(0.3, 0.8, 0.4)).abs() < 1e-9);
    }

    /// Worked out on another thread, the table comes in on a later poll.
    #[test]
    fn the_table_comes_in_off_the_tick() {
        let graph = lanes(1.5);
        let mut table = ShadowTable::default();
        table.refresh(&graph, vec![carrier()]);
        let started = std::time::Instant::now();
        while !table.ready() && started.elapsed() < std::time::Duration::from_secs(10) {
            std::thread::sleep(std::time::Duration::from_millis(10));
            table.poll();
        }
        assert!(table.ready());
        assert!(!table.spans().is_empty());
        table.refresh(&graph, vec![carrier()]);
        assert!(
            table.pending.is_none(),
            "an outline it has is not asked for again"
        );
    }
}
