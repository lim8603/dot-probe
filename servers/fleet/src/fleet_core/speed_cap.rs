//! The fleet's flow cap: a robot held short of another's way is slowed so it
//! comes to the end of what it was let drive about when the other has cleared
//! the way, rather than drive there at full speed, stand, and set off again.
//! Following, crossing at a node, entering a lane and passing too close on
//! another link are one rule; only what the holder clears differs.
//!
//! A cap only ever slows a robot: the robot drives by the least of it and its
//! own limits, and its release still ends where it stands. A cap that is wrong
//! or lost leaves the robot no faster than it drives with none. See ADR-103.

use probe_fleet_interface::{SPEED_CAP_CONTRACT, SpeedCapHeld};

use super::congestion::STANDING_MPS;
use super::{
    AlarmGrade, BTreeMap, FleetCore, HOLD_RESEND_EVERY_MS, HashMap, Interrupt, InterruptIntent,
    NodeWait, RELEASE_LATENCY_MS, Reach, RobotInput, SPEED_CAP_UNHEEDED_CODE, TravelTime,
    UNLIMITED_LINK_SPEED_MPS, Uuid, WaitKind, WorldContext, alarm_params, drives_by_release,
};
use crate::drive_shadow::{DriveNow, standing_on};
use crate::site_policy::SpeedCapMode;

/// The least cap the fleet sends, m/s: a robot that would have to go slower to
/// reach the end of its release as the way clears creeps there at this and
/// stands, waiting as it does with no cap, so its stall alarm still comes.
const CAP_FLOOR_MPS: f64 = 0.2;

/// The share of a robot's top speed at or above which it is not capped:
/// slowed that little, it would stand at the end of its release no later.
const NO_CAP_SHARE: f64 = 0.9;

/// How long (sim ms) a robot must need no cap before its cap is lifted. One
/// following another is held short again as soon as its release grows: lifted
/// at once, it would be capped and lifted tick after tick.
pub(super) const CAP_LIFT_AFTER_MS: u64 = 2_000;

/// How often (sim ms) a robot's cap may go up, at most. A lower cap goes out at
/// once: it is what keeps the robot from standing.
const CAP_RAISE_EVERY_MS: u64 = 1_000;

/// The least change to a cap worth sending, mm/s, or a tenth of the cap held
/// where that is more.
const CAP_STEP_MMPS: u32 = 100;

/// How long (sim ms) a robot heard on its task may go without saying it holds
/// a cap sent before it is taken not to heed its caps: long enough for it to
/// have been sent again and answered.
pub(super) const UNECHOED_AFTER_MS: u64 = 3_000;

/// How far (m/s) over the cap it says it holds a robot may drive.
const OVER_MARGIN_MPS: f64 = 0.1;

/// How long (sim ms) a robot may stay over its cap past the time slowing onto
/// it takes.
const OVER_AFTER_MS: u64 = 1_000;

/// A time (ms, as the reports arrived) between two reports of a robot from
/// which what it did before the gap no longer counts against it: the report
/// that ends it may have waited on the link, and the cap sent with it.
const REPORT_GAP_MS: u64 = 3_000;

/// The deceleration (m/s²) taken for a robot that says none: low, so that one
/// slowing gently is not taken to ignore its cap.
const ASSUMED_DECEL_MPS2: f64 = 0.3;

/// How a robot does not heed its caps.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Unheeding {
    /// It has not said it holds a cap sent.
    Unsaid,
    /// It drives at `speed` (m/s), over the `cap` (m/s) it says it holds.
    Over { cap: f64, speed: f64 },
}

/// A robot found not to heed its caps, over the connection it announced. It
/// outlasts the robot's tasks: what it did on one says what it will do on the
/// next.
#[derive(Debug, Clone, Copy)]
pub(super) struct Unheeded {
    announcement: u64,
    how: Unheeding,
}

/// Whether `input`'s robot takes a speed cap: it drives by releases and speaks
/// [`SPEED_CAP_CONTRACT`]. Any other robot is sent none: an older one refuses
/// the kind, and one that has not announced itself is taken not to.
pub(super) fn takes_speed_cap(input: &RobotInput) -> bool {
    drives_by_release(input)
        && input
            .handover
            .announce
            .as_ref()
            .is_some_and(|announce| announce.contract_version >= SPEED_CAP_CONTRACT)
}

/// The cap the fleet holds a robot to for one try of its task, numbered apart
/// from the task's releases.
#[derive(Debug, Clone)]
pub(super) struct FlowCap {
    task: Uuid,
    attempt: u32,
    /// The number of the latest cap, 0 before the first.
    revision: u32,
    /// What the latest cap says, mm/s; `None` = no cap.
    speed_mmps: Option<u32>,
    /// When (sim ms) the latest cap went out; `None` for one taken up off what
    /// the robot says it holds.
    sent_ms: Option<u64>,
    /// Since when (sim ms) the robot has needed no cap while it holds one.
    unneeded_since: Option<u64>,
    /// Since when (sim ms) the robot has said it holds an older cap than the
    /// latest.
    behind_since: Option<u64>,
    /// The number of a cap the robot has not said it holds, and since when
    /// (sim ms) it has been heard on the task without saying so. Counted from
    /// one number, as caps sent one after another leave the latest always a
    /// moment ahead.
    unsaid: Option<(u32, u64)>,
    /// Since when (sim ms) the robot has driven over the cap it says it holds,
    /// and how long (ms) it may, to slow onto it.
    over: Option<(u64, u64)>,
    /// The number of the latest report the robot's heeding was judged on, and
    /// when it arrived (see [`Heard`]).
    judged: Option<(u64, u64)>,
}

/// Which report of a robot is read, and when it arrived.
#[derive(Clone, Copy, Debug)]
struct Heard {
    /// The session's count of the robot's state frames.
    count: u64,
    /// When the frame arrived, ms on the fleet's monotonic clock; the tick's
    /// sim time where the session gave none.
    at_ms: u64,
}

impl Heard {
    const fn of(input: &RobotInput, now: u64) -> Self {
        Self {
            count: input.handover.heard_count,
            at_ms: match input.handover.heard_mono_ms {
                Some(at) => at,
                None => now,
            },
        }
    }
}

impl FlowCap {
    const fn new(task: Uuid, attempt: u32) -> Self {
        Self {
            task,
            attempt,
            revision: 0,
            speed_mmps: None,
            sent_ms: None,
            unneeded_since: None,
            behind_since: None,
            unsaid: None,
            over: None,
            judged: None,
        }
    }

    /// Takes up a cap the robot says it holds with a number past the latest,
    /// as after a fleet restart: numbering goes on from it, and the fleet holds
    /// the robot to what it holds until it sends another.
    fn take_up(&mut self, held: Option<SpeedCapHeld>) {
        if let Some(held) = held.filter(|held| held.revision > self.revision) {
            self.revision = held.revision;
            self.speed_mmps = held.speed_mmps;
            self.sent_ms = None;
        }
    }

    /// The cap to send at `now` for a robot that needs `wanted` (mm/s, `None`
    /// = no cap), if one is to go: as [`FlowCap::speed_mmps`] holds it, so
    /// `Some(None)` lifts the cap. A lower cap goes at once, a higher one no
    /// sooner than [`CAP_RAISE_EVERY_MS`] after the last, none for a change
    /// under [`CAP_STEP_MMPS`], and a lift only once the robot has needed no
    /// cap for [`CAP_LIFT_AFTER_MS`].
    #[allow(
        clippy::option_option,
        reason = "a cap to send, which is itself a speed or none"
    )]
    fn decide(&mut self, wanted: Option<u32>, now: u64) -> Option<Option<u32>> {
        match (wanted, self.speed_mmps) {
            (Some(want), None) => {
                self.unneeded_since = None;
                Some(Some(want))
            }
            (Some(want), Some(held)) => {
                self.unneeded_since = None;
                let raise_due = self
                    .sent_ms
                    .is_none_or(|sent| now.saturating_sub(sent) >= CAP_RAISE_EVERY_MS);
                let worth = want.abs_diff(held) >= CAP_STEP_MMPS.max(held / 10);
                (worth && (want < held || raise_due)).then_some(Some(want))
            }
            (None, None) => {
                self.unneeded_since = None;
                None
            }
            (None, Some(_)) => {
                let since = *self.unneeded_since.get_or_insert(now);
                (now.saturating_sub(since) >= CAP_LIFT_AFTER_MS).then_some(None)
            }
        }
    }

    /// Makes `speed_mmps` the latest cap, sent at `now`, under the next number.
    fn send(&mut self, speed_mmps: Option<u32>, now: u64) {
        self.revision += 1;
        self.speed_mmps = speed_mmps;
        self.sent_ms = Some(now);
        self.unneeded_since = None;
        self.behind_since = None;
        self.over = None;
    }

    /// Whether a robot on the task that says it holds `held` says it holds the
    /// latest.
    fn said(&self, held: Option<SpeedCapHeld>) -> bool {
        held.is_some_and(|held| held.revision >= self.revision)
    }

    /// Whether report `heard` is one the robot's heeding has not been judged
    /// on. The counts against the robot start again where it arrived
    /// [`REPORT_GAP_MS`] or more after the one before.
    fn new_report(&mut self, heard: Heard) -> bool {
        if self.judged.is_some_and(|(count, _)| count == heard.count) {
            return false;
        }
        if self
            .judged
            .is_some_and(|(_, at)| heard.at_ms.saturating_sub(at) >= REPORT_GAP_MS)
        {
            self.unheard();
        }
        self.judged = Some((heard.count, heard.at_ms));
        true
    }

    /// How the robot, heard on the task at `now` saying it holds `held` and
    /// driving as `drive` says in report `heard`, is found not to heed its
    /// caps, if it is. A report read again finds nothing.
    fn heeding(
        &mut self,
        held: Option<SpeedCapHeld>,
        drive: DriveNow,
        heard: Heard,
        now: u64,
    ) -> Option<Unheeding> {
        if !self.new_report(heard) {
            return None;
        }
        let said = held.map_or(0, |held| held.revision);
        if self.unsaid.is_some_and(|(revision, _)| said >= revision) {
            self.unsaid = None;
        }
        if self.unsaid.is_none() && self.behind(held) {
            self.unsaid = Some((self.revision, now));
        }
        if self
            .unsaid
            .is_some_and(|(_, since)| now.saturating_sub(since) >= UNECHOED_AFTER_MS)
        {
            return Some(Unheeding::Unsaid);
        }
        let speed = drive.speed.abs();
        let Some(cap) = self
            .speed_mmps
            .filter(|_| said == self.revision)
            .map(|held| f64::from(held) / 1_000.0)
            .filter(|cap| speed > cap + OVER_MARGIN_MPS)
        else {
            self.over = None;
            return None;
        };
        let (since, allowed) = *self
            .over
            .get_or_insert_with(|| (now, OVER_AFTER_MS.saturating_add(slowing_ms(drive, cap))));
        (now.saturating_sub(since) > allowed).then_some(Unheeding::Over { cap, speed })
    }

    /// Stops counting against the robot: it is not heard on the task.
    fn unheard(&mut self) {
        self.unsaid = None;
        self.over = None;
    }

    /// Whether a robot on the task that says it holds `held` holds less than
    /// the latest: an older cap, or none while the latest caps it.
    fn behind(&self, held: Option<SpeedCapHeld>) -> bool {
        self.revision > 0
            && held.map_or(self.speed_mmps.is_some(), |held| {
                held.revision < self.revision
            })
    }

    /// Whether the latest cap holds the robot to a speed.
    #[cfg(test)]
    pub(super) const fn holds_a_cap(&self) -> bool {
        self.speed_mmps.is_some()
    }

    /// The latest cap, for `robot`.
    const fn intent(&self, robot: Uuid) -> InterruptIntent {
        InterruptIntent {
            robot_id: robot,
            interrupt: Interrupt::SpeedCap {
                task_id: self.task,
                attempt: self.attempt,
                revision: self.revision,
                speed_cap_mmps: self.speed_mmps,
            },
        }
    }
}

/// How long (ms) at most a robot driving as `drive` says takes to slow to
/// `cap` (m/s). Under a jerk limit one still speeding up first lets that
/// acceleration die away, gaining speed meanwhile, and its deceleration then
/// builds up and dies away, never reaching its most on a small change.
fn slowing_ms(drive: DriveNow, cap: f64) -> u64 {
    let decel = drive.decel.unwrap_or(ASSUMED_DECEL_MPS2);
    let speed = drive.speed.abs();
    let seconds = drive.jerk.map_or_else(
        || (speed - cap).max(0.0) / decel,
        |jerk| {
            let accel = drive.accel.unwrap_or(0.0);
            let change = (speed + accel * accel / (2.0 * jerk) - cap).max(0.0);
            let slowing = if change >= decel * decel / jerk {
                change / decel + decel / jerk
            } else {
                2.0 * (change / jerk).sqrt()
            };
            accel / jerk + slowing
        },
    );
    // A speed over a deceleration and a jerk: seconds, far inside `u64`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let ms = (seconds * 1_000.0).round() as u64;
    ms
}

/// `mps` as whole mm/s.
fn mmps(mps: f64) -> u32 {
    // A cap is a positive speed of a few m/s at most.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let whole = (mps.max(0.0) * 1_000.0).round() as u32;
    whole
}

impl FleetCore {
    /// Works out the cap each robot that takes one is held to this tick, and
    /// sends what changed: one held short of another's way (this tick's
    /// [`Self::node_waits`]) is slowed so it reaches the end of its release as
    /// the robots holding it clear the way, and the cap of one that no longer
    /// needs it is lifted. A robot is not capped while a holder is silent,
    /// stands or does not drive through what it holds, while it waits for a
    /// zone, while the drive shadow holds it paused (two robots facing each
    /// other stand so, as before), or where the cap would hardly slow it.
    ///
    /// A cap rides MQTT and the fleet does not wait for an answer: a robot on
    /// the task that says it holds an older cap than the latest for
    /// [`HOLD_RESEND_EVERY_MS`] is sent the latest again, at that pace. A
    /// silent robot is sent nothing. With the site's speed cap off, no robot
    /// is capped, and a cap a robot still holds, as from before a restart, is
    /// lifted.
    ///
    /// A robot that does not say it holds a cap for [`UNECHOED_AFTER_MS`], or
    /// drives over one it says it holds past the time it takes to slow, as its
    /// reports go on saying (see [`FlowCap::new_report`]), stands under
    /// [`SPEED_CAP_UNHEEDED_CODE`] and is treated as one with no cap: what
    /// it holds is lifted at once. It is not paused, as its release ends where
    /// it stands all the same. That ends when it connects anew, or, where it
    /// had not said it held a cap, once it says it holds the latest. See
    /// ADR-103.
    pub(super) fn cap_speeds(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        let releases = &self.releases;
        self.speed_caps.retain(|robot, cap| {
            releases
                .get(robot)
                .is_some_and(|release| release.task == cap.task && release.attempt == cap.attempt)
        });
        self.forget_unheeded(inputs);
        let on = self.site.speed_cap == SpeedCapMode::On;
        let now = self.clock.sim_time_ms();
        let judged = on && !self.node_waits.is_empty();
        let heard: HashMap<Uuid, &RobotInput> = if judged {
            inputs.iter().map(|input| (input.robot_id, input)).collect()
        } else {
            HashMap::new()
        };
        // How far a body of no known outline reaches behind its centre: as far
        // as the longest that is known.
        let unknown_back = if judged {
            inputs
                .iter()
                .filter_map(|input| input.footprint.map(|f| 0.5 * f.length_m))
                .fold(0.0, f64::max)
        } else {
            0.0
        };
        let mut out = Vec::new();
        for input in inputs {
            let robot = input.robot_id;
            if input.silent || !takes_speed_cap(input) {
                if let Some(cap) = self.speed_caps.get_mut(&robot) {
                    cap.unheard();
                }
                continue;
            }
            let Some((task, attempt)) = self
                .releases
                .get(&robot)
                .map(|release| (release.task, release.attempt))
            else {
                continue;
            };
            let on_task = input.reported_executing == Some(task);
            let held = input.speed_cap.filter(|_| on_task);
            if !on && held.is_none() && !self.speed_caps.contains_key(&robot) {
                continue;
            }
            let cap = self
                .speed_caps
                .entry(robot)
                .or_insert_with(|| FlowCap::new(task, attempt));
            cap.take_up(held);
            let found = if on_task {
                cap.heeding(held, input.drive, Heard::of(input, now), now)
            } else {
                cap.unheard();
                None
            };
            let said = cap.said(held);
            let flagged = self.judge_unheeded(input, found, on_task && said);
            let wanted = if on && !flagged {
                self.wanted_cap(input, &heard, unknown_back)
            } else {
                None
            };
            let Some(cap) = self.speed_caps.get_mut(&robot) else {
                continue;
            };
            let decided = if flagged {
                cap.speed_mmps.is_some().then_some(None)
            } else {
                cap.decide(wanted, now)
            };
            if let Some(speed) = decided {
                cap.send(speed, now);
                tracing::debug!(%robot, revision = cap.revision, speed_mmps = ?speed, "speed cap sent");
                out.push(cap.intent(robot));
                continue;
            }
            // A lift of a robot that says nothing is sent until it says it holds
            // it: it may hold a cap all the same.
            let behind = if flagged { !said } else { cap.behind(held) };
            if !on_task || !behind {
                cap.behind_since = None;
                continue;
            }
            match cap.behind_since {
                None => cap.behind_since = Some(now),
                Some(since) if now.saturating_sub(since) >= HOLD_RESEND_EVERY_MS => {
                    cap.behind_since = Some(now);
                    tracing::warn!(%robot, revision = cap.revision, "a robot holds an older speed cap than sent: sent again");
                    out.push(cap.intent(robot));
                }
                Some(_) => {}
            }
        }
        out
    }

    /// Ends the finding against each robot that has connected anew since, or is
    /// no longer in the fleet.
    fn forget_unheeded(&mut self, inputs: &[RobotInput]) {
        let over: Vec<Uuid> = self
            .cap_unheeded
            .iter()
            .filter(|(robot, found)| {
                inputs
                    .iter()
                    .find(|input| input.robot_id == **robot)
                    .is_none_or(|input| input.handover.announcement != found.announcement)
            })
            .map(|(robot, _)| *robot)
            .collect();
        for robot in over {
            if let Some(cap) = self.speed_caps.get_mut(&robot) {
                cap.unheard();
            }
            self.clear_unheeded(robot);
        }
    }

    /// Takes this tick's finding on `input`'s robot, `found` not heeding or
    /// not, `said` that it holds the latest cap of the task it is on, and
    /// returns whether it stands as one that does not heed its caps.
    fn judge_unheeded(&mut self, input: &RobotInput, found: Option<Unheeding>, said: bool) -> bool {
        let robot = input.robot_id;
        match self.cap_unheeded.get(&robot).map(|standing| standing.how) {
            Some(Unheeding::Unsaid) if said => {
                self.clear_unheeded(robot);
                false
            }
            Some(_) => true,
            None => {
                let Some(how) = found else {
                    return false;
                };
                self.cap_unheeded.insert(
                    robot,
                    Unheeded {
                        announcement: input.handover.announcement,
                        how,
                    },
                );
                self.raise_unheeded(robot, how);
                true
            }
        }
    }

    fn raise_unheeded(&mut self, robot: Uuid, how: Unheeding) {
        let (message, params) = match how {
            Unheeding::Unsaid => (
                "the robot does not say it holds the speed cap sent, so traffic caps it no more — check its link and software",
                BTreeMap::new(),
            ),
            Unheeding::Over { cap, speed } => (
                "the robot drives over the speed cap it says it holds, so traffic caps it no more — check its software",
                alarm_params([
                    ("variant", "over_speed".to_owned()),
                    ("cap_mps", format!("{cap:.2}")),
                    ("speed_mps", format!("{speed:.2}")),
                ]),
            ),
        };
        tracing::warn!(%robot, ?how, "a robot does not heed its speed cap");
        self.stand_robot_alarm(
            SPEED_CAP_UNHEEDED_CODE,
            robot,
            AlarmGrade::Warning,
            Some((message.to_owned(), params)),
        );
    }

    fn clear_unheeded(&mut self, robot: Uuid) {
        if self.cap_unheeded.remove(&robot).is_some() {
            self.stand_robot_alarm(SPEED_CAP_UNHEEDED_CODE, robot, AlarmGrade::Warning, None);
        }
    }

    /// The cap `input`'s robot needs this tick, mm/s, or `None` for none: the
    /// speed that brings it to the end of its release, along what it was let
    /// drive and has not, as the last of the robots holding it has cleared the
    /// way and a release has had time to reach it; no lower than
    /// [`CAP_FLOOR_MPS`]. `heard` holds this tick's robots by id.
    fn wanted_cap(
        &self,
        input: &RobotInput,
        heard: &HashMap<Uuid, &RobotInput>,
        unknown_back: f64,
    ) -> Option<u32> {
        let robot = input.robot_id;
        if self.shadow_paused.contains_key(&robot) || self.traffic_waits.contains_key(&robot) {
            return None;
        }
        let wait = self.node_waits.get(&robot)?;
        let world = self.world.as_ref()?;
        let mine = self.robot_places.get(&robot)?;
        if wait.holders.is_empty() {
            return None;
        }
        let mut cleared_s: f64 = 0.0;
        for holder in &wait.holders {
            let holder = heard.get(holder)?;
            cleared_s =
                cleared_s.max(self.clears_in(world, wait, mine.outline, holder, unknown_back)?);
        }
        #[allow(
            clippy::cast_precision_loss,
            reason = "a latency of a few hundred ms is exact in f64"
        )]
        let late_s = RELEASE_LATENCY_MS as f64 / 1_000.0;
        let base: f64 = mine
            .let_on
            .iter()
            .map(|place| place.to_m - place.from_m)
            .sum();
        let need = base / (cleared_s + late_s);
        let top = top_now(world, input, mine);
        if need >= NO_CAP_SHARE * top {
            return None;
        }
        let cap = need.max(CAP_FLOOR_MPS);
        (cap < top).then(|| mmps(cap))
    }

    /// How long (s) `holder` takes to clear what holds the robot waiting by
    /// `wait` (of outline `mine`): its way there at the speed it drives now,
    /// and the corners on that way as the route costing reads its drive grade,
    /// braking for each, turning and getting back to speed. A node or a lane
    /// end it holds as the node it drives on from, or on its way to, so it
    /// lets it go as it reaches the route node past it. A stretch of its way
    /// that comes too close to the link waited for it clears once its body is
    /// past the stretch's far end.
    ///
    /// One standing where it turns in place (see [`Self::turning_in_place`])
    /// clears it once turned, its way read at its cruise speed. `None` where
    /// it may not clear it: silent, standing for anything else, or not driving
    /// through it.
    fn clears_in(
        &self,
        world: &WorldContext,
        wait: &NodeWait,
        mine: Option<usize>,
        holder: &RobotInput,
        unknown_back: f64,
    ) -> Option<f64> {
        if holder.silent {
            return None;
        }
        let travel = world.travel(&Reach::of(holder));
        let (set_off, speed) = if holder.drive.speed >= STANDING_MPS {
            (0.0, holder.drive.speed)
        } else {
            (
                self.turning_in_place(world, holder, &travel)?,
                travel.cruise_mps,
            )
        };
        let (way, corners) = match &wait.kind {
            WaitKind::Node | WaitKind::Lane => {
                self.way_to_let_go(world, holder, &wait.node, &travel)?
            }
            WaitKind::Shadow(link) => {
                let back = holder.footprint.map_or(unknown_back, |f| 0.5 * f.length_m);
                let (way, end) = self.way_past_stretch(world, link, mine, holder.robot_id)?;
                (way + back, self.corners_to(world, holder, &end, &travel))
            }
        };
        Some(set_off + way.max(0.0) / speed + corners)
    }

    /// The route of `holder`'s task and the index in it of the node it drives
    /// to next, while it says it drives that task.
    fn route_now(&self, holder: &RobotInput) -> Option<(&[String], usize)> {
        let route = self.routes.get(&holder.robot_id)?;
        let head = self.route_heads.get(&holder.robot_id)?;
        let next = holder
            .route_next
            .filter(|_| holder.reported_executing == Some(head.task))?;
        (next >= 1 && next < route.len()).then_some((route.as_slice(), next))
    }

    /// How long (s) `holder`, standing, takes to turn onto the route link it
    /// drives next and get back to speed: where it stands on the node it
    /// drives on from, let drive on, facing off that link, it is turning in
    /// place. `None` where it stands for anything the fleet can tell is not
    /// that: paused, held short of another's way itself, not let drive on,
    /// away from the node, or facing the way it goes.
    fn turning_in_place(
        &self,
        world: &WorldContext,
        holder: &RobotInput,
        travel: &TravelTime,
    ) -> Option<f64> {
        let robot = holder.robot_id;
        if holder.paused
            || self.node_waits.contains_key(&robot)
            || self.shadow_paused.contains_key(&robot)
            || self.traffic_waits.contains_key(&robot)
        {
            return None;
        }
        let (route, next) = self.route_now(holder)?;
        if self.releases.get(&robot)?.until < next {
            return None;
        }
        let (from, to) = (&route[next - 1], &route[next]);
        let (x, y) = holder.position;
        let at = standing_on(&world.graph, &(from.clone(), to.clone()), x, y)?.from_m;
        if at > world.graph.node_arrival_radius() {
            return None;
        }
        world
            .graph
            .time_to_set_off((from, to), holder.theta, travel)
            .filter(|secs| *secs > 0.0)
    }

    /// How far (m) `holder`'s centre is, along its route, from the route node
    /// past `node`, and how long (s) it spends on the corners before it: where
    /// it reaches that node, it no longer holds `node`. A robot holds the
    /// route node it drives on from until it reaches the next. `None` where
    /// `node` is not among those it drives from up to the end of what it was
    /// let drive, so it is not known to let it go, or the fleet cannot tell
    /// where on its route the robot is.
    fn way_to_let_go(
        &self,
        world: &WorldContext,
        holder: &RobotInput,
        node: &str,
        travel: &TravelTime,
    ) -> Option<(f64, f64)> {
        let (route, next) = self.route_now(holder)?;
        let (from, to) = (&route[next - 1], &route[next]);
        let (x, y) = holder.position;
        let at = standing_on(&world.graph, &(from.clone(), to.clone()), x, y)?.from_m;
        let last = self
            .releases
            .get(&holder.robot_id)
            .map_or(route.len() - 1, |release| release.until.max(next))
            .min(route.len() - 1);
        let mut way = world.graph.shape(from, to)?.length - at;
        for k in next - 1..last {
            if route[k] == node {
                let corners = world
                    .graph
                    .corners_along(&route[next - 1..=k + 1], travel)?;
                return Some((way, corners));
            }
            if k + 1 < last {
                way += world.graph.shape(&route[k + 1], &route[k + 2])?.length;
            }
        }
        None
    }

    /// How long (s) `holder` spends on the corners of its route up to the far
    /// end of `link`, a link of its way ahead. Nothing where `link` is the one
    /// it drives now, or the fleet cannot find it on the rest of its route.
    fn corners_to(
        &self,
        world: &WorldContext,
        holder: &RobotInput,
        link: &crate::drive_shadow::LinkKey,
        travel: &TravelTime,
    ) -> f64 {
        let Some((route, next)) = self.route_now(holder) else {
            return 0.0;
        };
        (next..route.len())
            .find(|&k| route[k - 1] == link.0 && route[k] == link.1)
            .and_then(|end| world.graph.corners_along(&route[next - 1..=end], travel))
            .unwrap_or(0.0)
    }

    /// How far (m) `holder`'s centre is from the far end of the farthest
    /// stretch of its way, where it stands and on what it was let drive, along
    /// which a robot of outline `mine` on `link` would pass too close to it,
    /// and the link of that stretch. `None` where none of its way comes so
    /// close.
    fn way_past_stretch(
        &self,
        world: &WorldContext,
        link: &crate::drive_shadow::LinkKey,
        mine: Option<usize>,
        holder: Uuid,
    ) -> Option<(f64, crate::drive_shadow::LinkKey)> {
        let spans = world.shadow.spans();
        let partners = spans.get(link)?;
        let theirs = self.robot_places.get(&holder)?;
        let overlap = |a: (f64, f64), from: f64, to: f64| from <= a.1 && to >= a.0;
        let mut far: Option<(f64, &crate::drive_shadow::LinkKey)> = None;
        for way in [&theirs.body, &theirs.let_on] {
            let mut ahead = 0.0;
            for place in way {
                for partner in partners.iter().filter(|p| {
                    p.link == place.link
                        && mine.is_none_or(|m| m == p.outlines.0)
                        && theirs.outline.is_none_or(|t| t == p.outlines.1)
                        && overlap(p.there_m, place.from_m, place.to_m)
                }) {
                    let past = ahead + partner.there_m.1 - place.from_m;
                    if far.is_none_or(|(f, _)| past > f) {
                        far = Some((past, &place.link));
                    }
                }
                ahead += place.to_m - place.from_m;
            }
        }
        far.map(|(past, end)| (past, end.clone()))
    }
}

/// The top speed (m/s) `input`'s robot drives by on the link it is on, left
/// uncapped: the link's, or the robot's own where lower. A top the robot says
/// is held down for a while, as by the fleet's own cap, says nothing of it.
fn top_now(
    world: &WorldContext,
    input: &RobotInput,
    mine: &crate::drive_shadow::RobotPlaces,
) -> f64 {
    let link_top = mine
        .let_on
        .first()
        .or_else(|| mine.body.first())
        .map_or(UNLIMITED_LINK_SPEED_MPS, |place| {
            world.link_speed(&place.link.0, &place.link.1)
        });
    input
        .drive
        .top
        .filter(|_| !input.drive.top_passing)
        .map_or(link_top, |top| top.min(link_top))
}

#[cfg(test)]
mod tests;
