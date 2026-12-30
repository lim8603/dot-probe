//! What the fleet decided about its robots that no robot report brings back
//! after a restart, shaped for `ledger.fleet_state` and taken back from it.
//!
//! A robot can say which task it drives, but not that the task is one of the
//! fleet's own moves rather than a stranger's, nor what the fleet meant to do
//! once it ends. Those are the fleet's decisions, so the fleet keeps them. Sim
//! instants are not kept: the clock of the process that wrote them is gone, so
//! the watches they timed start over, and a wait a robot is to sit out is kept
//! as the time left of it. See ADR-051.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use probe_charger::{ChargeCommand, ChargerId};
use probe_fleet_interface::EquipmentStep;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::keep_off::{links_of, nodes_of, off_links, off_nodes};
use super::traffic::{said_next_for, stands_still};
use super::uncommanded::Stray;
use super::{
    ChargeAssignment, ChargeStage, ChargeWait, DOOR_LEFT_OPEN_CODE, DOORS_LEFT_SEEN_CAP, FleetCore,
    GiveWay, HeldForLedger, LinkKey, NODE_AT_SLACK_M, ParkMove, RobotInput, SocJump, TaskState,
    TripWatch, UnheardWay,
};
use crate::drive_shadow::ON_LINK_M;
use crate::persist::FleetStateRow;
use crate::place_check::{Known, PlaceDoubt, Stretch};
use crate::task::RouteSent;

/// The kind of row holding a robot's [`OwnMoves`].
pub(super) const OWN_MOVE: &str = "own_move";

/// The kind of row holding the work held for a robot whose dispatch had no
/// answer ([`Unanswered`]).
pub(super) const UNANSWERED: &str = "unanswered";

/// Work held for a robot whose dispatch of it had no answer: it may have
/// taken the work with the answer lost.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct Unanswered {
    tasks: BTreeSet<Uuid>,
}

/// The kind of row holding the way a robot may be driving ([`UnheardWay`]): what a
/// restart keeps for it until it is heard.
pub(super) const UNHEARD_WAY: &str = "unheard_way";

/// The kinds of row that together say what a robot sent work may have and where it may be
/// driving. Work of an order goes out only once the ledger holds those of its robot: they
/// are all that keeps the next run from giving the work to another. See ADR-077.
pub const SENT_RECORDS: [&str; 2] = [UNANSWERED, UNHEARD_WAY];

/// The kind of row holding where a robot stands ([`LastPlace`]).
pub(super) const LAST_PLACE: &str = "last_place";

/// Where a robot last said it stood while localized (m): a restarted fleet keeps the
/// place for it until it is heard to say where it is. One that drives along a way is kept
/// that way instead ([`UNHEARD_WAY`]); one that stands on it, went silent on it or is on no
/// link of it is kept both, and its place alone once the way is let go.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct LastPlace {
    x: f64,
    y: f64,
    /// It is the robot's own word, not believed when it was written: kept from the others as
    /// any, and nothing a later word of the robot is measured by.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    unsure: bool,
    /// Where the robot said it was (m) while the fleet did not believe that and knew it
    /// elsewhere: it may be there as well as where it was known to be. With
    /// [`unsure`](Self::unsure), the row gives this place alone, as `x` and `y` too for a
    /// fleet that does not know this field: what the robot was known by is its way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    said: Option<(f64, f64)>,
    /// The map the robot named with `x` and `y`. A run on another map keeps the others from the
    /// place all the same, and measures nothing the robot says by it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    map: Option<String>,
}

/// The kind of row holding which payload work now over left on a robot
/// ([`AboardPayloadId`]).
pub(super) const PAYLOAD_ABOARD: &str = "payload_aboard";

/// Which payload a robot was left with: the order that puts it down does not say, and the
/// one that picked it up is over.
#[derive(Debug, Serialize, Deserialize)]
struct AboardPayloadId {
    #[serde(deserialize_with = "crate::persist::read_payload_id")]
    payload_id: String,
}

/// The kind of row holding what the fleet remembers of a robot's last
/// charges ([`ChargeMemory`]).
pub(super) const CHARGE_MEMORY: &str = "charge_memory";

/// The kind of row holding why a robot is not believed where it says it is until a person
/// has seen to it ([`KeptDoubt`]).
pub(super) const PLACE_DOUBT: &str = "place_doubt";

/// The part of a [`PlaceDoubt`] a restart keeps: without it the next run would believe the
/// robot once its place held, which a wrong one does as well.
#[derive(Debug, Serialize, Deserialize)]
struct KeptDoubt {
    variant: String,
    from: (f64, f64),
    to: (f64, f64),
    times: usize,
}

/// The kind of row holding that a robot was found moving with no order and no person has it
/// yet ([`KeptStray`]).
pub(super) const UNCOMMANDED: &str = "uncommanded";

/// The part of a [`Stray`] a restart keeps: without it the next run would let the robot go
/// and give it work, with a person maybe at it.
#[derive(Debug, Serialize, Deserialize)]
struct KeptStray {
    variant: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    task: Option<Uuid>,
    params: BTreeMap<String, String>,
}

/// Which of `known` a row names; the first where it names none of them.
fn read_variant<const N: usize>(named: &str, known: [&'static str; N]) -> &'static str {
    let named = known.iter().find(|variant| **variant == named);
    named.copied().unwrap_or(known[0])
}

/// The step (sim ms) the wait left before a robot is sent to charge again is
/// kept in, rounded up: the row then changes once a step rather than every
/// tick, and a restart can only make the robot wait longer, never send it to
/// the charger it stopped at sooner.
pub(super) const KEPT_WAIT_STEP_MS: u64 = 10_000;

/// What the fleet remembers of a robot's last charges until it next charges
/// to the end: the charge its safety policy stopped, the cycle that failed
/// and the jump its `SoC` made. Without it a restart sends the robot straight
/// back to the charger it stopped at and drops the alarm that says so. See
/// ADR-085.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct ChargeMemory {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stopped: Option<KeptWait>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    failed: Option<KeptWait>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    soc_jump: Option<KeptJump>,
}

/// A [`ChargeWait`] with the wait left in place of its sim instant.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct KeptWait {
    charger: String,
    reason: String,
    /// The wait after the last end, which the next end doubles.
    wait_ms: u64,
    /// Sim ms left of the wait, rounded up to [`KEPT_WAIT_STEP_MS`].
    left_ms: u64,
}

impl KeptWait {
    fn of(wait: &ChargeWait, now_ms: u64) -> Self {
        Self {
            charger: wait.charger.as_str().to_owned(),
            reason: wait.reason.clone(),
            wait_ms: wait.wait_ms,
            left_ms: wait
                .next_ms
                .saturating_sub(now_ms)
                .div_ceil(KEPT_WAIT_STEP_MS)
                * KEPT_WAIT_STEP_MS,
        }
    }

    fn into_wait(self, now_ms: u64) -> ChargeWait {
        ChargeWait {
            charger: ChargerId(self.charger),
            reason: self.reason,
            wait_ms: self.wait_ms,
            next_ms: now_ms.saturating_add(self.left_ms),
        }
    }
}

/// A [`SocJump`] as kept: it holds no instant.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct KeptJump {
    charger: String,
    from: f64,
    to: f64,
    within_ms: u64,
}

/// The kind of row holding the doors a robot left open ([`DoorsLeftOpen`]).
pub(super) const DOOR_OPEN: &str = "door_open";

/// The doors a robot drove through and could not get closed, whose
/// [`DOOR_LEFT_OPEN_CODE`] stands: only the alarm says the door is open, and
/// the robot reports it once.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct DoorsLeftOpen {
    /// By door: the task it was left open on and the handshake stage.
    doors: BTreeMap<String, (Uuid, String)>,
}

/// The kind of row holding the cancels out to a robot whose answer the fleet
/// awaits ([`CancelMarks`]).
pub(super) const CANCEL_MARK: &str = "cancel_mark";

/// The cancels the fleet sent a robot to have it let its work go, by task,
/// with what each was for: its answer is that, not the work failing. See
/// ADR-103.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct CancelMarks {
    /// To offer the drive again, taken back from behind idle robots.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    take_back: BTreeSet<Uuid>,
    /// To send the task round robots in its way, with the nodes to keep off: each such
    /// task, also one that keeps off links alone. A fleet that knows of no links to keep off
    /// goes by this.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    reroute: BTreeMap<Uuid, BTreeSet<String>>,
    /// The links the tasks of `reroute` are to keep off, for those that are to keep off any.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    reroute_links: BTreeMap<Uuid, BTreeSet<LinkKey>>,
    /// To make the robot give way, with where it moves.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    give_way: BTreeMap<Uuid, KeptGiveWay>,
    /// To steer the task off a link switched off under it.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    switched_off: BTreeSet<Uuid>,
}

/// A [`GiveWay`] as it is kept, the nodes and the links it keeps off apart.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct KeptGiveWay {
    node: String,
    off: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    off_links: BTreeSet<LinkKey>,
}

/// The fleet's own moves of one robot: its charge cycle, its move before a
/// swap, to a wait node or back onto the network, what it lets go of to give
/// way or is called back for, and the route the fleet holds for the move.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct OwnMoves {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    charge: Option<KeptCharge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    park: Option<ParkMove>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wait: Option<ParkMove>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rejoin: Option<ParkMove>,
    /// The task it let go of to give way, offered again once the move ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    giving_way: Option<Uuid>,
    /// The wait move it is being called back from for work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    calling_back: Option<Uuid>,
    /// The route held for one of these moves, with the move's task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    route: Option<(Uuid, Vec<String>)>,
    /// What [`route`](Self::route) was sent with. Absent from older rows, which
    /// read back as a route that names no layout and starts at its first node.
    #[serde(default, skip_serializing_if = "RouteSent::is_plain")]
    route_sent: RouteSent,
}

/// A charge cycle without its sim instants: the rate, rise and jump readings,
/// the trip watch and the wait for a stopped charge to end start over on the
/// clock of the process that reads it. The stop's answer may be what the
/// restart lost, so that wait must run again or the charger is never let go.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct KeptCharge {
    charger: String,
    stage: ChargeStage,
    nav_task: Uuid,
    charge_task: Uuid,
    target_soc: f64,
    dock_node: Option<String>,
    dock_xy: (f64, f64),
    step: Option<EquipmentStep>,
    for_work: bool,
}

impl KeptCharge {
    fn of(a: &ChargeAssignment) -> Self {
        Self {
            charger: a.charger.as_str().to_owned(),
            stage: a.stage,
            nav_task: a.nav_task,
            charge_task: a.charge_task,
            target_soc: a.target_soc,
            dock_node: a.dock_node.clone(),
            dock_xy: a.dock_xy,
            step: a.step.clone(),
            for_work: a.for_work,
        }
    }

    fn into_assignment(self, now_ms: u64) -> ChargeAssignment {
        let releasing_since_ms = (self.stage == ChargeStage::Releasing).then_some(now_ms);
        ChargeAssignment {
            charger: ChargerId(self.charger),
            stage: self.stage,
            nav_task: self.nav_task,
            charge_task: self.charge_task,
            target_soc: self.target_soc,
            dock_node: self.dock_node,
            dock_xy: self.dock_xy,
            step: self.step,
            releasing_since_ms,
            docked_at: None,
            charging_from: None,
            for_work: self.for_work,
            rise_from: None,
            jump_from: None,
            jumped: false,
            trip: TripWatch::default(),
        }
    }
}

impl FleetCore {
    /// What the fleet decided about each robot that no report of the robot
    /// brings back, one row per robot and kind, in robot then kind order.
    #[must_use]
    pub fn fleet_state_rows(&self) -> Vec<FleetStateRow> {
        fn row(robot_id: Uuid, kind: &str, body: &impl Serialize) -> Option<FleetStateRow> {
            Some(FleetStateRow {
                robot_id,
                kind: kind.to_owned(),
                body: serde_json::to_value(body).ok()?,
            })
        }
        let own = self
            .own_moves()
            .into_iter()
            .filter_map(|(robot, moves)| row(robot, OWN_MOVE, &moves));
        let mut unanswered: HashMap<Uuid, Unanswered> = HashMap::new();
        let held = &self.held_for_ledger;
        let held = held.iter().map(|(robot, held)| (&held.task, robot));
        let sent = self.unanswered.iter().chain(&self.awaited_answers);
        for (task, robot) in sent.chain(held) {
            unanswered.entry(*robot).or_default().tasks.insert(*task);
        }
        let unanswered = unanswered
            .into_iter()
            .filter_map(|(robot, held)| row(robot, UNANSWERED, &held));
        let cancels = self
            .cancel_marks()
            .into_iter()
            .filter_map(|(robot, marks)| row(robot, CANCEL_MARK, &marks));
        let doors = self
            .doors_left_open()
            .into_iter()
            .filter_map(|(robot, doors)| row(robot, DOOR_OPEN, &doors));
        let ways = self
            .ways_driven()
            .into_iter()
            .filter_map(|(robot, way)| row(robot, UNHEARD_WAY, &way));
        let robots = self.places_kept.keys().chain(self.places_said.keys());
        let robots: BTreeSet<Uuid> = robots.copied().collect();
        let places = robots
            .into_iter()
            .filter_map(|robot| row(robot, LAST_PLACE, &self.last_place_of(robot)?));
        let charges = self
            .charge_memories()
            .into_iter()
            .filter_map(|(robot, memory)| row(robot, CHARGE_MEMORY, &memory));
        let doubts = self.place_doubts.iter().filter_map(|(robot, doubt)| {
            let kept = KeptDoubt {
                variant: doubt.variant.to_owned(),
                from: doubt.from,
                to: doubt.to,
                times: doubt.times,
            };
            row(*robot, PLACE_DOUBT, &kept)
        });
        let strays = self.uncommanded.iter().filter_map(|(robot, watch)| {
            let stray = watch.stray.as_ref()?;
            let kept = KeptStray {
                variant: stray.variant.to_owned(),
                task: stray.task,
                params: stray.params.clone(),
            };
            row(*robot, UNCOMMANDED, &kept)
        });
        let aboard = self.aboard_ids.iter().filter_map(|(robot, id)| {
            let payload_id = id.clone();
            row(*robot, PAYLOAD_ABOARD, &AboardPayloadId { payload_id })
        });
        let mut rows: Vec<FleetStateRow> = own
            .chain(unanswered)
            .chain(cancels)
            .chain(doors)
            .chain(ways)
            .chain(places)
            .chain(charges)
            .chain(doubts)
            .chain(strays)
            .chain(aboard)
            .collect();
        rows.sort_unstable_by(|a, b| (a.robot_id, &a.kind).cmp(&(b.robot_id, &b.kind)));
        rows
    }

    /// Where `robot` may stand should the fleet end now, beside the way kept for it.
    fn last_place_of(&self, robot: Uuid) -> Option<LastPlace> {
        let said = self.places_said.get(&robot).copied();
        let stood = self.places_kept.get(&robot);
        if let Some(&(x, y)) = stood.filter(|_| !self.driving_on.contains(&robot)) {
            return Some(LastPlace {
                x,
                y,
                unsure: self.places_unsure.contains(&robot),
                said,
                map: self.places_on.get(&robot).cloned(),
            });
        }
        let (x, y) = said?;
        Some(LastPlace {
            x,
            y,
            unsure: true,
            said,
            map: None,
        })
    }

    /// Notes where each robot in `inputs` is known to stand ([`RobotInput::place`]), where
    /// one that is not believed says it is, and which of them drive along a way.
    ///
    /// The place is kept as it was first read until the robot has moved off it by more
    /// than [`NODE_AT_SLACK_M`]: a robot that stands still says a little else in each
    /// report, and its row would be written anew every tick. That much off, a robot
    /// that stopped where it arrived still reads as at its node.
    ///
    /// One at the robot's word alone stays that until the robot is believed: a report that
    /// gives no place, or none at all since a restart, says nothing for it.
    pub(super) fn keep_places(&mut self, inputs: &[RobotInput]) {
        self.driving_on = inputs
            .iter()
            .filter(|i| !i.silent && !stands_still(i) && self.is_along_its_way(i))
            .map(|i| i.robot_id)
            .collect();
        let (untold, taken_off) = (&self.place_doubts_untold, &self.taken_off);
        self.place_doubts.retain(|robot, _| {
            inputs.iter().any(|i| i.robot_id == *robot)
                || untold.contains(robot) && !taken_off.contains_key(robot)
        });
        for input in inputs {
            self.keep_doubt(input);
            self.keep_said(input);
            let Some((x, y)) = input.place() else {
                continue;
            };
            let robot = input.robot_id;
            if input.place_now().is_some() {
                self.places_unsure.remove(&robot);
                self.note_map_of(robot, input.placing.map.as_ref());
            } else if input.placing.unsure.is_some()
                && (input.placing.at_its_word || !self.places_kept.contains_key(&robot))
            {
                self.places_unsure.insert(robot);
                self.places_on.remove(&robot);
            }
            let kept = self.places_kept.entry(robot).or_insert((x, y));
            if (x - kept.0).hypot(y - kept.1) > NODE_AT_SLACK_M {
                *kept = (x, y);
            }
        }
    }

    /// Notes the map `robot` named with the place it is believed at, or that it named none.
    fn note_map_of(&mut self, robot: Uuid, map: Option<&String>) {
        match map {
            Some(map) if self.places_on.get(&robot) == Some(map) => {}
            Some(map) => {
                self.places_on.insert(robot, map.clone());
            }
            None => {
                self.places_on.remove(&robot);
            }
        }
    }

    /// Whether `input`'s robot is on a link of the way it may be driving, so that the way
    /// tells the next run where it may be. The way of one brought back onto the network is
    /// its node alone, and says nothing of the floor the robot crosses to it; nor does any
    /// way of a robot a person drives off it. See ADR-107.
    fn is_along_its_way(&self, input: &RobotInput) -> bool {
        let Some((world, (x, y))) = self.world.as_ref().zip(input.place()) else {
            return false;
        };
        let robot = input.robot_id;
        let next = if self.routes.contains_key(&robot) {
            self.said_next(input)
        } else {
            let way = self.unheard_ways.get(&robot);
            way.and_then(|way| said_next_for(input, way.task))
        };
        // Read from the node before the link it says it is on: the way may start one node
        // before the route does, and nearly every robot is found on the first links read.
        let way = self
            .way_let(robot)
            .skip(next.unwrap_or(0).saturating_sub(2));
        way.clone().zip(way.skip(1)).any(|(from, to)| {
            let shape = world.drawn().shape(from, to);
            shape.is_some_and(|shape| shape.distance_to(x, y) <= ON_LINK_M)
        })
    }

    /// Notes where `input`'s robot says it is while it is not believed and is known
    /// elsewhere. Only the latest such place is kept from the others in this run, so only
    /// that one is kept for the next. One read back stands until the robot is heard.
    fn keep_said(&mut self, input: &RobotInput) {
        let robot = input.robot_id;
        let said = input.placing.unsure;
        if let Some((x, y)) = said.filter(|_| input.place() != said) {
            let kept = self.places_said.entry(robot).or_insert((x, y));
            if (x - kept.0).hypot(y - kept.1) > NODE_AT_SLACK_M {
                *kept = (x, y);
            }
        } else if input.heard {
            self.places_said.remove(&robot);
        }
    }

    /// Notes whether a person is to see to where `input`'s robot says it is. One read back
    /// stands until the check of the robot's own places has taken it.
    fn keep_doubt(&mut self, input: &RobotInput) {
        let robot = input.robot_id;
        let doubt = input.placing.doubt.as_ref().filter(|doubt| doubt.lasting);
        if let Some(doubt) = doubt {
            self.place_doubts_untold.remove(&robot);
            if self.place_doubts.get(&robot) != Some(doubt) {
                self.place_doubts.insert(robot, doubt.clone());
            }
        } else if !self.place_doubts_untold.contains(&robot) {
            self.place_doubts.remove(&robot);
        }
    }

    /// Whether a person is to see to where `robot` says it is before that is believed.
    #[must_use]
    pub fn is_doubted(&self, robot: Uuid) -> bool {
        self.place_doubts.contains_key(&robot)
    }

    /// A person has seen to where `robot` says it is. Returns whether it waited for that.
    ///
    /// The others are kept from where it said it was until it is heard, as in a run that
    /// did not end: what the person saw to is whether its word counts, not where it stands.
    pub fn trust_place(&mut self, robot: Uuid) -> bool {
        self.place_doubts_untold.remove(&robot);
        self.place_doubts.remove(&robot).is_some()
    }

    /// Where `robot` was known to stand as the latest tick began, or before a restart
    /// if this run has not heard it say: what [`RobotInput::last_place`] is for a robot
    /// whose reports have not said.
    #[must_use]
    pub fn place_kept(&self, robot: Uuid) -> Option<(f64, f64)> {
        self.places_kept.get(&robot).copied()
    }

    /// Where `robot` last said it was, not believed and known elsewhere: what
    /// [`Placing::unsure`](crate::place_check::Placing::unsure) is for a robot this run has
    /// no place from yet.
    #[must_use]
    pub fn place_said(&self, robot: Uuid) -> Option<(f64, f64)> {
        self.places_said.get(&robot).copied()
    }

    /// Where `robot` was when the fleet last knew: the place it stood at, and the way it
    /// was let drive then, which it may have come to the end of since.
    #[must_use]
    pub fn known_of(&self, robot: Uuid) -> Known {
        let place = self.place_kept(robot);
        let place = place.filter(|_| !self.places_unsure.contains(&robot));
        let map = self.places_on.get(&robot).filter(|_| place.is_some());
        let let_drive: Vec<String> = self.way_let(robot).map(str::to_owned).collect();
        let way = self.stretches_of(&let_drive);
        let way_untold = !self.draws(&let_drive);
        let untold = self.place_doubts_untold.contains(&robot);
        let doubt = self.place_doubts.get(&robot).filter(|_| untold).cloned();
        Known {
            place,
            map: map.cloned(),
            way,
            way_untold,
            doubt,
        }
    }

    /// The nodes of the way `robot` may be driving, none where it has none: the whole route
    /// held for it, or the way kept for one that may not have heard its task end, from the
    /// start of the link it set off on where it stood on one.
    pub fn way_let(&self, robot: Uuid) -> impl Iterator<Item = &str> + Clone {
        let (behind, route) = if let Some(route) = self.routes.get(&robot) {
            let head = self.route_heads.get(&robot);
            (
                head.and_then(|head| head.behind.as_ref()),
                Some(route.as_slice()),
            )
        } else {
            let way = self.unheard_ways.get(&robot);
            (
                way.and_then(|way| way.behind.as_ref()),
                way.map(|way| way.route.as_slice()),
            )
        };
        let route = route.unwrap_or_default();
        behind.into_iter().chain(route).map(String::as_str)
    }

    /// Whether the world in force holds all of `way`, switched on or not: every node, and a
    /// link for each hop.
    fn draws(&self, way: &[String]) -> bool {
        let Some(world) = &self.world else {
            return way.is_empty();
        };
        let mut hops = way.windows(2);
        world.knows(way) && hops.all(|hop| world.drawn().shape(&hop[0], &hop[1]).is_some())
    }

    /// The floor under `way`, its nodes and the links between them; empty with no world.
    #[must_use]
    pub fn stretches_of(&self, way: &[String]) -> Vec<Stretch> {
        let Some(world) = &self.world else {
            return Vec::new();
        };
        let nodes = way.iter().filter_map(|id| world.drawn().get_node(id));
        let nodes = nodes.map(|n| (n.position.x, n.position.y));
        let mut floor: Vec<Stretch> = nodes.map(|at| (at, at)).collect();
        for hop in way.windows(2) {
            let shape = world.drawn().shape(&hop[0], &hop[1]);
            let points = shape.iter().flat_map(|shape| shape.points.windows(2));
            floor.extend(points.map(|p| ((p[0][0], p[0][1]), (p[1][0], p[1][1]))));
        }
        floor
    }

    /// How long a robot is heard before its place is believed where nothing the fleet knew
    /// speaks for it. See ADR-103.
    pub fn set_new_place_after(&mut self, after: std::time::Duration) {
        self.new_place_after = after;
    }

    /// See [`Self::set_new_place_after`].
    #[must_use]
    pub fn new_place_after(&self) -> std::time::Duration {
        self.new_place_after
    }

    /// The way each robot may be driving should the fleet end now: the whole of the
    /// route held for it, or the way kept for one not heard from.
    ///
    /// The whole route, not the release: a release reaches the robot before the ledger
    /// holds it, so the one read back may fall short of where the robot was let drive.
    /// Written with the tick that sends the route, it is there however soon after the
    /// fleet ends, the robot's answer in or not.
    fn ways_driven(&self) -> HashMap<Uuid, UnheardWay> {
        let mut ways = self.unheard_ways.clone();
        let held = self.held_for_ledger.iter();
        ways.extend(held.filter_map(|(robot, held)| Some((*robot, held.way.clone()?))));
        let routed = self.routes.keys();
        ways.extend(routed.filter_map(|robot| Some((*robot, self.whole_way(*robot)?))));
        ways
    }

    /// The whole of the route held for `robot`, as the way it may be driving.
    fn whole_way(&self, robot: Uuid) -> Option<UnheardWay> {
        let route = self.routes.get(&robot)?;
        let head = self.route_heads.get(&robot)?;
        Some(UnheardWay {
            task: head.task,
            behind: head.behind.clone(),
            route: route.clone(),
            until: route.len().checked_sub(1)?,
            attempt: head.attempt,
            sent: head.sent.clone(),
        })
    }

    /// Notes that the dispatch of `task` this tick decided for `robot` waits for the ledger
    /// to hold that the robot may have it. The work is offered again as any that did not go
    /// out ([`Self::dispatch_not_taken`]), and what the ledger was handed of it stands
    /// until [`Self::forget_held_for_ledger`]: taken back at once, it would be handed over
    /// anew each tick, and a ledger a tick behind would never have it in time.
    pub fn hold_for_ledger(&mut self, task: Uuid, robot: Uuid) {
        let way = self.whole_way(robot).filter(|way| way.task == task);
        self.held_for_ledger
            .insert(robot, HeldForLedger { task, way });
        self.dispatch_not_taken(task, robot);
    }

    /// Lets go the fleet's own moves [held for the ledger](Self::hold_for_ledger) once the
    /// fleet stops: nothing of them is out, and the stop would wait for them. A move out of
    /// the way of another robot stays: the stop waits for the work of that one.
    pub(super) fn let_held_moves_go_on_stop(&mut self) {
        if !self.stopping {
            return;
        }
        let makes_way = |robot: &Uuid| {
            let wait = self.wait_moves.get(robot);
            wait.is_some_and(|wait| !wait.keeps_off_ends)
        };
        let held = self.held_for_ledger.iter();
        let mut robots: Vec<Uuid> = held
            .filter(|(robot, held)| self.is_own_task(**robot, held.task) && !makes_way(robot))
            .map(|(robot, _)| *robot)
            .collect();
        robots.sort_unstable();
        for robot in robots {
            tracing::info!(%robot, "a move of the fleet's own that waits for the ledger is let go: the fleet stops");
            self.held_for_ledger.remove(&robot);
            self.let_own_moves_go(robot);
        }
    }

    /// Lets go of what stood for work [held for the ledger](Self::hold_for_ledger): the tick
    /// has decided anew, or no more work goes out.
    pub fn forget_held_for_ledger(&mut self) {
        self.held_for_ledger.clear();
    }

    /// The doors left open whose alarm stands, by the robot that left each.
    /// One whose alarm names no robot is kept under the nil id.
    fn doors_left_open(&self) -> HashMap<Uuid, DoorsLeftOpen> {
        let mut open: HashMap<Uuid, DoorsLeftOpen> = HashMap::new();
        for alarm in self
            .alarms
            .active_alarms()
            .filter(|a| a.code.as_str() == DOOR_LEFT_OPEN_CODE)
        {
            let param = |name: &str| alarm.params.get(name).cloned().unwrap_or_default();
            let robot = Uuid::parse_str(&param("robot")).unwrap_or_default();
            let task = Uuid::parse_str(&param("task")).unwrap_or_default();
            open.entry(robot)
                .or_default()
                .doors
                .insert(alarm.source.clone(), (task, param("stage")));
        }
        open
    }

    fn charge_memories(&self) -> HashMap<Uuid, ChargeMemory> {
        let now = self.clock.sim_time_ms();
        let mut memories: HashMap<Uuid, ChargeMemory> = HashMap::new();
        for (robot, wait) in &self.stopped_charges {
            memories.entry(*robot).or_default().stopped = Some(KeptWait::of(wait, now));
        }
        for (robot, wait) in &self.failed_charges {
            memories.entry(*robot).or_default().failed = Some(KeptWait::of(wait, now));
        }
        for (robot, jump) in &self.soc_jumps {
            memories.entry(*robot).or_default().soc_jump = Some(KeptJump {
                charger: jump.charger.as_str().to_owned(),
                from: jump.from,
                to: jump.to,
                within_ms: jump.within_ms,
            });
        }
        memories
    }

    /// The cancels out by robot. A cancel whose task is neither bound to a
    /// robot nor one of a robot's own moves cannot be told apart from another's
    /// answer, so it is left out.
    fn cancel_marks(&self) -> HashMap<Uuid, CancelMarks> {
        let mut marks: HashMap<Uuid, CancelMarks> = HashMap::new();
        for (task, robot) in &self.take_backs {
            marks.entry(*robot).or_default().take_back.insert(*task);
        }
        for (task, off) in &self.reroute_cancels {
            if let Some(robot) = self.cancel_robot(*task) {
                let held = marks.entry(robot).or_default();
                held.reroute.insert(*task, nodes_of(off).cloned().collect());
                let links: BTreeSet<LinkKey> = links_of(off).cloned().collect();
                if !links.is_empty() {
                    held.reroute_links.insert(*task, links);
                }
            }
        }
        for (task, way) in &self.yield_cancels {
            if let Some(robot) = self.cancel_robot(*task) {
                let held = marks.entry(robot).or_default();
                let kept = KeptGiveWay {
                    node: way.node.clone(),
                    off: nodes_of(&way.off).cloned().collect(),
                    off_links: links_of(&way.off).cloned().collect(),
                };
                held.give_way.insert(*task, kept);
            }
        }
        for task in &self.switched_off_cancels {
            if let Some(robot) = self.cancel_robot(*task) {
                marks.entry(robot).or_default().switched_off.insert(*task);
            }
        }
        marks
    }

    /// The robot a cancel of `task` went to: the one its work is bound to, or
    /// the one whose own move (charge trip, move before a swap, to a wait node
    /// or back onto the network) it is. A robot that tells its own work is bound to
    /// none after a restart before it is heard: the cancel read back names it.
    fn cancel_robot(&self, task: Uuid) -> Option<Uuid> {
        let read_back = || self.restored_cancels.get(&task).copied();
        let carries = || {
            self.mission_robot
                .get(&self.mission_of_task(task)?)
                .copied()
        };
        let bound = self.task_robot.get(&task).copied();
        bound.or_else(read_back).or_else(carries).or_else(|| {
            self.charge_assignments
                .keys()
                .chain(self.park_moves.keys())
                .chain(self.wait_moves.keys())
                .chain(self.rejoin_moves.keys())
                .copied()
                .find(|robot| self.is_own_task(*robot, task))
        })
    }

    fn own_moves(&self) -> HashMap<Uuid, OwnMoves> {
        let robots: BTreeSet<Uuid> = self
            .charge_assignments
            .keys()
            .chain(self.park_moves.keys())
            .chain(self.wait_moves.keys())
            .chain(self.rejoin_moves.keys())
            .chain(self.giving_way.keys())
            .chain(self.calling_back.keys())
            .copied()
            .collect();
        robots
            .into_iter()
            .map(|robot| {
                // A route read back but not yet taken up, as no report of the
                // robot has named its move since, is still the way it was sent.
                let route = self
                    .route_heads
                    .get(&robot)
                    .filter(|head| head.heard && self.is_own_task(robot, head.task))
                    .and_then(|head| {
                        Some((
                            head.task,
                            self.routes.get(&robot)?.clone(),
                            head.sent.clone(),
                        ))
                    })
                    .or_else(|| {
                        self.restored_own_routes
                            .get(&robot)
                            .filter(|(task, _, _)| self.own_drive(robot, *task).is_some())
                            .cloned()
                    })
                    // Stands as it was handed over while the move waits for the ledger.
                    .or_else(|| {
                        let held = self.held_for_ledger.get(&robot)?;
                        let way = held.way.as_ref();
                        let way = way.filter(|_| self.is_own_task(robot, held.task))?;
                        Some((held.task, way.route.clone(), way.sent.clone()))
                    });
                let (route, route_sent) = match route {
                    Some((task, nodes, sent)) => (Some((task, nodes)), sent),
                    None => (None, RouteSent::default()),
                };
                let moves = OwnMoves {
                    charge: self.charge_assignments.get(&robot).map(KeptCharge::of),
                    park: self.park_moves.get(&robot).cloned(),
                    wait: self.wait_moves.get(&robot).cloned(),
                    rejoin: self.rejoin_moves.get(&robot).cloned(),
                    giving_way: self.giving_way.get(&robot).copied(),
                    calling_back: self.calling_back.get(&robot).copied(),
                    route,
                    route_sent,
                };
                (robot, moves)
            })
            .collect()
    }

    /// Take back what a restart read from `ledger.fleet_state`. A row of a
    /// kind this fleet does not know, or one it cannot read, is passed over
    /// with a warning: the robot it is about is then judged as before. What
    /// the core already holds for a robot is kept: a ledger reached late
    /// restores into a running fleet.
    pub(super) fn restore_fleet_state(&mut self, rows: Vec<FleetStateRow>) {
        let mut cancels = Vec::new();
        let mut unanswered = Vec::new();
        for row in rows {
            let robot = row.robot_id;
            match row.kind.as_str() {
                OWN_MOVE => match serde_json::from_value::<OwnMoves>(row.body) {
                    Ok(moves) => self.restore_own_moves(robot, moves),
                    Err(e) => tracing::warn!(%robot, "fleet state: own moves unreadable: {e}"),
                },
                // Read once every own move is back, as the cancels are.
                UNANSWERED => match serde_json::from_value::<Unanswered>(row.body) {
                    Ok(held) => unanswered.push((robot, held)),
                    Err(e) => tracing::warn!(%robot, "fleet state: held work unreadable: {e}"),
                },
                // Read once every own move is back: a cancel out on one is
                // live only once its move is.
                CANCEL_MARK => match serde_json::from_value::<CancelMarks>(row.body) {
                    Ok(marks) => cancels.push((robot, marks)),
                    Err(e) => tracing::warn!(%robot, "fleet state: cancels out unreadable: {e}"),
                },
                UNHEARD_WAY => match serde_json::from_value::<UnheardWay>(row.body) {
                    Ok(way) => {
                        if !self.unheard_ways.contains_key(&robot)
                            && !self.routes.contains_key(&robot)
                        {
                            self.unheard_ways.insert(robot, way);
                            self.await_word_of(robot);
                        }
                    }
                    Err(e) => tracing::warn!(%robot, "fleet state: unheard way unreadable: {e}"),
                },
                // Kept until the robot says where it is, however long that takes: with
                // no restart, its place would be kept as long.
                LAST_PLACE => match serde_json::from_value::<LastPlace>(row.body) {
                    Ok(LastPlace {
                        x,
                        y,
                        unsure,
                        said,
                        map,
                    }) => {
                        if let Some(said) = said {
                            self.places_said.entry(robot).or_insert(said);
                            if unsure {
                                continue;
                            }
                        }
                        if !self.places_kept.contains_key(&robot) {
                            self.places_kept.insert(robot, (x, y));
                            self.note_map_of(robot, map.as_ref());
                            if unsure {
                                self.places_unsure.insert(robot);
                            }
                        } else if !unsure && self.places_unsure.remove(&robot) {
                            self.places_kept.insert(robot, (x, y));
                            self.note_map_of(robot, map.as_ref());
                        }
                    }
                    Err(e) => tracing::warn!(%robot, "fleet state: last place unreadable: {e}"),
                },
                DOOR_OPEN => match serde_json::from_value::<DoorsLeftOpen>(row.body) {
                    Ok(doors) => self.restore_doors_left_open(robot, doors),
                    Err(e) => tracing::warn!(%robot, "fleet state: open doors unreadable: {e}"),
                },
                CHARGE_MEMORY => match serde_json::from_value::<ChargeMemory>(row.body) {
                    Ok(memory) => self.restore_charge_memory(robot, memory),
                    Err(e) => tracing::warn!(%robot, "fleet state: charge memory unreadable: {e}"),
                },
                PLACE_DOUBT => match serde_json::from_value::<KeptDoubt>(row.body) {
                    Ok(kept) => {
                        let known = ["jumped", "moved", "speed_disagrees"];
                        self.place_doubts.entry(robot).or_insert(PlaceDoubt {
                            variant: read_variant(&kept.variant, known),
                            from: kept.from,
                            to: kept.to,
                            times: kept.times,
                            lasting: true,
                        });
                        self.place_doubts_untold.insert(robot);
                    }
                    Err(e) => tracing::warn!(%robot, "fleet state: place doubt unreadable: {e}"),
                },
                UNCOMMANDED => match serde_json::from_value::<KeptStray>(row.body) {
                    Ok(kept) => {
                        let known = ["no_task", "unknown", "taken", "ended_kept"];
                        let variant = read_variant(&kept.variant, known);
                        self.restore_stray(robot, Stray::kept(variant, kept.task, kept.params));
                    }
                    Err(e) => tracing::warn!(%robot, "fleet state: stopped robot unreadable: {e}"),
                },
                PAYLOAD_ABOARD => match serde_json::from_value::<AboardPayloadId>(row.body) {
                    Ok(kept) => self.restore_aboard_id(robot, kept),
                    Err(e) => tracing::warn!(%robot, "fleet state: payload unreadable: {e}"),
                },
                kind => tracing::warn!(%robot, kind, "fleet state: unknown kind passed over"),
            }
        }
        for (robot, held) in unanswered {
            self.restore_unanswered(robot, held);
        }
        for (robot, marks) in cancels {
            self.restore_cancel_marks(robot, marks);
        }
        self.assert_charge_commands();
    }

    /// Takes back which payload `robot` was left with, unless a person has said since that it
    /// has none aboard, or a robot kept by slot has had one taken on or off since.
    fn restore_aboard_id(&mut self, robot: Uuid, kept: AboardPayloadId) {
        let overtaken = self.is_kept_by_slot(robot) && self.learned_since.contains_key(&robot);
        if !overtaken && !self.confirmed_empty.contains(&robot) {
            self.aboard_ids.entry(robot).or_insert(kept.payload_id);
        }
    }

    /// Hold again for `robot` the work it may have taken with its answer lost: while the work
    /// has still not gone out, waits for that robot's word since it was taken away, or is a
    /// move of the fleet's own that has not been taken. The first steady report of the robot
    /// settles it, as any comes after the dispatch.
    fn restore_unanswered(&mut self, robot: Uuid, held: Unanswered) {
        for task in held.tasks {
            let pending = self
                .find_task(task)
                .is_some_and(|t| t.state() == TaskState::Pending)
                || self.is_withdrawn_out(task)
                || self.own_move_awaits_acceptance(robot, task);
            if self.unanswered.contains_key(&task) || !pending {
                continue;
            }
            self.unanswered.insert(task, robot);
            self.unanswered_marks.insert(task, 0);
            self.await_word_of(robot);
        }
    }

    /// Holds what was read back of `robot` for as long as it is not heard. An alarm names it
    /// for that once the claim window after the hand-over has passed (see
    /// [`Self::detect_comms_lost`]).
    pub(super) fn await_word_of(&mut self, robot: Uuid) {
        let since = self.waiting_since();
        self.unheard_since_restart.entry(robot).or_insert(since);
    }

    /// Raise again the alarm of each door `robot` left open, and note its
    /// report as taken, so the robot repeating it raises nothing more. A door
    /// whose alarm already stands is left as it is.
    fn restore_doors_left_open(&mut self, robot: Uuid, doors: DoorsLeftOpen) {
        let now = self.clock.sim_time_ms();
        for (door, (task, stage)) in doors.doors {
            let standing = self
                .alarms
                .active_alarms()
                .any(|a| a.code.as_str() == DOOR_LEFT_OPEN_CODE && a.source == door);
            if standing {
                continue;
            }
            if self.doors_left_seen.len() == DOORS_LEFT_SEEN_CAP {
                self.doors_left_seen.pop_front();
            }
            self.doors_left_seen.push_back((task, door.clone()));
            let alarm = Self::door_left_open_alarm(&door, robot, task, &stage, now);
            self.stand_alarm(DOOR_LEFT_OPEN_CODE, &door, Some(alarm));
        }
    }

    /// Take back what the fleet remembered of `robot`'s last charges. Its
    /// alarms stand again from these on the next tick that hears the robot.
    fn restore_charge_memory(&mut self, robot: Uuid, memory: ChargeMemory) {
        let now = self.clock.sim_time_ms();
        if let Some(wait) = memory.stopped {
            self.stopped_charges
                .entry(robot)
                .or_insert_with(|| wait.into_wait(now));
        }
        if let Some(wait) = memory.failed {
            self.failed_charges
                .entry(robot)
                .or_insert_with(|| wait.into_wait(now));
        }
        if let Some(jump) = memory.soc_jump {
            self.soc_jumps.entry(robot).or_insert_with(|| SocJump {
                charger: ChargerId(jump.charger),
                from: jump.from,
                to: jump.to,
                within_ms: jump.within_ms,
            });
        }
    }

    /// Take back the cancels out to `robot` whose work is still live, or that
    /// went to one of its own moves now restored, so its answer reads as what
    /// the cancel was for. Each goes out once more as the robot is heard: it
    /// may never have reached the robot (see
    /// [`Self::resend_restored_cancels`]).
    fn restore_cancel_marks(&mut self, robot: Uuid, mut marks: CancelMarks) {
        let live = |core: &Self, task: Uuid| {
            core.find_task(task)
                .is_some_and(|t| t.state().can_transition_to(TaskState::Failed))
                || core.is_own_task(robot, task)
        };
        let mut kept = Vec::new();
        for task in marks.switched_off {
            if live(self, task) {
                self.switched_off_cancels.insert(task);
                kept.push(task);
            }
        }
        for task in marks.take_back {
            if live(self, task) {
                self.take_backs.entry(task).or_insert(robot);
                kept.push(task);
            }
        }
        for (task, nodes) in marks.reroute {
            if live(self, task) {
                let links = marks.reroute_links.remove(&task).unwrap_or_default();
                let off = &off_nodes(nodes) | &off_links(links);
                self.reroute_cancels.entry(task).or_insert(off);
                kept.push(task);
            }
        }
        for (task, way) in marks.give_way {
            if live(self, task) {
                let way = GiveWay {
                    node: way.node,
                    off: &off_nodes(way.off) | &off_links(way.off_links),
                };
                self.yield_cancels.entry(task).or_insert(way);
                kept.push(task);
            }
        }
        for task in kept {
            self.restored_cancels.insert(task, robot);
        }
    }

    fn restore_own_moves(&mut self, robot: Uuid, moves: OwnMoves) {
        let since = self.waiting_since();
        self.own_moves_restored.entry(robot).or_insert(since);
        if let Some(charge) = moves.charge {
            let now = self.clock.sim_time_ms();
            self.read_back.insert(charge.nav_task, 0);
            self.charge_assignments
                .entry(robot)
                .or_insert_with(|| charge.into_assignment(now));
        }
        for (held, kept) in [
            (&mut self.park_moves, moves.park),
            (&mut self.wait_moves, moves.wait),
            (&mut self.rejoin_moves, moves.rejoin),
        ] {
            if let Some(kept) = kept {
                held.entry(robot).or_insert(kept);
            }
        }
        if let Some(task) = moves.giving_way {
            self.giving_way.entry(robot).or_insert(task);
        }
        if let Some(task) = moves.calling_back {
            self.calling_back.entry(robot).or_insert(task);
        }
        if let Some((task, nodes)) = moves.route
            && !self.routes.contains_key(&robot)
        {
            self.restored_own_routes
                .insert(robot, (task, nodes, moves.route_sent));
        }
    }

    /// Tell each charger what its charge cycle wants of it now: held for a
    /// robot on its way, power for one docked at a charger the fleet commands,
    /// idle once the fleet has let the robot go. A restart and a new set of
    /// chargers both find chargers that know nothing of the cycles under way.
    pub(super) fn assert_charge_commands(&self) {
        for assignment in self.charge_assignments.values() {
            // A robot that works the charger over its own PIO asks it for
            // power itself, so the fleet only holds that charger.
            let docked = matches!(
                assignment.stage,
                ChargeStage::Docking | ChargeStage::Charging
            );
            let command = match assignment.stage {
                ChargeStage::Releasing => ChargeCommand::Idle,
                _ if docked && assignment.step.is_none() => ChargeCommand::Charge,
                _ => ChargeCommand::Reserve,
            };
            let _ = self.command_charger(&assignment.charger, command);
        }
    }

    /// The task of the fleet's own move `robot` drives and the node it drives
    /// to, while the move is a drive: a charge cycle on its way to the
    /// charger, or a move before a swap, to a wait node or back onto the
    /// network.
    fn own_drive(&self, robot: Uuid, task: Uuid) -> Option<String> {
        if let Some(a) = self.charge_assignments.get(&robot)
            && a.nav_task == task
            && matches!(a.stage, ChargeStage::Dispatching | ChargeStage::EnRoute)
        {
            return a.dock_node.clone();
        }
        [&self.park_moves, &self.wait_moves, &self.rejoin_moves]
            .iter()
            .find_map(|moves| moves.get(&robot).filter(|m| m.task == task))
            .map(|m| m.node.clone())
    }

    /// The target and kept route of the fleet's own move `task` that `robot`
    /// drives, for [`Self::restore_routes`] to take back: the route the ledger
    /// kept for that very task with what it was sent with, or none, to be
    /// planned from where the robot stands.
    pub(super) fn own_drive_to_take_back(
        &mut self,
        robot: Uuid,
        task: Uuid,
    ) -> Option<(String, Vec<String>, RouteSent)> {
        let target = self.own_drive(robot, task)?;
        let (kept, sent) = self
            .restored_own_routes
            .remove(&robot)
            .filter(|(kept_task, _, _)| *kept_task == task)
            .map(|(_, nodes, sent)| (nodes, sent))
            .unwrap_or_default();
        Some((target, kept, sent))
    }

    /// Let go of kept routes whose move is over: the robot never reported it
    /// again, or it ended.
    pub(super) fn drop_stale_own_routes(&mut self) {
        let stale: Vec<Uuid> = self
            .restored_own_routes
            .iter()
            .filter(|(robot, (task, _, _))| self.own_drive(**robot, *task).is_none())
            .map(|(robot, _)| *robot)
            .collect();
        for robot in stale {
            self.restored_own_routes.remove(&robot);
        }
    }
}

#[cfg(test)]
mod tests;
