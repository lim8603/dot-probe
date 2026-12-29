//! The fleet's emergency stops, robot by robot: each Actor stops its robot, asks it to let go
//! of a released stop and has it stand until the resume; the tick says who still stands and
//! why, and which robots nothing may set going.
//!
//! What a robot is told is decided from the latch at the moment it is told, never queued: a
//! release or a resume that waited in a queue could let a robot out of a stop set since. The
//! resume itself is the pause's ordinary end, which the core sends each robot nothing else
//! holds. See ADR-088.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};

use probe_alarm::AlarmGrade;

use probe_fleet_interface::{InitRobot, Interrupt, ReleaseAnswer, ReleaseReceipt};
use probe_fleet_interface::{RobotFaultState, RobotModeState, capability};
use uuid::Uuid;

use super::{ESTOP_NOT_TAKEN_CODE, FleetRuntime, LATCH_RESEND_EVERY, RobotActor, off_worker};
use crate::clock;
use crate::estop_latch::Stage;
use crate::estop_live::{EstopLive, EstopStanding, StandReason};
use crate::fleet_core::{FleetCore, PauseEnds, RobotInput, STANDING_MPS};
use crate::snapshot::RobotSnapshot;

/// How long a robot may take to answer a release, or to be seen going on once it may, before
/// it is said not to.
const ANSWER_WITHIN: Duration = Duration::from_secs(10);
/// How long a robot is left to answer before it is asked again.
const ASK_AGAIN: Duration = Duration::from_secs(2);
/// How long before one that refused is asked again: what kept it from it may be over.
const ASK_REFUSED_AGAIN: Duration = Duration::from_secs(10);
/// How long after a robot was sent something its reports may still be from before: it may go on
/// reporting a stop it let go of, or none that it was just sent. A stop reported after that is
/// another, and not the fleet's to release.
const SEEN_WITHIN: Duration = Duration::from_secs(3);
/// How long a robot that is heard may take to say that it stopped, before it is said not to.
const STOPS_WITHIN: Duration = Duration::from_secs(5);
/// How long a fleet that just started waits to hear a robot before it counts as offline.
const HEARD_WITHIN: Duration = Duration::from_secs(30);

/// The alarms of a robot that name what else keeps it stopped, with that.
const STOPPED_BY: [(&str, StandReason); 3] = [
    ("INTERLOCK_ESTOP_INPUT", StandReason::EstopInput),
    ("VDA5050_EMERGENCY_STOPPED", StandReason::EstopInput),
    ("SAFETY_FIELD_HW_PROTECTIVE", StandReason::HwProtective),
];
/// The alarm of a robot that stands in a pause a person set at it, or may have.
const PAUSED_AT_ROBOT: &str = "VDA5050_PAUSED_AT_ROBOT";
/// The alarm of a VDA 5050 robot that stands in the pause the fleet's stop is to it.
const STOPPED_BY_PAUSE: &str = "VDA5050_STOPPED_BY_PAUSE";
/// Its alarm once it has not taken that pause.
const PAUSE_NOT_TAKEN: &str = "VDA5050_STOP_NOT_TAKEN";

/// What of a robot's report its release goes by.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a fact of its own that the robot reports, in any combination"
)]
#[derive(Debug, Clone, Copy)]
struct Seen {
    heard: bool,
    stopped: bool,
    paused: bool,
    automatic: bool,
    /// It may have been sent before the fleet's last stop reached the robot.
    dated: bool,
}

impl Seen {
    fn of(robot: &RobotSnapshot) -> Self {
        Self {
            heard: robot.reported && !robot.silent,
            stopped: robot.fault == RobotFaultState::EmergencyStop,
            paused: robot.paused,
            automatic: robot.mode.is_automatic(),
            dated: false,
        }
    }
}

/// What to tell a robot of a released stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tell {
    /// To let go of the stop and stand on.
    Release,
    /// To stand, as something let it out of the hold the release left it in.
    Hold,
}

/// How far a robot is with letting go of the fleet's last stop of it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Released {
    /// The stop, by its number.
    stop: u64,
    /// When the robot was first asked.
    asked: Option<Instant>,
    /// The last it said, and when.
    said: Option<(ReleaseAnswer, Instant)>,
}

/// The release of one robot, as its Actor follows it.
#[derive(Debug, Default)]
pub(super) struct Release {
    so_far: Released,
    told_at: Option<Instant>,
    receipt: Option<ReleaseReceipt>,
    /// The robot was told something since the fleet last stopped it, which it may take after
    /// its last report.
    under_way: bool,
}

impl Release {
    pub(super) const fn so_far(&self) -> Released {
        self.so_far
    }

    /// Takes the robot's answer, and says what to tell the robot now that the fleet stands
    /// with it at `stage`.
    fn next(&mut self, stage: Stage, seen: Seen, now: Instant) -> Option<Tell> {
        let (stop, resumed) = match stage {
            Stage::Released(stop) => (stop, false),
            Stage::Resumed(stop) => (stop, true),
            Stage::Clear | Stage::Stopped(_) => {
                self.so_far = Released::default();
                self.told_at = None;
                self.receipt = None;
                return None;
            }
        };
        if stop != self.so_far.stop {
            self.so_far = Released {
                stop,
                ..Released::default()
            };
            self.told_at = None;
            self.receipt = None;
        }
        if let Some(answer) = self.receipt.as_ref().and_then(ReleaseReceipt::try_take) {
            self.so_far.said = Some((answer, now));
        }
        if !seen.heard {
            return None;
        }
        let free = !seen.stopped && !seen.paused;
        if resumed && free && !seen.dated && self.so_far.said.is_none() {
            // It never took the stop, or a person let it out: asked now, it would stand.
            self.so_far.said = Some((ReleaseAnswer::Taken, now));
        }
        let (tell, after) = match self.so_far.said {
            None => (Tell::Release, ASK_AGAIN),
            Some((ReleaseAnswer::Refused(_), _)) if seen.stopped => {
                (Tell::Release, ASK_REFUSED_AGAIN)
            }
            Some(_) if !resumed && free && seen.automatic => (Tell::Hold, ASK_AGAIN),
            Some(_) => return None,
        };
        let told = self.told_at;
        if told.is_some_and(|at| now.saturating_duration_since(at) < after) {
            return None;
        }
        self.told_at = Some(now);
        self.under_way = true;
        if tell == Tell::Release {
            self.so_far.asked.get_or_insert(now);
        }
        Some(tell)
    }
}

impl RobotActor {
    /// Has the robot do what the fleet's stops want of it. A robot that missed a stop, joined
    /// after it or was reset at the vehicle is stopped again, and so is one that may still
    /// take a release or a resume sent before the stop. A silent robot is left to the offline
    /// path; sending to it would only wait on a robot that cannot hear.
    pub(super) fn tend_stop(&mut self) {
        let robot = self.session.robot_id();
        let stage = self.latch.stage_of(robot);
        let heard = self.session.last_heard();
        let since_stop = |sent| heard.map(|heard| heard.saturating_duration_since(sent));
        let seen = Seen {
            dated: self
                .latch_sent
                .is_some_and(|sent| since_stop(sent) < Some(SEEN_WITHIN)),
            ..Seen::of(self.session.snapshot())
        };
        if let Stage::Stopped(stop) = stage {
            let due = self.latch_stop != stop
                || self
                    .latch_sent
                    .is_none_or(|at| clock::since(at) >= LATCH_RESEND_EVERY);
            if seen.heard && due && (!seen.stopped || self.release.under_way) {
                self.note_stop_sent();
                self.latch_stopping = true;
                tracing::warn!(
                    %robot,
                    "emergency stop latched: stopping a robot that reports none",
                );
                off_worker(|| self.interrupt(&Interrupt::EmergencyStop));
            }
        } else {
            self.latch_stopping = false;
        }
        match self.release.next(stage, seen, clock::now()) {
            Some(Tell::Release) => match off_worker(|| self.session.release_stop()) {
                Ok(receipt) => self.release.receipt = Some(receipt),
                Err(e) => tracing::warn!(%robot, error = %e, "the release was not sent"),
            },
            Some(Tell::Hold) => {
                off_worker(|| self.interrupt(&Interrupt::Pause));
            }
            None => {}
        }
    }

    /// Says in the handover `init`, which goes out now, how the fleet's stops stand with the
    /// robot: that may have changed while it waited behind an answer. The robot takes its hold
    /// from the handover, so one that stands until the resume stands on, and so does one
    /// resumed until it is seen free of what else holds it.
    pub(super) fn name_stops_in(&self, init: &mut InitRobot) {
        let stage = self.latch.stage_of(self.session.robot_id());
        let seen = Seen::of(self.session.snapshot());
        init.emergency_stop = matches!(stage, Stage::Stopped(_));
        init.paused |= match stage {
            Stage::Clear | Stage::Stopped(_) => false,
            Stage::Released(_) => true,
            Stage::Resumed(_) => !seen.heard || seen.paused,
        };
    }

    /// Hands the robot a stop broadcast to all at once, unless it was just sent it from the
    /// latch.
    pub(super) fn take_broadcast(&mut self, stop: &Interrupt) {
        let just_sent = self.latch.stage_of(self.session.robot_id())
            == Stage::Stopped(self.latch_stop)
            && self
                .latch_sent
                .is_some_and(|at| clock::since(at) < LATCH_RESEND_EVERY);
        if !just_sent {
            self.note_stop_sent();
            self.guarded("emergency stop", |actor| {
                off_worker(|| actor.interrupt(stop))
            });
        }
        // The robot is now estopped *because of* this broadcast; latch last_fault so
        // poll_once doesn't re-report it as a fresh safety event (which would re-broadcast
        // in a loop).
        self.last_fault = RobotFaultState::EmergencyStop;
    }

    /// Notes that the robot is sent the fleet's stop now.
    fn note_stop_sent(&mut self) {
        if let Stage::Stopped(stop) = self.latch.stage_of(self.session.robot_id()) {
            self.latch_stop = stop;
        }
        self.latch_sent = Some(clock::now());
        self.release.under_way = false;
    }
}

/// A robot of a released stop, as the tick judges it.
struct View<'a> {
    robot: &'a RobotSnapshot,
    /// The fleet resumed it.
    resumed: bool,
    release: Released,
    /// What else of the fleet's holds it.
    held_by: Option<PauseEnds>,
    /// Since when nothing but the word to go on is missing, and it stands.
    may_go_since: Option<Instant>,
    now: Instant,
}

/// What the tick makes of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Judged {
    /// Why it stands; `None` where it stands for the resume alone, or goes on.
    reason: Option<StandReason>,
    /// Nothing may set it going.
    kept: bool,
    /// Seen going on.
    went_on: bool,
}

impl Judged {
    const fn kept(reason: Option<StandReason>) -> Self {
        Self {
            reason,
            kept: true,
            went_on: false,
        }
    }

    const fn goes_on(reason: StandReason) -> Self {
        Self {
            reason: Some(reason),
            kept: false,
            went_on: false,
        }
    }
}

fn raises(robot: &RobotSnapshot, code: &str) -> bool {
    let mut alarms = robot.frame_alarms().iter();
    alarms.any(|alarm| alarm.code == code)
}

impl View<'_> {
    fn long(&self, since: Instant) -> bool {
        self.now.saturating_duration_since(since) >= ANSWER_WITHIN
    }

    fn raises(&self, code: &str) -> bool {
        raises(self.robot, code)
    }

    /// What its alarms name that keeps it stopped.
    fn named(&self) -> Option<StandReason> {
        let mut named = STOPPED_BY.into_iter();
        let named = named.find(|(code, _)| self.raises(code));
        named.map(|(_, reason)| reason)
    }

    /// Why it is in an emergency stop still.
    fn why_stopped(&self) -> Option<StandReason> {
        let named = self.named();
        // Until it says or lets show more, the answer is on its way.
        let on_its_way = self.resumed.then_some(StandReason::Traffic);
        match self.release.said {
            Some((ReleaseAnswer::Refused(Some(keeps)), _)) => Some(keeps.into()),
            Some((ReleaseAnswer::Refused(None), _)) => named.or(Some(StandReason::ReleaseRefused)),
            Some((ReleaseAnswer::Taken, at))
                if self.now.saturating_duration_since(at) >= SEEN_WITHIN =>
            {
                named.or(Some(StandReason::Fault))
            }
            None if self.release.asked.is_some_and(|at| self.long(at)) => {
                named.or(Some(StandReason::ReleaseRefused))
            }
            _ => named.or(on_its_way),
        }
    }

    fn judge(&self) -> Judged {
        let robot = self.robot;
        if robot.silent || !robot.reported {
            return Judged::kept(Some(StandReason::Offline));
        }
        if robot.fault == RobotFaultState::EmergencyStop {
            return Judged::kept(self.why_stopped());
        }
        if !robot.fault.is_clear() {
            return Judged::kept(Some(match self.release.said {
                Some((ReleaseAnswer::Refused(Some(keeps)), _)) => keeps.into(),
                _ => self.named().unwrap_or(StandReason::Fault),
            }));
        }
        if robot.mode != RobotModeState::Automatic {
            return Judged::kept(Some(StandReason::NotAutomatic));
        }
        if self.raises(PAUSED_AT_ROBOT) {
            return Judged::kept(Some(StandReason::PausedAtRobot));
        }
        if !self.resumed {
            return Judged::kept(None);
        }
        // One that took its work up again reports `Navigating` where its field keeps it, too.
        let moves = robot.velocity.abs() >= STANDING_MPS;
        // Until then its report may be from before the stop.
        let let_go = self.release.said.is_some();
        if !robot.paused && let_go {
            return if robot.field_violation && !moves {
                Judged::goes_on(StandReason::FieldOccupied)
            } else {
                Judged {
                    reason: None,
                    kept: false,
                    went_on: true,
                }
            };
        }
        if !let_go {
            let late = self.release.asked.is_some_and(|at| self.long(at));
            return Judged::kept(Some(if late {
                StandReason::ReleaseRefused
            } else {
                StandReason::Traffic
            }));
        }
        Judged::goes_on(match self.held_by {
            Some(PauseEnds::ByPerson) => StandReason::Fault,
            _ if robot.field_violation => StandReason::FieldOccupied,
            None if self.may_go_since.is_some_and(|at| self.long(at)) => {
                StandReason::ReleaseRefused
            }
            Some(PauseEnds::ByItself) | None => StandReason::Traffic,
        })
    }
}

/// What a robot makes of the stop in force on it, as far as the fleet knows.
#[derive(Debug)]
struct Heeding {
    /// The stop, by its number.
    stop: u64,
    /// The robot was last heard stopped for it.
    stopped: bool,
    /// Since when it is heard and does not say so.
    since: Instant,
    /// It took too long. That stands until it says it stopped, heard or not.
    not_taken: bool,
}

impl Heeding {
    const fn new(stop: u64, now: Instant) -> Self {
        Self {
            stop,
            stopped: false,
            since: now,
            not_taken: false,
        }
    }

    /// Takes the robot's latest report, and says why it may not have stopped.
    fn judge(&mut self, stop: u64, robot: &RobotSnapshot, now: Instant) -> Option<StandReason> {
        if self.stop != stop {
            self.stop = stop;
            self.stopped = false;
        }
        if robot.silent || !robot.reported {
            self.since = now;
            return (!self.stopped).then_some(StandReason::StopUnconfirmed);
        }
        let by_pause = [STOPPED_BY_PAUSE, PAUSED_AT_ROBOT];
        self.stopped = robot.fault == RobotFaultState::EmergencyStop
            || robot.paused && by_pause.into_iter().any(|code| raises(robot, code));
        if self.stopped {
            self.since = now;
            self.not_taken = false;
            return None;
        }
        self.not_taken |= now.saturating_duration_since(self.since) >= STOPS_WITHIN
            || raises(robot, PAUSE_NOT_TAKEN);
        self.not_taken.then_some(StandReason::StopNotTaken)
    }
}

/// Who still stands of the fleet's stops, as the last tick judged it.
#[derive(Debug)]
pub(super) struct Standing {
    /// When this run began to listen for its robots.
    began: Instant,
    /// Since when each resumed robot that stands could go on.
    may_go_since: HashMap<Uuid, Instant>,
    /// The robots a stop is in force on.
    heeding: HashMap<Uuid, Heeding>,
    live: Option<EstopLive>,
}

impl Default for Standing {
    fn default() -> Self {
        Self {
            began: clock::now(),
            may_go_since: HashMap::new(),
            heeding: HashMap::new(),
            live: Some(EstopLive::default()),
        }
    }
}

/// Stands [`ESTOP_NOT_TAKEN_CODE`] on `robot`, or takes it down.
fn stand_not_taken(core: &mut FleetCore, robot: Uuid, not_taken: bool) {
    let text = not_taken.then(|| {
        let text = "the robot does not say that it stopped for the fleet's emergency stop and \
                    may be driving - stop it at the robot; the fleet goes on asking and lets it \
                    no further";
        (text.to_owned(), BTreeMap::new())
    });
    core.stand_robot_alarm(ESTOP_NOT_TAKEN_CODE, robot, AlarmGrade::Danger, text);
}

impl FleetRuntime {
    /// The fleet's emergency stops as the last tick had them; `None` while the stored ones are
    /// not read.
    #[must_use]
    pub fn estop_live(&self) -> Option<&EstopLive> {
        self.standing.live.as_ref()
    }

    /// Whether the fleet's stops let `robot` take work.
    pub(super) fn stops_let_work(&self, robot: &RobotSnapshot) -> bool {
        match self.estop_latch.stage_of(robot.robot_id) {
            Stage::Clear => true,
            Stage::Stopped(_) | Stage::Released(_) => false,
            Stage::Resumed(_) => !robot.paused,
        }
    }

    /// Tells the history what was done to the stops, judges every robot of one, and tells the
    /// core whom nothing may set going. Stands [`ESTOP_NOT_TAKEN_CODE`] on one that does not
    /// stop; the adapter of a VDA 5050 robot says as much of it itself.
    pub(super) fn judge_stops(&mut self, inputs: &[RobotInput]) {
        for act in self.estop_latch.take_acts() {
            self.core.note_stop_act(act);
        }
        let now = clock::now();
        let unread = self.estop_latch.is_unread();
        let stops = self.estop_latch.state();
        let mut kept = HashSet::new();
        let mut stopped = HashSet::new();
        let mut standing = Vec::new();
        let mut resuming = false;
        for handle in &self.handles {
            let robot_id = handle.robot_id;
            let stage = stops.stage_of(robot_id);
            if unread || stage.holds() {
                kept.insert(robot_id);
            }
            if stage.holds() {
                stopped.insert(robot_id);
            }
            if let Stage::Stopped(stop) = stage {
                let heeding = self.standing.heeding.entry(robot_id);
                let heeding = heeding.or_insert(Heeding::new(stop, now));
                let robot = handle.latest_report().snapshot;
                if let Some(reason) = heeding.judge(stop, &robot, now) {
                    standing.push(EstopStanding { robot_id, reason });
                }
                let told_by_adapter = handle.capabilities().has(capability::VDA5050);
                let not_taken = heeding.not_taken && !told_by_adapter;
                stand_not_taken(&mut self.core, robot_id, not_taken);
            } else if self.standing.heeding.remove(&robot_id).is_some() {
                stand_not_taken(&mut self.core, robot_id, false);
            }
            let (stop, resumed) = match stage {
                Stage::Clear | Stage::Stopped(_) => {
                    self.standing.may_go_since.remove(&robot_id);
                    continue;
                }
                Stage::Released(stop) => (stop, false),
                Stage::Resumed(stop) => (stop, true),
            };
            let report = handle.latest_report();
            let release = Some(report.release).filter(|release| release.stop == stop);
            let input = inputs.iter().find(|input| input.robot_id == robot_id);
            let held_by = input.and_then(|input| self.core.held_by(input));
            let judged = View {
                robot: &report.snapshot,
                resumed,
                release: release.unwrap_or_default(),
                held_by,
                may_go_since: self.standing.may_go_since.get(&robot_id).copied(),
                now,
            }
            .judge();
            let waits_for_word = resumed
                && !judged.kept
                && !judged.went_on
                && held_by.is_none()
                && judged.reason != Some(StandReason::FieldOccupied);
            if waits_for_word {
                self.standing.may_go_since.entry(robot_id).or_insert(now);
            } else {
                self.standing.may_go_since.remove(&robot_id);
            }
            if judged.kept {
                kept.insert(robot_id);
            }
            if judged.went_on {
                self.estop_latch.went_on(robot_id, stop);
            }
            if let Some(reason) = judged.reason {
                standing.push(EstopStanding { robot_id, reason });
                let unheard = !report.snapshot.reported
                    && now.saturating_duration_since(self.standing.began) < HEARD_WITHIN;
                resuming |= resumed && (reason.passes() || unheard);
            }
        }
        self.standing.live = (!unread).then(|| EstopLive::of(&stops, standing, resuming));
        self.core.keep_stopped(kept, stopped, unread);
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod told_tests;
