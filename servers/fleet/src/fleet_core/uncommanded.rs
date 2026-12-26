//! Robots heard on automatic that move with no order of the fleet's: one judgement,
//! whatever the robot says of its work.
//!
//! Most often a person drives the robot by hand and it does not say so. One that runs
//! away, of a make whose word cannot be relied on, looks the same from here. It is told to
//! stand, an alarm calls a person, and it is given nothing until one has it: until its key
//! is heard on another mode than automatic, or a person releases it. The stop is let go
//! with the alarm. A robot that does not say its mode says neither.

use super::traffic::{said_next_for, said_speed};
use super::world::joins_links;
use super::{
    AlarmCode, BTreeMap, ChargeStage, ENDED_TASK_GRACE_MS, FleetCore, HOLD_RESEND_EVERY_MS,
    Interrupt, InterruptIntent, LinkShape, RobotInput, STANDING_MPS, TASK_MISMATCH_CODE, Uuid,
    alarm_params, stands_still,
};
use crate::drive_shadow::ON_LINK_M;
use crate::place_check::PlaceMotion;

/// How long a robot whose last order ended, or whose key just came to automatic, may
/// still move (sim ms): it slows from full speed, ends a turn on the spot, and the
/// person who drove it by hand steps away.
const GRACE_MS: u64 = 10_000;

/// The same for a robot that still names the work it was told to stop: some makes drive
/// on to the next node before they give an order up.
const STOPPING_GRACE_MS: u64 = 30_000;

/// How far (m) a robot that moves on its own has come from where it stood: about its own
/// length, past what its place wanders while it stands or turns on the spot.
const MOVED_M: f64 = 1.0;

/// The alarm's param that says how far (m) the robot moved. It tells the alarm of a move with
/// no order from those of the same code about the work a robot names.
const MOVED_PARAM: &str = "moved_m";

/// How long (sim ms) it has moved by then: a key turned to manual may be told of a report
/// or two after the robot moved.
const MOVES_FOR_MS: u64 = 3_000;

/// The same for one that says no speed, or that it stands: its place alone speaks for it.
const MOVES_UNSAID_FOR_MS: u64 = 10_000;

/// A robot that makes no move for this long (sim ms) stands, and is measured from there
/// anew: a place that drifts over hours is no move.
const STANDS_AFTER_MS: u64 = 60_000;

/// How far (m) the place of a robot that stood goes at once before that is its localizer
/// setting it right rather than a robot that creeps: past the step a robot is read to move
/// by, made between two reports of one that goes slower than it says it stands.
const SET_RIGHT_M: f64 = 0.2;

/// How far (m) a robot comes along its link between two looks that count as under way: past
/// what the place of one that stands wavers by.
const COMES_ALONG_M: f64 = 0.05;

/// The watch on one robot with no order of the fleet's.
#[derive(Debug, Clone)]
pub(super) struct Uncommanded {
    /// Since when (sim ms) it has none.
    since: u64,
    /// The link it was on then, where it named work it was told to stop.
    drives_out: Option<DrivesOut>,
    /// Where it stood, and where it was last seen (m); `None` while its place does not tell.
    seen: Option<Seen>,
    /// How it has moved since.
    moves: Option<Moves>,
    /// Found moving on its own.
    pub(super) stray: Option<Stray>,
}

/// The link a robot was on as it was told to stop. One that stops on no link drives it out
/// first, for as long as it takes: other robots, a person or its own pace may hold it up on
/// the way. The way is kept from others while the robot names its work.
#[derive(Debug, Clone)]
struct DrivesOut {
    task: Uuid,
    link: LinkShape,
    /// How far (m) along the link it has come.
    along: f64,
    /// Until when (sim ms) it may still move for that.
    until: u64,
    /// How far (m) along the link it was as it last counted as coming along; `None` before
    /// its place was first seen on it.
    came: Option<f64>,
    /// Until when (sim ms) it may name the work with no person called; 0 before it came
    /// along at all.
    names_until: u64,
}

impl DrivesOut {
    /// Takes in where `input`'s robot, which names `executing` as its work, is at `now`. On
    /// its way to the end of the link it has time from now on; off that way, or off the
    /// work, what is left of the time to stand in. While its place does not tell it has the
    /// time the rest of the link takes at the speed it last said there.
    ///
    /// It names the work with cause while it comes along. Held up short of the end it has
    /// [`STOPPING_GRACE_MS`] more; at the end, or off the way, what any has to let the work
    /// go: to stand by the node with it is no way of driving out the link. One that sets
    /// off from where it stands on a link stops there too, and has no cause to drive it out.
    fn takes(&mut self, input: &RobotInput, executing: Option<Uuid>, now: u64) {
        let stands_by = now + GRACE_MS;
        if executing != Some(self.task) {
            self.until = self.until.min(stands_by);
            return;
        }
        let Some((x, y)) = input.place_now() else {
            return;
        };
        let (off, along) = self.link.place(x, y);
        if off > ON_LINK_M || along < self.along - MOVED_M {
            self.until = self.until.min(stands_by);
            self.names_until = self.names_until.min(now + ENDED_TASK_GRACE_MS);
            return;
        }
        self.along = self.along.max(along);
        let came = *self.came.get_or_insert(along);
        if along - came >= COMES_ALONG_M && !joins_links(input) {
            self.came = Some(along);
            let at_the_end = self.link.length - along <= ON_LINK_M;
            self.names_until = now
                + if at_the_end {
                    ENDED_TASK_GRACE_MS
                } else {
                    STOPPING_GRACE_MS
                };
        }
        let mps = said_speed(input).filter(|mps| *mps >= STANDING_MPS);
        let left_s = mps.map_or(0.0, |mps| (self.link.length - along).max(0.0) / mps);
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the way along one link, at no slower than a robot stands"
        )]
        let link_takes = (left_s * 1_000.0) as u64;
        self.until = stands_by + link_takes;
    }
}

#[derive(Debug, Clone, Copy)]
struct Seen {
    from: (f64, f64),
    at: (f64, f64),
}

#[derive(Debug, Clone, Copy)]
struct Moves {
    /// How long (sim ms) it has gone on for, and how far (m) by its speed.
    for_ms: u64,
    /// For how much of that (sim ms) its place went on and it said that it drives.
    said_ms: u64,
    far: f64,
    /// When (sim ms) it was last seen to.
    last: u64,
    /// It has not stood since then.
    goes_on: bool,
}

/// A robot found moving with no order of the fleet's.
#[derive(Debug, Clone)]
pub(super) struct Stray {
    /// What it says of its work, as the alarm's variant.
    pub(super) variant: &'static str,
    /// The task it named then.
    pub(super) task: Option<Uuid>,
    /// Where it stood and how far it had come from there, the mode it is heard in and
    /// since when, for the alarm.
    pub(super) params: BTreeMap<String, String>,
    /// When (sim ms) it was last told to stand; `None` before it was.
    told: Option<u64>,
}

impl Stray {
    /// One found by an earlier fleet run, as it was kept.
    pub(super) fn kept(
        variant: &'static str,
        task: Option<Uuid>,
        params: BTreeMap<String, String>,
    ) -> Self {
        Self {
            variant,
            task,
            params,
            told: None,
        }
    }
}

impl Uncommanded {
    fn new(now: u64, drives_out: Option<DrivesOut>) -> Self {
        Self {
            since: now,
            drives_out,
            seen: None,
            moves: None,
            stray: None,
        }
    }

    /// Measures the robot, which is at `at`, from there.
    fn starts_from(&mut self, at: Option<(f64, f64)>) {
        self.seen = at.map(|at| Seen { from: at, at });
        self.moves = None;
    }

    /// Takes in that the robot is at `at` and moves so, or stands. Returns how far (m) it
    /// has come from where it stood, once that is a move of its own.
    ///
    /// A move goes on: a place that jumps once and stays was set right, and what the robot
    /// is measured from goes with it. One that creeps stands between its steps too, by all
    /// that is told of it, and is known by how small they are.
    fn sees(&mut self, at: (f64, f64), motion: PlaceMotion, now: u64) -> Option<f64> {
        let Some(seen) = &mut self.seen else {
            self.starts_from(Some(at));
            return None;
        };
        let was = std::mem::replace(&mut seen.at, at);
        if motion == PlaceMotion::Stands {
            let lately = |m: &&mut Moves| now.saturating_sub(m.last) < STANDS_AFTER_MS;
            match self.moves.as_mut().filter(lately) {
                Some(moves) => moves.goes_on = false,
                None => self.starts_from(Some(at)),
            }
            return None;
        }
        let step = (at.0 - was.0, at.1 - was.1);
        let moves = self.moves.get_or_insert(Moves::from(now));
        // A small step after it stood is a move from here on: the time it stood is no part
        // of it.
        if moves.goes_on {
            let ms = now.saturating_sub(moves.last);
            moves.for_ms += ms;
            if motion == PlaceMotion::Moves {
                moves.said_ms += ms;
            }
        } else if step.0.hypot(step.1) >= SET_RIGHT_M {
            seen.from = (seen.from.0 + step.0, seen.from.1 + step.1);
        }
        (moves.last, moves.goes_on) = (now, true);
        let far = (at.0 - seen.from.0).hypot(at.1 - seen.from.1);
        let long = moves.said_ms >= MOVES_FOR_MS || moves.for_ms >= MOVES_UNSAID_FOR_MS;
        (far >= MOVED_M && long).then_some(far)
    }

    /// Takes in that the robot, whose place does not tell, says it drives at `mps`, or that
    /// it drives and not how fast, `mps` being the most it can. Returns how far (m) it has
    /// come by that, once it is a move of its own.
    fn hears(&mut self, mps: f64, motion: PlaceMotion, now: u64) -> Option<f64> {
        if self.seen.is_some() || mps < STANDING_MPS {
            self.starts_from(None);
            return None;
        }
        let moves = self.moves.get_or_insert(Moves::from(now));
        let ms = now.saturating_sub(moves.last);
        moves.for_ms += ms;
        #[allow(clippy::cast_precision_loss, reason = "a tick of a few hundred ms")]
        let seconds = ms as f64 / 1_000.0;
        moves.far += mps * seconds;
        moves.last = now;
        let long = if motion == PlaceMotion::MovesUnsaid {
            MOVES_UNSAID_FOR_MS
        } else {
            MOVES_FOR_MS
        };
        (moves.far >= MOVED_M && moves.for_ms >= long).then_some(moves.far)
    }
}

impl Moves {
    const fn from(now: u64) -> Self {
        Self {
            for_ms: 0,
            said_ms: 0,
            far: 0.0,
            last: now,
            goes_on: false,
        }
    }
}

impl FleetCore {
    /// Whether the fleet has given `input`'s robot anything to move for: an order's task,
    /// a charge cycle or a move of the fleet's own, or work sent whose answer has not
    /// come. After a restart, work waiting for its robot to claim it counts too.
    ///
    /// Work the fleet called off, a drive to a charger too, is no order once the cancel is
    /// out: the grace is what the robot has to end it in. Nor is any for one that drives on without a word of it
    /// ([`Self::drives_unsaid_for_long`]).
    fn has_order(&self, input: &RobotInput) -> bool {
        let robot = input.robot_id;
        if self.drives_unsaid_for_long(robot) {
            return false;
        }
        let stands = |task: Uuid| !self.cancel_out(task) && !self.is_update_hold(task);
        let names_one = input
            .said_on()
            .is_some_and(|task| stands(task) && self.reported_task_variant(robot, task).is_none());
        let mut own_moves = [&self.park_moves, &self.wait_moves, &self.rejoin_moves].into_iter();
        let mut answers = self.unanswered.iter().chain(&self.awaited_answers);
        names_one
            || self
                .task_robot
                .iter()
                .any(|(task, to)| *to == robot && stands(*task))
            || self.charge_assignments.get(&robot).is_some_and(|cycle| {
                cycle.stage == ChargeStage::Releasing || stands(cycle.nav_task)
            })
            || own_moves.any(|moves| moves.get(&robot).is_some_and(|own| stands(own.task)))
            || answers.any(|(_, to)| *to == robot)
            || self
                .unclaimed
                .as_ref()
                .is_some_and(|work| work.missions.values().any(|to| *to == Some(robot)))
    }

    /// Whether `robot` was found moving with no order of the fleet's, and no person has it
    /// yet (see the module): one may be at it, so it is given nothing, and the fleet does not
    /// let it go by itself.
    #[must_use]
    pub fn is_stray(&self, robot: Uuid) -> bool {
        self.uncommanded
            .get(&robot)
            .is_some_and(|watch| watch.stray.is_some())
    }

    /// Takes back that `robot` was found moving with no order before the fleet was started
    /// anew, unless this run found it out itself. It stands since, or is told again to.
    pub(super) fn restore_stray(&mut self, robot: Uuid, stray: Stray) {
        let now = self.clock.sim_time_ms();
        let watch = self
            .uncommanded
            .entry(robot)
            .or_insert_with(|| Uncommanded::new(now, None));
        watch.stray.get_or_insert(stray);
    }

    /// A person has seen to `robot`, which was found moving with no order: it is let go and
    /// may be given work. Moving on its own again, it is found out again. Returns whether it
    /// was held for that.
    pub fn let_stray_go(&mut self, robot: Uuid) -> bool {
        let stray = self.is_stray(robot);
        if stray {
            self.uncommanded.remove(&robot);
            self.note_released(robot);
        }
        stray
    }

    /// Whether `robot`, told to stop `task`, still drives out the link it was on then, so
    /// that it names the work with cause.
    pub(super) fn names_as_it_drives_out(&self, robot: Uuid, task: Uuid) -> bool {
        let watch = self.uncommanded.get(&robot);
        watch
            .and_then(|watch| watch.drives_out.as_ref())
            .is_some_and(|out| out.task == task && self.clock.sim_time_ms() < out.names_until)
    }

    /// Whether the alarm that `robot` moved with no order stands and the robot is not held for
    /// it any more: a person released it, and it has not been heard since.
    pub(super) fn is_released_unheard(&self, robot: Uuid) -> bool {
        let code = AlarmCode::new(TASK_MISMATCH_CODE);
        let alarm = self.alarms.get(&code, &robot.to_string());
        !self.is_stray(robot) && alarm.is_some_and(|alarm| alarm.params.contains_key(MOVED_PARAM))
    }

    /// Whether `input`'s robot moves by its speed, or, found moving with no order, by its
    /// place: what such a robot says of its speed is not relied on.
    pub(super) fn moves(&self, input: &RobotInput) -> bool {
        !stands_still(input)
            || self.is_stray(input.robot_id) && input.placing.motion != PlaceMotion::Stands
    }

    /// Watches `input`'s robot, which names `executing` as its work, for a move no order
    /// of the fleet's asked for, and returns the Pause for one that makes it. It is told
    /// again at [`HOLD_RESEND_EVERY_MS`] for as long as it moves. One that takes the Pause
    /// and drives on keeps its alarm, and its place and the link it is on from others.
    ///
    /// A robot whose place is not known now is judged by its own word alone. One that is
    /// not heard steadily says nothing of a move.
    pub(super) fn watch_uncommanded(
        &mut self,
        input: &RobotInput,
        executing: Option<Uuid>,
    ) -> Option<InterruptIntent> {
        let robot = input.robot_id;
        let now = self.clock.sim_time_ms();
        // Not to say its mode is no word that a person has it.
        let unsaid_by_a_stray = input.mode_unsaid && self.is_stray(robot);
        if !(input.automatic || unsaid_by_a_stray) {
            if self.is_stray(robot) {
                tracing::info!(%robot, "the robot is heard off automatic: a person has it, and its stop is let go");
            }
            self.uncommanded.remove(&robot);
            return None;
        }
        if !self.is_stray(robot) {
            let steady = input.heard && !input.silent && !input.settling;
            let watched = steady && !self.awaiting_handover && !self.has_order(input);
            if !watched {
                self.uncommanded.remove(&robot);
                return None;
            }
            let at = input.place_now();
            let drives_out = executing
                .filter(|_| !self.uncommanded.contains_key(&robot))
                .and_then(|task| self.drives_out(input, task));
            let grace = executing.map_or(GRACE_MS, |task| {
                self.stop_grace_ms(robot, task).max(STOPPING_GRACE_MS)
            });
            let watch = self
                .uncommanded
                .entry(robot)
                .or_insert_with(|| Uncommanded::new(now, drives_out));
            let still_drives_out = watch.drives_out.as_mut().is_some_and(|out| {
                out.takes(input, executing, now);
                now < out.until
            });
            if still_drives_out || now.saturating_sub(watch.since) < grace {
                watch.starts_from(at);
                return None;
            }
            let far = match at {
                Some(at) => watch.sees(at, input.placing.motion, now),
                None => watch.hears(input.drive.speed.abs(), input.placing.motion, now),
            }?;
            let from = watch.seen.map(|seen| seen.from).or(input.place());
            let stray = self.stray(robot, executing, from, far);
            tracing::warn!(%robot, variant = stray.variant, far_m = far, "a robot on automatic moves with no order of the fleet's: it is told to stand");
            self.uncommanded.get_mut(&robot)?.stray = Some(stray);
        }
        let moves = !input.silent && self.moves(input);
        let stray = self.uncommanded.get_mut(&robot)?.stray.as_mut()?;
        let lately = |told: u64| now.saturating_sub(told) < HOLD_RESEND_EVERY_MS;
        if !moves || stray.told.is_some_and(lately) {
            return None;
        }
        stray.told = Some(now);
        Some(InterruptIntent {
            robot_id: robot,
            interrupt: Interrupt::Pause,
        })
    }

    /// The link `input`'s robot, told to stop `task`, is on by its word: the one to the node
    /// it says it drives to next, on the way it was sent. `None` where it does not say, was
    /// not let drive to that node, or joins that way along no link.
    fn drives_out(&self, input: &RobotInput, task: Uuid) -> Option<DrivesOut> {
        let robot = input.robot_id;
        let its = self.route_heads.get(&robot).map(|head| head.task) == Some(task);
        let held = self.routes.get(&robot).filter(|_| its).map(|route| {
            let release = self.releases.get(&robot);
            (route, release.map_or(usize::MAX, |release| release.until))
        });
        let (route, until) = held.or_else(|| {
            let kept = self.unheard_ways.get(&robot);
            let kept = kept.filter(|way| way.task == task);
            kept.map(|way| (&way.route, way.until))
        })?;
        let next = said_next_for(input, task).filter(|next| *next <= until)?;
        let to = route.get(next)?;
        let world = self.world.as_ref()?;
        let link = if let Some(before) = next.checked_sub(1) {
            world.drawn().shape(&route[before], to)
        } else {
            let (x, y) = input.place_now()?;
            let on = world.link_onto(&world.spot(x, y, false), to)?;
            world.drawn().shape(&on.link.0, &on.link.1)
        };
        Some(DrivesOut {
            task,
            link: link?.clone(),
            along: 0.0,
            until: 0,
            came: None,
            names_until: 0,
        })
    }

    /// What the alarm says of `robot`, which came `far` m from `from`.
    fn stray(
        &self,
        robot: Uuid,
        executing: Option<Uuid>,
        from: Option<(f64, f64)>,
        far: f64,
    ) -> Stray {
        let place = |(x, y): (f64, f64)| format!("{x:.1}, {y:.1}");
        let variant = match executing.map(|task| self.reported_task_variant(robot, task)) {
            None => "no_task",
            Some(Some(variant @ ("unknown" | "taken"))) => variant,
            Some(_) => "ended_kept",
        };
        let heard_for = self
            .automatic_since
            .get(&robot)
            .map_or(0, |since| self.clock.sim_time_ms().saturating_sub(*since));
        let since = (self.wall_clock)().saturating_sub(heard_for);
        Stray {
            variant,
            task: executing,
            params: alarm_params([
                ("from", from.map_or_else(|| "-".to_owned(), place)),
                (MOVED_PARAM, format!("{far:.1}")),
                ("mode", "Automatic".to_owned()),
                ("mode_since_ms", since.to_string()),
            ]),
            told: None,
        }
    }
}

#[cfg(test)]
mod tests;
