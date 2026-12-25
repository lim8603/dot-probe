//! Robots heard on automatic that move with no order of the fleet's: one judgement,
//! whatever the robot says of its work.
//!
//! Most often a person drives the robot by hand and it does not say so. One that runs
//! away, of a make whose word cannot be relied on, looks the same from here. It is told to
//! stand, an alarm calls a person, and it is given nothing until one has it: until its key
//! is heard on another mode than automatic, or a person releases it. The stop is let go
//! with the alarm. A robot that does not say its mode says neither.

use super::{
    BTreeMap, FleetCore, HOLD_RESEND_EVERY_MS, Interrupt, InterruptIntent, RobotInput, Uuid,
    alarm_params, stands_still,
};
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

/// How long (sim ms) it has moved by then: a key turned to manual may be told of a report
/// or two after the robot moved.
const MOVES_FOR_MS: u64 = 3_000;

/// The same for one that says no speed, or that it stands: its place alone speaks for it.
const MOVES_UNSAID_FOR_MS: u64 = 10_000;

/// A robot that makes no move for this long (sim ms) stands, and is measured from there
/// anew: a place that drifts over hours is no move.
const STANDS_AFTER_MS: u64 = 60_000;

/// The watch on one robot with no order of the fleet's.
#[derive(Debug, Clone)]
pub(super) struct Uncommanded {
    /// Since when (sim ms) it has none.
    since: u64,
    /// Where it stood.
    from: (f64, f64),
    /// When (sim ms) it was first and last seen to move from there.
    moved: Option<(u64, u64)>,
    /// Found moving on its own.
    pub(super) stray: Option<Stray>,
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

impl Uncommanded {
    fn new(at: (f64, f64), now: u64) -> Self {
        Self {
            since: now,
            from: at,
            moved: None,
            stray: None,
        }
    }

    /// Takes in that the robot is at `at` and moves so, or stands. Returns how far (m) it
    /// has come from where it stood, once that is a move of its own.
    fn sees(&mut self, at: (f64, f64), motion: PlaceMotion, now: u64) -> Option<f64> {
        let long = match motion {
            PlaceMotion::Stands => {
                let last = self.moved.map_or(self.since, |(_, last)| last);
                if self.moved.is_none() || now.saturating_sub(last) >= STANDS_AFTER_MS {
                    (self.from, self.moved) = (at, None);
                }
                return None;
            }
            PlaceMotion::Moves => MOVES_FOR_MS,
            PlaceMotion::MovesUnsaid => MOVES_UNSAID_FOR_MS,
        };
        let first = self.moved.map_or(now, |(first, _)| first);
        self.moved = Some((first, now));
        let far = (at.0 - self.from.0).hypot(at.1 - self.from.1);
        (far >= MOVED_M && now.saturating_sub(first) >= long).then_some(far)
    }
}

impl FleetCore {
    /// Whether the fleet has given `input`'s robot anything to move for: an order's task,
    /// a charge cycle or a move of the fleet's own, or work sent whose answer has not
    /// come. After a restart, work waiting for its robot to claim it counts too.
    ///
    /// Work the fleet called off is no order once the cancel is out: the grace is what the
    /// robot has to end it in. Nor is any for one that drives on without a word of it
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
            || self.charge_assignments.contains_key(&robot)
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
    pub(super) fn is_stray(&self, robot: Uuid) -> bool {
        self.uncommanded
            .get(&robot)
            .is_some_and(|watch| watch.stray.is_some())
    }

    /// A person has seen to `robot`, which was found moving with no order: it is let go and
    /// may be given work. Moving on its own again, it is found out again. Returns whether it
    /// was held for that.
    pub fn let_stray_go(&mut self, robot: Uuid) -> bool {
        let stray = self.is_stray(robot);
        if stray {
            self.uncommanded.remove(&robot);
        }
        stray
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
    /// A robot whose place is not known now, or that is not heard steadily, says nothing of
    /// a move.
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
            let Some(at) = input.place_now().filter(|_| watched) else {
                self.uncommanded.remove(&robot);
                return None;
            };
            let grace = executing.map_or(GRACE_MS, |task| {
                self.stop_grace_ms(robot, task).max(STOPPING_GRACE_MS)
            });
            let watch = self
                .uncommanded
                .entry(robot)
                .or_insert_with(|| Uncommanded::new(at, now));
            if now.saturating_sub(watch.since) < grace {
                watch.from = at;
                return None;
            }
            let far = watch.sees(at, input.placing.motion, now)?;
            let from = watch.from;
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

    /// What the alarm says of `robot`, which came `far` m from `from`.
    fn stray(&self, robot: Uuid, executing: Option<Uuid>, from: (f64, f64), far: f64) -> Stray {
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
                ("from", format!("{:.1}, {:.1}", from.0, from.1)),
                ("moved_m", format!("{far:.1}")),
                ("mode", "Automatic".to_owned()),
                ("mode_since_ms", since.to_string()),
            ]),
            told: None,
        }
    }
}

#[cfg(test)]
mod tests;
