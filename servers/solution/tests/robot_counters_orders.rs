//! Restores of a robot's counters (ADR-091) under shuffled event orders.
//!
//! A scene of controller replacements is played in an order a seeded random
//! walk picks among the events possible at each step: the held chain X, the
//! new controller Y, a second controller Z (new, a disk copy of Y, or an older
//! build), rows made and delivered by pull, by fill or late, restores and part
//! replacements asked, retried, answered or lost, links changing and hardware
//! values read blank for a while. The test keeps its own account of what each
//! controller did, independent of Solution, and checks Solution's state
//! against it after every event.
//!
//! A failing seed prints its scene and events, and the shortest event order
//! found that still fails. One seed is replayed, its events printed, with
//! `COUNTERS_ORDER_SEED`; `COUNTERS_ORDER_RUNS` sets how many seeds a sweep
//! plays.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! PROBE_REQUIRE_DB=1 cargo test -p probe-solution-server --features test-support \
//!     --test robot_counters_orders
//! COUNTERS_ORDER_SEED=17 cargo test ... --test robot_counters_orders -- --nocapture
//! ```
// Integration-test binary: a panic in a fixture helper *is* this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use probe_proto::fleet as pb;
use probe_solution_server::robot_counters::{
    RobotCountersView, fill_gap, pull_fleet, restores, robots_to_fill, view,
};
use prost::Message as _;
use rand::rngs::StdRng;
use rand::{Rng as _, SeedableRng as _};
use serde_json::json;
use sha2::{Digest as _, Sha256};
use uuid::Uuid;

mod common;
use common::stand_in_fleet::{RobotWrite, StandIn};
use common::{Fixture, Opts, fixture, name, request, role_token};

/// How many seeds a sweep plays by default, over the tests that share it.
const RUNS: u64 = 200;

/// How many events one seed plays.
const STEPS: usize = 36;

/// How many runs one shrink of a failing order may play.
const SHRINK_RUNS: usize = 300;

/// Properties Solution is known to break, each shown by an ignored replay
/// below: a sweep prints their breaks and goes on. Remove one once its replay
/// passes.
const KNOWN_BROKEN: &[&str] = &[];

// --- the scene ----------------------------------------------------------------

/// A controller that can be connected with the robot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Ctl {
    Y,
    Z,
}

impl Ctl {
    const fn index(self) -> usize {
        match self {
            Self::Y => 0,
            Self::Z => 1,
        }
    }
}

/// Who made a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Maker {
    X,
    Y,
    Z,
}

/// What the second controller is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Second {
    /// A new controller of its own chain.
    New,
    /// Y's disk, copied when the scene says, started on another PC.
    DiskCopy,
    /// A build that does not carry restores aimed at a controller: it answers
    /// them UNSUPPORTED and carries out part replacements without a target.
    OldBuild,
}

/// How a write's call goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Delivery {
    Answered,
    /// The robot carries it out; its answer is lost on the way back.
    AnswerLost,
    /// The request is lost on the way to the robot.
    RequestLost,
}

/// One step of a scene. Requests are named by label: the first use of a label
/// asks a new request, a later one retries it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Event {
    Connect(Ctl),
    Disconnect,
    /// The connected controller makes a report row, having counted `metres`.
    Report {
        metres: u8,
    },
    /// The `nth` row `maker` made is delivered by a pull.
    Pull {
        maker: Maker,
        nth: usize,
    },
    /// A pull that delivers no row, only the links.
    PullLinks,
    /// A fill, when the pull's round would list the robot.
    Fill,
    Restore {
        label: usize,
        delivery: Delivery,
    },
    Replace {
        label: usize,
        delivery: Delivery,
    },
    /// A controller's hardware value reads blank, or reads again.
    Host {
        ctl: Ctl,
        blank: bool,
    },
    /// Y's disk is copied, and the copy started as the second controller.
    CopyY,
}

/// What a seed fixes before its events.
#[derive(Clone, Debug)]
struct Scene {
    /// X made a fourth row before it was taken out, delivered only late.
    x4: bool,
    y_host: bool,
    second: Second,
    second_host: bool,
}

impl Scene {
    fn of(rng: &mut StdRng) -> Self {
        let second = match rng.gen_range(0..3) {
            0 => Second::New,
            1 => Second::DiskCopy,
            _ => Second::OldBuild,
        };
        Self {
            x4: rng.gen_bool(0.5),
            y_host: rng.gen_bool(0.7),
            second,
            second_host: rng.gen_bool(0.6),
        }
    }
}

// --- the account the test keeps -------------------------------------------------

/// Which chain a row goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Lineage {
    X,
    /// A controller's own chain, before any restore.
    Own,
    /// The chain a restore began.
    Restored(Uuid),
}

/// A row as made.
#[derive(Clone, Debug)]
struct Made {
    row: pb::RobotCountersRow,
    maker: Maker,
    nth: usize,
    identity: String,
    lineage: Lineage,
    /// The counts its odometer adds up, by id: each count made once.
    counts: Vec<usize>,
}

/// A controller's store.
#[derive(Clone, Debug)]
struct Store {
    maker: Maker,
    old_build: bool,
    identity: String,
    host: String,
    blank: bool,
    /// The chain it goes on now, oldest first: what it answers a fill from.
    chain: Vec<pb::RobotCountersRow>,
    lineage: Lineage,
    restored: Option<Uuid>,
    /// The rows of each command carried out, by request id.
    commands: HashMap<String, Vec<pb::RobotCountersRow>>,
    /// The counts a copy added.
    base: Vec<usize>,
    /// The counts its disk counted, a copied disk's with it.
    own: Vec<usize>,
    lift: f64,
    lift_serial: Option<String>,
}

impl Store {
    fn new(maker: Maker, host: String, old_build: bool) -> Self {
        Self {
            maker,
            old_build,
            identity: Uuid::new_v4().to_string(),
            host,
            blank: false,
            chain: Vec::new(),
            lineage: Lineage::Own,
            restored: None,
            commands: HashMap::new(),
            base: Vec::new(),
            own: Vec::new(),
            lift: 0.0,
            lift_serial: None,
        }
    }

    /// The hardware value it reads now.
    fn reading(&self) -> String {
        if self.blank {
            String::new()
        } else {
            self.host.clone()
        }
    }

    /// Its answer to a write meant for `target` when that is not this
    /// controller: chain identity and hardware value compare as given.
    fn wrong(&self, target: Option<&pb::RobotCountersTarget>) -> Option<Answer> {
        let target = target.cloned().unwrap_or_default();
        (target.chain_id.is_empty()
            || target.chain_id != self.identity
            || target.host_id != self.reading())
        .then(|| pb::RobotCountersWriteResponse {
            outcome: pb::RobotCountersOutcome::WrongController.into(),
            reason: "the write is meant for another controller".to_owned(),
            answered_chain_id: self.identity.clone(),
            answered_host_id: self.reading(),
            ..Default::default()
        })
    }

    /// Why a copy may not be added to this store, as the store refuses it.
    fn refuses(&self, copy_hash: &[u8], copy_id: Option<&str>, first_hash: Option<&[u8]>) -> bool {
        if self.restored.is_some() || self.chain.iter().any(|r| r.kind != "report") {
            return true;
        }
        if self.chain.iter().any(|r| r.hash == copy_hash) {
            return true;
        }
        if copy_id.is_some_and(|id| id == self.identity) {
            return true;
        }
        if copy_id.is_some() && !self.chain.is_empty() {
            return false;
        }
        let Some(first_hash) = first_hash else {
            return true;
        };
        self.chain.first().is_some_and(|r| r.hash == first_hash)
    }
}

/// What a controller announces of itself, as the fleet lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Announce {
    chain_id: String,
    host_id: String,
    restore_target: bool,
    /// The controller had carried a restore out when it announced this.
    restored: bool,
}

type Answer = pb::RobotCountersWriteResponse;

/// The test's account of the scene.
#[derive(Clone, Debug)]
struct World {
    robot: Uuid,
    scene: Scene,
    /// Each count's metres, by id.
    counts: Vec<f64>,
    made: Vec<Made>,
    /// X's rows, the fourth only when the scene has it.
    x_rows: Vec<pb::RobotCountersRow>,
    stores: [Option<Store>; 2],
    connected: Option<Ctl>,
    /// The link Solution read last; `None` while none is connected.
    pulled: Option<Announce>,
    /// Restores carried out, by request: by whom and for which chain.
    applied: HashMap<Uuid, (Ctl, String)>,
    /// Restores their target refused.
    refused: HashSet<Uuid>,
    delivery: Delivery,
    /// The rows of the last write carried out, answered or not.
    last_done: Vec<pb::RobotCountersRow>,
    restore_labels: HashMap<usize, Uuid>,
    replace_labels: HashMap<usize, Uuid>,
    clock: i64,
    /// Whether Solution offered a restore at the last check: a new restore
    /// is picked more often then.
    restorable: bool,
    /// What the run reached, for the sweep's tally.
    reached: BTreeSet<String>,
}

fn seal(kind: &str, body: &pb::CountersBody) -> pb::RobotCountersRow {
    let bytes = body.encode_to_vec();
    pb::RobotCountersRow {
        robot_id: body.robot_id.clone(),
        seq: body.seq,
        kind: kind.to_owned(),
        hash: Sha256::digest(&bytes).to_vec(),
        body: bytes,
        fleet_received_at_ms: 1_765_000_000_500,
    }
}

fn counter(item: &str, value: f64, unit: &str) -> pb::CounterValue {
    pb::CounterValue {
        item: item.to_owned(),
        value,
        unit: unit.to_owned(),
        source: "robot".to_owned(),
    }
}

fn outcome(outcome: pb::RobotCountersOutcome, reason: &str) -> Answer {
    pb::RobotCountersWriteResponse {
        outcome: outcome.into(),
        reason: reason.to_owned(),
        ..Default::default()
    }
}

fn done(rows: Vec<pb::RobotCountersRow>) -> Answer {
    pb::RobotCountersWriteResponse {
        outcome: pb::RobotCountersOutcome::Done.into(),
        rows,
        ..Default::default()
    }
}

impl World {
    fn new(robot: Uuid, scene: Scene) -> Self {
        let x_identity = Uuid::new_v4().to_string();
        let second = match scene.second {
            Second::New => Some(Store::new(Maker::Z, host_value(scene.second_host), false)),
            Second::OldBuild => Some(Store::new(Maker::Z, String::new(), true)),
            Second::DiskCopy => None,
        };
        let mut world = Self {
            robot,
            counts: vec![100.0, 1.0, 1.0, 1.0],
            made: Vec::new(),
            x_rows: Vec::new(),
            stores: [
                Some(Store::new(Maker::Y, host_value(scene.y_host), false)),
                second,
            ],
            scene,
            connected: None,
            pulled: None,
            applied: HashMap::new(),
            refused: HashSet::new(),
            delivery: Delivery::Answered,
            last_done: Vec::new(),
            restore_labels: HashMap::new(),
            replace_labels: HashMap::new(),
            clock: 1_765_000_000_000,
            restorable: false,
            reached: BTreeSet::new(),
        };
        let rows: u64 = if world.scene.x4 { 4 } else { 3 };
        let mut prev = vec![0; 32];
        for seq in 1..=rows {
            let counts: Vec<usize> = (0..usize::try_from(seq).unwrap()).collect();
            let body = pb::CountersBody {
                seq,
                prev_hash: prev.clone(),
                robot_id: robot.to_string(),
                taken_ms: world.tick(),
                robot: vec![counter("odometer", world.metres(&counts), "m")],
                parts: vec![pb::PartCounters {
                    name: "lift".to_owned(),
                    serial: None,
                    values: vec![counter("strokes", 9.0, "count")],
                }],
                request_id: String::new(),
                chain_id: x_identity.clone(),
                host_id: String::new(),
            };
            let row = seal("report", &body);
            prev.clone_from(&row.hash);
            world.x_rows.push(row.clone());
            world.made.push(Made {
                row,
                maker: Maker::X,
                nth: counts.len() - 1,
                identity: x_identity.clone(),
                lineage: Lineage::X,
                counts,
            });
        }
        world
    }

    fn tick(&mut self) -> i64 {
        self.clock += 1;
        self.clock
    }

    fn metres(&self, counts: &[usize]) -> f64 {
        counts.iter().map(|c| self.counts[*c]).sum()
    }

    fn store(&self, ctl: Ctl) -> Option<&Store> {
        self.stores[ctl.index()].as_ref()
    }

    fn store_mut(&mut self, ctl: Ctl) -> &mut Store {
        self.stores[ctl.index()]
            .as_mut()
            .expect("the controller exists")
    }

    /// What the connected controller announces, as the fleet lists it now.
    fn announce(&self) -> Option<Announce> {
        let store = self.store(self.connected?)?;
        Some(if store.old_build {
            Announce {
                chain_id: String::new(),
                host_id: String::new(),
                restore_target: false,
                restored: store.restored.is_some(),
            }
        } else {
            Announce {
                chain_id: store.identity.clone(),
                host_id: store.reading(),
                restore_target: true,
                restored: store.restored.is_some(),
            }
        })
    }

    /// A row `ctl` makes now, going on its chain: of `kind`, for `request_id`.
    fn append(&mut self, ctl: Ctl, kind: &str, request_id: &str) -> pb::RobotCountersRow {
        let taken_ms = self.tick();
        let robot = self.robot.to_string();
        let store = self.store(ctl).expect("the controller exists");
        let (seq, prev_hash) = store
            .chain
            .last()
            .map_or((1, vec![0; 32]), |r| (r.seq + 1, r.hash.clone()));
        let counts: Vec<usize> = store.base.iter().chain(&store.own).copied().collect();
        let body = pb::CountersBody {
            seq,
            prev_hash,
            robot_id: robot,
            taken_ms,
            robot: vec![counter("odometer", self.metres(&counts), "m")],
            parts: vec![pb::PartCounters {
                name: "lift".to_owned(),
                serial: store.lift_serial.clone(),
                values: vec![counter("strokes", store.lift, "count")],
            }],
            request_id: request_id.to_owned(),
            chain_id: store.identity.clone(),
            host_id: store.reading(),
        };
        let row = seal(kind, &body);
        let (maker, identity, lineage) =
            (store.maker, store.identity.clone(), store.lineage.clone());
        self.store_mut(ctl).chain.push(row.clone());
        self.keep(row.clone(), maker, identity, lineage, counts);
        row
    }

    fn keep(
        &mut self,
        row: pb::RobotCountersRow,
        maker: Maker,
        identity: String,
        lineage: Lineage,
        counts: Vec<usize>,
    ) {
        let nth = self.made.iter().filter(|m| m.maker == maker).count();
        self.made.push(Made {
            row,
            maker,
            nth,
            identity,
            lineage,
            counts,
        });
    }

    fn report(&mut self, ctl: Ctl, metres: u8) {
        self.counts.push(f64::from(metres));
        let count = self.counts.len() - 1;
        let store = self.store_mut(ctl);
        store.own.push(count);
        store.lift += 1.0;
        self.append(ctl, "report", "");
    }

    /// The connected controller's answer to `write`, as the call delivers it.
    fn answer(&mut self, write: &RobotWrite) -> Answer {
        let Some(ctl) = self.connected else {
            return outcome(pb::RobotCountersOutcome::NotConnected, "not heard");
        };
        if self.delivery == Delivery::RequestLost {
            return outcome(pb::RobotCountersOutcome::Failed, "the request was lost");
        }
        let answer = match write {
            RobotWrite::Restore(request) => self.restore(ctl, request),
            RobotWrite::ReplacePart(request) => self.replace(ctl, request),
            RobotWrite::Baseline(_) => outcome(pb::RobotCountersOutcome::Unsupported, "no"),
        };
        if answer.outcome() == pb::RobotCountersOutcome::Done {
            self.last_done.clone_from(&answer.rows);
        }
        self.reached
            .insert(format!("robot answered {:?}", answer.outcome()));
        if self.delivery == Delivery::AnswerLost {
            return outcome(pb::RobotCountersOutcome::Failed, "the answer was lost");
        }
        answer
    }

    /// A restore, as the controller `ctl` carries it out or refuses it.
    fn restore(&mut self, ctl: Ctl, request: &pb::RestoreRobotCountersRequest) -> Answer {
        let refused = |why: &str| outcome(pb::RobotCountersOutcome::Refused, why);
        let store = self.store(ctl).expect("the controller exists");
        if store.old_build {
            return outcome(pb::RobotCountersOutcome::Unsupported, "an older build");
        }
        if let Some(rows) = store.commands.get(&request.request_id) {
            return done(rows.clone());
        }
        if let Some(wrong) = store.wrong(request.target.as_ref()) {
            return wrong;
        }
        let request_id = Uuid::parse_str(&request.request_id).expect("a request id");
        let head = request.head.clone().unwrap_or_default();
        if Sha256::digest(&head.body).as_slice() != head.hash {
            return refused("the copy does not hash");
        }
        let Ok(body) = pb::CountersBody::decode(head.body.as_slice()) else {
            return refused("the copy does not read");
        };
        if body.seq != head.seq || body.robot_id != self.robot.to_string() {
            return refused("the copy is not this robot's row");
        }
        let copy_id = match (request.copy_chain_id.as_str(), body.chain_id.as_str()) {
            ("", "") => None,
            (named, "") | ("", named) => Some(named.to_owned()),
            (named, carried) if named == carried => Some(named.to_owned()),
            _ => return refused("the copy is not of the chain named"),
        };
        if Uuid::parse_str(&request.continue_chain_id).is_err() {
            return refused("no identity to go on with");
        }
        if store.refuses(
            &head.hash,
            copy_id.as_deref(),
            request.first_hash.as_deref(),
        ) {
            self.refused.insert(request_id);
            return refused("the store refuses the copy");
        }
        let target_chain = request.target.clone().unwrap_or_default().chain_id;
        let copy = self
            .made
            .iter()
            .find(|m| m.row.hash == head.hash)
            .expect("a copy is a row the scene made")
            .clone();
        let (copy_lift, copy_serial) = body
            .parts
            .first()
            .map_or((0.0, None), |p| (p.values[0].value, p.serial.clone()));
        let taken_ms = self.tick();
        let store = self.store_mut(ctl);
        let differs = matches!((&store.lift_serial, &copy_serial), (Some(a), Some(b)) if a != b);
        if !differs {
            store.lift += copy_lift;
            if store.lift_serial.is_none() {
                store.lift_serial = copy_serial;
            }
        }
        store.base.clone_from(&copy.counts);
        store.identity.clone_from(&request.continue_chain_id);
        store.lineage = Lineage::Restored(request_id);
        store.restored = Some(request_id);
        let counts: Vec<usize> = store.base.iter().chain(&store.own).copied().collect();
        let (serial, lift, host, maker) = (
            store.lift_serial.clone(),
            store.lift,
            store.reading(),
            store.maker,
        );
        let body = pb::CountersBody {
            seq: head.seq + 1,
            prev_hash: head.hash.clone(),
            robot_id: self.robot.to_string(),
            taken_ms,
            robot: vec![counter("odometer", self.metres(&counts), "m")],
            parts: vec![pb::PartCounters {
                name: "lift".to_owned(),
                serial,
                values: vec![counter("strokes", lift, "count")],
            }],
            request_id: request.request_id.clone(),
            chain_id: request.continue_chain_id.clone(),
            host_id: host,
        };
        let row = seal("restored", &body);
        let store = self.store_mut(ctl);
        store.chain = vec![row.clone()];
        store
            .commands
            .insert(request.request_id.clone(), vec![row.clone()]);
        self.keep(
            row.clone(),
            maker,
            request.continue_chain_id.clone(),
            Lineage::Restored(request_id),
            counts,
        );
        self.applied.insert(request_id, (ctl, target_chain));
        done(vec![row])
    }

    /// A part replacement, as the controller `ctl` carries it out. An older
    /// build does not read the target.
    fn replace(&mut self, ctl: Ctl, request: &pb::ReplaceRobotPartRequest) -> Answer {
        let store = self.store(ctl).expect("the controller exists");
        if let Some(rows) = store.commands.get(&request.request_id) {
            return done(rows.clone());
        }
        if !store.old_build
            && let Some(wrong) = store.wrong(request.target.as_ref())
        {
            return wrong;
        }
        let store = self.store_mut(ctl);
        store.lift = 0.0;
        store.lift_serial.clone_from(&request.serial);
        let row = self.append(ctl, "part_replaced", &request.request_id);
        self.store_mut(ctl)
            .commands
            .insert(request.request_id.clone(), vec![row.clone()]);
        done(vec![row])
    }

    fn row_of(&self, maker: Maker, nth: usize) -> Option<&Made> {
        self.made.iter().find(|m| m.maker == maker && m.nth == nth)
    }

    fn made_by_hash(&self, hash: &[u8]) -> Option<&Made> {
        self.made.iter().find(|m| m.row.hash == hash)
    }

    fn enabled(&self, event: &Event) -> bool {
        match event {
            Event::Connect(ctl) => self.store(*ctl).is_some() && self.connected != Some(*ctl),
            Event::Disconnect | Event::Report { .. } => self.connected.is_some(),
            Event::Pull { maker, nth } => self.row_of(*maker, *nth).is_some(),
            Event::Host { ctl, blank } => self
                .store(*ctl)
                .is_some_and(|s| !s.old_build && s.blank != *blank && !s.host.is_empty()),
            Event::CopyY => self.scene.second == Second::DiskCopy && self.stores[1].is_none(),
            Event::PullLinks | Event::Fill | Event::Restore { .. } | Event::Replace { .. } => true,
        }
    }

    /// Y's disk copied and started on another PC as the second controller.
    fn copy_y(&mut self) {
        let mut copy = self.store(Ctl::Y).expect("Y").clone();
        copy.maker = Maker::Z;
        copy.blank = false;
        // Two PCs that both read no hardware value cannot be told apart.
        copy.host = if self.scene.second_host || copy.host.is_empty() {
            Uuid::new_v4().to_string()
        } else {
            String::new()
        };
        self.stores[1] = Some(copy);
    }
}

fn host_value(reads: bool) -> String {
    if reads {
        Uuid::new_v4().to_string()
    } else {
        String::new()
    }
}

/// Picks the next event among those possible now.
fn pick(world: &World, rng: &mut StdRng, pulled: &HashSet<Vec<u8>>) -> Event {
    let mut choices: Vec<(u32, Event)> = Vec::new();
    let first = world.connected.is_none() && world.made.len() == world.x_rows.len();
    for ctl in [Ctl::Y, Ctl::Z] {
        let weight = if first && ctl == Ctl::Y { 30 } else { 3 };
        choices.push((weight, Event::Connect(ctl)));
        let blank = !world.store(ctl).is_some_and(|s| s.blank);
        choices.push((1, Event::Host { ctl, blank }));
    }
    choices.push((1, Event::Disconnect));
    choices.push((
        5,
        Event::Report {
            metres: rng.gen_range(1..=5),
        },
    ));
    let fresh: Vec<&Made> = world
        .made
        .iter()
        .filter(|m| !pulled.contains(&m.row.hash))
        .collect();
    let any: Vec<&Made> = world.made.iter().collect();
    let from = if !fresh.is_empty() && rng.gen_bool(0.8) {
        fresh
    } else {
        any
    };
    let row = from[rng.gen_range(0..from.len())];
    choices.push((
        6,
        Event::Pull {
            maker: row.maker,
            nth: row.nth,
        },
    ));
    choices.push((1, Event::PullLinks));
    choices.push((2, Event::Fill));
    let delivery = match rng.gen_range(0..20) {
        0..10 => Delivery::Answered,
        10..18 => Delivery::AnswerLost,
        _ => Delivery::RequestLost,
    };
    let restores = world.restore_labels.len();
    choices.push((
        if world.restorable { 6 } else { 1 },
        Event::Restore {
            label: restores,
            delivery,
        },
    ));
    if restores > 0 {
        choices.push((
            3,
            Event::Restore {
                label: rng.gen_range(0..restores),
                delivery,
            },
        ));
    }
    let replaces = world.replace_labels.len();
    if replaces < 2 {
        choices.push((
            1,
            Event::Replace {
                label: replaces,
                delivery,
            },
        ));
    }
    if replaces > 0 {
        choices.push((
            1,
            Event::Replace {
                label: rng.gen_range(0..replaces),
                delivery,
            },
        ));
    }
    choices.push((2, Event::CopyY));
    choices.retain(|(_, e)| world.enabled(e));
    let total: u32 = choices.iter().map(|(w, _)| w).sum();
    let mut roll = rng.gen_range(0..total);
    for (weight, event) in choices {
        if roll < weight {
            return event;
        }
        roll -= weight;
    }
    unreachable!("a choice is always picked")
}

// --- running a scene --------------------------------------------------------------

/// What a test's runs share.
struct Ctx {
    fx: Fixture,
    fleet: StandIn,
    url: String,
    manager: String,
    solution: Uuid,
    /// The run under way, which the stand-in robot answers from.
    world: Arc<Mutex<Option<World>>>,
}

/// The head as stored: its number, hash, the chain's state and reason, and
/// the held chain's identity.
type HeadRead = (
    Option<i64>,
    Option<Vec<u8>>,
    String,
    Option<String>,
    Option<String>,
);

/// A property broken, and where.
#[derive(Clone, Debug)]
struct Broken {
    property: &'static str,
    detail: String,
    step: usize,
}

/// Where a run's events come from.
enum Source {
    Seeded(Box<StdRng>),
    Fixed(Vec<Event>),
}

struct Played {
    events: Vec<Event>,
    broken: Option<Broken>,
    /// The first break of each property in [`KNOWN_BROKEN`].
    known: Vec<Broken>,
    reached: BTreeSet<String>,
}

fn broke(property: &'static str, detail: String) -> Broken {
    Broken {
        property,
        detail,
        step: 0,
    }
}

impl Ctx {
    async fn new(tag: &str) -> Option<Self> {
        let fx = fixture().await?;
        let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
        let manager = role_token(&fx, &format!("orders-{tag}-manager"), "Manager").await;
        let solution = running_solution(&fx, &url).await;
        let world: Arc<Mutex<Option<World>>> = Arc::new(Mutex::new(None));
        let answering = Arc::clone(&world);
        fleet.answer_writes(Arc::new(move |write| {
            let mut world = answering.lock().unwrap();
            world.as_mut().expect("a run under way").answer(write)
        }));
        Some(Self {
            fx,
            fleet,
            url,
            manager,
            solution,
            world,
        })
    }

    fn snapshot(&self) -> World {
        self.world.lock().unwrap().clone().expect("a run under way")
    }

    fn with<T>(&self, f: impl FnOnce(&mut World) -> T) -> T {
        f(self
            .world
            .lock()
            .unwrap()
            .as_mut()
            .expect("a run under way"))
    }

    /// Lists the connected controller with the stand-in fleet as the world has
    /// it now.
    fn list_link(&self, robot: Uuid) {
        match self.snapshot().announce() {
            Some(a) => self
                .fleet
                .hold_link(robot, &a.chain_id, &a.host_id, a.restore_target),
            None => self.fleet.drop_link(robot),
        }
    }

    async fn pull(&self, robot: Uuid, rows: Vec<pb::RobotCountersRow>) {
        self.list_link(robot);
        self.fleet.hold_counters(rows);
        pull_fleet(&self.fx.pool, &self.url, &[robot], &[])
            .await
            .expect("pulled");
        let announce = self.snapshot().announce();
        self.with(|w| w.pulled = announce);
    }

    async fn post(&self, uri: &str, body: serde_json::Value) -> common::Reply {
        request(
            &self.fx.app,
            "POST",
            uri,
            Some(body),
            Opts {
                token: Some(&self.manager),
                ..Opts::default()
            },
        )
        .await
    }

    /// Plays `scene` with events from `source`. A run stops at the first
    /// property broken; one of [`KNOWN_BROKEN`] is noted and the run goes on,
    /// unless `strict`.
    async fn play(&self, scene: &Scene, mut source: Source, strict: bool) -> Played {
        let robot = seed_robot(&self.fx).await;
        sqlx::query("UPDATE solutions SET robot_assignments = $2 WHERE id = $1")
            .bind(self.solution)
            .bind(json!([{ "instances": [robot.to_string()] }]))
            .execute(&self.fx.pool)
            .await
            .expect("the robot assigned");
        *self.world.lock().unwrap() = Some(World::new(robot, scene.clone()));
        let x_rows = self.snapshot().x_rows[..3].to_vec();
        self.pull(robot, x_rows).await;
        let mut played = Played {
            events: Vec::new(),
            broken: None,
            known: Vec::new(),
            reached: BTreeSet::new(),
        };
        let mut pulled: HashSet<Vec<u8>> = HashSet::new();
        let mut fixed = 0;
        loop {
            let event = match &mut source {
                Source::Seeded(rng) => {
                    if played.events.len() >= STEPS {
                        break;
                    }
                    pick(&self.snapshot(), rng, &pulled)
                }
                Source::Fixed(events) => {
                    let Some(event) = events.get(fixed).cloned() else {
                        break;
                    };
                    fixed += 1;
                    if !self.snapshot().enabled(&event) {
                        continue;
                    }
                    event
                }
            };
            played.events.push(event.clone());
            let mut found = self.step(robot, &event, &mut pulled).await;
            found.extend(self.check(robot).await);
            let step = played.events.len();
            for mut broken in found {
                broken.step = step;
                if !strict && KNOWN_BROKEN.contains(&broken.property) {
                    if !played.known.iter().any(|k| k.property == broken.property) {
                        played.known.push(broken);
                    }
                } else if played.broken.is_none() {
                    played.broken = Some(broken);
                }
            }
            if played.broken.is_some() {
                break;
            }
        }
        played.reached = self.snapshot().reached;
        *self.world.lock().unwrap() = None;
        played
    }

    async fn step(&self, robot: Uuid, event: &Event, pulled: &mut HashSet<Vec<u8>>) -> Vec<Broken> {
        let mut found = Vec::new();
        match event {
            Event::Connect(ctl) => self.with(|w| w.connected = Some(*ctl)),
            Event::Disconnect => self.with(|w| w.connected = None),
            Event::Report { metres } => self.with(|w| {
                let ctl = w.connected.expect("connected");
                w.report(ctl, *metres);
            }),
            Event::Host { ctl, blank } => self.with(|w| w.store_mut(*ctl).blank = *blank),
            Event::CopyY => self.with(World::copy_y),
            Event::Pull { maker, nth } => {
                let row = self
                    .snapshot()
                    .row_of(*maker, *nth)
                    .expect("enabled")
                    .row
                    .clone();
                pulled.insert(row.hash.clone());
                self.pull(robot, vec![row]).await;
            }
            Event::PullLinks => self.pull(robot, Vec::new()).await,
            Event::Fill => {
                let world = self.snapshot();
                let listed = robots_to_fill(&self.fx.pool, &[robot])
                    .await
                    .expect("listed")
                    .contains(&robot);
                if let Some(ctl) = world.connected
                    && listed
                {
                    let chain = world.store(ctl).expect("connected").chain.clone();
                    self.list_link(robot);
                    self.fleet.hold_chain(robot, chain);
                    // A fill the robot does not answer is tried next round.
                    let _ = fill_gap(&self.fx.pool, &self.url, robot).await;
                }
            }
            Event::Restore { label, delivery } => {
                let request_id = self.with(|w| {
                    w.delivery = *delivery;
                    w.last_done.clear();
                    *w.restore_labels.entry(*label).or_insert_with(Uuid::new_v4)
                });
                let reply = self
                    .post(
                        &format!("/api/v1/robot-instances/{robot}/counters/restore"),
                        json!({ "request_id": request_id }),
                    )
                    .await;
                found.extend(self.written(robot, &reply).await);
            }
            Event::Replace { label, delivery } => {
                let request_id = self.with(|w| {
                    w.delivery = *delivery;
                    w.last_done.clear();
                    *w.replace_labels.entry(*label).or_insert_with(Uuid::new_v4)
                });
                let reply = self
                    .post(
                        &format!("/api/v1/robot-instances/{robot}/counters/part-replacements"),
                        json!({ "part": "lift", "serial": format!("L-{label}"),
                                "request_id": request_id }),
                    )
                    .await;
                found.extend(self.written(robot, &reply).await);
            }
        }
        self.list_link(robot);
        found
    }

    /// A write the API answered done has its row in the chain held. A row kept
    /// apart under a restore whose outcome is unknown is neither done nor a
    /// failure known as final: it may still join the chain, so the answer says
    /// to ask again.
    async fn written(&self, robot: Uuid, reply: &common::Reply) -> Option<Broken> {
        assert!(
            reply.status == StatusCode::OK
                || reply.status == StatusCode::CONFLICT
                || reply.status == StatusCode::UNPROCESSABLE_ENTITY,
            "an answer the console words: {} {}",
            reply.status,
            reply.body
        );
        let Some(last) = self.snapshot().last_done.last().cloned() else {
            return (reply.status == StatusCode::OK).then(|| {
                broke(
                    "written_row_in_chain",
                    format!("answered 200 with no row carried out: {}", reply.body),
                )
            });
        };
        let verdict: Option<String> = sqlx::query_scalar(
            "SELECT verdict FROM robot_counter_rows
              WHERE robot_instance_id = $1 AND hash = $2 ORDER BY id LIMIT 1",
        )
        .bind(robot)
        .bind(&last.hash)
        .fetch_optional(&self.fx.pool)
        .await
        .expect("verdict");
        let pending: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM robot_counter_rows w
                              JOIN robot_counter_restores r
                                ON r.robot_instance_id = w.robot_instance_id
                               AND r.continue_chain_id = w.chain_id
                             WHERE w.robot_instance_id = $1 AND w.hash = $2
                               AND w.verdict = 'held' AND r.outcome = 'sent')",
        )
        .bind(robot)
        .bind(&last.hash)
        .fetch_one(&self.fx.pool)
        .await
        .expect("the restore the row is kept under");
        if pending
            && (reply.status != StatusCode::CONFLICT
                || reply.body["reason_code"] == "robot_counters_row_refused")
        {
            return Some(broke(
                "written_pending_is_unknown",
                format!(
                    "its {} row {} waits under a restore not settled, answered {} {}",
                    last.kind, last.seq, reply.status, reply.body
                ),
            ));
        }
        if reply.status != StatusCode::OK {
            return None;
        }
        match verdict.as_deref() {
            Some("verified" | "unverified") => None,
            other => Some(broke(
                "written_row_in_chain",
                format!(
                    "answered 200 but its {} row {} is kept as {other:?}",
                    last.kind, last.seq
                ),
            )),
        }
    }

    /// Every property, against the world as the test has it now.
    #[allow(
        clippy::too_many_lines,
        reason = "one property after another, each a short block read in order"
    )]
    async fn check(&self, robot: Uuid) -> Vec<Broken> {
        let mut found = Vec::new();
        let world = self.snapshot();
        let pool = &self.fx.pool;
        let head: HeadRead = sqlx::query_as(
            "SELECT seq, hash, chain, mismatch_reason, chain_id FROM robot_counters
                  WHERE robot_instance_id = $1",
        )
        .bind(robot)
        .fetch_one(pool)
        .await
        .expect("head");
        let (_, head_hash, chain, reason, held_identity) = head;
        let rows: Vec<(i64, Vec<u8>, String, Option<String>)> = sqlx::query_as(
            "SELECT seq, hash, verdict, chain_id FROM robot_counter_rows
              WHERE robot_instance_id = $1 ORDER BY id",
        )
        .bind(robot)
        .fetch_all(pool)
        .await
        .expect("rows");
        let asked: Vec<(Uuid, String, Vec<Uuid>)> = sqlx::query_as(
            "SELECT request_id, outcome, unknown_before FROM robot_counter_restores
              WHERE robot_instance_id = $1 ORDER BY id",
        )
        .bind(robot)
        .fetch_all(pool)
        .await
        .expect("restores");
        let link = restores::link(pool, robot).await.expect("link");
        let shown = view(pool, robot).await.expect("view").expect("the robot");
        let in_chain = |hash: &[u8]| {
            rows.iter()
                .any(|(_, h, v, _)| h == hash && (v == "verified" || v == "unverified"))
        };
        let restored_row_held = |request: Uuid| {
            world.made.iter().any(|m| {
                m.row.kind == "restored"
                    && m.lineage == Lineage::Restored(request)
                    && in_chain(&m.row.hash)
            })
        };

        // Late refusals and late rows never change which controller Solution
        // treats as connected: only a pull does.
        let read = link
            .filter(|l| l.connected)
            .map(|l| (l.chain_id, l.host_id, l.restore_target));
        let expected = world
            .pulled
            .clone()
            .map(|a| (a.chain_id, a.host_id, a.restore_target));
        if read != expected {
            found.push(broke(
                "link_is_last_pulled",
                format!("Solution has {read:?}, the last pull listed {expected:?}"),
            ));
        }

        // The head only ever moves along X or a restored chain whose restored
        // row was taken in, and no count is added twice.
        if let Some(hash) = &head_hash {
            let made = world.made_by_hash(hash).expect("a head the scene made");
            let along = match &made.lineage {
                Lineage::X => true,
                Lineage::Own => false,
                Lineage::Restored(request) => restored_row_held(*request),
            };
            if !along {
                found.push(broke(
                    "head_lineage",
                    format!(
                        "the head is {:?}'s row {} of {:?} under {}",
                        made.maker, made.row.seq, made.lineage, made.identity
                    ),
                ));
            }
            let distinct: HashSet<_> = made.counts.iter().collect();
            if distinct.len() != made.counts.len() {
                found.push(broke(
                    "no_count_twice",
                    format!(
                        "the head, {:?}'s row {}, adds counts {:?}",
                        made.maker, made.row.seq, made.counts
                    ),
                ));
            }
        }

        // A restore is settled applied only when its target carried it out,
        // and refused only when its target refused it.
        for (request, settled, _) in &asked {
            let wrong = match settled.as_str() {
                "applied" => !world.applied.contains_key(request),
                "refused" => !world.refused.contains(request),
                _ => false,
            };
            if wrong {
                found.push(broke(
                    "settled_by_target",
                    format!(
                        "{request} settled {settled}; carried out {:?}, refused {}",
                        world.applied.get(request),
                        world.refused.contains(request)
                    ),
                ));
                break;
            }
        }

        // Retries under one id send what was first recorded, and every copy
        // is a row of X or of a restored chain taken in.
        let writes: Vec<_> = self
            .fleet
            .writes()
            .into_iter()
            .filter(|w| w.robot_id == robot.to_string())
            .collect();
        let mut first: HashMap<&str, &common::stand_in_fleet::CountersWrite> = HashMap::new();
        for write in &writes {
            let first = *first.entry(write.request_id.as_str()).or_insert(write);
            if first != write {
                found.push(broke(
                    "retries_send_recorded",
                    format!("first {first:?}, then {write:?}"),
                ));
                break;
            }
            if let Some((_, hash, _)) = &write.restore_from {
                let lineage = world.made_by_hash(hash).map(|m| m.lineage.clone());
                let fed = match lineage {
                    Some(Lineage::X) => true,
                    Some(Lineage::Restored(request)) => restored_row_held(request),
                    _ => false,
                };
                if !fed {
                    found.push(broke(
                        "copy_from_held_lineage",
                        format!("{} copies a row of {lineage:?}", write.request_id),
                    ));
                    break;
                }
            }
        }

        // A restore is offered only to a controller waiting for one, and to
        // one waiting for one with nothing else in the way.
        let restarted = chain == "mismatch" && reason.as_deref() == Some("chain_restarted");
        let waiting = world
            .pulled
            .as_ref()
            .filter(|a| a.restore_target && !a.chain_id.is_empty() && !a.restored);
        let facts = waiting.map(|a| {
            let own: Vec<_> = rows
                .iter()
                .filter(|(_, h, _, id)| {
                    id.as_deref() == Some(a.chain_id.as_str())
                        && world
                            .made_by_hash(h)
                            .is_some_and(|m| m.lineage == Lineage::Own)
                })
                .collect();
            let forked = own
                .iter()
                .any(|(s, h, _, _)| own.iter().any(|(t, g, _, _)| s == t && h != g));
            let seen = !own.is_empty() && held_identity.as_deref() != Some(a.chain_id.as_str());
            let ended = world
                .applied
                .values()
                .any(|(_, target)| *target == a.chain_id);
            (seen && !forked, ended)
        });
        if shown.restorable && !(restarted && facts.is_some_and(|(ok, _)| ok)) {
            found.push(broke(
                "restorable_only_when_waiting",
                format!(
                    "restorable with {chain} {reason:?}, link {:?}, facts {facts:?}",
                    world.pulled
                ),
            ));
        }
        if !shown.restorable && restarted && facts == Some((true, false)) {
            found.push(broke(
                "restorable_when_waiting",
                format!("not restorable with link {:?}", world.pulled),
            ));
        }
        let blocked = match (&world.pulled, restarted) {
            (None, true) => Some("not_connected"),
            (Some(a), true) if !a.restore_target || a.chain_id.is_empty() => Some("needs_update"),
            _ => None,
        };
        if shown.restore_blocked.as_deref() != blocked {
            found.push(broke(
                "restore_blocked",
                format!(
                    "shown {:?}, expected {blocked:?} for {:?}",
                    shown.restore_blocked, world.pulled
                ),
            ));
        }

        // A restore that overlapped an earlier one the scene carried out shows
        // it: listed once both are settled, unknown before.
        let overlapped = overlapped_requests(&shown);
        let outcome_of = |request: &Uuid| {
            asked
                .iter()
                .find(|(r, _, _)| r == request)
                .map(|(_, o, _)| o.as_str())
        };
        for (later, settled, before) in &asked {
            if !world.applied.contains_key(later) {
                continue;
            }
            for earlier in before.iter().filter(|e| world.applied.contains_key(e)) {
                // The chain reads as overlapped, or by a reason no restore
                // answers that was found first: overlap never replaces one.
                let visible = match (settled.as_str(), outcome_of(earlier)) {
                    ("applied", Some("applied")) => {
                        overlapped.contains(earlier)
                            && chain == "mismatch"
                            && reason.as_deref().is_some_and(|r| r != "chain_restarted")
                    }
                    (_, Some("sent")) | ("sent", _) => shown.previous_restore_unknown,
                    _ => false,
                };
                if !visible {
                    found.push(broke(
                        "overlap_shown",
                        format!(
                            "{later} ({settled}) after {earlier} ({:?}): listed {overlapped:?}, \
                             {chain} {reason:?}, unknown {}",
                            outcome_of(earlier),
                            shown.previous_restore_unknown
                        ),
                    ));
                    break;
                }
            }
        }
        for earlier in &overlapped {
            if outcome_of(earlier) != Some("applied") || !world.applied.contains_key(earlier) {
                found.push(broke(
                    "overlap_shown",
                    format!("{earlier} listed as overlapped but not carried out"),
                ));
                break;
            }
        }
        self.with(|w| {
            w.restorable = shown.restorable;
            let reached = &mut w.reached;
            if shown.restorable {
                reached.insert("restorable".into());
            }
            if let Some(reason) = &reason {
                reached.insert(format!("reason {reason}"));
            }
            for (_, settled, before) in &asked {
                reached.insert(format!("restore settled {settled}"));
                if !before.is_empty() {
                    reached.insert("restore asked with an earlier one unknown".into());
                }
            }
            if !overlapped.is_empty() {
                reached.insert("overlap listed".into());
            }
            if head_hash
                .as_deref()
                .and_then(|h| world.made_by_hash(h))
                .is_some_and(|m| matches!(m.lineage, Lineage::Restored(_)))
            {
                reached.insert("head on a restored chain".into());
            }
            if rows.iter().any(|(_, _, v, _)| v == "held") {
                reached.insert("row kept apart".into());
            }
        });
        found
    }

    /// The shortest order of `events` found that still breaks `property`.
    async fn shrink(&self, scene: &Scene, events: Vec<Event>, property: &str) -> Vec<Event> {
        let mut shortest = events;
        let mut runs = 0;
        let mut progress = true;
        while progress && runs < SHRINK_RUNS {
            progress = false;
            let mut i = 0;
            while i < shortest.len() && runs < SHRINK_RUNS {
                let mut fewer = shortest.clone();
                fewer.remove(i);
                runs += 1;
                let played = self.play(scene, Source::Fixed(fewer), true).await;
                match played.broken {
                    Some(b) if b.property == property => {
                        shortest = played.events;
                        progress = true;
                    }
                    _ => i += 1,
                }
            }
        }
        shortest
    }
}

/// The earlier restores the view shows as overlapped.
fn overlapped_requests(shown: &RobotCountersView) -> Vec<Uuid> {
    shown.overlapped_restores.clone()
}

async fn seed_robot(fx: &Fixture) -> Uuid {
    let model: Uuid =
        sqlx::query_scalar("INSERT INTO robot_models (name) VALUES ($1) RETURNING id")
            .bind(name("model"))
            .fetch_one(&fx.pool)
            .await
            .expect("seed robot model");
    sqlx::query_scalar(
        "INSERT INTO robot_instances (model_id, serial_number) VALUES ($1, $2) RETURNING id",
    )
    .bind(model)
    .bind(name("amr"))
    .fetch_one(&fx.pool)
    .await
    .expect("seed robot instance")
}

/// A running solution, its fleet the stand-in at `url`; it holds no robot yet.
async fn running_solution(fx: &Fixture, url: &str) -> Uuid {
    let map_id: Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(name("map"))
        .fetch_one(&fx.pool)
        .await
        .expect("seed map");
    let install = common::seed_sw_instance(&fx.pool, "fleet").await;
    sqlx::query("UPDATE sw_instances SET service_url = $2 WHERE id = $1")
        .bind(install)
        .bind(url)
        .execute(&fx.pool)
        .await
        .expect("fleet install");
    sqlx::query_scalar(
        "INSERT INTO solutions (name, map_id, robot_assignments, state, fleet_sw_instance_id)
         VALUES ($1, $2, '[]', 'Running(Live)', $3) RETURNING id",
    )
    .bind(name("sol"))
    .bind(map_id)
    .bind(install)
    .fetch_one(&fx.pool)
    .await
    .expect("running solution")
}

fn listing(events: &[Event]) -> String {
    let mut out = String::new();
    for (i, event) in events.iter().enumerate() {
        let _ = writeln!(out, "    {:>2}. {event:?}", i + 1);
    }
    out
}

/// Plays the seeds `seeds`, or only `COUNTERS_ORDER_SEED` when set, and fails
/// with every property broken, its seed and its shortest order found. A break
/// of one of [`KNOWN_BROKEN`] is printed, not failed, unless
/// `COUNTERS_ORDER_STRICT` is set.
async fn sweep(tag: &str, seeds: std::ops::Range<u64>) {
    let Some(ctx) = Ctx::new(tag).await else {
        return;
    };
    let only: Option<u64> = std::env::var("COUNTERS_ORDER_SEED")
        .ok()
        .and_then(|s| s.parse().ok());
    let strict = std::env::var("COUNTERS_ORDER_STRICT").is_ok();
    let seeds: Vec<u64> = match only {
        Some(seed) if seeds.contains(&seed) => vec![seed],
        Some(_) => return,
        None => seeds.collect(),
    };
    let started = std::time::Instant::now();
    let mut reports = Vec::new();
    let mut shrunk: HashSet<&'static str> = HashSet::new();
    let mut tally: BTreeMap<String, u64> = BTreeMap::new();
    let mut known: BTreeMap<&'static str, Vec<u64>> = BTreeMap::new();
    for seed in &seeds {
        let mut rng = StdRng::seed_from_u64(*seed);
        let scene = Scene::of(&mut rng);
        let played = ctx
            .play(&scene, Source::Seeded(Box::new(rng)), strict)
            .await;
        for reached in &played.reached {
            *tally.entry(reached.clone()).or_default() += 1;
        }
        for broken in &played.known {
            known.entry(broken.property).or_default().push(*seed);
        }
        if only.is_some() {
            println!(
                "seed {seed} {scene:?}\n{}broken {:?}\nknown {:?}",
                listing(&played.events),
                played.broken,
                played.known
            );
        }
        let Some(broken) = played.broken else {
            continue;
        };
        let mut report = format!(
            "seed {seed} broke {} at event {}: {}\n  scene {scene:?}\n  events:\n{}",
            broken.property,
            broken.step,
            broken.detail,
            listing(&played.events)
        );
        if shrunk.insert(broken.property) {
            let shortest = ctx
                .shrink(&scene, played.events.clone(), broken.property)
                .await;
            let replayed = ctx
                .play(&scene, Source::Fixed(shortest.clone()), true)
                .await;
            let _ = write!(
                report,
                "  shortest order found ({} events):\n{}  which breaks it as: {:?}\n",
                shortest.len(),
                listing(&shortest),
                replayed.broken
            );
        }
        reports.push(report);
    }
    println!(
        "{tag}: {} seeds in {:.1} s, {} broken, known breaks by seed {known:?}; \
         seeds that reached each: {tally:#?}",
        seeds.len(),
        started.elapsed().as_secs_f64(),
        reports.len()
    );
    assert!(reports.is_empty(), "{}", reports.join("\n"));
}

/// Plays `events` on `scene` strictly and fails with the first property
/// broken.
async fn replay(tag: &str, scene: Scene, events: Vec<Event>) {
    let Some(ctx) = Ctx::new(tag).await else {
        return;
    };
    let played = ctx.play(&scene, Source::Fixed(events), true).await;
    assert!(
        played.broken.is_none(),
        "{:?}\n{}",
        played.broken,
        listing(&played.events)
    );
}

fn runs() -> u64 {
    std::env::var("COUNTERS_ORDER_RUNS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(RUNS)
}

/// The seeds split in four, so the parts run side by side.
fn quarter(n: u64) -> std::ops::Range<u64> {
    let runs = runs();
    let size = runs.div_ceil(4);
    (n * size).min(runs)..((n + 1) * size).min(runs)
}

#[tokio::test]
async fn restores_keep_their_properties_in_shuffled_orders_first_quarter() {
    sweep("first", quarter(0)).await;
}

#[tokio::test]
async fn restores_keep_their_properties_in_shuffled_orders_second_quarter() {
    sweep("second", quarter(1)).await;
}

#[tokio::test]
async fn restores_keep_their_properties_in_shuffled_orders_third_quarter() {
    sweep("third", quarter(2)).await;
}

#[tokio::test]
async fn restores_keep_their_properties_in_shuffled_orders_fourth_quarter() {
    sweep("fourth", quarter(3)).await;
}

/// A restore retried after a later restore took the chain over: the robot
/// answers it done from its command rows, its restored row is kept apart, and
/// the restore is shown as overlapped.
#[tokio::test]
async fn a_restore_retried_after_a_later_one_took_over_is_shown_overlapped() {
    let scene = Scene {
        x4: false,
        y_host: true,
        second: Second::New,
        second_host: true,
    };
    let lost = Delivery::AnswerLost;
    replay(
        "retried-after-later",
        scene,
        vec![
            Event::Connect(Ctl::Y),
            Event::Report { metres: 1 },
            Event::Pull {
                maker: Maker::Y,
                nth: 0,
            },
            Event::Restore {
                label: 0,
                delivery: lost,
            },
            Event::Connect(Ctl::Z),
            Event::Report { metres: 1 },
            Event::Pull {
                maker: Maker::Z,
                nth: 0,
            },
            Event::Restore {
                label: 1,
                delivery: Delivery::Answered,
            },
            Event::Connect(Ctl::Y),
            Event::Restore {
                label: 0,
                delivery: Delivery::Answered,
            },
        ],
    )
    .await;
}

/// A part replacement on a restored chain whose restored row's answer was
/// lost: the robot carried it out, and its row waits apart under the restore
/// whose outcome is unknown until the restored row comes.
#[tokio::test]
async fn a_replacement_whose_row_waits_apart_under_an_unknown_restore_is_done() {
    let scene = Scene {
        x4: false,
        y_host: true,
        second: Second::New,
        second_host: true,
    };
    replay(
        "replacement-apart",
        scene,
        vec![
            Event::Connect(Ctl::Y),
            Event::Report { metres: 1 },
            Event::Pull {
                maker: Maker::Y,
                nth: 0,
            },
            Event::Restore {
                label: 0,
                delivery: Delivery::AnswerLost,
            },
            Event::Report { metres: 1 },
            Event::Pull {
                maker: Maker::Y,
                nth: 2,
            },
            Event::Replace {
                label: 0,
                delivery: Delivery::Answered,
            },
        ],
    )
    .await;
}

/// A part replacement on a restored chain whose restored row was found to go
/// on from a stale copy (X's late row passed the copy): the chain never
/// becomes the held chain, so the replacement's row is refused with it and
/// the write is not answered done.
#[tokio::test]
async fn a_replacement_on_a_stale_restored_chain_is_not_answered_done() {
    let scene = Scene {
        x4: true,
        y_host: false,
        second: Second::OldBuild,
        second_host: true,
    };
    replay(
        "replacement-stale",
        scene,
        vec![
            Event::Connect(Ctl::Y),
            Event::Report { metres: 5 },
            Event::Report { metres: 5 },
            Event::Pull {
                maker: Maker::Y,
                nth: 1,
            },
            Event::Restore {
                label: 0,
                delivery: Delivery::AnswerLost,
            },
            Event::Pull {
                maker: Maker::X,
                nth: 3,
            },
            Event::Pull {
                maker: Maker::Y,
                nth: 2,
            },
            Event::Replace {
                label: 0,
                delivery: Delivery::Answered,
            },
        ],
    )
    .await;
}

/// Y's disk copied before either counted: both go on Y's identity and their
/// rows went two ways. The copy carried a restore out, which ended Y's
/// restart; Y's next row does not open it again, so no restore is offered for
/// an identity known to have gone two ways.
#[tokio::test]
async fn an_identity_that_went_two_ways_is_not_offered_a_restore_again() {
    let scene = Scene {
        x4: true,
        y_host: true,
        second: Second::DiskCopy,
        second_host: true,
    };
    replay(
        "two-ways-again",
        scene,
        vec![
            Event::Connect(Ctl::Y),
            Event::CopyY,
            Event::Report { metres: 2 },
            Event::Connect(Ctl::Z),
            Event::Report { metres: 5 },
            Event::Pull {
                maker: Maker::Z,
                nth: 0,
            },
            Event::Restore {
                label: 0,
                delivery: Delivery::RequestLost,
            },
            Event::Pull {
                maker: Maker::Y,
                nth: 0,
            },
            Event::Restore {
                label: 0,
                delivery: Delivery::AnswerLost,
            },
            Event::Connect(Ctl::Y),
            Event::Pull {
                maker: Maker::Z,
                nth: 1,
            },
            Event::Replace {
                label: 0,
                delivery: Delivery::Answered,
            },
        ],
    )
    .await;
}

/// Y's disk copied after Y counted, Y restored, then the copy connected: the
/// copy's row does not open Y's ended restart again, so the copy is not
/// restored from a chain that already holds what Y counted before the disk
/// was copied, which the copy would count again.
#[tokio::test]
async fn a_disk_copy_of_a_restored_controller_does_not_add_its_counts_twice() {
    let scene = Scene {
        x4: false,
        y_host: true,
        second: Second::DiskCopy,
        second_host: true,
    };
    replay(
        "copy-counted-twice",
        scene,
        vec![
            Event::Connect(Ctl::Y),
            Event::Report { metres: 1 },
            Event::CopyY,
            Event::Pull {
                maker: Maker::Y,
                nth: 0,
            },
            Event::Restore {
                label: 0,
                delivery: Delivery::Answered,
            },
            Event::Connect(Ctl::Z),
            Event::Report { metres: 2 },
            Event::Pull {
                maker: Maker::Z,
                nth: 0,
            },
            Event::Restore {
                label: 1,
                delivery: Delivery::Answered,
            },
        ],
    )
    .await;
}

/// A restore whose answer was lost, carried out by Y, and a later one carried
/// out by Z from the same copy: once Y's restored row comes, the two show as
/// overlapped.
#[tokio::test]
async fn two_restores_from_one_copy_show_as_overlapped() {
    let scene = Scene {
        x4: false,
        y_host: true,
        second: Second::New,
        second_host: true,
    };
    replay(
        "overlapped",
        scene,
        vec![
            Event::Connect(Ctl::Y),
            Event::Report { metres: 1 },
            Event::Pull {
                maker: Maker::Y,
                nth: 0,
            },
            Event::Restore {
                label: 0,
                delivery: Delivery::AnswerLost,
            },
            Event::Connect(Ctl::Z),
            Event::Report { metres: 1 },
            Event::Pull {
                maker: Maker::Z,
                nth: 0,
            },
            Event::Restore {
                label: 1,
                delivery: Delivery::Answered,
            },
            Event::Pull {
                maker: Maker::Y,
                nth: 1,
            },
        ],
    )
    .await;
}
