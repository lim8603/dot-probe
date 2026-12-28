//! Whether the fleet takes a robot at its word on where it stands.
//!
//! A reported place can be wrong: a localizer snaps to the next aisle for a moment, or
//! finds itself in the wrong one as the robot starts, and holds there. Read as it is, the
//! place the robot really stands at would be free for another. So a place is checked
//! against the last one the fleet believes, which the ledger carries over a restart: one
//! the robot could have come to is taken, and any other only once it has held for a while,
//! the robot having had the time to find itself. Every robot's reports pass here, whatever
//! protocol brings them, before anything reads its place. See ADR-103.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use probe_fleet_interface::{RobotRunState, RobotStateUpdated};

use crate::fleet_core::STANDING_MPS;

/// The top speed (m/s) of a robot that has not said its own: past what vehicles that
/// share a floor with people drive.
pub const UNSAID_TOP_MPS: f64 = 3.0;

/// How much farther (m) than its top speed allows a place may lie: a localizer corrects
/// itself by some tenths of a metre, and a report waits its turn on either side.
const MARGIN_M: f64 = 1.0;

/// How long a place must hold before it is believed: three reports of a robot that says
/// something once a second.
pub const SETTLES: Duration = Duration::from_secs(3);

/// How long a robot is heard, counted from the first word of its boot, before a place is
/// believed that nothing the fleet knew speaks for: one just switched on may take its
/// first match for its place, and hold to it, until it has looked round. Unless the host
/// sets another.
pub const NEW_PLACE_AFTER: Duration = Duration::from_mins(1);

/// How long a robot with no task is unheard before it is to hold a place it has come to
/// meanwhile, off the way it was let drive: nothing the fleet gave it took it there.
const LONG_UNHEARD: Duration = Duration::from_secs(10);

/// How far (m) apart the places of a robot that stands may lie meanwhile: past the
/// wander of a localizer that has found itself, short of a robot's own length.
const WITHIN_M: f64 = 0.3;

/// How many jumps within [`COUNTED_FOR`] make a robot's word one a person must see to:
/// one is an outlier, and two are one with its way back.
const JUMPS: usize = 3;

/// How long a jump counts. Outliers minutes apart have one cause, such as an aisle that
/// looks like the next; hours apart they need not.
const COUNTED_FOR: Duration = Duration::from_mins(10);

/// The least move (m) read as one: past what the place of a standing robot wanders from
/// one report to the next.
const STEP_M: f64 = 0.1;

/// How long after its last step a robot counts as moving: two reports of one that says
/// something once a second.
const MOVES_FOR: Duration = Duration::from_secs(2);

/// How many steps in a row a robot may say it stands before that counts against its
/// word: one that has just stopped says so of the step before.
///
/// Its speed is read off its places from then on: read so at once, a robot that has just
/// stopped would seem to drive on.
const DISAGREES_AFTER: u32 = 3;

/// What the fleet makes of where a robot says it is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Placing {
    /// Where the robot says it is while the fleet does not believe it (m). It may be there
    /// or where it was last believed to be, so both are kept from other robots.
    pub unsure: Option<(f64, f64)>,
    /// Where the fleet takes it to stand meanwhile (m): where it was last known to, or at its
    /// word where nothing else is known of it. `None` for one known by its way alone, which
    /// the fleet holds for it.
    pub stands: Option<(f64, f64)>,
    /// It says where it is now, and is heard for a while before that is believed.
    pub settling: bool,
    /// Why its word is in doubt, where it does not add up.
    pub doubt: Option<PlaceDoubt>,
    /// Whether it moves, by its places and its speed together.
    pub motion: PlaceMotion,
    /// How fast it goes by its places (m/s), where it says step after step that it stands.
    pub steps_mps: Option<f64>,
    /// It names another map than the fleet runs on: another floor, or this one under another
    /// name. Which of the two, only people know.
    pub elsewhere: bool,
    /// [`stands`](Self::stands) is its word alone: nothing is known of it on this map.
    pub at_its_word: bool,
    /// The map it named with the place last believed; `None` for one that names none.
    pub map: Option<String>,
}

/// A place that does not add up.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaceDoubt {
    /// What does not: `jumped`, farther than the robot can drive in the time; `moved`,
    /// away from where it stood before it, or the fleet, started; or `speed_disagrees`,
    /// going on while the robot says it stands.
    pub variant: &'static str,
    /// Where the fleet last believed it to be, and where it says it is (m).
    pub from: (f64, f64),
    pub to: (f64, f64),
    /// How often its word did not add up lately.
    pub times: usize,
    /// It came so often that the robot is not believed again until a person has seen to
    /// it.
    pub lasting: bool,
}

/// Whether a robot moves, by its places and its speed together.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PlaceMotion {
    /// Its place stays, or does not tell and it says how fast it goes, which is then all
    /// there is to go by, or that it does not drive. One that says it drives while its
    /// place stays spins its wheels or says a speed that is not its own.
    #[default]
    Stands,
    /// Its place goes on, and it says it drives.
    Moves,
    /// Its place goes on, and it says no speed or that it stands. Or its place does not
    /// tell, and it says that it drives and not how fast.
    MovesUnsaid,
}

/// What a report says of where its robot is.
#[derive(Debug, Clone, Default)]
pub struct Said<'a> {
    /// Its place (m); `None` while it is not localized.
    pub at: Option<(f64, f64)>,
    /// The map that place is on; `None` where it does not say.
    pub map: Option<&'a str>,
    /// How fast it says it goes (m/s); `None` where it leaves that out.
    pub speed: Option<f64>,
    /// It says that it drives, whatever its speed.
    pub drives: bool,
    /// When it made the report, by its own clock (Unix ms).
    pub made_ms: Option<i64>,
    /// The boot it runs.
    pub boot: Option<&'a str>,
    /// How often it may have booted since without a word of it (see
    /// [`HandoverReport::untold_boots`](probe_fleet_interface::HandoverReport::untold_boots)).
    pub untold_boots: u32,
    /// It is on a task.
    pub at_work: bool,
    /// Its key is on automatic.
    pub automatic: bool,
    /// The most it can drive (m/s), where it announced that.
    pub top_mps: Option<f64>,
}

impl<'a> Said<'a> {
    /// What `state` says, of a robot that drives `top_mps` at most.
    #[must_use]
    pub fn of(state: &'a RobotStateUpdated, top_mps: Option<f64>) -> Self {
        Self {
            at: state.localized.then_some((state.x, state.y)),
            map: state.map_id.as_deref(),
            speed: (!state.velocity_unsaid).then(|| state.velocity.abs()),
            drives: state.run_state == RobotRunState::Navigating,
            made_ms: state.handover.wall_clock_ms,
            boot: state.handover.boot_id.as_deref(),
            untold_boots: state.handover.untold_boots,
            at_work: state.executing_task.is_some(),
            automatic: state.mode.is_automatic(),
            top_mps,
        }
    }

    fn says_it_drives(&self) -> bool {
        self.speed.is_some_and(|speed| speed >= STANDING_MPS)
    }

    /// The most it can drive (m/s), or is taken to.
    fn top(&self) -> f64 {
        let top = self.top_mps.filter(|top| top.is_finite() && *top > 0.0);
        top.unwrap_or(UNSAID_TOP_MPS)
    }
}

/// A place a report gave.
#[derive(Debug, Clone, Copy)]
struct Fix {
    at: (f64, f64),
    made_ms: Option<i64>,
    heard: Instant,
    /// It was on a task then.
    at_work: bool,
}

impl Fix {
    /// How long before `later` this one was, as far as either clock tells.
    ///
    /// The robot's own clock is the one that counts: reports held up on the wireless
    /// arrive in a bunch, seconds of driving within a moment. But it can stand still or
    /// be set back. The longer of the two times is taken, for too long a time only lets a
    /// jump pass, where too short a one calls an honest robot wrong.
    fn until(&self, later: &Self) -> Duration {
        let heard = later.heard.saturating_duration_since(self.heard);
        let made = later.made_ms.zip(self.made_ms);
        let made = made.and_then(|(later, this)| u64::try_from(later.checked_sub(this)?).ok());
        heard.max(made.map_or(Duration::ZERO, Duration::from_millis))
    }
}

/// A place a robot is to hold before it is believed there.
#[derive(Debug, Clone, Copy)]
struct Trying {
    from: (f64, f64),
    since: Instant,
    last: Fix,
    /// It does not add up with where the robot was believed to be.
    doubted: bool,
}

/// A stretch of floor from one point to another (m).
pub type Stretch = ((f64, f64), (f64, f64));

/// Where the fleet knows a robot to have been, before it has the robot's word for it.
#[derive(Debug, Clone, Default)]
pub struct Known {
    /// Where it stood (m).
    pub place: Option<(f64, f64)>,
    /// The map it named with that place; `None` for one that names none.
    pub map: Option<String>,
    /// The way it was let drive, which it may have come to the end of since.
    pub way: Vec<Stretch>,
    /// Part of that way cannot be told on the floor, as before the world is in: the robot
    /// may be there, so that it is not on the rest is nothing against its word.
    pub way_untold: bool,
    /// What a person was to see to before it is believed again.
    pub doubt: Option<PlaceDoubt>,
}

impl Known {
    fn is_empty(&self) -> bool {
        self.place.is_none() && self.way.is_empty() && !self.way_untold
    }

    /// How far (m) `at` lies off it, and from where.
    fn nearest(&self, at: (f64, f64)) -> Option<(f64, (f64, f64))> {
        let stood = self.place.iter().map(|place| (*place, *place));
        let along = stood.chain(self.way.iter().copied());
        let off_each = along.map(|(a, b)| (off(at, a, b), a));
        off_each.min_by(|a, b| a.0.total_cmp(&b.0))
    }
}

/// The step a robot's place last made.
#[derive(Debug, Clone, Copy)]
struct Step {
    to: Fix,
    /// How fast it went over it (m/s).
    mps: f64,
    /// When, and whether the robot said it drives; `None` before the first.
    made: Option<(Instant, bool)>,
}

/// The check of one robot's places. See the module.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each holds of the robot or not, apart from the others"
)]
#[derive(Debug, Default)]
pub struct PlaceCheck {
    /// Whether the robot's first place is checked as well.
    checks_first: bool,
    /// The map the fleet runs on; `None` with no world yet.
    map: Option<String>,
    /// The map the robot last named.
    names: Option<String>,
    believed: Option<Fix>,
    /// The map it named with the place believed.
    believed_on: Option<String>,
    /// Where the fleet knows the robot to have been, while it starts and is not believed
    /// yet.
    known: Known,
    /// The way the fleet has let it drive.
    way: Vec<Stretch>,
    /// How long a robot is heard before a place that is not there is believed.
    new_place_after: Duration,
    boot: Option<String>,
    /// How often it may have booted unsaid; `None` before its first report.
    untold_boots: Option<u32>,
    /// It said that it booted, rather than that it may have.
    booted: bool,
    /// When this boot of the robot was first heard.
    first_heard: Option<Instant>,
    /// It has said where it is since it booted.
    placed: bool,
    /// It said it does not know its place since it was last believed.
    lost: bool,
    trying: Option<Trying>,
    /// Where it said it was (m), not believed, before it booted or on another map: it may stand
    /// there still, and that is kept from the others until it says where it is on this one.
    said_before: Option<(f64, f64)>,
    /// When its word last did not add up, oldest first.
    jumps: VecDeque<Instant>,
    doubt: Option<PlaceDoubt>,
    step: Option<Step>,
    /// The steps in a row it made while it said it stands, on its own by its order or not.
    unsaid: u32,
    /// Those of them no order nor person explains.
    disagreed: u32,
}

impl PlaceCheck {
    /// Has the first place the robot gives checked too. Without this it is believed at its
    /// first word, as a simulated robot may be.
    pub fn check_first(&mut self) {
        self.checks_first = true;
    }

    /// The fleet runs on `map` from now on, and says whether that changes what it makes of the
    /// robot's place. One given on another map is none this one's are measured by.
    pub fn set_map(&mut self, map: Option<String>) -> bool {
        if self.map == map {
            return false;
        }
        let was_elsewhere = self.is_elsewhere();
        self.map = map;
        let others = self.is_another(self.believed_on.as_deref());
        let known = self.is_another(self.known.map.as_deref());
        if known {
            self.known.map = None;
            self.said_before = self.said_before.or(self.known.place.take());
        }
        if others || self.is_elsewhere() {
            let said = self.trying.take().map(|trying| trying.last.at);
            let believed = self.believed.filter(|_| others).map(|fix| fix.at);
            self.said_before = said.or(self.said_before).or(believed);
            self.lost = true;
            self.step = None;
            self.unsaid = 0;
        }
        if others {
            self.believed = None;
            self.believed_on = None;
        }
        others || known || was_elsewhere || self.is_elsewhere()
    }

    /// Whether the robot names another map than the fleet runs on.
    #[must_use]
    pub fn is_elsewhere(&self) -> bool {
        self.is_another(self.names.as_deref())
    }

    fn is_another(&self, map: Option<&str>) -> bool {
        let both = map.zip(self.map.as_deref());
        both.is_some_and(|(names, map)| names != map)
    }

    /// Where the fleet takes the robot to stand (m), its word aside.
    #[must_use]
    pub fn stands(&self) -> Option<(f64, f64)> {
        self.believed.map(|fix| fix.at).or(self.known.place)
    }

    /// The robot was on `known` when the fleet last knew, and is heard for `new_place_after`
    /// before it is believed elsewhere. Said again once more is known, as when the ledger is
    /// reached late: a robot that still waits is measured anew, and one believed by then has
    /// this run's own word for where it is. That a person is to see to it holds for either.
    /// Returns whether the place was taken.
    pub fn was_on(&mut self, mut known: Known, new_place_after: Duration) -> bool {
        self.new_place_after = new_place_after;
        self.doubt = known.doubt.take().or_else(|| self.doubt.take());
        if self.believed.is_some() {
            return false;
        }
        if self.is_another(known.map.as_deref()) {
            self.said_before = self.said_before.or(known.place.take());
        }
        if known.is_empty() {
            return false;
        }
        self.known = known;
        self.placed = false;
        true
    }

    /// How long the robot is heard before it is believed where nothing known speaks
    /// for its place. A robot that waits now goes by it from its next report.
    pub fn set_new_place_after(&mut self, after: Duration) {
        self.new_place_after = after;
    }

    /// The robot is let drive `way` from now on, or no way.
    pub fn is_let_drive(&mut self, way: Vec<Stretch>) {
        self.way = way;
    }

    /// A person has seen to the robot: its place is taken again once it holds.
    pub fn trust_again(&mut self, now: Instant) {
        self.jumps.clear();
        self.doubt = None;
        if let Some(trying) = &mut self.trying {
            trying.from = trying.last.at;
            trying.since = now;
        }
    }

    /// Takes in what a report `said` that came at `now`.
    pub fn take(&mut self, said: &Said<'_>, now: Instant) -> Placing {
        let untold = self.untold_boots.replace(said.untold_boots);
        if let Some(boot) = said.boot
            && self.boot.as_deref() != Some(boot)
        {
            if self.boot.is_some() {
                self.starts_anew();
                self.booted = true;
            }
            self.boot = Some(boot.to_owned());
        } else if untold.is_some_and(|before| before != said.untold_boots) {
            self.starts_anew();
        }
        self.first_heard.get_or_insert(now);
        // One that says neither where it is nor on which map is on the one it named last.
        if (said.map.is_some() || said.at.is_some()) && self.names.as_deref() != said.map {
            self.names = said.map.map(str::to_owned);
        }
        let elsewhere = self.is_elsewhere();
        let Some(at) = said.at.filter(|_| !elsewhere) else {
            self.lost = true;
            self.step = None;
            self.unsaid = 0;
            if said.at.is_some() {
                self.trying = None;
                self.said_before = said.at;
            }
            if let Some(trying) = &mut self.trying {
                trying.since = now;
            }
            return self.unplaced_now(unplaced(said), now);
        };
        self.said_before = None;
        let fix = Fix {
            at,
            made_ms: said.made_ms,
            heard: now,
            at_work: said.at_work,
        };
        let mut believed = self.believes(said, &fix);
        let motion = if believed {
            self.motion(said, &fix)
        } else {
            self.step = None;
            self.unsaid = 0;
            unplaced(said)
        };
        if believed && self.distrusts() {
            self.try_at(&fix, false);
            believed = false;
        }
        if believed {
            self.believed = Some(fix);
            if self.believed_on.as_deref() != said.map {
                self.believed_on = said.map.map(str::to_owned);
            }
            self.known = Known::default();
            self.trying = None;
            self.lost = false;
            self.booted = false;
        }
        Placing {
            settling: !believed,
            ..self.placing((!believed).then_some(at), motion, now)
        }
    }

    /// The robot booted, or may have. It is where it was or on the way it was let drive,
    /// unless people moved it the while. Where the fleet knew it to be stands until it is
    /// believed, however often it boots. So does where it said it was, until it says it anew.
    fn starts_anew(&mut self) {
        if let Some(last) = self.believed {
            self.known = Known {
                place: Some(last.at),
                map: self.believed_on.clone(),
                way: self.way.clone(),
                ..Known::default()
            };
        }
        self.first_heard = None;
        self.placed = false;
        let said = self.trying.take().map(|trying| trying.last.at);
        self.said_before = said.or(self.said_before);
    }

    /// What the fleet makes of where the robot is while that is not believed, or not said, as
    /// it does or does not move.
    pub fn unplaced_now(&mut self, motion: PlaceMotion, now: Instant) -> Placing {
        let unsure = self.trying.map(|trying| trying.last.at);
        self.placing(unsure.or(self.said_before), motion, now)
    }

    fn placing(
        &mut self,
        unsure: Option<(f64, f64)>,
        motion: PlaceMotion,
        now: Instant,
    ) -> Placing {
        let at_its_word = unsure.filter(|_| self.known.is_empty());
        let says_it_stands = motion == PlaceMotion::MovesUnsaid && self.unsaid >= DISAGREES_AFTER;
        let stands = self.stands();
        Placing {
            unsure,
            stands: stands.or(at_its_word),
            elsewhere: self.is_elsewhere(),
            at_its_word: stands.is_none() && at_its_word.is_some(),
            map: self.believed_on.clone(),
            settling: false,
            doubt: self.standing_doubt(now),
            motion,
            steps_mps: self.step.filter(|_| says_it_stands).map(|step| step.mps),
        }
    }

    /// Whether `fix` is where the robot is, as far as can be told. Where it is not, starts
    /// or goes on trying the place.
    fn believes(&mut self, said: &Said<'_>, fix: &Fix) -> bool {
        let in_reach = |from: &Fix| {
            let far = apart(from.at, fix.at);
            far <= said.top().mul_add(from.until(fix).as_secs_f64(), MARGIN_M)
        };
        let known = self.known.nearest(fix.at);
        let where_known = known.is_some_and(|(far, _)| far <= MARGIN_M);
        if !std::mem::replace(&mut self.placed, true) {
            // One on a task drives its way: where nothing is known against that, to wait for
            // it to hold still would stop it, and its next reports are checked as any others.
            // So does one that may not have booted, on a way the fleet does not know.
            let drives_on = || match &self.believed {
                None => self.known.is_empty(),
                Some(from) => !self.booted && self.known.way.is_empty() && in_reach(from),
            };
            if where_known || !self.checks_first || said.at_work && drives_on() {
                return true;
            }
            let moved = known.filter(|_| !self.known.way_untold);
            if let Some((_, from)) = moved {
                self.note("moved", from, fix);
            }
            self.try_at(fix, moved.is_some());
            return false;
        }
        let Some(last) = self.trying.map(|trying| trying.last).or(self.believed) else {
            return true;
        };
        let starts = self.first_heard.is_some_and(|first| {
            self.checks_first && fix.heard.saturating_duration_since(first) < self.new_place_after
        });
        if !in_reach(&last) {
            let doubted = self.trying.is_some_and(|trying| trying.doubted);
            // One place that did not add up is over once the robot is back: where it was
            // believed, or on a task as far on as it can have driven since. One that booted
            // or lost its place meanwhile has no such way back.
            let back = |from: &Fix| {
                apart(from.at, fix.at) <= MARGIN_M
                    || (said.at_work || from.at_work) && in_reach(from)
            };
            let starts_or_lost = self.lost || !self.known.is_empty();
            if where_known || doubted && !starts_or_lost && self.believed.as_ref().is_some_and(back)
            {
                return true;
            }
            // One that starts finds itself: that it says another place then is no jump.
            if self.trying.is_none() || !starts {
                self.note("jumped", last.at, fix);
            }
            self.try_at(fix, doubted || self.doubt.is_some());
            return false;
        }
        let Some(trying) = &mut self.trying else {
            let astray = !last.at_work
                && last.until(fix) >= LONG_UNHEARD
                && apart(last.at, fix.at) > MARGIN_M
                && !on(&self.way, fix.at);
            if (self.lost || astray) && !said.at_work {
                self.try_at(fix, false);
                return false;
            }
            return true;
        };
        trying.last = *fix;
        // This boot found itself there before: the place is no first match of a robot that has
        // not looked round.
        let stood_here = self.known.is_empty()
            && self
                .believed
                .is_some_and(|from| apart(from.at, fix.at) <= MARGIN_M);
        // One that drives is not to stand still for it: that no jump comes is enough.
        let drives = said.at_work || said.says_it_drives();
        if !drives && apart(trying.from, fix.at) > WITHIN_M {
            (trying.from, trying.since) = (fix.at, fix.heard);
        }
        (!starts || stood_here) && fix.heard.saturating_duration_since(trying.since) >= SETTLES
    }

    fn try_at(&mut self, fix: &Fix, doubted: bool) {
        self.trying = Some(Trying {
            from: fix.at,
            since: fix.heard,
            last: *fix,
            doubted,
        });
    }

    /// Whether the robot moves, `fix` being believed: its place takes steps, whatever it
    /// says. That it says it stands the while counts against its word, but not on a task,
    /// which takes it on: a make that reports no speed says so of every drive. Nor off
    /// automatic, where a person may carry or push it.
    fn motion(&mut self, said: &Said<'_>, fix: &Fix) -> PlaceMotion {
        let mut step = *self.step.get_or_insert(Step {
            to: *fix,
            mps: 0.0,
            made: None,
        });
        let far = apart(step.to.at, fix.at);
        let ago = |when: Instant| fix.heard.saturating_duration_since(when);
        if far < STEP_M && step.made.is_none_or(|(when, _)| ago(when) >= MOVES_FOR) {
            // It stands: the next step takes from here on, and is the first of its row.
            step.to = Fix {
                at: step.to.at,
                ..*fix
            };
            self.step = Some(step);
            self.disagreed = 0;
        } else if far >= STEP_M {
            let took_s = step.to.until(fix).as_secs_f64();
            // Reports held up on the way arrive all at once.
            let mps = (far / took_s).min(said.top());
            step = Step {
                to: *fix,
                mps: if took_s > 0.0 { mps } else { step.mps },
                made: Some((fix.heard, said.says_it_drives())),
            };
            self.step = Some(step);
            let says_it_stands = said.speed.is_some() && !said.says_it_drives();
            self.unsaid = if says_it_stands { self.unsaid + 1 } else { 0 };
            let on_its_own = said.automatic && !said.at_work;
            let disagrees = on_its_own && says_it_stands;
            self.disagreed = if disagrees { self.disagreed + 1 } else { 0 };
            if self.disagreed == DISAGREES_AFTER
                && let Some(last) = self.believed
            {
                self.note("speed_disagrees", last.at, fix);
            }
        }
        match step.made {
            Some((when, agrees)) if ago(when) < MOVES_FOR => {
                if agrees {
                    PlaceMotion::Moves
                } else {
                    PlaceMotion::MovesUnsaid
                }
            }
            _ => PlaceMotion::Stands,
        }
    }

    /// Counts that `fix` does not add up with the robot at `from`.
    fn note(&mut self, variant: &'static str, from: (f64, f64), fix: &Fix) {
        let counted = |at: &Instant| fix.heard.saturating_duration_since(*at) < COUNTED_FOR;
        self.jumps.retain(counted);
        self.jumps.push_back(fix.heard);
        self.doubt = Some(PlaceDoubt {
            variant,
            from,
            to: fix.at,
            times: self.jumps.len(),
            lasting: self.distrusts() || self.jumps.len() >= JUMPS,
        });
    }

    /// Whether a person is to see to the robot before it is believed again.
    fn distrusts(&self) -> bool {
        self.doubt.as_ref().is_some_and(|doubt| doubt.lasting)
    }

    /// The doubt that stands at `now`: until its place has held for a while since, or a
    /// person has seen to it.
    fn standing_doubt(&mut self, now: Instant) -> Option<PlaceDoubt> {
        let tries = self.trying.is_some_and(|trying| trying.doubted);
        let lately = |at: &Instant| now.saturating_duration_since(*at) < SETTLES;
        if !self.distrusts() && !tries && !self.jumps.back().is_some_and(lately) {
            self.doubt = None;
        }
        self.doubt.clone()
    }
}

/// Whether a robot moves whose place does not tell: its own word is all there is. One that
/// says neither that it drives nor how fast stands, or what waits for it to would wait for
/// as long as it is lost.
const fn unplaced(said: &Said<'_>) -> PlaceMotion {
    if said.speed.is_none() && said.drives {
        PlaceMotion::MovesUnsaid
    } else {
        PlaceMotion::Stands
    }
}

fn apart(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Whether `at` lies on `way`.
fn on(way: &[Stretch], at: (f64, f64)) -> bool {
    way.iter().any(|(a, b)| off(at, *a, *b) <= MARGIN_M)
}

/// How far (m) `at` lies off the straight stretch from `a` to `b`.
pub(crate) fn off(at: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx.mul_add(dx, dy * dy);
    let along = if length > 0.0 {
        ((at.0 - a.0).mul_add(dx, (at.1 - a.1) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    apart(at, (a.0 + along * dx, a.1 + along * dy))
}

#[cfg(test)]
mod tests;
