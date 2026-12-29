//! The lines an order's work makes for the record of payload instances, and what the
//! core notes for them: where a person who settled the work said that its payload is,
//! and which payload a robot was left with. See ADR-115.
//!
//! A payload has lines only while it is known which one it is: read by a robot where
//! the fleet reads its type, or named by a person. One nobody could read has none.

use super::scans::{Reading, reading_at, reading_of};
use super::{FleetCore, MissionId, Settlement, Uuid};
use crate::mission::{Mission, PayloadSettlement};
use crate::order::Order;
use crate::payload_hold::{HANDOVER_STEPS, starts_laden};
use crate::payload_moves::{MoveKind, MovePlace, PayloadMove};
use crate::task::{Task, TaskState};

/// The steps of `mission` in the order they are done.
pub(super) fn steps(mission: &Mission) -> impl DoubleEndedIterator<Item = &Task> {
    let order = mission.dag().topological_order().unwrap_or_default();
    order.into_iter().filter_map(|id| mission.dag().task(id))
}

/// Where `step`, a pick or a drop, takes its payload from or to.
fn place_of(step: &Task) -> Option<MovePlace> {
    let target = step.target()?.to_owned();
    Some(if step.is_at_port() {
        MovePlace::Port(target)
    } else {
        MovePlace::Node(target)
    })
}

/// Which payload `reading` of a pick says it took on, where that makes it known: a person
/// said it, or a robot read it and the fleet reads payloads of its type (`type_read`). The
/// number a robot gives one of another type is its own.
fn known<'a>(reading: &Reading<'a>, type_read: bool) -> Option<&'a str> {
    reading.id.filter(|_| reading.said || type_read)
}

/// The lines of one mission as they are told.
struct Lines<'a> {
    order: &'a Order,
    told: Vec<PayloadMove>,
}

impl Lines<'_> {
    /// Adds a line `source` makes, learned at `at_ms`. Two steps may be learned done in one
    /// instant, as after a restart: the later one still says that it is the later.
    fn tell(
        &mut self,
        (kind, source): (MoveKind, Uuid),
        payload_id: &str,
        place: MovePlace,
        robot_id: Option<Uuid>,
        at_ms: u64,
    ) {
        let after = self.told.last().map_or(0, |line| line.at_ms + 1);
        self.told.push(PayloadMove {
            id: kind.line_of(source),
            payload_id: payload_id.to_owned(),
            payload_type: self.order.spec().payload_type().map(str::to_owned),
            kind,
            place,
            robot_id,
            solution_id: None,
            at_ms: at_ms.max(after),
            counts: false,
        });
    }
}

/// Every line the work of `mission`, a mission of `order`, has made so far, oldest first.
///
/// They follow from the order and the mission as the ledger keeps them and from nothing
/// else, so whoever reads those back finds the same lines. A payload picked again after a
/// person took back that it was aboard has a line for each pick. A drop done over has one
/// for each try too, for where the payload is, and only the first is a use.
pub(super) fn moves_of(order: &Order, mission: &Mission) -> Vec<PayloadMove> {
    let mut lines = Lines {
        order,
        told: Vec::new(),
    };
    let mut aboard: Option<&str> = None;
    for step in steps(mission).filter(|t| t.state() == TaskState::Completed) {
        let source = step.id().as_uuid();
        let done_at_ms = step.done_at_ms().unwrap_or_default();
        match step.task_type() {
            "pick" => {
                let reading = reading_at(mission, step);
                aboard = reading.as_ref().and_then(|r| known(r, step.is_type_read()));
                let (Some(reading), Some(id)) = (reading, aboard) else {
                    continue;
                };
                // Aboard since the pick was done, and since it was said for one a person
                // named after that.
                let at_ms = if reading.said || done_at_ms == 0 {
                    reading.at_ms
                } else {
                    done_at_ms
                };
                let robot = step.done_by().or(reading.robot);
                if let Some(robot) = robot {
                    let on = MovePlace::Robot(robot);
                    lines.tell((MoveKind::Loaded, source), id, on, Some(robot), at_ms);
                }
                let wanted = order.spec().payload_id.as_deref();
                let wanted = wanted.filter(|wanted| *wanted != id);
                if let Some((wanted, sought)) = wanted.zip(place_of(step)) {
                    lines.tell((MoveKind::Missing, source), wanted, sought, robot, at_ms);
                }
            }
            "drop" => {
                let id = aboard.take().or_else(|| step.brought());
                let (Some(id), Some(place)) = (id, place_of(step)) else {
                    continue;
                };
                let what = (MoveKind::PutDown, source);
                lines.tell(what, id, place, step.done_by(), done_at_ms);
                if let Some(line) = lines.told.last_mut() {
                    line.counts = !step.is_done_before();
                }
            }
            _ => {}
        }
    }
    if let Some(settled) = mission.settled() {
        lines.tell(
            (MoveKind::Settled, mission.id().as_uuid()),
            &settled.payload_id,
            settled.place.clone(),
            Some(settled.robot_id),
            settled.at_ms,
        );
    }
    lines.told
}

impl FleetCore {
    /// Notes that the fleet serves `solution` from here on.
    pub fn note_served(&mut self, solution: &str) {
        self.served = Some(solution.to_owned());
    }

    /// The solution the fleet serves, or served last since it started.
    #[must_use]
    pub fn served(&self) -> Option<&str> {
        self.served.as_deref()
    }

    /// Notes on `task`, a pick or drop `robot` is learned now to have done, what its lines
    /// are to say: who did it, and for a drop that starts the mission which payload the
    /// robot came with.
    pub(super) fn note_handover_done(&mut self, task: Uuid, robot: Uuid) {
        let comes_first = self.mission_of_task(task).is_some_and(|mission| {
            let mut handovers = self.missions.of_id(mission).into_iter().flat_map(steps);
            let first = handovers.find(|t| HANDOVER_STEPS.contains(&t.task_type()));
            first.is_some_and(|t| t.id().as_uuid() == task && t.task_type() == "drop")
        });
        let slot = self.find_task(task).and_then(Task::slot);
        let brought = self.id_aboard(robot, slot).filter(|_| comes_first).cloned();
        if let Some(task) = self.find_task_mut(task) {
            task.note_done_by(robot);
            if brought.is_some() {
                task.note_brought(brought);
            }
        }
    }

    /// Which payload the work of `mission`, on `robot`, is about, where that is known: the
    /// one its last pick took on, or the one the robot came with.
    ///
    /// Where that pick is to be done over and has not gone out, what was read of a payload
    /// last still stands: that is the one the person found somewhere else. Not so what a pick
    /// read that is still done: that payload is the one before, put down since.
    pub(super) fn payload_in_hand(&self, mission: MissionId, robot: Uuid) -> Option<String> {
        let found = self.missions.of_id(mission)?;
        let type_read = steps(found).any(Task::is_type_read);
        if let Some(reading) = reading_of(found) {
            return known(&reading, type_read).map(str::to_owned);
        }
        if starts_laden(found) {
            return self.id_aboard(robot, self.slot_in_hand(mission)).cloned();
        }
        let last = found.scans().last().filter(|_| type_read)?;
        let of_it = |step: &Task| step.id().as_uuid() == last.report.task_id;
        let done = |step: &Task| of_it(step) && step.state() == TaskState::Completed;
        if steps(found).any(done) {
            return None;
        }
        last.report.id.clone()
    }

    /// Forgets which payload was left on a robot that reads empty with no work of its own,
    /// where the fleet does not remember it laden: people have taken it off since a person sent
    /// the robot there with it, and the next one it puts down is another.
    pub(super) fn forget_ids_taken_off(&mut self) {
        let read_empty = self.loads_read.iter().filter(|(_, aboard)| !**aboard);
        let taken_off: Vec<Uuid> = read_empty
            .map(|(robot, _)| *robot)
            .filter(|robot| self.aboard_ids.contains_key(robot) && !self.laden.contains(robot))
            .filter(|robot| !self.mission_robot.values().any(|of| of == robot))
            .collect();
        for robot in taken_off {
            self.aboard_ids.remove(&robot);
        }
        self.forget_ids_taken_out();
    }

    /// Remembers which payload `mission`, over now with one aboard `robot`, leaves there.
    pub(super) fn remember_which(&mut self, mission: MissionId, robot: Uuid) {
        match self.payload_in_hand(mission, robot) {
            Some(id) => self.aboard_ids.insert(robot, id),
            None => self.aboard_ids.remove(&robot),
        };
    }

    /// Keeps on `mission` where the person who settled it says that its payload,
    /// `payload_id` held on `robot`, is.
    pub(super) fn note_settlement(
        &mut self,
        mission: MissionId,
        payload_id: String,
        robot: Uuid,
        settlement: &Settlement,
    ) {
        let place = self.place_settled(mission, settlement);
        let at_ms = self.wall_ms();
        if let Some(mission) = self.missions.of_id_mut(mission) {
            mission.keep_settlement(PayloadSettlement {
                payload_id,
                robot_id: robot,
                place,
                at_ms,
            });
        }
    }

    /// Where `settlement` of `mission` has the payload: the port the order's payload goes to
    /// or was picked at, or what a person named, where the site has that.
    fn place_settled(&self, mission: MissionId, settlement: &Settlement) -> MovePlace {
        let place = match settlement {
            Settlement::Delivered => {
                let record = self.orders.record_of_mission(mission);
                record.and_then(|r| r.order().spec().destination())
            }
            Settlement::ReturnedToOrigin => {
                let found = self.missions.of_id(mission);
                found.and_then(crate::payload_hold::picked_at)
            }
            Settlement::Elsewhere { place } => Some(place.as_str()),
            Settlement::Unknown => None,
        };
        let Some(place) = place else {
            return MovePlace::Unknown(None);
        };
        let Some(world) = &self.world else {
            return MovePlace::Unknown(Some(place.to_owned()));
        };
        let place = world.canonical_place(place, self.site.order_targets);
        if world.is_port(place) {
            MovePlace::Port(place.to_owned())
        } else if world.is_node(place) {
            MovePlace::Node(place.to_owned())
        } else {
            MovePlace::Unknown(Some(place.to_owned()))
        }
    }
}
