//! What a pick is asked to read of the payload it takes on, and what becomes of the
//! reading: kept once on its mission, compared with the id the order names and told
//! to the upstream. A robot that took on another payload than the order's, or one
//! nobody could read, is held with it at a wait node until it is said where that
//! goes, or which it is. The site, or the payload's type, may have said that beforehand: a
//! wrong one is put away or carried on, and one nobody could read carried on. See ADR-115.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use probe_fleet_interface::handover::features::PAYLOAD_SCAN;
use probe_fleet_interface::{ScanReport, ScanRequest, TaskSpec};
use probe_host_interface::{HostIdentityState, HostPayloadIdentity};

use super::holds::may_set_off;
use super::{
    Alarm, AlarmGrade, AlarmRecovery, ExceptionReport, FleetCore, Hold, HoldError, HostOrderState,
    MissionId, OrderId, PayloadJudgement, RobotInput, Uuid, alarm_params,
};
use crate::ids::TaskId;
use crate::mission::{Mission, PayloadConfirmation, TaskScan};
use crate::order::StepKind;
use crate::order_manager::OrderRecord;
use crate::payload_hold::{EndReason, HeldOutcome, PutAway};
use crate::site_policy::OnMismatch;
use crate::task::{Task, TaskState};

/// How many readings a robot makes of an identifier before it gives up.
const SCAN_TRIES: u8 = 3;

/// Alarm code standing on an order whose robot carries another payload than the
/// one the order names.
pub const PAYLOAD_ID_MISMATCH_CODE: &str = "order_payload_id_mismatch";
/// Alarm code standing on an order whose robot carries a payload whose
/// identifier nobody could read.
pub const PAYLOAD_ID_UNREAD_CODE: &str = "order_payload_id_unread";

/// The `variant` of [`PAYLOAD_ID_MISMATCH_CODE`] while the payload is on its way to the
/// site's put-away port. Where it does not go there, that is the word of why
/// ([`NotPutAway::as_str`](crate::payload_hold::NotPutAway::as_str)).
const PUT_AWAY: &str = "put_away";
/// The `variant` of [`PAYLOAD_ID_UNREAD_CODE`] and of [`PAYLOAD_ID_MISMATCH_CODE`] where the
/// payload goes on all the same.
const CARRIED_ON: &str = "carried_on";
/// The `variant` of [`PAYLOAD_ID_MISMATCH_CODE`] while the payload is on its way to where the
/// upstream or a person said, which `goes_to` names.
const SENT_ON: &str = "sent_on";

/// Why the work is not to take a payload where the order says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum IdentityStop {
    /// It is another payload than the order names.
    Mismatch,
    /// Nobody could read which it is.
    Unread,
}

impl IdentityStop {
    /// What holds work that stops for this and for nothing else.
    pub(super) const fn cause(self) -> EndReason {
        match self {
            Self::Mismatch => EndReason::PayloadMismatch,
            Self::Unread => EndReason::PayloadUnread,
        }
    }

    /// Writes this on `hold`, whatever it is held for, once. Work that is to end some
    /// other way already still does, and waits for a word all the same, or to be put away
    /// where `put_away` says that such a payload is.
    pub(super) fn stamp(self, hold: &mut Hold, put_away: bool) {
        match self {
            Self::Mismatch if !hold.is_wrong() => {
                hold.mismatched = true;
                hold.put_away = put_away.then_some(PutAway::Due);
                if hold.outcome == HeldOutcome::MissionFailed && !hold.withdrawn {
                    hold.outcome = HeldOutcome::PayloadMismatch;
                }
                // A word given before this was known is no answer to it.
                hold.place_given = false;
            }
            Self::Mismatch => {}
            Self::Unread => hold.unread = true,
        }
    }
}

/// The grade of an alarm about a payload's identity, and its values.
type Said = (AlarmGrade, BTreeMap<String, String>);

/// What a person's word of which payload is aboard did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdEntered {
    /// The robot that has it.
    pub robot: Uuid,
    /// The same was entered before: nothing was done.
    pub repeated: bool,
    /// The work goes on by it.
    pub went_on: bool,
}

/// What is known of which payload a pick took on.
pub(super) struct Reading<'a> {
    /// The pick.
    task: Uuid,
    /// And its try.
    attempt: u32,
    /// The identifier; `None` where nobody could read it.
    pub(super) id: Option<&'a str>,
    /// A person said it, not the robot.
    pub(super) said: bool,
    /// The robot that read it.
    pub(super) robot: Option<Uuid>,
    /// Wall clock, Unix ms, the fleet learned it.
    pub(super) at_ms: u64,
}

/// What is known of the payload the last pick of `mission` that went out took on.
pub(super) fn reading_of(mission: &Mission) -> Option<Reading<'_>> {
    let dag = mission.dag();
    let order = dag.topological_order().ok()?;
    let mut steps = order.iter().rev().filter_map(|id| dag.task(*id));
    let pick = steps.find(|t| {
        Some(t.task_type()) == StepKind::Pick.action_task_type()
            && (t.state() != TaskState::Pending || t.went_out_before())
    })?;
    reading_at(mission, pick)
}

/// What is known of the payload `pick`, a step of `mission`, took on.
///
/// Only the last try of the pick speaks: one before it may have taken on another
/// payload. A pick done that asked for a reading and brought none left its payload
/// unread: the robot was stopped as it read, and a person found the payload aboard. One
/// that asked for none says nothing.
pub(super) fn reading_at<'a>(mission: &'a Mission, pick: &Task) -> Option<Reading<'a>> {
    let (task, attempt) = (pick.id().as_uuid(), pick.attempt());
    let reading = |id, robot, at_ms| Reading {
        task,
        attempt,
        id,
        said: false,
        robot,
        at_ms,
    };
    let said = mission.confirmed();
    if let Some(said) = said.filter(|said| (said.task_id, said.attempt) == (task, attempt)) {
        return Some(Reading {
            said: true,
            ..reading(Some(said.payload_id.as_str()), None, said.at_ms)
        });
    }
    let mut scans = mission.scans().iter();
    if let Some(scan) =
        scans.find(|scan| (scan.report.task_id, scan.report.attempt) == (task, attempt))
    {
        return Some(reading(
            scan.report.id.as_deref(),
            Some(scan.robot_id),
            scan.at_ms,
        ));
    }
    let unread = pick.state() == TaskState::Completed && pick.scan_asked();
    unread.then(|| reading(None, None, pick.done_at_ms().unwrap_or_default()))
}

impl FleetCore {
    /// What the pick `spec` sends `robot` is to read: nothing unless the payload
    /// type it takes on is read and the robot says it reads. The id the order
    /// names is never among it: the robot says what it reads and the fleet judges.
    pub(super) fn scan_asked(
        &self,
        inputs: &[RobotInput],
        robot: Uuid,
        spec: &TaskSpec,
    ) -> Option<ScanRequest> {
        if Some(spec.task_type.as_str()) != StepKind::Pick.action_task_type() {
            return None;
        }
        let source = self.payload_facts.scan_by(spec.payload.as_deref()?)?;
        let input = inputs.iter().find(|input| input.robot_id == robot)?;
        let reads = input.handover.announce.as_ref()?.carries(PAYLOAD_SCAN);
        reads.then(|| ScanRequest {
            sources: vec![source],
            tries: SCAN_TRIES,
        })
    }

    /// Keeps on the pick or drop `spec`, as it goes out, what its end is judged by: whether
    /// it asks for a reading, as a pick that ends without the one it asked for has left its
    /// payload unread; and whether its payload type is read and its place a port, which a
    /// restarted fleet knows only from the handover on. With it goes the slot `robot` is told
    /// to work, where it works by slots: the ledger holds which one before the robot has it.
    pub(super) fn note_sent_out(&mut self, robot: Uuid, spec: &TaskSpec) {
        let Some(task) = self.find_task(spec.task_id) else {
            return;
        };
        if !crate::payload_hold::HANDOVER_STEPS.contains(&task.task_type()) {
            return;
        }
        let (read, at_port) = self.type_read_and_port(task, spec.payload.as_deref());
        let new = (spec.scan.is_some(), read, at_port);
        let told = spec.equipment.as_ref().and_then(|step| step.slot.as_ref());
        let works = |slot: &&String| self.slots_of(robot).is_some_and(|s| s.contains(slot));
        let slot = told.filter(works).cloned();
        if new == (task.scan_asked(), task.is_type_read(), task.is_at_port())
            && slot.as_deref() == task.slot()
        {
            return;
        }
        if let Some(task) = self.find_task_mut(spec.task_id) {
            task.note_scan_asked(new.0);
            task.note_type_read(new.1);
            task.note_at_port(new.2);
            task.note_slot(slot);
        }
    }

    /// Whether the pick or drop `task` takes on a payload of a type the fleet reads,
    /// `payload`, and whether its place is a port.
    fn type_read_and_port(&self, task: &Task, payload: Option<&str>) -> (bool, bool) {
        let picks = Some(task.task_type()) == StepKind::Pick.action_task_type();
        let read = payload.is_some_and(|payload| self.payload_facts.scan_by(payload).is_some());
        let place = self.world.as_ref().zip(task.target());
        let at_port = place.is_some_and(|(world, place)| world.is_port(place));
        (picks && read, at_port)
    }

    /// Keeps on the pick or drop `task`, which a person says is done though this try of it
    /// never went out, what [`Self::note_sent_out`] would have.
    ///
    /// A pick of a type that is read counts as one that asked for a reading and brought none,
    /// whether or not its robot reads: people have put the payload on it by hand, and nobody
    /// has said which one it is.
    pub(super) fn note_done_unsent(&mut self, task: Uuid) {
        let Some(found) = self.find_task(task).filter(|task| {
            task.state() == TaskState::Pending && (!task.went_out_before() || task.is_done_before())
        }) else {
            return;
        };
        let payload = self.mission_of_task(task);
        let payload = payload.and_then(|mission| self.payload_type_of(mission));
        let (read, at_port) = self.type_read_and_port(found, payload.as_deref());
        if let Some(task) = self.find_task_mut(task) {
            task.note_scan_asked(read);
            task.note_type_read(read);
            task.note_at_port(at_port);
        }
    }

    /// Keeps each reading the robots' reports carry on the mission of its task,
    /// once per task and try, and tells the upstream. A report repeats a reading
    /// until its robot's next dispatch. One of a task the fleet does not hold is
    /// dropped, and looked at again while it comes: missions may still be on their
    /// way back after a restart. Every kind of robot's readings come in here, so here they
    /// are [`cleaned`](ScanReport::cleaned) of what their readers put around them.
    pub(super) fn take_scans(&mut self, inputs: &[RobotInput]) {
        for input in inputs {
            let Some(report) = &input.last_scan else {
                continue;
            };
            let reading = (report.task_id, report.attempt);
            let heard = self.scans_heard.insert(input.robot_id, reading) == Some(reading);
            let Some(mission) = self.missions.of_task(TaskId::from_uuid(report.task_id)) else {
                if !heard {
                    tracing::warn!(
                        robot = %input.robot_id,
                        task = %report.task_id,
                        attempt = report.attempt,
                        "a robot read a payload for a task the fleet does not hold: dropped"
                    );
                }
                continue;
            };
            if mission.has_scan(report) {
                continue;
            }
            let mission = mission.id();
            let scan = TaskScan {
                report: report.cleaned(),
                robot_id: input.robot_id,
                at_ms: self.wall_ms(),
            };
            if let Some(mission) = self.missions.of_id_mut(mission) {
                mission.keep_scan(scan);
            }
            self.outdate_answer(mission, report);
            let order = self.orders.record_of_mission(mission);
            if let Some(order) = order.map(|record| record.order().id()) {
                self.report_scan(order);
            }
        }
    }

    /// Has what was said of the payload of `mission` before the reading just kept say
    /// nothing any more: where a wrong one was to go is no answer to another found since,
    /// and work sent on for a wrong one is ordinary work again where it was that no more.
    ///
    /// `scan` is that reading: one of a try that is over changes nothing.
    fn outdate_answer(&mut self, mission: MissionId, scan: &ScanReport) {
        let now = self.missions.of_id(mission).and_then(reading_of);
        if now.is_none_or(|now| (now.task, now.attempt) != (scan.task_id, scan.attempt)) {
            return;
        }
        let wrong = self.reads_as(mission) == Some(IdentityStop::Mismatch);
        if wrong {
            let on = self.winding_up.get_mut(&mission);
            let holds = on.into_iter().chain(self.held.get_mut(&mission));
            for hold in holds.filter(|hold| hold.is_wrong()) {
                hold.place_given = false;
            }
        } else if let Some(hold) = self.winding_up.get_mut(&mission) {
            hold.mismatched = false;
            if hold.outcome == HeldOutcome::PayloadMismatch {
                self.winding_up.remove(&mission);
            }
        }
    }

    /// Judges anew each hold that waits for which payload is aboard once that is known all the
    /// same: the robot's reading came after the hold, or a person said it before the handover,
    /// when nobody knew what the site makes of a wrong one.
    ///
    /// The robot has stood with the payload since, and people may have taken it off. So the
    /// work goes on by itself only where the robot may set off and the payload is still aboard
    /// ([`Self::still_aboard`]); otherwise a person has it go on, and is asked for no
    /// identifier any more. A wrong payload is put away on the same terms.
    fn judge_identified(&mut self, inputs: &[RobotInput]) {
        if self.awaiting_handover {
            return;
        }
        let awaits = self
            .held
            .iter()
            .filter(|(_, hold)| hold.unread && hold.judgement != PayloadJudgement::Absent);
        let known = awaits.filter_map(|(mission, hold)| {
            let read = reading_of(self.missions.of_id(*mission)?)?;
            read.id?;
            let mut robots = inputs.iter().filter(|i| i.robot_id == hold.robot);
            let sets_off = robots.any(may_set_off) && self.still_aboard(*mission, hold);
            Some((*mission, hold.cause, read.said, sets_off))
        });
        for (mission, cause, said, sets_off) in known.collect::<Vec<_>>() {
            let goes = self.is_identified(mission);
            if goes && sets_off {
                // It is there to go on: nothing refuses what may.
                let _ = self.go_on(mission.as_uuid(), said);
                continue;
            }
            let Some(hold) = self.held.get_mut(&mission) else {
                continue;
            };
            if hold.put_away == Some(PutAway::Due) {
                hold.put_away = Some(PutAway::PutOff);
            }
            if hold.cause != cause && self.site.exception_report == ExceptionReport::Notify {
                self.tell_reading(mission);
            }
        }
    }

    /// Writes on each hold what was read of its payload, where that is still with the
    /// robot and is to stop the work: a reading may come after the hold, and the site's
    /// word on it after both. So it is on what a person sent on. Only a hold that waited for
    /// which payload it is, and for nothing else, goes on by it ([`Self::judge_identified`]).
    pub(super) fn take_up_readings(&mut self, inputs: &[RobotInput]) {
        self.judge_identified(inputs);
        let sent_on = self.redirects.iter().map(|(m, r)| (m, &r.hold));
        let holds = self.held.iter().chain(sent_on);
        let new: Vec<(MissionId, IdentityStop)> = holds
            .filter(|(_, hold)| hold.judgement != PayloadJudgement::Absent)
            .filter_map(|(mission, hold)| {
                let stop = self.identity_stop(*mission)?;
                let known = match stop {
                    IdentityStop::Mismatch => hold.is_wrong(),
                    IdentityStop::Unread => hold.unread,
                };
                (!known).then_some((*mission, stop))
            })
            .collect();
        for (mission, stop) in new {
            let put_away = self.is_to_be_put_away(mission);
            if let Some(hold) = self.held.get_mut(&mission) {
                stop.stamp(hold, put_away);
            } else if let Some(sent_on) = self.redirects.get_mut(&mission) {
                // It goes where a person said.
                stop.stamp(&mut sent_on.hold, false);
            }
            self.tell_unread_with_no_reading(mission);
        }
    }

    /// The missions under way that are to stop for what was read of the payload aboard,
    /// and have not been told since where it goes.
    pub(super) fn to_stop_for_a_reading(&self) -> Vec<MissionId> {
        let live = self.missions.iter().filter(|m| !m.state().is_terminal());
        live.map(Mission::id)
            .filter(|m| {
                !self.held.contains_key(m)
                    && !self.withdrawn.contains_key(m)
                    && !self.redirects.contains_key(m)
                    && self
                        .identity_stop(*m)
                        .is_some_and(|stop| stop == IdentityStop::Unread || !self.answered(*m))
            })
            .collect()
    }

    /// Whether it is said where the wrong payload of `mission`, which goes on, is to go.
    fn answered(&self, mission: MissionId) -> bool {
        let on = self.winding_up.get(&mission);
        on.is_some_and(|hold| hold.is_wrong() && hold.place_given)
    }

    /// What the last reading of `mission`'s payload says against taking it where the
    /// order says, whatever the site makes of it.
    fn reads_as(&self, mission: MissionId) -> Option<IdentityStop> {
        let Some(read) = reading_of(self.missions.of_id(mission)?)?.id else {
            return Some(IdentityStop::Unread);
        };
        let record = self.orders.record_of_mission(mission)?;
        let expected = record.order().spec().payload_id.as_deref()?;
        (expected != read).then_some(IdentityStop::Mismatch)
    }

    /// Whether the fleet reads payloads of the type `mission` carries. A robot may say what
    /// it read all the same, by numbers of its own: that is kept and told, and stops
    /// nothing.
    fn reads_payload_of(&self, mission: MissionId) -> bool {
        let payload = self.payload_type_of(mission);
        payload.is_some_and(|payload| self.payload_facts.scan_by(&payload).is_some())
    }

    /// What becomes of a payload of `mission` that is not its order's: as the payload's type
    /// says, or else the site.
    fn on_mismatch_of(&self, mission: MissionId) -> OnMismatch {
        let payload = self.payload_type_of(mission);
        let of_type = payload.and_then(|payload| self.payload_facts.on_mismatch(&payload));
        of_type.unwrap_or(self.site.on_mismatch)
    }

    /// What becomes of the payload of held `mission`, whose identifier is awaited, once a person
    /// enters another than the order's. Where it would be put away and the site has no port to
    /// use, the order is over or the robot stands for something else, that is to wait. `None`
    /// where it would be carried on and the work stands for more than the identifier.
    pub(super) fn on_other_id(&self, mission: MissionId, hold: &Hold) -> Option<OnMismatch> {
        let says = self.on_mismatch_of(mission);
        match says {
            OnMismatch::Wait => Some(says),
            OnMismatch::CarryOn => hold.goes_on_once_identified().then_some(says),
            OnMismatch::PutAway => {
                let sets_off = self.put_away_port().is_some()
                    && hold.is_for_a_word()
                    && !hold.is_of_an_order_over()
                    && self.put_down_elsewhere(mission).is_some();
                Some(if sets_off { says } else { OnMismatch::Wait })
            }
        }
    }

    /// The port the site has payloads put away at, where it is one a robot can go to.
    fn put_away_port(&self) -> Option<&str> {
        let world = self.world.as_ref()?;
        let port = self.site.put_away_at.as_deref()?;
        (world.is_port(port) && world.place_node(port).is_some()).then_some(port)
    }

    /// The port the payload of `mission`, found wrong, is about to be put away at: its robot
    /// ends the step it is on first. `None` where it will not be, as far as that is known by
    /// now: the robot's way there is judged as it sets off.
    fn about_to_put_away_at(&self, mission: MissionId) -> Option<&str> {
        let stops = !self.held.contains_key(&mission)
            && !self.withdrawn.contains_key(&mission)
            && !self.redirects.contains_key(&mission)
            && self.identity_stop(mission) == Some(IdentityStop::Mismatch)
            && !self.answered(mission);
        if !stops || !self.is_to_be_put_away(mission) {
            return None;
        }
        let tasks = self.missions.of_id(mission)?.dag().tasks().iter();
        let to_come = tasks.filter(|t| {
            t.state() == TaskState::Pending
                && crate::payload_hold::HANDOVER_STEPS.contains(&t.task_type())
        });
        let goes = match to_come.count() {
            0 => true,
            1 => self.delivery_of(mission).is_some(),
            _ => false,
        };
        self.put_away_port().filter(|_| goes)
    }

    /// Whether a payload of `mission` that is not its order's is put away.
    pub(super) fn is_to_be_put_away(&self, mission: MissionId) -> bool {
        self.on_mismatch_of(mission) == OnMismatch::PutAway
    }

    /// Whether the payload of `mission` is of a type that is carried on though nobody could
    /// read it.
    fn carries_unread(&self, mission: MissionId) -> bool {
        let payload = self.payload_type_of(mission);
        payload.is_some_and(|payload| self.payload_facts.carries_unread(&payload))
    }

    /// Why the work of `mission` is not to take its payload where the order says, by
    /// the last reading and what the site and the payload's type say of a wrong one and of
    /// one nobody could read. Nothing is judged before the handover: it brings those words
    /// and the types that are read.
    pub(super) fn identity_stop(&self, mission: MissionId) -> Option<IdentityStop> {
        let stop = self.reads_as(mission)?;
        let carries_on = match stop {
            IdentityStop::Mismatch => self.on_mismatch_of(mission) == OnMismatch::CarryOn,
            IdentityStop::Unread => self.carries_unread(mission),
        };
        let read = self.missions.of_id(mission).and_then(reading_of);
        let counts = read.is_some_and(|read| read.said) || self.reads_payload_of(mission);
        (counts && !carries_on && !self.awaiting_handover).then_some(stop)
    }

    /// Whether `mission` comes to its end with a payload aboard that the handover may yet
    /// have it stop for. Nothing more of its work goes out meanwhile, and ended it could
    /// not be held.
    pub(super) fn ends_unjudged(&self, mission: &Mission) -> bool {
        self.awaiting_handover
            && !mission.state().is_terminal()
            && mission.is_completable()
            && crate::payload_hold::ends_laden(mission)
            && self.reads_as(mission.id()).is_some()
    }

    /// Takes the upstream's word of where the payload of `mission` goes for its answer to
    /// a wrong one it was told of, where the work has yet to stop for that: it goes on
    /// there, and its order ends as that of a wrong payload.
    pub(super) fn take_as_answer(&mut self, mission: MissionId) {
        if self.held.contains_key(&mission)
            || self.identity_stop(mission) != Some(IdentityStop::Mismatch)
        {
            return;
        }
        let Some((robot, judged)) = self.may_carry(mission) else {
            return;
        };
        let since_ms = self.clock.sim_time_ms();
        let on = self.winding_up.entry(mission).or_insert_with(|| Hold {
            robot,
            cause: EndReason::PayloadMismatch,
            judgement: judged.judgement,
            place: judged.at.place,
            grounds: judged.at.grounds,
            outcome: HeldOutcome::MissionFailed,
            since_ms,
            resumable: false,
            withdrawn: false,
            place_given: false,
            unread: false,
            mismatched: false,
            put_away: None,
            refused: None,
            blocked_by: None,
            hangs: false,
            held_with: None,
            kept_by: None,
            word_to_come: false,
        });
        IdentityStop::Mismatch.stamp(on, false);
        on.place_given = true;
    }

    /// A person says which payload the robot of held `mission` has, where reading it
    /// failed. The one the order names, or any where it names none, has the work go
    /// on. Another is a mismatch, and is treated as one read. Before the handover the word is
    /// kept, and judged once that has come ([`Self::judge_identified`]).
    ///
    /// # Errors
    /// [`HoldError::NotHeld`] for a mission not held, and [`HoldError::NoIdAwaited`]
    /// for one that awaits no identifier.
    pub fn confirm_payload_id(
        &mut self,
        mission: Uuid,
        payload_id: &str,
        by: Option<&str>,
    ) -> Result<IdEntered, HoldError> {
        let id = MissionId::from_uuid(mission);
        let found = self.missions.of_id(id).ok_or(HoldError::NotHeld)?;
        let reading = reading_of(found).map(|r| {
            let same = r.said && r.id == Some(payload_id);
            (r.task, r.attempt, same)
        });
        if let Some((.., true)) = reading {
            let held = self.held.get(&id).map(|hold| hold.robot);
            let robot = held.or_else(|| self.mission_robot.get(&id).copied());
            return Ok(IdEntered {
                robot: robot.unwrap_or_else(Uuid::nil),
                repeated: true,
                went_on: false,
            });
        }
        let hold = self.held.get(&id).ok_or(HoldError::NotHeld)?;
        let robot = hold.robot;
        let (true, Some((task_id, attempt, _))) = (hold.unread, reading) else {
            return Err(HoldError::NoIdAwaited);
        };
        let confirmation = PayloadConfirmation {
            task_id,
            attempt,
            payload_id: payload_id.to_owned(),
            by: by.map(str::to_owned),
            at_ms: self.wall_ms(),
        };
        if let Some(found) = self.missions.of_id_mut(id) {
            found.keep_confirmation(confirmation);
        }
        tracing::info!(%mission, %robot, payload_id, "a person says which payload is aboard");
        // From here on the word is kept, and what stands against going on is the hold's to
        // say.
        let goes = !self.awaiting_handover && self.is_identified(id);
        let went_on = goes
            && self
                .go_on(mission, true)
                .inspect_err(
                    |e| tracing::warn!(%mission, "its payload is known, and it stays held: {e}"),
                )
                .is_ok();
        // Going on, it was told already where the site has the upstream hear of holds.
        let told = went_on && self.site.exception_report == ExceptionReport::Notify;
        let order = self.orders.record_of_mission(id).map(|r| r.order().id());
        if let Some(order) = order.filter(|_| !told) {
            self.report_scan(order);
        }
        Ok(IdEntered {
            robot,
            repeated: false,
            went_on,
        })
    }

    /// Lets the hold of `mission` wait no more for which payload is aboard, now that it is
    /// known, and says whether the work goes on by that: where nothing but that
    /// held it, or where it waited for the upstream's word of where the payload goes too
    /// and has that. Otherwise the hold says what it stands for.
    fn is_identified(&mut self, mission: MissionId) -> bool {
        let stop = self.identity_stop(mission);
        let put_away = self.is_to_be_put_away(mission);
        let Some(hold) = self.held.get_mut(&mission) else {
            return false;
        };
        hold.unread = false;
        if let Some(stop) = stop {
            stop.stamp(hold, put_away);
        }
        let goes = hold.goes_on_once_identified();
        if !goes && hold.cause == EndReason::PayloadUnread {
            hold.cause = match hold.outcome {
                _ if hold.is_wrong() => EndReason::PayloadMismatch,
                _ if hold.withdrawn => EndReason::UpstreamCancel,
                HeldOutcome::DeadlineExceeded => EndReason::DeadlineExceeded,
                HeldOutcome::Cancelled { .. } => EndReason::WorldSwap,
                _ => hold.cause,
            };
        }
        goes
    }

    /// What becomes of the payload of `mission`, which is wrong, where the site has such a one
    /// put away: that it is on its way or about to be, or why it waits instead, and the port.
    fn put_away_said(&self, mission: MissionId) -> Option<(&'static str, String)> {
        let sent_on = self.redirects.get(&mission);
        if let Some(sent_on) = sent_on.filter(|sent_on| sent_on.put_away) {
            return Some((PUT_AWAY, sent_on.place.clone()));
        }
        if let Some(port) = self.about_to_put_away_at(mission) {
            return Some((PUT_AWAY, port.to_owned()));
        }
        let (why, port) = self.held.get(&mission)?.not_put_away()?;
        Some((why.as_str(), port.unwrap_or_default().to_owned()))
    }

    /// Where the payload of `mission`, which is wrong, is on its way by the word of a person or
    /// of the upstream, given since that was known; not while it is held.
    fn sent_on_to(&self, mission: MissionId) -> Option<&str> {
        if let Some(sent_on) = self.redirects.get(&mission) {
            return Some(&sent_on.place)
                .filter(|_| !sent_on.put_away)
                .map(String::as_str);
        }
        if self.held.contains_key(&mission) || !self.answered(mission) {
            return None;
        }
        let record = self.orders.record_of_mission(mission)?;
        record.order().spec().destination()
    }

    /// What the alarm of the payload of `mission`, which is wrong, says of what becomes of it,
    /// and its grade: with that decided nobody is called. Nothing is said of one that waits to
    /// be told where it goes with the site having it wait.
    fn wrong_said(&self, mission: MissionId) -> Said {
        let said = |variant: &str| ("variant", variant.to_owned());
        if let Some((variant, port)) = self.put_away_said(mission) {
            let params = alarm_params([said(variant), ("put_away_at", port)]);
            return (AlarmGrade::Warning, params);
        }
        if let Some(place) = self.sent_on_to(mission) {
            let params = alarm_params([said(SENT_ON), ("goes_to", place.to_owned())]);
            return (AlarmGrade::Caution, params);
        }
        let carried_on = !self.held.contains_key(&mission)
            && !self.awaiting_handover
            && self.on_mismatch_of(mission) == OnMismatch::CarryOn;
        if carried_on {
            return (AlarmGrade::Caution, alarm_params([said(CARRIED_ON)]));
        }
        (AlarmGrade::Warning, BTreeMap::new())
    }

    /// Whether the payload of `mission`, which nobody could read, goes on all the same: its
    /// type has it so, and nothing waits, or waited, for a person to say which it is.
    fn goes_on_unread(&self, mission: MissionId) -> bool {
        let sent_on = self.redirects.get(&mission).map(|r| &r.hold);
        let hold = self.held.get(&mission).or(sent_on);
        self.carries_unread(mission) && !hold.is_some_and(|hold| hold.unread)
    }

    /// Stands one alarm per order whose robot has a payload read to be another than
    /// the order's, or one nobody could read, and clears it once that payload is off
    /// the robot or the order has ended. What it asks of a person is its `variant`: where the
    /// payload is put away, sent on or carried on they have nothing to say, and one sent on or
    /// carried on stands at the grade that calls nobody.
    pub(super) fn signal_payload_identities(&mut self) {
        let mut wrong: BTreeMap<(&'static str, String), Said> = BTreeMap::new();
        for record in self.orders.records() {
            if record.order().state().is_terminal() {
                continue;
            }
            for mission in record.missions() {
                let live = self.missions.of_id(*mission);
                let live = live.filter(|m| !m.state().is_terminal());
                let hold = self.held.get(mission);
                let judged = hold.is_some_and(Hold::of_identity) || self.reads_payload_of(*mission);
                if !judged || live.and_then(reading_of).is_none() {
                    continue;
                }
                let robot = match hold {
                    Some(hold) => {
                        (hold.judgement != PayloadJudgement::Absent).then_some(hold.robot)
                    }
                    None => self.may_carry(*mission).map(|(robot, _)| robot),
                };
                let Some(robot) = robot else {
                    continue;
                };
                let order = record.order().id().as_uuid();
                let Some(identity) = self.payload_identity(order) else {
                    continue;
                };
                let mut params = alarm_params([
                    ("order", record.external_id().to_owned()),
                    ("robot", robot.to_string()),
                    ("expected", identity.expected.unwrap_or_default()),
                    ("read", identity.scanned.unwrap_or_default()),
                ]);
                let mut grade = AlarmGrade::Warning;
                let code = match identity.state {
                    Some(HostIdentityState::Mismatch) => {
                        let (said_at, mut said) = self.wrong_said(*mission);
                        grade = said_at;
                        params.append(&mut said);
                        PAYLOAD_ID_MISMATCH_CODE
                    }
                    Some(HostIdentityState::Unreadable) => {
                        if self.goes_on_unread(*mission) {
                            grade = AlarmGrade::Caution;
                            params.append(&mut alarm_params([("variant", CARRIED_ON.to_owned())]));
                        }
                        PAYLOAD_ID_UNREAD_CODE
                    }
                    _ => continue,
                };
                wrong.insert((code, record.order().id().to_string()), (grade, params));
            }
        }
        let stale: Vec<(String, String)> = self
            .alarms
            .active_alarms()
            .filter(|a| {
                let code = a.code.as_str();
                code == PAYLOAD_ID_MISMATCH_CODE || code == PAYLOAD_ID_UNREAD_CODE
            })
            .filter(|a| {
                !wrong
                    .keys()
                    .any(|(code, source)| a.code.as_str() == *code && a.source == *source)
            })
            .map(|a| (a.code.to_string(), a.source.clone()))
            .collect();
        for (code, source) in stale {
            self.stand_alarm(&code, &source, None);
        }
        let now = self.clock.sim_time_ms();
        for ((code, source), (grade, params)) in wrong {
            let said = |key: &str| params.get(key).map(String::as_str).unwrap_or_default();
            let order = said("order");
            let mut message = if code == PAYLOAD_ID_MISMATCH_CODE {
                format!("The robot of order {order} carries another payload than the order names")
            } else {
                format!("The identifier of the payload of order {order} could not be read")
            };
            match said("variant") {
                "" => {}
                CARRIED_ON => message.push_str(": it is carried on all the same"),
                PUT_AWAY => {
                    // Writing to a string never fails.
                    let _ = write!(message, ": it is put away at {}", said("put_away_at"));
                }
                why => {
                    let port = said("put_away_at");
                    // Writing to a string never fails.
                    let _ = write!(message, ": it cannot be put away at `{port}` ({why})");
                }
            }
            let alarm = Alarm::new(code, grade, message, &source, now)
                .with_params(params)
                .with_recovery(AlarmRecovery::Auto);
            self.stand_alarm(code, &source, Some(alarm));
        }
    }

    /// Whether anything is known, or known not to be, of which payload `mission` took on.
    pub(super) fn is_read(&self, mission: MissionId) -> bool {
        self.missions.of_id(mission).and_then(reading_of).is_some()
    }

    /// Tells the upstream what is read now of the payload of `mission`.
    pub(super) fn tell_reading(&mut self, mission: MissionId) {
        let order = self.orders.record_of_mission(mission);
        if let Some(order) = order.map(|record| record.order().id()) {
            self.report_scan(order);
        }
    }

    /// Tells the upstream of an order still open how it stands, now that a reading
    /// came: held where it is held and the site has the upstream hear of holds,
    /// under way otherwise.
    fn report_scan(&mut self, order_id: OrderId) {
        let Some(record) = self.orders.record(order_id) else {
            return;
        };
        if record.order().state().is_terminal() {
            return;
        }
        let external_id = record.external_id().to_owned();
        let notify = self.site.exception_report == ExceptionReport::Notify;
        let hold = record.missions().iter().find_map(|m| self.held.get(m));
        match hold.filter(|_| notify).map(|h| (h.cause, h.located())) {
            Some((cause, at)) => self.report_held(&external_id, order_id, cause, at),
            None => {
                self.report_upstream(&external_id, order_id, HostOrderState::Processing, None);
            }
        }
    }

    /// Tells the upstream that the payload of `mission` is unread where no reading said
    /// so: the pick it asked one of ended without.
    pub(super) fn tell_unread_with_no_reading(&mut self, mission: MissionId) {
        let Some(found) = self.missions.of_id(mission) else {
            return;
        };
        let read = reading_of(found);
        let of_it = |r: &Reading<'_>| {
            let mut scans = found.scans().iter();
            r.id.is_none()
                && !scans.any(|s| (s.report.task_id, s.report.attempt) == (r.task, r.attempt))
        };
        let order = self.orders.record_of_mission(mission);
        let order = order.filter(|_| read.as_ref().is_some_and(of_it));
        if let Some(order) = order.map(|record| record.order().id()) {
            self.report_scan(order);
        }
    }

    /// Which payload `order_id` names and which one is aboard by the last reading,
    /// or by the person who said where that failed; `None` for an order that names
    /// none and of which none was read.
    pub(super) fn payload_identity(&self, order_id: Uuid) -> Option<HostPayloadIdentity> {
        self.identity_of(self.orders.record(OrderId::from_uuid(order_id))?)
    }

    /// [`Self::payload_identity`] for a live frame: `None` too where the fleet holds the
    /// order's missions no more, as it then cannot tell whether a payload was read.
    #[must_use]
    pub fn live_payload_identity(&self, record: &OrderRecord) -> Option<HostPayloadIdentity> {
        let mut missions = record.missions().iter();
        let known = missions.all(|id| self.missions.of_id(*id).is_some());
        known.then(|| self.identity_of(record)).flatten()
    }

    fn identity_of(&self, record: &OrderRecord) -> Option<HostPayloadIdentity> {
        let expected = record.order().spec().payload_id.clone();
        let read = record
            .missions()
            .iter()
            .filter_map(|id| self.missions.of_id(*id))
            .filter_map(reading_of)
            .max_by_key(|read| read.at_ms);
        let Some(Reading {
            id: scanned, said, ..
        }) = read
        else {
            return expected.map(|expected| HostPayloadIdentity {
                expected: Some(expected),
                scanned: None,
                state: Some(HostIdentityState::NotScanned),
            });
        };
        let scanned = scanned.map(str::to_owned);
        let state = match (&expected, &scanned) {
            (_, None) => Some(HostIdentityState::Unreadable),
            (Some(expected), Some(scanned)) if expected != scanned => {
                Some(HostIdentityState::Mismatch)
            }
            _ if said => Some(HostIdentityState::PersonConfirmed),
            (Some(_), Some(_)) => Some(HostIdentityState::Match),
            (None, Some(_)) => None,
        };
        Some(HostPayloadIdentity {
            expected,
            scanned,
            state,
        })
    }
}

#[cfg(test)]
mod move_tests;
#[cfg(test)]
pub(crate) use move_tests::core_with_a_use;
#[cfg(test)]
mod put_away_tests;
#[cfg(test)]
mod stop_tests;
#[cfg(test)]
mod template_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod word_tests;
