//! What a robot says of the route it holds, and the fleet asking for it.
//!
//! A robot drives the route it was sent, and the index and release it reports
//! count in that route. Where the fleet does not hold that very route (a
//! restart whose ledger kept none, or one of another name; a dispatch whose
//! acceptance was lost and that was planned again), it does not guess: a robot
//! that says what route it holds is asked for its nodes, and its answer gives
//! the fleet the route, the release the robot holds and the name every later
//! release carries. Meanwhile a robot that says a release is neither held nor
//! called off: it drives no further than its release, and what that release
//! may reach is kept from others (see [`FleetCore::drives_unheld_release`]).
//! One that says no release has nothing holding what it may reach, so it is
//! asked and handled as a robot that does not say its route at once. A robot
//! that gives no fitting answer stands [`ROUTE_UNCONFIRMED_CODE`] and is then
//! handled that way too. See ADR-051 and ADR-113.

use super::progress::sends_routeless_move_again;
use super::{
    Alarm, AlarmGrade, ChargeAssignment, ChargeStage, FleetCore, HOLD_RESEND_EVERY_MS, HeldRoute,
    Interrupt, InterruptIntent, ROUTE_UNCONFIRMED_CODE, RobotInput, RouteSent, Uuid, alarm_params,
    awaits_boot_announce, drives_by_release,
};

/// How long (sim ms) a robot's word on its route may stay unsettled before
/// [`ROUTE_UNCONFIRMED_CODE`] stands and the drive is handled as one whose
/// robot does not say its route. The same as
/// [`ANNOUNCE_GRACE_MS`](crate::readiness::ANNOUNCE_GRACE_MS): both wait on a
/// robot's first word after it is heard.
pub(super) const ROUTE_WORD_GRACE_MS: u64 = 10_000;

/// A robot's word on its route the fleet has not settled: the task it is
/// about, since when (sim ms), when it was last asked, whether an answer
/// about this very route did not fit, and whether the grace has passed.
#[derive(Debug, Clone)]
pub(super) struct RouteAsk {
    task: Uuid,
    since_ms: u64,
    asked_ms: Option<u64>,
    unfit: bool,
    gave_up: bool,
}

impl RouteAsk {
    const fn new(task: Uuid, now_ms: u64) -> Self {
        Self {
            task,
            since_ms: now_ms,
            asked_ms: None,
            unfit: false,
            gave_up: false,
        }
    }
}

/// How a robot's word on the route it holds stands against what the fleet
/// holds for the task it reports.
enum RouteWord {
    /// Nothing to settle: it does not say, reports no task of the fleet's, or
    /// holds the route the fleet does.
    Settled,
    /// It reports this task of the fleet's and says it holds no route.
    None(Uuid),
    /// It holds another route for this task than the fleet does, or one where
    /// the fleet holds none.
    Other(Uuid),
}

/// Whether `input`'s robot says a release the fleet reads: what it may reach
/// with no route held is then kept from others (see
/// [`FleetCore::drives_unheld_release`]).
fn covered_by_release(input: &RobotInput) -> bool {
    input.release.is_some() && (drives_by_release(input) || awaits_boot_announce(input))
}

/// Whether `input`'s robot says it holds the route with no nodes: work sent
/// with no route. The fleet holds none for such work either, so there is
/// nothing to take back, plan or ask for.
pub(super) fn holds_no_nodes(input: &RobotInput) -> bool {
    input
        .held_route
        .as_ref()
        .and_then(|said| said.route.as_ref())
        .is_some_and(|held| held.hash == sent_of(held).hash(&[]))
}

/// What `held` says the route was sent with.
fn sent_of(held: &HeldRoute) -> RouteSent {
    RouteSent {
        layout: held.layout.clone(),
        starts_on_link: held.starts_on_link,
        rejoin: held.rejoin,
    }
}

/// The alarm for a route of `task` the fleet could not confirm on `source`'s
/// robot. `how` says whether the task is a move of the fleet's own, and then
/// whether the fleet sends it again; whether the robot was asked; and whether
/// an answer of its did not fit.
fn route_unconfirmed_alarm(
    source: &str,
    now: u64,
    task: Uuid,
    (own_move, asked, unfit): (Option<bool>, bool, bool),
) -> Alarm {
    let cause = match (asked, unfit) {
        (false, _) => "none",
        (true, true) => "mismatch",
        (true, false) => "no_answer",
    };
    let variant = match (own_move, asked, unfit) {
        (Some(true), ..) => "own_move_resent",
        (Some(false), ..) => "own_move_left",
        (None, false, _) => "none_while_executing",
        (None, true, true) => "mismatch",
        (None, true, false) => "no_answer",
    };
    let words = match own_move {
        None => {
            "the fleet could not confirm the route the robot holds for its task — a \
             drive whose route the fleet does not hold is held where it is, then \
             called off to go out again; check the robot's agent and that the robot \
             and the fleet hold the same layout"
        }
        Some(true) => {
            "the fleet could not confirm the route the robot holds for a move of the \
             fleet's own — the move is sent again once the robot stands at the end of \
             what it was let drive; check the robot's agent and that the robot and \
             the fleet hold the same layout"
        }
        Some(false) => {
            "the fleet could not confirm the route the robot holds for a move of the \
             fleet's own — the fleet does not send this move again; check the robot \
             and its agent on site"
        }
    };
    Alarm::new(
        ROUTE_UNCONFIRMED_CODE,
        AlarmGrade::Warning,
        words,
        source,
        now,
    )
    .with_params(alarm_params([
        ("variant", variant.to_owned()),
        ("cause", cause.to_owned()),
        ("task", task.to_string()),
    ]))
}

impl FleetCore {
    /// Whether the route the fleet holds for `robot`'s `task` is the one
    /// `said` names. Where the fleet holds none, a route with no nodes is
    /// none to hold: work that does not drive is sent with one.
    fn holds_route_named(&self, robot: Uuid, task: Uuid, said: &HeldRoute) -> bool {
        match self.route_heads.get(&robot).filter(|h| h.task == task) {
            Some(head) => head.attempt == said.attempt && head.hash == said.hash,
            None => said.hash == sent_of(said).hash(&[]),
        }
    }

    fn route_word(&self, input: &RobotInput) -> RouteWord {
        let robot = input.robot_id;
        // Before its boot is announced nothing of what a robot restored is
        // judged, its route's name included; nor before the solution's
        // handover, on the world the fleet booted with.
        let judged = input.heard && !awaits_boot_announce(input) && !self.awaiting_handover;
        let Some(said) = input.held_route.as_ref().filter(|_| judged) else {
            return RouteWord::Settled;
        };
        let live = input.reported_executing.filter(|task| {
            self.task_robot.get(task) == Some(&robot) || self.is_own_task(robot, *task)
        });
        match (live, said.route.as_ref()) {
            (None, _) => RouteWord::Settled,
            (Some(task), None) => RouteWord::None(task),
            (Some(task), Some(held)) if self.holds_route_named(robot, task, held) => {
                RouteWord::Settled
            }
            (Some(task), Some(_)) => RouteWord::Other(task),
        }
    }

    /// Whether the fleet has given up asking `robot` for the route of `task`.
    fn gave_up_asking(&self, robot: Uuid, task: Uuid) -> bool {
        self.route_asks
            .get(&robot)
            .is_some_and(|ask| ask.task == task && ask.gave_up)
    }

    /// Whether `input`'s robot holds a route for its task that the fleet does
    /// not, is still asked for it, and says a release: until the answer comes
    /// or the asking is given up, its drive is not held, called off, planned
    /// anew or sent again. Only under a release: what it may reach is then
    /// kept from others, and a robot that says none would drive unseen.
    pub(super) fn awaits_route_word(&self, input: &RobotInput) -> bool {
        covered_by_release(input)
            && matches!(self.route_word(input),
                RouteWord::Other(task) if !self.gave_up_asking(input.robot_id, task))
    }

    /// Whether `input`'s robot says something of the route it holds while the
    /// fleet still waits for its solution's handover. The world the fleet
    /// booted with may not be the one its routes were planned on, so until the
    /// handover no route's name is judged, no robot asked and no answer read:
    /// asked now, a robot's answer would be dropped for naming nodes the boot
    /// world lacks.
    pub(super) fn route_word_waits_for_handover(&self, input: &RobotInput) -> bool {
        self.awaiting_handover && input.held_route.is_some()
    }

    /// Whether `task` is a move of the fleet's own to `robot` that still
    /// waits for the robot's acceptance, and so is sent again each tick.
    pub(super) fn own_move_awaits_acceptance(&self, robot: Uuid, task: Uuid) -> bool {
        [&self.park_moves, &self.wait_moves, &self.rejoin_moves]
            .iter()
            .any(|moves| {
                moves
                    .get(&robot)
                    .is_some_and(|m| m.task == task && !m.accepted)
            })
            || self.charge_assignments.get(&robot).is_some_and(|a| {
                (a.nav_task == task && a.stage == ChargeStage::Dispatching)
                    || (a.charge_task == task && a.stage == ChargeStage::Docking)
            })
    }

    /// Takes back, from each robot's answers about the route it holds, the
    /// route the fleet lacks for the task the robot reports: its nodes, with
    /// the name the robot's frame gives. An answer is used only when it is
    /// about the task, try and route the robot's frame names now (an answer
    /// comes apart from the frames, so one about earlier work may come late),
    /// its nodes hash to that name, the try is the one the fleet holds the
    /// task on, and the layout holds every node. One that is about the frame's
    /// route and does not fit is noted, for the alarm to say so; any other is
    /// dropped. The release is taken back from the frame by the tick's
    /// traffic step, as for any route with none. See ADR-113.
    ///
    /// No answer is read while a cancel of the task is out: the drive is
    /// already called off, and a route taken now would be driven by traffic,
    /// which grows its release, though the robot's answer to the cancel ends
    /// it. A cancel that never reached the robot is forgotten, and the asking
    /// goes on, so the next answer is then taken.
    pub(super) fn take_route_answers(&mut self, inputs: &[RobotInput]) {
        let now = self.clock.sim_time_ms();
        for input in inputs {
            if input.route_answers.is_empty() {
                continue;
            }
            let robot = input.robot_id;
            let RouteWord::Other(task) = self.route_word(input) else {
                continue;
            };
            if self.cancel_out(task) {
                tracing::debug!(%robot, %task, "a route answer for a drive already called off is dropped");
                continue;
            }
            let Some(held) = input.held_route.as_ref().and_then(|s| s.route.as_ref()) else {
                continue;
            };
            let sent = sent_of(held);
            for answer in &input.route_answers {
                let about_frame = answer.task == Some(task)
                    && answer
                        .route
                        .as_ref()
                        .is_some_and(|r| r.attempt == held.attempt && r.hash == held.hash);
                if !about_frame {
                    tracing::debug!(%robot, %task, "a route answer about other work than the robot reports now is dropped");
                    // About this task under another name than the frame's: late,
                    // or a robot whose answers and frames disagree, which the
                    // alarm then names.
                    if answer.task == Some(task) && answer.route.is_some() {
                        self.note_unfit_answer(robot, task, now);
                    }
                    continue;
                }
                let fits = sent.hash(&answer.nodes) == held.hash
                    && held.attempt == self.attempt_of(task)
                    && self
                        .world
                        .as_ref()
                        .is_some_and(|world| world.knows(&answer.nodes));
                if !fits {
                    tracing::warn!(%robot, %task, nodes = answer.nodes.len(), "a route answer does not fit the name the robot gives, the try the fleet holds or the layout: dropped, asked again");
                    self.note_unfit_answer(robot, task, now);
                    continue;
                }
                tracing::info!(%robot, %task, nodes = answer.nodes.len(), "route taken back from the robot that drives it");
                self.take_sent_route(
                    robot,
                    task,
                    answer.nodes.clone(),
                    input.position,
                    held.attempt,
                    sent.clone(),
                );
                if let Some(found) = self.find_task_mut(task) {
                    found.record_sent_route(answer.nodes.clone(), sent.clone());
                }
                self.restored_own_routes.remove(&robot);
                self.take_back_pause(input);
                break;
            }
        }
    }

    /// The task of the fleet's own move `robot` took and is to be on now: a
    /// move to a wait node, before a swap or back onto the network once
    /// accepted, or its charge cycle's task (see [`ChargeAssignment::out`]).
    pub(super) fn own_move_taken(&self, robot: Uuid) -> Option<Uuid> {
        [&self.wait_moves, &self.park_moves, &self.rejoin_moves]
            .into_iter()
            .find_map(|moves| moves.get(&robot).filter(|m| m.accepted).map(|m| m.task))
            .or_else(|| {
                self.charge_assignments
                    .get(&robot)
                    .and_then(ChargeAssignment::out)
            })
    }

    /// Notes that an answer of `robot` about `task` did not fit, for the alarm
    /// to say so.
    fn note_unfit_answer(&mut self, robot: Uuid, task: Uuid, now: u64) {
        let ask = self
            .route_asks
            .entry(robot)
            .or_insert_with(|| RouteAsk::new(task, now));
        if ask.task != task {
            *ask = RouteAsk::new(task, now);
        }
        ask.unfit = true;
    }

    /// Settles each robot's word on the route it holds against what the fleet
    /// holds, after the routes a restart kept are taken back. Returns the
    /// questions to send.
    ///
    /// A robot that holds another route for its task than the fleet does, or
    /// one where the fleet holds none, is asked for it, again every
    /// [`HOLD_RESEND_EVERY_MS`] as a release is sent again, until its answer
    /// fits (see [`Self::take_route_answers`]). A route the fleet holds for
    /// the task under another name is let go where the robot says a release:
    /// the robot's index and release do not count in it, and with no route
    /// held what the robot's release may reach is kept from others. Where it
    /// says none the route stays, read by where the robot stands: let go, a
    /// robot traffic holds on it would be resumed with nothing holding its
    /// way. A move of the fleet's own still waiting for
    /// its acceptance is taken as accepted: the robot runs it, so sending it
    /// again under its id would only plan another route for a drive under
    /// way.
    ///
    /// A word unsettled for [`ROUTE_WORD_GRACE_MS`] stands
    /// [`ROUTE_UNCONFIRMED_CODE`], and the drive is from then on handled as
    /// one whose robot does not say its route (see [`Self::restore_routes`]).
    /// The asking goes on: a fitting answer still gives the route. A robot that
    /// says it holds no route for the task it reports is not asked, as there
    /// is nothing to answer with: it stands the alarm at once, a route the
    /// fleet took as its own is let go, and its drive is handled as one with
    /// no route recorded, which calls it off to go out again on a route the
    /// robot is sent. The alarm on a move of the fleet's own says instead
    /// whether the fleet sends the move again (see
    /// [`FleetCore::watch_lost_moves`]): one that is not stays with its robot
    /// until the robot ends it or lets it go, for a person to see to. A silent
    /// robot is left
    /// as it stands, its alarm with it,
    /// and the time it is silent does not count: its comms alarm says that.
    pub(super) fn ask_routes(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        let now = self.clock.sim_time_ms();
        self.route_asks
            .retain(|robot, _| inputs.iter().any(|i| i.robot_id == *robot));
        let mut questions = Vec::new();
        for input in inputs {
            let robot = input.robot_id;
            let source = robot.to_string();
            if input.silent {
                if let Some(ask) = self.route_asks.get_mut(&robot).filter(|a| !a.gave_up) {
                    ask.since_ms = now;
                }
                continue;
            }
            let word = self.route_word(input);
            let (task, asked) = match word {
                RouteWord::Settled => {
                    self.route_asks.remove(&robot);
                    self.stand_alarm(ROUTE_UNCONFIRMED_CODE, &source, None);
                    continue;
                }
                RouteWord::None(task) => (task, false),
                RouteWord::Other(task) => (task, true),
            };
            if asked && self.own_move_awaits_acceptance(robot, task) {
                tracing::warn!(%robot, %task, "the robot runs the fleet's move whose acceptance never came: taken as accepted");
                self.confirm_dispatch(task, robot);
            }
            let gave_up = self.gave_up_asking(robot, task);
            let lets_go = self
                .route_heads
                .get(&robot)
                .filter(|head| head.task == task)
                .is_some_and(|head| {
                    if asked {
                        !gave_up && covered_by_release(input)
                    } else {
                        head.heard
                    }
                });
            if lets_go {
                tracing::warn!(%robot, %task, "the robot does not hold the route the fleet holds for its task: the fleet's is let go");
                self.clear_route(robot);
            }
            // Whether a move of the fleet's own is sent again: what the
            // alarm tells the operator to do turns on it.
            let own_move = self.is_own_task(robot, task).then(|| {
                self.own_move_taken(robot) == Some(task) && sends_routeless_move_again(input, task)
            });
            let ask = self
                .route_asks
                .entry(robot)
                .or_insert_with(|| RouteAsk::new(task, now));
            if ask.task != task {
                *ask = RouteAsk::new(task, now);
            }
            if asked
                && ask
                    .asked_ms
                    .is_none_or(|at| now.saturating_sub(at) >= HOLD_RESEND_EVERY_MS)
            {
                ask.asked_ms = Some(now);
                questions.push(InterruptIntent {
                    robot_id: robot,
                    interrupt: Interrupt::SayRoute,
                });
            }
            // The grace is for an answer to come: a robot that says it holds
            // no route has none to give.
            if !asked || now.saturating_sub(ask.since_ms) >= ROUTE_WORD_GRACE_MS {
                ask.gave_up = true;
            }
            let how = (own_move, asked, ask.unfit);
            let alarm = ask
                .gave_up
                .then(|| route_unconfirmed_alarm(&source, now, task, how));
            self.stand_alarm(ROUTE_UNCONFIRMED_CODE, &source, alarm);
        }
        questions
    }
}

#[cfg(test)]
mod tests;
