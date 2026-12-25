//! Random drives on a reference seed: the seed's own route network, robots and
//! orders through the fleet's whole tick, to find where robots are left waiting on
//! each other before a full-size run meets it.
//!
//! A drive's number picks everything the seed leaves open: where each robot starts
//! and how fast it drives, which of the seed's orders come in and when, and the
//! order the fleet is told of its robots.
//!
//! The robots are rolling ones (see [`speed`](super::speed)) with their models'
//! bodies, on the links' own curves. At a port a robot ends its drive at the dock's
//! entry node, drives in for the pick or the drop, stands there a while, backs out,
//! and ends the work at the entry node (see ADR-094). It turns in no time, hears the
//! fleet within the tick and never runs low, so nothing here charges, breaks down or
//! falls silent.
//!
//! A drive ends when every order is done and every robot stands, when two robots
//! meet, or when no robot has moved for [`QUIET`] ticks. [`Ending`] says which, and
//! each robot left under way says where it stands and whom it waits for.

use probe_world::{LinkShape, OrientationType, Port};
use serde_json::{Value, json};

use super::*;
use crate::fleet_core::wait_bench::{self, Seed};
use crate::node_pairs::Footprint;
use crate::order::{OrderStep, StepKind};
use crate::payload_fit::{Carrier, DeclaredPayload, PayloadFacts};
use crate::site_policy::AppliedPolicy;

/// Ticks nobody has moved for after which a drive counts as stuck: two minutes, past
/// every wait the fleet itself puts a time to.
const QUIET: u32 = 600;
/// Ticks after which a drive is cut off with robots still moving: two hours.
const LONGEST: u32 = 36_000;
/// Ticks a robot stands under way after which it is written down whom it waits for:
/// five minutes, past a wait behind a few robots working one port after another.
const LONG_WAIT: u32 = 1_500;
/// How fast (m/s) a robot backs out of a dock.
const BACKING_MPS: f64 = 0.3;
/// How near each other (m) two robots may start.
const START_APART_M: f64 = 4.0;
/// How far (m) a body may reach into another's and not count: the bench's rounding.
const TOUCH_M: f64 = 0.02;

/// The `BATT-50` reference seed, cut down to what a drive needs. Made again with
/// `python deploy/drills/fleet_drive_site.py <seed dir> <out.json>` from the seed
/// directory `solution-seed` writes.
const SITE: &str = include_str!("../../../tests/data/batt_50_site.json");

/// Numbers that follow from a drive's number alone (splitmix64).
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, count: usize) -> usize {
        usize::try_from(self.next() % count as u64).expect("below a usize")
    }

    /// A number from `low` up to `high`.
    fn between(&mut self, low: f64, high: f64) -> f64 {
        #[allow(clippy::cast_precision_loss, reason = "a share, 53 bits of it")]
        let share = (self.next() >> 11) as f64 / (1_u64 << 53) as f64;
        (high - low).mul_add(share, low)
    }

    fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            items.swap(i, self.below(i + 1));
        }
    }
}

/// One of the seed's flows of payloads, and how often it comes (1/s).
struct Flow {
    origin: String,
    destination: String,
    payload: String,
    rate: f64,
}

/// A seed as a drive needs it.
struct Site {
    seed: Seed,
    ports: Vec<Port>,
    flows: Vec<Flow>,
    declared: BTreeMap<String, DeclaredPayload>,
    /// By model id.
    carriers: HashMap<String, Carrier>,
    policy: AppliedPolicy,
    places: HashMap<String, (f64, f64)>,
    /// How each link has a robot face, by its end nodes.
    facing: HashMap<(String, String), (OrientationType, f64)>,
}

impl Site {
    fn of(overlay: &Value, bundle: &Value, orders: &Value) -> Self {
        let seed = wait_bench::seed_of(overlay, bundle);
        let text = |value: &Value| value.as_str().expect("text").to_owned();
        let list = |value: &Value| value.as_array().expect("a list").clone();
        let flows = list(&orders["orders"])
            .iter()
            .map(|order| Flow {
                origin: text(&order["origin"]),
                destination: text(&order["destination"]),
                payload: text(&order["payload_type"]),
                rate: 1.0 / order["period_secs"].as_f64().expect("a period"),
            })
            .collect();
        let declared = list(&bundle["payloads"])
            .iter()
            .map(|payload| {
                let says = DeclaredPayload {
                    weight_kg: payload["body"]["weight_kg"].as_f64(),
                    max_exposure_secs: None,
                };
                (text(&payload["name"]), says)
            })
            .collect();
        let carriers = list(&bundle["robot_models"])
            .iter()
            .map(|model| {
                let carries = Carrier {
                    accepts: Some(list(&model["payloads"]).iter().map(text).collect()),
                    max_payload_kg: model["body"]["max_payload_kg"].as_f64(),
                };
                (text(&model["stand_in"]), carries)
            })
            .collect();
        let places = seed
            .nodes
            .iter()
            .map(|n| (n.id.clone(), (n.position.x, n.position.y)))
            .collect();
        let facing = seed
            .links
            .iter()
            .filter_map(|link| {
                let drive = link.drive.as_ref()?;
                let faces = (drive.orientation_type, drive.orientation);
                Some(((link.from.clone(), link.to.clone()), faces))
            })
            .collect();
        Self {
            ports: serde_json::from_value(overlay["ports"].clone()).expect("ports"),
            policy: AppliedPolicy::read(&bundle["policy"].to_string()).expect("a policy"),
            seed,
            flows,
            declared,
            carriers,
            places,
            facing,
        }
    }

    /// The seed in the directory `PROBE_SEED_DIR` names, as `solution-seed` writes it.
    fn read() -> Option<Self> {
        let dir = std::path::PathBuf::from(std::env::var_os("PROBE_SEED_DIR")?);
        let read = |name: &str| -> Value {
            serde_json::from_slice(&std::fs::read(dir.join(name)).expect("seed file"))
                .expect("json")
        };
        Some(Self::of(
            &read("overlay.json"),
            &read("bundle.json"),
            &read("orders-transfer.json"),
        ))
    }

    /// [`SITE`] with every eighth of its robots, some of each model.
    fn small() -> Self {
        let site: Value = serde_json::from_str(SITE).expect("site json");
        let mut site = Self::of(&site["overlay"], &site["bundle"], &site["orders"]);
        let mut nth = 0;
        site.seed.robots.retain(|_| {
            nth += 1;
            nth % 8 == 1
        });
        site
    }

    fn core(&self, walkers: &[Walker]) -> FleetCore {
        let mut core = wait_bench::core_of(&self.seed);
        let graph = RouteGraph::from_nodes_and_links(self.seed.nodes.clone(), &self.seed.links);
        core.set_world_with_ports(graph, self.seed.zones.clone(), &self.ports);
        core.site = self.policy.site;
        core.set_payload_facts(PayloadFacts {
            declared: Some(self.declared.clone()),
            carriers: walkers
                .iter()
                .map(|w| (w.bot.id, self.carriers[&w.model].clone()))
                .collect(),
        });
        core
    }

    /// The point `share` of the way along the link from `from` to `to`, and which way
    /// the link runs there.
    fn along(&self, core: &FleetCore, from: &str, to: &str, share: f64) -> ((f64, f64), f64) {
        let world = core.world.as_ref().expect("a world");
        world.graph.shape(from, to).map_or_else(
            || {
                let ((ax, ay), (bx, by)) = (self.places[from], self.places[to]);
                let at = ((bx - ax).mul_add(share, ax), (by - ay).mul_add(share, ay));
                (at, (by - ay).atan2(bx - ax))
            },
            |shape| point_on(shape, share),
        )
    }

    /// The way a robot driving that link faces where the link runs `runs`.
    fn faces(&self, from: &str, to: &str, runs: f64) -> f64 {
        match self.facing.get(&(from.to_owned(), to.to_owned())) {
            Some((OrientationType::Global, theta)) => *theta,
            Some((OrientationType::Tangential, theta)) => runs + theta,
            None => runs,
        }
    }
}

/// The point `share` of the way along `shape`, and which way it runs there.
fn point_on(shape: &LinkShape, part_way: f64) -> ((f64, f64), f64) {
    let pieces = || {
        shape
            .points
            .windows(2)
            .map(|w| (w[0], w[1], (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])))
    };
    let mut left = part_way.clamp(0.0, 1.0) * pieces().map(|(_, _, m)| m).sum::<f64>();
    let mut last = ((shape.points[0][0], shape.points[0][1]), 0.0);
    for (a, b, length) in pieces().filter(|(_, _, m)| *m > 0.0) {
        let part = (left / length).min(1.0);
        let at = (
            (b[0] - a[0]).mul_add(part, a[0]),
            (b[1] - a[1]).mul_add(part, a[1]),
        );
        last = (at, (b[1] - a[1]).atan2(b[0] - a[0]));
        if left <= length {
            break;
        }
        left -= length;
    }
    last
}

/// What a robot is doing at a port once it stands in the dock.
enum AtPort {
    /// Standing there for so many ticks more.
    Working(u32),
    /// Backing out, so far (m) from the contact node.
    BackingOut(f64),
}

/// A robot of a drive: the bench's, with what the seed says of it and its work at
/// ports.
struct Walker {
    bot: Bot,
    model: String,
    body: Footprint,
    theta: f64,
    /// Ticks it stands in a dock for a pick or a drop.
    handling: u32,
    loaded: bool,
    /// The kind of the work under way and the order it is for.
    work: (String, Option<String>),
    at_port: Option<AtPort>,
    /// The work under way came with no route: the robot works the dock its work names,
    /// and has no route to say how far along it is.
    unrouted: bool,
    /// Where it was a tick ago, and the ticks since it moved, under way.
    was: (f64, f64),
    still: u32,
}

/// Whether `task_type` is a pick or a drop.
fn is_handling(task_type: &str) -> bool {
    [StepKind::Pick, StepKind::Drop]
        .iter()
        .any(|kind| kind.action_task_type() == Some(task_type))
}

impl Walker {
    /// Takes up what the fleet sent it. A drive into a dock ends at the entry node, as
    /// the work in the dock starts there.
    fn take(&mut self, spec: &TaskSpec) {
        self.work = (spec.task_type.clone(), spec.external_id.clone());
        let mut spec = spec.clone();
        let into_a_dock = spec.route.len() > 1
            && spec
                .equipment
                .as_ref()
                .is_some_and(|step| spec.route.last() == Some(&step.contact_node));
        if spec.task_type == NAVIGATE && into_a_dock {
            spec.route.pop();
        }
        self.unrouted = is_handling(&spec.task_type) && spec.route.is_empty();
        if self.unrouted
            && let Some(step) = &spec.equipment
        {
            spec.route = vec![self.bot.at.clone(), step.contact_node.clone()];
        }
        self.bot.take(&spec);
    }

    /// The link it is on and how far along, for one that is on a link.
    fn on_link(&self, site: &Site) -> Option<(String, String, f64)> {
        let drive = self.bot.drive.as_ref()?;
        if let Some(AtPort::BackingOut(gone)) = self.at_port {
            let [.., entry, contact] = drive.route.as_slice() else {
                return None;
            };
            let share = gone / speed::distance(&site.places, contact, entry);
            return Some((contact.clone(), entry.clone(), share));
        }
        if !drive.moving {
            return None;
        }
        let (from, to) = (&drive.route[drive.at], &drive.route[drive.at + 1]);
        let rolling = self.bot.rolling.as_ref().expect("a rolling robot");
        let share = rolling.share_of(speed::distance(&site.places, from, to));
        Some((from.clone(), to.clone(), share))
    }

    /// Turns to face as the link it is on has it; backing out it keeps its heading.
    fn face(&mut self, site: &Site, core: &FleetCore) {
        if self.at_port.is_some() {
            return;
        }
        if let Some((from, to, share)) = self.on_link(site) {
            let (_, runs) = site.along(core, &from, &to, share);
            self.theta = site.faces(&from, &to, runs);
        }
    }

    fn position(&self, site: &Site, core: &FleetCore) -> (f64, f64) {
        self.on_link(site).map_or_else(
            || site.places[&self.bot.at],
            |(from, to, share)| site.along(core, &from, &to, share).0,
        )
    }

    fn report(&mut self, site: &Site, core: &FleetCore) -> RobotInput {
        let mut robot = self.bot.report_whole(&site.places);
        robot.position = self.position(site, core);
        robot.theta = self.theta;
        robot.footprint = Some(self.body);
        robot.model_id = Some(self.model.clone());
        robot.reported_load = Some(self.loaded);
        robot.capabilities.add(capability::LOAD_HANDLING);
        if let Some(announce) = robot.handover.announce.as_mut() {
            announce.capabilities = [capability::NAVIGATION, capability::LOAD_HANDLING]
                .map(str::to_owned)
                .to_vec();
            announce.drive = Some(probe_fleet_interface::AnnouncedDrive {
                kinematics: probe_fleet_interface::Kinematics::Differential,
                transfer_sides_mrad: Vec::new(),
                depart_mrad: 87,
                follows_curves: true,
                joins_links: false,
                stops_on_links: false,
                takes_speed_caps: true,
            });
        }
        if matches!(self.at_port, Some(AtPort::BackingOut(_))) {
            robot.drive.speed = -BACKING_MPS;
        }
        if self.unrouted && self.bot.drive.is_some() {
            robot.route_next = None;
            robot.release = None;
        }
        robot
    }

    /// Drives or works one tick, and says whether anything of it moved.
    fn drive_on(&mut self, site: &Site) -> bool {
        match self.at_port {
            None => self.drive_to_work(site),
            Some(AtPort::Working(left)) => {
                if left > 0 {
                    self.at_port = Some(AtPort::Working(left - 1));
                    return true;
                }
                self.loaded = Some(self.work.0.as_str()) == StepKind::Pick.action_task_type();
                if self.bot.drive.as_ref().is_some_and(|d| d.route.len() > 1) {
                    self.at_port = Some(AtPort::BackingOut(0.0));
                } else {
                    self.leave_port(None);
                }
                true
            }
            Some(AtPort::BackingOut(gone)) => {
                #[allow(clippy::cast_precision_loss, reason = "a tick of a few hundred ms")]
                let gone = BACKING_MPS.mul_add(DEFAULT_TICK_DT_MS as f64 / 1_000.0, gone);
                let drive = self.bot.drive.as_ref().expect("the work it backs out of");
                let [.., entry, contact] = drive.route.as_slice() else {
                    unreachable!("a dock has a way out");
                };
                if gone < speed::distance(&site.places, contact, entry) {
                    self.at_port = Some(AtPort::BackingOut(gone));
                } else {
                    let entry = entry.clone();
                    self.leave_port(Some(entry));
                }
                true
            }
        }
    }

    /// Drives one tick of the work under way. The drive into a dock for a pick or a
    /// drop does not end the work, which goes on in the dock.
    fn drive_to_work(&mut self, site: &Site) -> bool {
        if !is_handling(&self.work.0) {
            return self.bot.drive_on(&site.places);
        }
        let Some(drive) = self.bot.drive.as_mut() else {
            return false;
        };
        let last = drive.route.len() - 1;
        // Once on the way into the dock the robot breaks nothing off.
        if drive.moving && drive.at + 1 == last {
            drive.cancelled = false;
        }
        let docked = Drive {
            task: drive.task,
            attempt: drive.attempt,
            route: drive.route.clone(),
            at: last,
            moving: false,
            released: last,
            cancelled: false,
        };
        let moved = self.bot.drive_on(&site.places);
        self.stay_docked(docked);
        moved
    }

    /// Takes back the end of the work `docked` that arriving in the dock gave, and
    /// starts the work there.
    fn stay_docked(&mut self, docked: Drive) {
        let arrived = self.bot.events.iter().position(|event| {
            matches!(event, RobotTaskEvent::TaskCompleted { task_id, .. } if *task_id == docked.task)
        });
        if let Some(arrived) = arrived {
            self.bot.events.remove(arrived);
            self.bot.drive = Some(docked);
            self.at_port = Some(AtPort::Working(self.handling));
        }
    }

    /// Ends the work at the port, the robot standing at `entry`, or where it worked.
    fn leave_port(&mut self, entry: Option<String>) {
        self.at_port = None;
        if let Some(entry) = entry {
            self.bot.at = entry;
        }
        self.bot.end(true);
    }

    /// Notes whether it moved, for how long it has stood under way.
    fn note_still(&mut self, at: (f64, f64)) {
        let moved = (at.0 - self.was.0).hypot(at.1 - self.was.1) > 1e-6;
        let waits = self.bot.drive.is_some() && self.at_port.is_none() && !moved;
        self.still = if waits { self.still + 1 } else { 0 };
        self.was = at;
    }

    /// Its body's corners at `at`, a little inside its sides.
    fn corners(&self, at: (f64, f64)) -> [(f64, f64); 4] {
        let (sin, cos) = self.theta.sin_cos();
        let long = self.body.length_m / 2.0 - TOUCH_M;
        let wide = self.body.width_m / 2.0 - TOUCH_M;
        [(long, wide), (-long, wide), (-long, -wide), (long, -wide)].map(|(l, w)| {
            (
                l.mul_add(cos, -w * sin) + at.0,
                l.mul_add(sin, w * cos) + at.1,
            )
        })
    }
}

/// Whether two bodies overlap: no side of either parts them.
fn overlap(a: &[(f64, f64); 4], b: &[(f64, f64); 4]) -> bool {
    let parted = |one: &[(f64, f64); 4], other: &[(f64, f64); 4]| {
        (0..2).any(|side| {
            let (from, to) = (one[side], one[side + 1]);
            let across = (from.1 - to.1, to.0 - from.0);
            let span = |body: &[(f64, f64); 4]| {
                body.iter()
                    .map(|p| p.0.mul_add(across.0, p.1 * across.1))
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), at| {
                        (low.min(at), high.max(at))
                    })
            };
            let ((a_low, a_high), (b_low, b_high)) = (span(one), span(other));
            a_high < b_low || b_high < a_low
        })
    };
    !parted(a, b) && !parted(b, a)
}

/// How a drive ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ending {
    /// Every order done, every robot standing.
    Done,
    /// Two robots on one node, head-on on a link, or touching.
    Met,
    /// Nobody moves, with work left.
    Stuck,
    /// Still moving after [`LONGEST`].
    CutOff,
}

/// What one drive came to.
struct Drove {
    number: u64,
    ending: Ending,
    ticks: u32,
    orders: usize,
    done: usize,
    /// All of it, for the file the drives are written to.
    record: Value,
    /// What the fleet sent and the robots did, a line each.
    log: Vec<String>,
}

/// What a drive's number picks.
struct Picked {
    walkers: Vec<Walker>,
    /// Each order's tick and flow, the latest first.
    orders: Vec<(u32, usize)>,
    at_wait_nodes: bool,
    orders_a_robot: usize,
}

/// A node for each of the seed's robots to start at, one it may stand at: a wait node
/// that takes its model, or any node outside the zones and [`START_APART_M`] from the
/// others' starts.
fn starts(site: &Site, dice: &mut Dice, at_wait_nodes: bool) -> Vec<String> {
    let in_a_zone = |n: &RouteNode| {
        site.seed
            .zones
            .iter()
            .any(|z| z.polygon.contains_point(n.position.x, n.position.y))
    };
    let mut free: Vec<&RouteNode> = site
        .seed
        .nodes
        .iter()
        .filter(|n| n.ends_moves() && !n.has_constraint("dock"))
        .filter(|n| {
            if at_wait_nodes {
                n.service_point
            } else {
                !in_a_zone(n)
            }
        })
        .collect();
    // Few wait nodes take some models, and others may have taken them all: drawn again.
    loop {
        dice.shuffle(&mut free);
        if let Some(taken) = seated(site, free.clone(), at_wait_nodes) {
            return taken;
        }
    }
}

/// The first of `free` each robot may start at, robot by robot; `None` when one is left
/// with none.
fn seated(site: &Site, mut free: Vec<&RouteNode>, at_wait_nodes: bool) -> Option<Vec<String>> {
    let mut taken: Vec<&RouteNode> = Vec::new();
    for (_, model, _) in &site.seed.robots {
        let fits = |n: &RouteNode| {
            if at_wait_nodes {
                return n.wait_models.is_empty() || n.wait_models.contains(model);
            }
            taken.iter().all(|t| {
                (t.position.x - n.position.x).hypot(t.position.y - n.position.y) >= START_APART_M
            })
        };
        let at = free.iter().position(|n| fits(n))?;
        taken.push(free.remove(at));
    }
    Some(taken.into_iter().map(|n| n.id.clone()).collect())
}

fn pick(site: &Site, number: u64) -> Picked {
    let mut dice = Dice(number);
    let at_wait_nodes = number.is_multiple_of(2);
    let orders_a_robot = [1, 2, 4][dice.below(3)];
    let mut walkers: Vec<Walker> = starts(site, &mut dice, at_wait_nodes)
        .into_iter()
        .zip(&site.seed.robots)
        .enumerate()
        .map(|(i, (node, ((_, _, theta), model, body)))| {
            // The bench names its robots for the life of the test.
            let name: &'static str = Box::leak(format!("R{:03}", i + 1).into_boxed_str());
            Walker {
                was: site.places[&node],
                bot: Bot {
                    name,
                    id: Uuid::from_u128(i as u128 + 1),
                    at: node,
                    legs: VecDeque::new(),
                    drive: None,
                    events: Vec::new(),
                    from: 0,
                    paused: false,
                    bodied: true,
                    rolling: Some(Rolling::new(dice.between(0.5, 1.5))),
                },
                model: model.clone(),
                body: *body,
                theta: *theta,
                handling: u32::try_from(50 + dice.below(100)).expect("a few ticks"),
                loaded: false,
                work: (String::new(), None),
                at_port: None,
                unrouted: false,
                still: 0,
            }
        })
        .collect();
    let count = walkers.len() * orders_a_robot;
    let total: f64 = site.flows.iter().map(|f| f.rate).sum();
    let mut orders: Vec<(u32, usize)> = (0..count)
        .map(|_| {
            // Two minutes for each order a robot is to do.
            let tick = u32::try_from(dice.below(600 * orders_a_robot)).expect("a tick");
            let mut at = dice.between(0.0, total);
            let flow = site.flows.iter().position(|f| {
                at -= f.rate;
                at < 0.0
            });
            (tick, flow.unwrap_or(0))
        })
        .collect();
    orders.sort_unstable_by(|a, b| b.cmp(a));
    dice.shuffle(&mut walkers);
    Picked {
        walkers,
        orders,
        at_wait_nodes,
        orders_a_robot,
    }
}

/// Two robots that meet, and how.
fn met(core: &FleetCore, site: &Site, walkers: &[Walker]) -> Option<Value> {
    let at: Vec<(f64, f64)> = walkers.iter().map(|w| w.position(site, core)).collect();
    let on: Vec<Option<(String, String, f64)>> = walkers.iter().map(|w| w.on_link(site)).collect();
    let pair = |how: &str, i: usize, j: usize| {
        let robot = |k: usize| {
            json!({
                "robot": walkers[k].bot.name,
                "at": [at[k].0, at[k].1],
                "theta": walkers[k].theta,
                "node": walkers[k].bot.at,
                "link": on[k].as_ref().map(|(from, to, _)| [from.clone(), to.clone()]),
                "at_port": walkers[k].at_port.is_some(),
                "route": walkers[k].bot.drive.as_ref().map(|d| d.route.clone()),
                "released": walkers[k].bot.drive.as_ref().map(|d| d.released),
            })
        };
        Some(json!({"how": how, "a": robot(i), "b": robot(j)}))
    };
    let reach = |w: &Walker| w.body.length_m.hypot(w.body.width_m) / 2.0;
    for i in 0..walkers.len() {
        for j in i + 1..walkers.len() {
            match (&on[i], &on[j]) {
                (None, None) if walkers[i].bot.at == walkers[j].bot.at => {
                    return pair("node", i, j);
                }
                (Some((from, to, _)), Some((back, ahead, _))) if from == ahead && to == back => {
                    return pair("head-on", i, j);
                }
                _ => {}
            }
            let apart = (at[i].0 - at[j].0).hypot(at[i].1 - at[j].1);
            if apart < reach(&walkers[i]) + reach(&walkers[j])
                && overlap(&walkers[i].corners(at[i]), &walkers[j].corners(at[j]))
            {
                return pair("bodies", i, j);
            }
        }
    }
    None
}

/// The robots `from` and all they wait for, one behind another: where each stands,
/// what it is doing, and whom the fleet has it wait for.
fn waits_of(core: &FleetCore, walkers: &[Walker], from: BTreeSet<Uuid>) -> Vec<Value> {
    let name = |id: &Uuid| {
        walkers
            .iter()
            .find(|w| w.bot.id == *id)
            .map_or("?", |w| w.bot.name)
    };
    let names = |ids: &[Uuid]| ids.iter().map(name).collect::<Vec<_>>();
    let mut wanted = from.clone();
    let mut follow: Vec<Uuid> = from.into_iter().collect();
    while let Some(id) = follow.pop() {
        let nodes = core.node_waits.get(&id).into_iter();
        let zones = core.traffic_waits.get(&id).into_iter().flatten();
        let held_by = nodes
            .flat_map(|wait| &wait.holders)
            .chain(zones.flat_map(|wait| wait.standing.iter().chain(&wait.granted)));
        for holder in held_by {
            if wanted.insert(*holder) {
                follow.push(*holder);
            }
        }
    }
    walkers
        .iter()
        .filter(|w| wanted.contains(&w.bot.id))
        .map(|w| {
            let id = w.bot.id;
            let node_wait = core.node_waits.get(&id).map(|wait| {
                let kind = match &wait.kind {
                    WaitKind::Node => "node",
                    WaitKind::Lane => "lane",
                    WaitKind::Shadow(_) => "shadow",
                };
                json!({"node": wait.node, "kind": kind, "holders": names(&wait.holders)})
            });
            let zone_waits: Vec<Value> = core
                .traffic_waits
                .get(&id)
                .into_iter()
                .flatten()
                .map(|wait| {
                    json!({
                        "zone": wait.zone,
                        "standing": names(&wait.standing),
                        "granted": names(&wait.granted),
                    })
                })
                .collect();
            json!({
                "robot": w.bot.name,
                "at": w.bot.at,
                "theta": w.theta,
                "work": w.work.0,
                "order": w.work.1,
                "at_port": w.at_port.is_some(),
                "loaded": w.loaded,
                "paused": w.bot.paused,
                "still_ticks": w.still,
                "drive": w.bot.drive.as_ref().map(|d| json!({
                    "route": d.route, "at": d.at, "released": d.released,
                    "attempt": d.attempt, "cancelled": d.cancelled, "on_link": d.moving,
                })),
                "node_wait": node_wait,
                "zone_waits": zone_waits,
                "ring": core.traffic_rings.get(&id).map(|ring| names(ring)),
            })
        })
        .collect()
}

/// Has the fleet take in the order `name` for a payload of `flow`.
fn submit(core: &mut FleetCore, flow: &Flow, name: &str) {
    let spec = OrderSpec::new(&flow.origin, &flow.destination, &flow.payload).with_steps(vec![
        OrderStep::new(StepKind::Pick, &flow.origin),
        OrderStep::new(StepKind::Drop, &flow.destination),
    ]);
    core.submit_order(Order::new(OrderSource::OrderSimulator, spec), name)
        .expect("an order the site can do");
}

/// Hands `walker` what the fleet sent it, noting all but releases.
fn hear(walker: &mut Walker, sent: &Interrupt, log: &mut Vec<String>, tick: u32) {
    match sent {
        Interrupt::Release {
            task_id,
            released_until,
            ..
        } => {
            let mine = |drive: &Drive| drive.task == *task_id;
            if walker.bot.drive.as_ref().is_some_and(mine) {
                walker.bot.let_go(*released_until as usize);
            }
        }
        Interrupt::CancelTask { task_id } => {
            log.push(format!("{tick} {} cancelled", walker.bot.name));
            if walker.at_port.is_none() {
                walker.bot.cancel(*task_id);
            }
        }
        other => {
            if matches!(other, Interrupt::Pause | Interrupt::Resume) {
                log.push(format!("{tick} {} {other:?}", walker.bot.name));
            }
            walker.bot.hear(other);
        }
    }
}

/// A drive under way: the orders not done yet, and what is counted as it goes.
#[derive(Default)]
struct Course {
    tick: u32,
    open: BTreeSet<String>,
    done: usize,
    cancels: u32,
    pauses: u32,
    /// The picks and drops sent with no route.
    unrouted: u32,
    /// The zones two robots were in at once, each with the ticks they were and how
    /// the later one came in.
    shared: BTreeMap<String, (u32, &'static str)>,
    /// The robots in each zone a tick ago.
    inside: BTreeMap<String, BTreeSet<&'static str>>,
    /// The robots that stood [`LONG_WAIT`], each with when and whom it waited for.
    long_waits: Vec<Value>,
    /// The longest any robot stood under way, in ticks, and which one.
    stood: (u32, &'static str),
    log: Vec<String>,
}

impl Course {
    /// Runs one tick of the fleet and the robots, and says whether anything moved.
    fn step(&mut self, core: &mut FleetCore, site: &Site, walkers: &mut [Walker]) -> bool {
        let tick = self.tick;
        let inputs: Vec<RobotInput> = walkers.iter_mut().map(|w| w.report(site, core)).collect();
        let decision = core.begin_tick(&inputs);
        let mut moved = false;
        for dispatch in &decision.dispatches {
            core.confirm_dispatch(dispatch.task_uuid, dispatch.robot_id);
            if let Some(walker) = walkers.iter_mut().find(|w| w.bot.id == dispatch.robot_id) {
                self.log.push(format!(
                    "{tick} {} sent {} {} {:?} until {:?}",
                    walker.bot.name,
                    dispatch.spec.task_type,
                    dispatch.spec.external_id.as_deref().unwrap_or("-"),
                    dispatch.spec.route,
                    dispatch.spec.released_until,
                ));
                walker.take(&dispatch.spec);
                self.unrouted += u32::from(walker.unrouted);
                moved = true;
            }
        }
        for told in &decision.interrupts {
            if let Some(walker) = walkers.iter_mut().find(|w| w.bot.id == told.robot_id) {
                hear(walker, &told.interrupt, &mut self.log, tick);
                self.cancels += u32::from(matches!(told.interrupt, Interrupt::CancelTask { .. }));
                self.pauses += u32::from(matches!(told.interrupt, Interrupt::Pause));
            }
        }
        core.finish_tick();
        for walker in &mut *walkers {
            moved |= walker.drive_on(site);
            walker.face(site, core);
            walker.note_still(walker.position(site, core));
            if walker.still > self.stood.0 {
                self.stood = (walker.still, walker.bot.name);
            }
            self.note_ended(walker);
        }
        self.note_shared(core, site, walkers);
        for walker in walkers.iter().filter(|w| w.still == LONG_WAIT) {
            let chain = waits_of(core, walkers, BTreeSet::from([walker.bot.id]));
            self.long_waits
                .push(json!({"tick": tick, "robot": walker.bot.name, "chain": chain}));
        }
        moved
    }

    /// Notes the zones two robots are in at once. A zone takes one at a time, but a
    /// robot backing out of a dock comes back unasked into the zone its entry node
    /// lies in.
    fn note_shared(&mut self, core: &FleetCore, site: &Site, walkers: &[Walker]) {
        let world = core.world.as_ref().expect("a world");
        let mut inside: BTreeMap<String, BTreeSet<&'static str>> = BTreeMap::new();
        for walker in walkers {
            let (x, y) = walker.position(site, core);
            for zone in world.zones_of(x, y) {
                inside
                    .entry(zone.to_owned())
                    .or_default()
                    .insert(walker.bot.name);
            }
        }
        for (zone, robots) in inside.iter().filter(|(_, robots)| robots.len() > 1) {
            let before = self.inside.get(zone);
            let came = walkers.iter().find(|w| {
                robots.contains(w.bot.name) && !before.is_some_and(|b| b.contains(w.bot.name))
            });
            let how = came.map(|w| {
                if w.at_port.is_some() {
                    "out of a dock"
                } else {
                    "on its way"
                }
            });
            let shared = self.shared.entry(zone.clone()).or_default();
            shared.0 += 1;
            if let Some(how) = how
                && shared.1 != "on its way"
            {
                shared.1 = how;
            }
        }
        self.inside = inside;
    }

    /// Notes the work of `walker` that ended this tick, and the order it was the last
    /// of.
    fn note_ended(&mut self, walker: &Walker) {
        for event in &walker.bot.events {
            let done = matches!(event, RobotTaskEvent::TaskCompleted { .. });
            self.log.push(format!(
                "{} {} {} {} at {}",
                self.tick,
                walker.bot.name,
                if done { "done" } else { "let go" },
                walker.work.0,
                walker.bot.at
            ));
            let dropped = Some(walker.work.0.as_str()) == StepKind::Drop.action_task_type();
            if done && dropped && walker.work.1.as_ref().is_some_and(|o| self.open.remove(o)) {
                self.done += 1;
            }
        }
    }
}

/// Drives the drive `number` on `site` to its end.
fn drive(site: &Site, number: u64) -> Drove {
    let mut picked = pick(site, number);
    let mut core = site.core(&picked.walkers);
    let total = picked.orders.len();
    let mut course = Course::default();
    let mut quiet = 0;
    let mut meeting = None;
    let ending = loop {
        while picked
            .orders
            .last()
            .is_some_and(|(from, _)| *from <= course.tick)
        {
            let (_, flow) = picked.orders.pop().expect("an order");
            let name = format!("S-{:04}", total - picked.orders.len());
            let flow = &site.flows[flow];
            course.log.push(format!(
                "{} order {name} {} -> {}",
                course.tick, flow.origin, flow.destination
            ));
            submit(&mut core, flow, &name);
            course.open.insert(name);
        }
        let moved = course.step(&mut core, site, &mut picked.walkers);
        meeting = met(&core, site, &picked.walkers).or(meeting);
        if meeting.is_some() {
            break Ending::Met;
        }
        quiet = if moved { 0 } else { quiet + 1 };
        if picked.orders.is_empty() {
            let standing = picked.walkers.iter().all(|w| w.bot.drive.is_none());
            if course.open.is_empty() && standing && quiet > 10 {
                break Ending::Done;
            }
            if quiet >= QUIET {
                break Ending::Stuck;
            }
        }
        course.tick += 1;
        if course.tick >= LONGEST {
            break Ending::CutOff;
        }
    };
    let alarms: Vec<Value> = core
        .active_alarms()
        .map(|alarm| {
            let robot = |w: &&Walker| w.bot.id.to_string() == alarm.source;
            let of = picked.walkers.iter().find(robot).map(|w| w.bot.name);
            json!({"code": alarm.code.as_str(), "of": of, "params": alarm.params})
        })
        .collect();
    let still_there = if ending == Ending::Done {
        Vec::new()
    } else {
        let under_way = picked.walkers.iter().filter(|w| w.bot.drive.is_some());
        waits_of(
            &core,
            &picked.walkers,
            under_way.map(|w| w.bot.id).collect(),
        )
    };
    let record = json!({
        "number": number,
        "ending": format!("{ending:?}"),
        "ticks": course.tick,
        "at_wait_nodes": picked.at_wait_nodes,
        "orders_a_robot": picked.orders_a_robot,
        "orders": total,
        "done": course.done,
        "cancels": course.cancels,
        "pauses": course.pauses,
        "stood_ticks": course.stood.0,
        "stood": course.stood.1,
        "shared_zones": course.shared,
        "unrouted": course.unrouted,
        "long_waits": course.long_waits,
        "alarms": alarms,
        "held": core.held().len(),
        "trace": format!("{:016x}", trace_of(&course.log)),
        "met": meeting,
        "left": still_there,
        "open": course.open.iter().take(20).collect::<Vec<_>>(),
    });
    Drove {
        number,
        ending,
        ticks: course.tick,
        orders: total,
        done: course.done,
        record,
        log: course.log,
    }
}

/// A number for all that is in `log` (FNV-1a): the same drive again gives the same.
fn trace_of(log: &[String]) -> u64 {
    log.iter()
        .flat_map(|line| line.bytes().chain(*b"\n"))
        .fold(0xCBF2_9CE4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3)
        })
}

/// A few robots at an order each get through their work on a seed's own network, and
/// the same number is the same drive, tick for tick: a drive that ends badly can be
/// driven again to see why.
#[test]
fn a_few_robots_get_through_their_orders_on_a_seed() {
    let site = Site::small();
    let on = &site;
    let drives: Vec<Drove> = std::thread::scope(|scope| {
        let under_way: Vec<_> = [3, 3, 12]
            .map(|number| scope.spawn(move || drive(on, number)))
            .into_iter()
            .collect();
        under_way
            .into_iter()
            .map(|drive| drive.join().expect("a drive"))
            .collect()
    });
    for drove in &drives {
        assert_eq!(drove.ending, Ending::Done, "{:#}", drove.record);
        assert_eq!(drove.done, site.seed.robots.len(), "{:#}", drove.record);
    }
    assert_eq!(drives[0].log, drives[1].log, "one number, one drive");
}

/// Drives the numbers `PROBE_DRIVES` names (`from..to`) on the seed at
/// `PROBE_SEED_DIR`, `PROBE_DRIVE_THREADS` at a time, and writes a line of JSON for
/// each to `PROBE_DRIVE_OUT`. With `PROBE_DRIVE_LOG`, a directory, each drive that did
/// not end well also leaves its log there, and a run of one drive always does.
/// Starts no more drives once two robots met in one, unless `PROBE_DRIVE_ON` is set.
#[test]
#[ignore = "drives on a seed named by PROBE_SEED_DIR for minutes"]
fn drives_on_a_seed() {
    use std::io::Write as _;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    let Some(site) = Site::read() else {
        eprintln!("PROBE_SEED_DIR not set");
        return;
    };
    let var = |name: &str| std::env::var(name).ok();
    let (from, to) = var("PROBE_DRIVES")
        .and_then(|range| {
            let (from, to) = range.split_once("..")?;
            Some((from.parse().ok()?, to.parse().ok()?))
        })
        .unwrap_or((0_u64, 100_u64));
    let threads = var("PROBE_DRIVE_THREADS")
        .and_then(|n| n.parse().ok())
        .unwrap_or(1_usize);
    let out = var("PROBE_DRIVE_OUT").map(|path| {
        std::sync::Mutex::new(std::fs::File::create(path).expect("a file to write to"))
    });
    let logs = var("PROBE_DRIVE_LOG").map(std::path::PathBuf::from);
    let keep_going = var("PROBE_DRIVE_ON").is_some();
    let (next, halted) = (AtomicU64::new(from), AtomicBool::new(false));
    let bad = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while !halted.load(Ordering::Relaxed) {
                    let number = next.fetch_add(1, Ordering::Relaxed);
                    if number >= to {
                        break;
                    }
                    let drove = drive(&site, number);
                    if let Some(out) = &out {
                        writeln!(out.lock().expect("the file"), "{}", drove.record)
                            .expect("written");
                    }
                    if let Some(dir) = &logs
                        && (drove.ending != Ending::Done || to - from == 1)
                    {
                        let path = dir.join(format!("drive-{number}.log"));
                        std::fs::write(path, drove.log.join("\n")).expect("written");
                    }
                    if drove.ending != Ending::Done {
                        bad.lock().expect("the list").push(format!(
                            "{}: {:?} after {} ticks, {}/{} orders",
                            drove.number, drove.ending, drove.ticks, drove.done, drove.orders
                        ));
                    }
                    if drove.ending == Ending::Met && !keep_going {
                        halted.store(true, Ordering::Relaxed);
                    }
                }
            });
        }
    });
    let mut bad = bad.into_inner().expect("the list");
    bad.sort();
    assert!(bad.is_empty(), "{} drives: {}", bad.len(), bad.join("\n"));
}
