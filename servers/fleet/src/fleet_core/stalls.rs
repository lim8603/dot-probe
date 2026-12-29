//! Stalls: rings of robots waiting on each other, robots that stopped driving, and
//! waits that run too long.

use super::{
    Alarm, AlarmCode, AlarmGrade, AlarmOrigin, AlarmRecovery, BTreeMap, BTreeSet, Blocked,
    DRIVE_STALLED_CODE, DriveWatch, FIELD_STOP_PUSH_AFTER_MS, FleetCore, HashMap, HashSet,
    LONG_WAIT_AFTER_MS, RobotFaultState, RobotInput, RobotRunState, RouteHead, STOP_WAITING_CODE,
    SentOff, Task, Uuid, WORLD_SWAP_WAITING_CODE, WaitKind, alarm_params, body_reach, wait_rings,
};
use crate::drive_shadow::whole_link;
use crate::snapshot::{CIRCUIT_BREAKER, NOT_LOCALIZED, SILENT, UNCOMMANDED};
use probe_fleet_interface::handover::{
    EMERGENCY_STOP, FAULT, NO_HANDOVER, NOT_AUTOMATIC, alarm_refusal,
};

/// How far apart (m) the bodies of two robots may stand, at most, for one to
/// be taken to stand in the other's protective field when that one stops on
/// it: the reach of the protective field at creep speed. The fleet does not
/// know the fields a robot draws, and on a curve they do not point the way to
/// its next node, so the robot nearest it counts, wherever it stands.
const FIELD_NEAR_M: f64 = 1.0;

/// Metres a robot's position must change to count as progress: past the jitter
/// of a robot's localization standing still.
const STALL_MOVE_M: f64 = 0.02;

/// Radians a robot's heading must change to count as progress, two degrees:
/// turning on the spot is driving too.
const STALL_TURN_RAD: f64 = 2.0 * std::f64::consts::PI / 180.0;

/// Metres a blocked robot must get from where it stopped to be blocked no
/// longer: more than one that creeps on and stops again makes each time.
pub(super) const STALL_CLEAR_M: f64 = 0.5;

/// How often a robot must be sent off the way of its work, coming no nearer its end for the danger
/// limit, to be taken to go to and fro for good. One sent off less often may as well drive a long
/// way round, or stand in a queue, before it is as near as it was.
const SENT_OFF_FOR_GOOD: u32 = 4;

/// The alarm of a robot stopped by its software protective field, which drives
/// on by itself once the field is clear.
pub(super) const SW_PROTECTIVE_FIELD_CODE: &str = "SAFETY_FIELD_SW_PROTECTIVE";

impl FleetCore {
    /// Raises [`STOP_WAITING_CODE`] while a stop has waited past
    /// [`LONG_WAIT_AFTER_MS`] on what still runs, and
    /// [`WORLD_SWAP_WAITING_CODE`] while a reserved world has, each with how
    /// many missions, charging robots and robots being moved it waits on, and
    /// for a stop that waits for held missions (see [`HeldOnStop::Wait`]) how
    /// many of those, which end only once a person settles them; clears each
    /// once its wait ends.
    pub fn judge_long_waits(&mut self) {
        let now = self.clock.sim_time_ms();
        let blockers = self.swap_blockers();
        let stop_waits = self.stopping && !self.stop_drained();
        let swap_waits = self.world_reserved() && !blockers.is_empty();
        // Held missions hold a stop only where the site has it wait for them,
        // and never a reserved world.
        let held = if self.stop_waits_on_held {
            self.held.len()
        } else {
            0
        };
        let (stop_since, swap_since) = &mut self.waits_since_ms;
        let since = |waits: bool, slot: &mut Option<u64>| {
            if waits {
                Some(*slot.get_or_insert(now))
            } else {
                *slot = None;
                None
            }
        };
        let waits = [
            (
                STOP_WAITING_CODE,
                "the stop",
                since(stop_waits, stop_since),
                held,
            ),
            (
                WORLD_SWAP_WAITING_CODE,
                "the reserved world",
                since(swap_waits, swap_since),
                0,
            ),
        ];
        for (code, what, since, held) in waits {
            let alarm = since
                .filter(|since| now.saturating_sub(*since) >= LONG_WAIT_AFTER_MS)
                .map(|since| {
                    let minutes = now.saturating_sub(since) / 60_000;
                    let (missions, charging, moving) = (
                        blockers.missions.len(),
                        blockers.charging.len(),
                        blockers.parking.len(),
                    );
                    let message = if held == 0 {
                        format!(
                            "{what} has waited {minutes} min on {missions} mission(s) under way, \
                             {charging} robot(s) charging and {moving} robot(s) being moved; it \
                             goes on once they end"
                        )
                    } else {
                        format!(
                            "{what} has waited {minutes} min on {missions} mission(s) under way, \
                             {charging} robot(s) charging, {moving} robot(s) being moved and \
                             {held} held mission(s); it goes on once they end, a held one once \
                             a person settles it"
                        )
                    };
                    Alarm::new(code, AlarmGrade::Caution, message, "fleet", since).with_params(
                        alarm_params([
                            ("minutes", minutes.to_string()),
                            ("missions", missions.to_string()),
                            ("charging", charging.to_string()),
                            ("moving", moving.to_string()),
                            ("held", held.to_string()),
                        ]),
                    )
                });
            self.stand_alarm(code, "fleet", alarm);
        }
    }

    /// Finds the rings among this tick's waits, for the stall alarm and the
    /// robots sent round to read: a robot held for a zone waits for the robots
    /// standing in it and those let in, one held short of a node or lane for
    /// that one's holders. Each ring that forms or ends is logged, so a run can
    /// count rings and how long each stood. See ADR-103.
    ///
    /// A robot stood on its protective field past [`FIELD_STOP_PUSH_AFTER_MS`]
    /// waits for the robot nearest it, within [`FIELD_NEAR_M`], when traffic
    /// holds that one waiting for it: the field holds the one as traffic holds
    /// the other, and neither would move. Traffic leaves room enough for both
    /// as a rule (see [`NodeHolds`]); where a layout or a robot's way does
    /// not, the ring is found, named by the stall alarm, and the robot traffic
    /// holds gives way (see [`Self::give_way`]). See ADR-105.
    ///
    /// Policy TP-10.
    pub(super) fn find_wait_rings(&mut self, inputs: &[RobotInput]) {
        let mut waits: BTreeMap<Uuid, Vec<Uuid>> = BTreeMap::new();
        for (robot, zones) in &self.traffic_waits {
            waits.entry(*robot).or_default().extend(
                zones
                    .iter()
                    .flat_map(|w| w.standing.iter().chain(&w.granted)),
            );
        }
        for (robot, wait) in &self.node_waits {
            waits.entry(*robot).or_default().extend(&wait.holders);
        }
        let now = self.clock.sim_time_ms();
        self.field_waits.clear();
        for (stopped, since) in &self.field_stopped_since {
            let Some((input, at)) = inputs
                .iter()
                .find(|i| i.robot_id == *stopped)
                .filter(|_| now.saturating_sub(*since) >= FIELD_STOP_PUSH_AFTER_MS)
                .and_then(|i| Some((i, i.place_now()?)))
            else {
                continue;
            };
            let nearest = inputs
                .iter()
                .filter(|other| other.robot_id != *stopped)
                .filter_map(|other| {
                    let (x, y) = other.place()?;
                    let away = (x - at.0).hypot(y - at.1);
                    Some((away - body_reach(input) - body_reach(other), other.robot_id))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((gap, near)) = nearest else {
                continue;
            };
            if gap <= FIELD_NEAR_M && waits.get(&near).is_some_and(|w| w.contains(stopped)) {
                self.field_waits.insert(*stopped, near);
                waits.entry(*stopped).or_default().push(near);
            }
        }
        let rings = wait_rings::rings(&waits);
        let before: BTreeSet<&Vec<Uuid>> = self.traffic_rings.values().collect();
        let now: BTreeSet<&Vec<Uuid>> = rings.iter().collect();
        for ring in now.difference(&before) {
            tracing::warn!(robots = ?ring, "robots wait for each other in a ring");
        }
        for ring in before.difference(&now) {
            tracing::info!(robots = ?ring, "a ring of waiting robots ended");
        }
        self.traffic_rings = rings
            .iter()
            .flat_map(|ring| ring.iter().map(|robot| (*robot, ring.clone())))
            .collect();
    }

    /// The robots of this tick's rings that are rings no robot can give way
    /// in (see [`Self::give_way`]).
    fn in_rings_with_no_way_aside(&self) -> HashSet<Uuid> {
        self.traffic_rings
            .iter()
            .filter(|(_, ring)| self.rings_with_no_way_aside.contains(*ring))
            .map(|(robot, _)| *robot)
            .collect()
    }

    /// Whether `a` and `b` are in one ring of this tick's waits: each waits,
    /// through any robots between, for the other.
    pub(super) fn same_ring(&self, a: Uuid, b: Uuid) -> bool {
        self.traffic_rings
            .get(&a)
            .is_some_and(|ring| ring.contains(&b))
    }

    /// Whether work `robot` let go of for a person waits for it (see
    /// [`Self::kept_for_robot`]), or work it has the payload of, or may have.
    fn work_waits_for(&self, robot: Uuid) -> bool {
        let mut kept = self.kept_for_robot.iter();
        kept.any(|mission| self.mission_robot.get(mission) == Some(&robot))
            || self.waits_with_payload(robot)
    }

    /// Whether `robot` has the payload of work, or may have, of which nothing is out with it:
    /// it finished a leg, and the next waits for it, or the work begins by putting down what is
    /// aboard and nothing of it went out yet. Held, that waits for a person.
    ///
    /// Read off what the last tick left of such work
    /// ([`Self::note_what_may_be_held`]) and not judged again: every robot is asked for here on
    /// every tick.
    fn waits_with_payload(&self, robot: Uuid) -> bool {
        self.may_be_held_since.keys().any(|id| {
            self.mission_robot.get(id) == Some(&robot)
                && !self.held.contains_key(id)
                && !self.withdrawn.contains_key(id)
                && self.missions.of_id(*id).is_some_and(|mission| {
                    let mut tasks = mission.dag().tasks().iter();
                    !tasks.any(Self::is_out)
                })
        })
    }

    /// Whether the fleet has `input`'s robot drive, or holds it back from that: a way it holds
    /// for it, work or a move of the fleet's own alike.
    fn has_a_way(&self, input: &RobotInput) -> bool {
        self.routes.contains_key(&input.robot_id)
            || self.drives_unheld_release(input) && self.on_live_work(input)
            || self.waits_to_set_off(input.robot_id)
    }

    /// Whether `input`'s robot, at nothing the fleet gave it, takes no work while the next leg
    /// of what it has the payload of waits for it, for as long as that lasts: people have it,
    /// the site switched it off, or it says that it is not ready. One on a move of the fleet's
    /// own takes none either, and is no such robot: blocked on that, it is blocked as any.
    fn keeps_work_waiting(&self, input: &RobotInput) -> bool {
        (!input.available || !self.overrides.robot_available(input.robot_id))
            && !self.has_a_way(input)
            && self.waits_with_payload(input.robot_id)
    }

    /// Whether `robot`, which stalls, drives restored work the fleet kept no route for.
    fn has_no_route_kept(&self, robot: Uuid) -> bool {
        !self.routes.contains_key(&robot) && !self.work_waits_for(robot)
    }

    /// Whether `input`'s robot says it is at the charge of its charge cycle.
    fn at_its_charge(&self, input: &RobotInput) -> bool {
        self.charge_assignments
            .get(&input.robot_id)
            .is_some_and(|cycle| input.reported_executing == Some(cycle.charge_task))
    }

    /// Raise [`DRIVE_STALLED_CODE`] on each robot that holds a move and has made
    /// no progress for the limit, and lower it once the robot moves again or
    /// stops being watched. See ADR-085.
    ///
    /// It rises to `Danger` once the robot has stayed blocked for the danger
    /// limit: from where it stopped it has not got [`STALL_CLEAR_M`], however
    /// often it crept on or turned, so the alarm then stands until it has, or
    /// the robot stops being watched, or its task changes. One people have taken
    /// over does not rise, and is not blocked for as long as they have it: they are
    /// at it already. See ADR-079.
    ///
    /// Watched = the fleet holds a route for the robot, or a move it holds back
    /// while the robot's first leg is held, or the drive shadow holds it on the way of work
    /// taken away from it (see [`Self::waits_to_set_off`]), or a person has the robot while
    /// work it let go of for that waits for it, or it takes no work while the next leg of what
    /// it has the payload of does: that people have a robot is no alarm, and that a payload
    /// goes nowhere for it is one. Left out while the robot works at a place
    /// on automatic (it stands there by design, and its own step limits watch the
    /// handshake; people having taken it over, those stand still, and it waits with its
    /// work in hand), charges (it has no way to drive, and the charge's
    /// own watch tells one that does not rise), is faulted or raises an alarm that refuses work
    /// (that alarm already names the stop), reports its software protective field, whatever
    /// grade it gives that (a ring no robot can give way in apart), or is silent (the comms
    /// alarm does). Progress = its position moves by more than [`STALL_MOVE_M`] or its
    /// heading by more than [`STALL_TURN_RAD`].
    ///
    /// A wait traffic holds the robot in counts: nothing ends it but another
    /// robot leaving, so the alarm names the zones it waits for and the robots
    /// standing in them, for the operator to clear, and says of those that take no word
    /// to move why (see [`Self::say_who_is_stuck`]). A robot traffic lets go
    /// this tick (`let_go`) starts its watch over: it stands a moment longer
    /// before it sets off, with no hold left to name, and a wait that ended
    /// just short of the limit would raise the alarm with no reason. That does
    /// not end the time it has been blocked, for it has not moved.
    ///
    /// A robot of a ring no robot can give way in (see [`Self::give_way`])
    /// stalls at once: nothing the fleet does moves it, and the limit would
    /// only keep the stop silent.
    ///
    /// One the fleet sends aside or round off the way of its work again and again stalls too,
    /// however much it moves, once that work has come no nearer for the danger limit (see
    /// [`Self::comes_no_nearer`]).
    pub(super) fn watch_drive_stalls(&mut self, inputs: &[RobotInput], let_go: &[Uuid]) {
        let now_ms = self.clock.sim_time_ms();
        let names: HashMap<Uuid, String> = inputs
            .iter()
            .map(|i| {
                let name = i
                    .serial_number
                    .clone()
                    .unwrap_or_else(|| i.robot_id.to_string());
                (i.robot_id, name)
            })
            .collect();
        let mut stalled = Vec::new();
        let mut lower = Vec::new();
        let no_way_aside = self.in_rings_with_no_way_aside();
        for input in inputs {
            let robot = input.robot_id;
            let stands = self.judge_drive(input, let_go, no_way_aside.contains(&robot));
            let no_nearer = self.comes_no_nearer(input);
            if stands.is_some() || no_nearer {
                stalled.push((robot, stands, no_nearer));
            } else {
                lower.push(robot);
            }
        }
        let gone: Vec<Uuid> = self
            .drive_watch
            .keys()
            .chain(self.sent_off.keys())
            .filter(|robot| !names.contains_key(robot))
            .copied()
            .collect();
        for robot in gone {
            self.drive_watch.remove(&robot);
            self.sent_off.remove(&robot);
            lower.push(robot);
        }

        let code = AlarmCode::new(DRIVE_STALLED_CODE);
        for robot in lower {
            if let Some(t) = self.alarms.clear(&code, &robot.to_string(), now_ms) {
                self.emit_alarm_transition(t);
            }
        }
        for (robot, stands, no_nearer) in stalled {
            // Where it stands now says more than that it came no nearer.
            let mut alarm = match stands {
                Some(_) => self.drive_stall_alarm(robot, &names, now_ms),
                None => self.no_nearer_alarm(robot, now_ms),
            };
            alarm.grade = match stands {
                Some(grade) if !no_nearer => grade,
                _ => AlarmGrade::Danger,
            };
            if stands.is_some() && !self.traffic_rings.contains_key(&robot) {
                let mut holders = self.holders_of_wait(robot);
                if holders.is_empty() {
                    let zones = self.traffic_waits.get(&robot).into_iter().flatten();
                    holders.extend(zones.flat_map(|wait| wait.granted.iter().copied()));
                }
                self.say_who_is_stuck(&mut alarm, &holders, inputs);
            }
            if let Some(t) = self.alarms.raise(alarm) {
                self.emit_alarm_transition(t);
            }
        }
    }

    /// Whether `input`'s robot is one [`Self::watch_drive_stalls`] counts the
    /// progress of. `no_way_aside` = it is in a ring no robot can give way in.
    fn drive_watched(&self, input: &RobotInput, no_way_aside: bool) -> bool {
        let taken_over = !input.automatic && !input.mode_unsaid;
        (self.has_a_way(input)
            || taken_over && self.work_waits_for(input.robot_id)
            || self.keeps_work_waiting(input))
            && self.left_to_drive(input, no_way_aside)
    }

    /// Whether nothing but its way keeps `input`'s robot where it is: no work at a place, no
    /// charge and no stop of its own that another alarm names. `no_way_aside` as for
    /// [`Self::drive_watched`].
    fn left_to_drive(&self, input: &RobotInput, no_way_aside: bool) -> bool {
        let taken_over = !input.automatic && !input.mode_unsaid;
        // Its own alarm names a stop on the software protective field, but
        // nothing the fleet does ends a ring that the stop is part of.
        let in_field = input
            .reported_alarms
            .iter()
            .any(|alarm| alarm.code == SW_PROTECTIVE_FIELD_CODE);
        (input.run_state != RobotRunState::Working || taken_over)
            && !self.at_its_charge(input)
            && !input.silent
            && input.reported_fault == RobotFaultState::None
            && !input
                .reported_alarms
                .iter()
                .any(|a| a.code != SW_PROTECTIVE_FIELD_CODE && a.refuses_work())
            && (!in_field || no_way_aside)
    }

    /// Keeps how near `input`'s robot has come to the end of its way for `task`, work of an
    /// order the fleet calls off now to send the robot aside or round for `holders`. Called off
    /// again before it has come nearer, the work keeps the time it has come no nearer for; that
    /// runs from the first time it is called off, or since the robot stopped before. So it
    /// does where `task` is the robot's move aside: it gives way with that work, and is no nearer
    /// to taking it up.
    pub(super) fn keep_way_made(&mut self, input: &RobotInput, task: Uuid, holders: &str) {
        let robot = input.robot_id;
        let moves = self.wait_moves.get(&robot);
        let work = match self.giving_way.get(&robot) {
            Some(work) if moves.is_some_and(|aside| aside.task == task) => *work,
            _ => task,
        };
        let to = self.goes_to(work);
        let now = self.clock.sim_time_ms();
        let stopped = self.drive_watch.get(&robot);
        let stood_ms = stopped.map_or(0, |watch| now.saturating_sub(watch.since_ms));
        if let Some(kept) = self.sent_off.get_mut(&robot)
            && kept.task == work
            && kept.to == to
        {
            if kept.times == 0 {
                (kept.no_nearer_ms, kept.counted_to) = (stood_ms, now);
            }
            kept.times += 1;
            holders.clone_into(&mut kept.holders);
            return;
        }
        if self.driving_task(task).is_none() {
            return;
        }
        let Some(left_m) = self.way_left_m(input) else {
            return;
        };
        let kept = SentOff {
            task,
            to,
            left_m,
            no_nearer_ms: stood_ms,
            counted_to: now,
            times: 1,
            holders: holders.to_owned(),
        };
        self.sent_off.insert(robot, kept);
    }

    /// Takes back that `robot` was sent off the way of its work: the cancel did not reach it.
    pub(super) fn was_not_sent_off(&mut self, robot: Uuid) {
        if let Some(kept) = self.sent_off.get_mut(&robot) {
            kept.times = kept.times.saturating_sub(1);
        }
    }

    /// Where the work `task` goes.
    fn goes_to(&self, task: Uuid) -> Option<String> {
        self.find_task(task)?.target().map(str::to_owned)
    }

    /// Whether `input`'s robot, sent aside or round off the way of its work
    /// [`SENT_OFF_FOR_GOOD`] times, has come no nearer the end of that way for the danger limit,
    /// by more than [`STALL_CLEAR_M`]. The time runs on while it drives aside, on every way it
    /// is sent again and while its protective field stops it for a robot it meets. While it
    /// stands for another reason of its own (see [`Self::left_to_drive`]) the time stands too,
    /// and neither it nor the times start over: a moment's silence brings the work no nearer.
    /// A robot is no longer watched so once that work has ended, is held, goes elsewhere, or is
    /// another robot's, nor while people have the robot: they may leave it farther off, with that
    /// way to drive again. How near it came stays known through all else, or one that comes near
    /// and is driven off by turns would be taken to get on each time.
    fn comes_no_nearer(&mut self, input: &RobotInput) -> bool {
        let robot = input.robot_id;
        let Some(kept) = self.sent_off.get(&robot) else {
            return false;
        };
        let task = kept.task;
        let mission = self.mission_of_task(task);
        let its_own = mission.and_then(|mission| self.mission_robot.get(&mission)) == Some(&robot);
        let goes_on =
            |work: &Task| !work.state().is_terminal() && work.target() == kept.to.as_deref();
        let held = mission.is_some_and(|mission| self.held.contains_key(&mission));
        let taken_over = !input.automatic && !input.mode_unsaid;
        if !its_own || held || taken_over || !self.find_task(task).is_some_and(goes_on) {
            self.sent_off.remove(&robot);
            return false;
        }
        let now = self.clock.sim_time_ms();
        let on_it = |head: &RouteHead| head.task == task;
        let left_m = self
            .route_heads
            .get(&robot)
            .is_some_and(on_it)
            .then(|| self.way_left_m(input))
            .flatten();
        let drives = self.left_to_drive(input, true);
        let limit_ms = self.drive_stall_danger_after_ms;
        let Some(kept) = self.sent_off.get_mut(&robot) else {
            return false;
        };
        if drives {
            kept.no_nearer_ms += now.saturating_sub(kept.counted_to);
        }
        kept.counted_to = now;
        let nearer = left_m.filter(|left| *left < kept.left_m - STALL_CLEAR_M);
        if let Some(left_m) = nearer {
            kept.left_m = left_m;
            kept.no_nearer_ms = 0;
            kept.times = 0;
        }
        kept.times >= SENT_OFF_FOR_GOOD && kept.no_nearer_ms >= limit_ms
    }

    /// How far (m) `input`'s robot has still to drive on its route, from where it stands to the
    /// node it says it drives to next and on; over the whole route where it does not say.
    /// `None` for one with no route.
    fn way_left_m(&self, input: &RobotInput) -> Option<f64> {
        let route = self.routes.get(&input.robot_id)?;
        let world = self.world.as_ref()?;
        let next = self.said_next(input).unwrap_or(0);
        let at = route.get(next).and_then(|id| world.drawn().get_node(id));
        let onto = input.place().zip(at).map_or(0.0, |((x, y), node)| {
            (x - node.position.x).hypot(y - node.position.y)
        });
        let links = (next + 1..route.len()).filter_map(|i| whole_link(world.drawn(), route, i));
        Some(onto + links.map(|link| link.to_m).sum::<f64>())
    }

    /// The [`DRIVE_STALLED_CODE`] alarm for `robot`, which moves and whose work comes no nearer
    /// (see [`Self::comes_no_nearer`]).
    fn no_nearer_alarm(&self, robot: Uuid, now_ms: u64) -> Alarm {
        let mut params = alarm_params([
            (
                "limit_s",
                (self.drive_stall_danger_after_ms / 1000).to_string(),
            ),
            ("variant", "no_nearer".to_owned()),
        ]);
        if let Some(kept) = self.sent_off.get(&robot) {
            params.insert("holders".to_owned(), kept.holders.clone());
        }
        Alarm::new(
            DRIVE_STALLED_CODE,
            AlarmGrade::Danger,
            "the robot is sent aside or round again and again, and its work has come no nearer past the danger limit: robots that meet keep each other from their ways, however they move — move one of them or cancel its work",
            robot.to_string(),
            now_ms,
        )
        .with_params(self.with_stall_values(robot, params))
        .with_recovery(AlarmRecovery::Auto)
        .with_origin(AlarmOrigin::Control)
    }

    /// Counts this tick into `input`'s robot's watch, and gives the grade its
    /// stall alarm stands at, `None` where it does not stand.
    fn judge_drive(
        &mut self,
        input: &RobotInput,
        let_go: &[Uuid],
        no_way_aside: bool,
    ) -> Option<AlarmGrade> {
        let robot = input.robot_id;
        if !self.drive_watched(input, no_way_aside) {
            self.drive_watch.remove(&robot);
            return None;
        }
        // Nor is one blocked on a way that has none and takes no work.
        let taken_over = !input.automatic && !input.mode_unsaid || self.keeps_work_waiting(input);
        let now_ms = self.clock.sim_time_ms();
        let here = DriveWatch {
            task: self
                .route_heads
                .get(&robot)
                .map(|head| head.task)
                .or(input.reported_executing),
            at: input.place(),
            theta: input.theta,
            since_ms: now_ms,
            blocked: None,
        };
        let watch = self.drive_watch.entry(robot).or_insert(here);
        let turn = input.theta - watch.theta;
        let turned = turn.sin().atan2(turn.cos()).abs();
        let moved = match (here.at, watch.at) {
            (Some(at), Some(was)) => (at.0 - was.0).hypot(at.1 - was.1) > STALL_MOVE_M,
            (at, was) => at != was,
        };
        let new_task = watch.task != here.task;
        let mut blocked = watch
            .blocked
            .filter(|b| !new_task && !taken_over && !b.left_by(here.at));
        if let Some(blocked) = &mut blocked {
            blocked.at = blocked.at.or(here.at);
        }
        // Position alone: one turning on the spot gets nowhere.
        if new_task || taken_over || !moved {
            let stopped = if new_task || taken_over {
                &here
            } else {
                &*watch
            };
            blocked.get_or_insert(Blocked {
                at: stopped.at,
                since_ms: stopped.since_ms,
            });
        }
        let start_over = new_task || let_go.contains(&robot) || moved || turned > STALL_TURN_RAD;
        if start_over {
            *watch = here;
        }
        watch.blocked = blocked;
        let stood_ms = now_ms.saturating_sub(watch.since_ms);
        let blocked_long = blocked
            .is_some_and(|b| now_ms.saturating_sub(b.since_ms) >= self.drive_stall_danger_after_ms);
        if blocked_long {
            Some(AlarmGrade::Danger)
        } else if !start_over && (stood_ms >= self.drive_stall_timeout_ms || no_way_aside) {
            Some(AlarmGrade::Warning)
        } else {
            None
        }
    }

    /// Why `input`'s robot does not take the fleet's word to move, and so stands in others'
    /// way until a person sees to it; `None` for one that would. In the words
    /// [`NotReady::code`](crate::snapshot::NotReady::code) gives for work it takes none of.
    pub(super) fn why_stuck(&self, input: &RobotInput) -> Option<String> {
        let refusing = || input.reported_alarms.iter().find(|a| a.refuses_work());
        let why = if input.silent || !input.heard {
            SILENT
        } else if input.tripped {
            CIRCUIT_BREAKER
        } else if self.is_stray(input.robot_id) {
            UNCOMMANDED
        } else if input.handover.awaits_announce() {
            NO_HANDOVER
        } else if !input.automatic && !input.mode_unsaid {
            NOT_AUTOMATIC
        } else if input.reported_fault == RobotFaultState::EmergencyStop {
            EMERGENCY_STOP
        } else if !input.reported_fault.is_clear() {
            FAULT
        } else if let Some(alarm) = refusing() {
            return Some(alarm_refusal(&alarm.code));
        } else if !input.localized {
            NOT_LOCALIZED
        } else {
            return None;
        };
        Some(why.to_owned())
    }

    /// Adds to `alarm`, of a robot or an order that waits for `holders`, which of them are
    /// stuck where they stand, as `stuck`, each with why: nothing the fleet does moves those.
    pub(super) fn say_who_is_stuck(
        &self,
        alarm: &mut Alarm,
        holders: &[Uuid],
        inputs: &[RobotInput],
    ) {
        let held = inputs.iter().filter(|i| holders.contains(&i.robot_id));
        let mut stuck: Vec<String> = held
            .filter_map(|input| {
                let why = self.why_stuck(input)?;
                let id = || input.robot_id.to_string();
                let name = input.serial_number.clone().unwrap_or_else(id);
                Some(format!("{name} ({why})"))
            })
            .collect();
        if stuck.is_empty() {
            return;
        }
        stuck.sort_unstable();
        let stuck = stuck.join(", ");
        alarm.message = format!(
            "{}; {stuck} cannot be told to move — see to what keeps it, move it by hand, or take it off the roster if it is gone",
            alarm.message
        );
        alarm.params.insert("stuck".to_owned(), stuck);
    }

    /// The [`DRIVE_STALLED_CODE`] alarm for `robot`, naming what traffic holds
    /// it for when it does: the zones it waits for and the robots, by `names`,
    /// standing in them, or, when none stands there, the robots let into them;
    /// else the node its release is held short of and the robots holding it.
    /// Either way the holders are named, so the waits can be followed from one
    /// alarm to the next round a deadlock. A robot in a ring of waits says so
    /// instead (see [`Self::ring_stall_text`]).
    fn drive_stall_alarm(&self, robot: Uuid, names: &HashMap<Uuid, String>, now_ms: u64) -> Alarm {
        let limit_s = (self.drive_stall_timeout_ms / 1000).to_string();
        let name = |id: &Uuid| names.get(id).cloned().unwrap_or_else(|| id.to_string());
        let (message, params) = match (
            self.traffic_rings.get(&robot),
            self.traffic_waits.get(&robot),
            self.node_waits.get(&robot),
        ) {
            (Some(ring), ..) => self.ring_stall_text(ring, limit_s, &name),
            (None, None, Some(wait)) => {
                let (message, variant) = match &wait.kind {
                    WaitKind::Lane => (
                        "the robot holds a move but has not moved past the drive-stall limit: traffic holds it short of a two-way lane another robot drives the other way — check that robot",
                        "traffic_lane",
                    ),
                    WaitKind::Node => (
                        "the robot holds a move but has not moved past the drive-stall limit: traffic holds it short of a node another robot stands at or was let drive to — move that robot or the work that keeps it there",
                        "traffic_node",
                    ),
                    WaitKind::Shadow(_) => (
                        "the robot holds a move but has not moved past the drive-stall limit: traffic holds it short of a link alongside or across which it would pass too close to another robot standing by it or let drive by it — check that robot",
                        "traffic_shadow",
                    ),
                };
                let mut params = alarm_params([
                    ("limit_s", limit_s),
                    ("variant", variant.to_owned()),
                    ("nodes", wait.node.clone()),
                    (
                        "holders",
                        wait.holders.iter().map(name).collect::<Vec<_>>().join(", "),
                    ),
                ]);
                if let WaitKind::Shadow((from, to)) = &wait.kind {
                    params.insert("link".to_owned(), format!("{from} → {to}"));
                }
                (message, params)
            }
            (None, Some(waits), _) => {
                let zones: Vec<&str> = waits.iter().map(|w| w.zone.as_str()).collect();
                let standing: Vec<&Uuid> = waits.iter().flat_map(|w| &w.standing).collect();
                let reserved = standing.is_empty();
                let mut holders: Vec<String> = if reserved {
                    waits
                        .iter()
                        .flat_map(|w| w.granted.iter().map(name))
                        .collect()
                } else {
                    standing.into_iter().map(name).collect()
                };
                holders.dedup();
                // No robot stands there: one granted entry has yet to cross.
                let (variant, message) = if reserved {
                    (
                        "traffic_reserved",
                        "the robot holds a move but has not moved past the drive-stall limit: traffic holds it for zones another robot was let into and has not entered — check that robot",
                    )
                } else {
                    (
                        "traffic",
                        "the robot holds a move but has not moved past the drive-stall limit: traffic holds it for zones others stand in — move those robots or the work that keeps them there",
                    )
                };
                (
                    message,
                    alarm_params([
                        ("limit_s", limit_s),
                        ("variant", variant.to_owned()),
                        ("zones", zones.join(", ")),
                        ("holders", holders.join(", ")),
                    ]),
                )
            }
            (None, None, None) if self.has_no_route_kept(robot) => (
                "the robot drives work taken back after a fleet restart with no route kept for it and has not let it go past the drive-stall limit: it is held where it is and its drive is called off once it stands where it can set off — check the robot",
                alarm_params([("limit_s", limit_s), ("variant", "restored".to_owned())]),
            ),
            (None, None, None) => (
                "the robot holds a move but has not moved past the drive-stall limit — check what stops it on site and in its alarms",
                alarm_params([("limit_s", limit_s)]),
            ),
        };
        let (message, params) = if self.held_by_unmovable(robot) {
            let mut params = params;
            params.insert("variant".to_owned(), "traffic_no_wait_node".to_owned());
            (
                "the robot holds a move but has not moved past the drive-stall limit: idle robots stand in its way with no free wait node to be moved aside to, and it has no way round them — it goes once one of them takes work or a wait node frees; if none does, move them or free a wait node they may use",
                params,
            )
        } else {
            (message, params)
        };
        Alarm::new(
            DRIVE_STALLED_CODE,
            AlarmGrade::Warning,
            message,
            robot.to_string(),
            now_ms,
        )
        .with_params(self.with_stall_values(robot, params))
        .with_recovery(AlarmRecovery::Auto)
        .with_origin(AlarmOrigin::Control)
    }

    /// Whether traffic holds `robot`, outside a ring, only for idle robots that
    /// stand at the node or in the zones it waits for and found no wait node to
    /// be moved aside to (see [`Self::push_idle_blockers`]). The robot is sent
    /// round them where it can (see [`Self::reroute_blocked`]), and drives
    /// through them are held before they set off (see
    /// [`Self::plan_route_round_idle`]); one with no way round waits until one
    /// of them takes work or a wait node frees. The stall alarm says so, and
    /// names them for a person where neither comes. See ADR-104.
    pub(super) fn held_by_unmovable(&self, robot: Uuid) -> bool {
        let unmovable = |holders: &[Uuid]| {
            !holders.is_empty() && holders.iter().all(|h| self.unpushed.contains(h))
        };
        if self.traffic_rings.contains_key(&robot) {
            return false;
        }
        match (self.traffic_waits.get(&robot), self.node_waits.get(&robot)) {
            (Some(waits), _) => {
                let standing: Vec<Uuid> = waits.iter().flat_map(|w| w.standing.clone()).collect();
                unmovable(&standing)
            }
            (None, Some(wait)) => !wait.kind.lane() && unmovable(&wait.holders),
            (None, None) => false,
        }
    }

    /// The stall alarm's message and params for a robot in `ring`, a ring of
    /// waits: the ring's robots by name, and what each waits for by kind
    /// (`node`, `lane`, `shadow`, `zone`, or `reserved` = a zone a robot was let into and
    /// has not entered), name and holders. None of them moves first, so the
    /// operator moves one or cancels its work. A ring no robot can give way
    /// in says so (`give_way` = `none`): its alarm stands before the limit.
    fn ring_stall_text(
        &self,
        ring: &[Uuid],
        limit_s: String,
        name: &impl Fn(&Uuid) -> String,
    ) -> (&'static str, BTreeMap<String, String>) {
        let joined = |ids: Vec<&Uuid>| ids.into_iter().map(name).collect::<Vec<_>>().join(" and ");
        let mut robots: Vec<String> = ring.iter().map(name).collect();
        robots.sort_unstable();
        let mut waits = Vec::new();
        for robot in ring {
            if let Some(wait) = self.node_waits.get(robot) {
                let kind = match wait.kind {
                    WaitKind::Node => "node",
                    WaitKind::Lane => "lane",
                    WaitKind::Shadow(_) => "shadow",
                };
                let holders = joined(wait.holders.iter().collect());
                waits.push(format!("{} {kind} {} by {holders}", name(robot), wait.node));
            }
            for wait in self.traffic_waits.get(robot).into_iter().flatten() {
                let kind = if wait.standing.is_empty() {
                    "reserved"
                } else {
                    "zone"
                };
                let holders = joined(wait.standing.iter().chain(&wait.granted).collect());
                waits.push(format!("{} {kind} {} by {holders}", name(robot), wait.zone));
            }
        }
        waits.sort_unstable();
        let mut params = alarm_params([
            ("limit_s", limit_s),
            ("variant", "traffic_ring".to_owned()),
            ("ring", robots.join(", ")),
            ("waits", waits.join("; ")),
        ]);
        let message = if self.rings_with_no_way_aside.contains(ring) {
            params.insert("give_way".to_owned(), "none".to_owned());
            "the robot holds a move but waits in a ring of robots each waiting for the next, and none of them can give way off the others' ways, so none moves first — move one of them or cancel its work"
        } else {
            "the robot holds a move but has not moved past the drive-stall limit: it waits in a ring of robots each waiting for the next, so none moves first — move one of them or cancel its work"
        };
        (message, params)
    }
}

/// `seconds` of driving as whole milliseconds.
pub(super) fn drive_ms(seconds: f64) -> u64 {
    // A route takes a finite, non-negative number of seconds, far below what
    // a u64 of milliseconds holds.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let ms = (seconds.max(0.0) * 1000.0).round() as u64;
    ms
}

#[cfg(test)]
mod tests;
