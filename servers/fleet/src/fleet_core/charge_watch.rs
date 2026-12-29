//! Watching a charge: how fast a robot fills and drains, its trip to the charger,
//! and the alarms when either goes wrong.

use super::{
    Alarm, AlarmCode, AlarmGrade, BTreeMap, CHARGE_FAILED_CODE, CHARGE_HELD_DANGER_SOC,
    CHARGE_HELD_LADEN_CODE, CHARGE_HELD_UNFIT_CODE, CHARGE_NOT_RISING_MS, CHARGE_SOC_JUMP_CODE,
    CHARGE_STOPPED_CODE, CHARGE_TRIP_LATE_CODE, CHARGE_WAITING_AFTER_MS, CHARGE_WAITING_CODE,
    ChargeCommand, ChargeStage, ChargerId, DRAIN_READ_AFTER_MS, DrainReading, EquipmentStep,
    FleetCore, HashMap, HashSet, Interrupt, InterruptIntent, Reach, ReportedAlarm, RobotInput,
    SOC_FELL_CODE, SOC_JUMP, SOC_JUMP_WINDOW_MS, SOC_UNKNOWN_AFTER_MS, SOC_UNKNOWN_CODE, SocJump,
    TRIP_ARRIVE_CLEAR_SOC, TRIP_ARRIVE_FLOOR_SOC, TRIP_CHECK_MS, TRIP_STALL_MS, TripLate, Uuid,
    alarm_params, arrival_soc, clearly_sooner, fell_faster_than_drains, may_be_sent,
};

/// The rise in `SoC` that counts as a charge making progress.
const CHARGE_RISE_MIN: f64 = 0.01;

/// The `SoC` above which a charge is not judged for progress: the top of a
/// charge is slow by nature.
const CHARGE_WATCH_BELOW_SOC: f64 = 0.95;

/// The rate (`SoC` per sim ms) a robot is taken to drain at until its own
/// reads: half the battery an hour, above the 0.4 robots drained at on the
/// 200-robot site. See [`FleetCore::read_drain`].
const DRAIN_RATE_DEFAULT: f64 = 0.5 / 3_600_000.0;

/// The speed (m/s) above which a robot counts as moving for its drain
/// reading: below the slowest an AMR drives, above what localization noise
/// moves a standing one.
const DRAIN_MOVING_MPS: f64 = 0.1;

/// The share of a drain reading a robot may have moved and still count it as
/// standing.
const DRAIN_STAND_SHARE: f64 = 0.1;

/// The least share of a drain reading a robot must have moved for the reading
/// to say what it drains driving. What it drains standing is taken out first,
/// so a window it drove only part of reads the drive alone.
const DRAIN_DRIVE_SHARE: f64 = 0.25;

/// The seconds closer to its charger a robot must get within
/// [`TRIP_STALL_MS`] for its trip to count as moving.
const TRIP_STALL_GAIN_S: f64 = 30.0;

impl FleetCore {
    /// Raises [`CHARGE_HELD_LADEN_CODE`] for each robot left carrying a payload, or
    /// reading one the fleet does not know of with no work under way, whose charge is
    /// down to where it would be sent to charge, and clears it for any other. A
    /// silent robot's stands as it is.
    ///
    /// The grade only rises while the alarm stands: a robot carrying a payload
    /// is not charging, so a reading that climbs back is the sensor's noise, and
    /// a grade that fell back on it would ring again on the next reading.
    pub(super) fn signal_charge_held(&mut self, inputs: &[RobotInput]) {
        let now = self.clock.sim_time_ms();
        for input in inputs.iter().filter(|i| !i.silent) {
            let source = input.robot_id.to_string();
            let low = input.battery.is_finite() && input.battery <= self.low_soc;
            let carries = low
                && (self.remembers_payload(input.robot_id)
                    || input.reported_load == Some(true) && !self.is_at_work(input.robot_id));
            let alarm = carries.then(|| {
                Alarm::new(
                    CHARGE_HELD_LADEN_CODE,
                    self.held_charge_grade(CHARGE_HELD_LADEN_CODE, &source, input.battery),
                    "the robot needs charging and carries a payload, so it is not sent \
                     to a charger — send a drop pinned to it or take the payload off",
                    &source,
                    now,
                )
                .with_params(alarm_params([(
                    "battery",
                    format!("{:.0}", input.battery * 100.0),
                )]))
            });
            self.stand_alarm(CHARGE_HELD_LADEN_CODE, &source, alarm);
        }
    }

    /// Whether a mission of `robot`'s is under way.
    fn is_at_work(&self, robot: Uuid) -> bool {
        self.missions.iter().any(|mission| {
            Self::under_way(mission) && self.mission_robot.get(&mission.id()) == Some(&robot)
        })
    }

    /// The grade of `code` on a robot that needs charging and is not charging:
    /// a `Warning`, a `Danger` at [`CHARGE_HELD_DANGER_SOC`]. It only rises while
    /// the alarm stands, as [`signal_charge_held`](Self::signal_charge_held) says
    /// why.
    ///
    /// Never an `Emergency`: that grade means a stop and a latch a person
    /// releases, and the fleet's alarm stops nothing and clears once the robot
    /// charges. The robot's own state-of-charge alarm stops it when the battery
    /// itself runs out.
    fn held_charge_grade(&self, code: &str, source: &str, battery: f64) -> AlarmGrade {
        let grade = if battery <= CHARGE_HELD_DANGER_SOC {
            AlarmGrade::Danger
        } else {
            AlarmGrade::Warning
        };
        self.alarms
            .get(&AlarmCode::new(code), source)
            .map_or(grade, |a| a.grade.max(grade))
    }

    /// Raises, for each robot, what its last charge ended on or what keeps it
    /// from any charger: [`CHARGE_STOPPED_CODE`], [`CHARGE_FAILED_CODE`],
    /// [`CHARGE_SOC_JUMP_CODE`], [`CHARGE_TRIP_LATE_CODE`],
    /// [`PULLED_OFF_CHARGER_CODE`], [`CHARGE_HELD_UNFIT_CODE`],
    /// [`CHARGE_WAITING_CODE`] and [`SOC_UNKNOWN_CODE`], and clears each once it
    /// no longer holds. A silent robot's stand as they are.
    pub(super) fn signal_charge_trouble(&mut self, inputs: &[RobotInput]) {
        let now = self.clock.sim_time_ms();
        let stands: Vec<(ChargerId, Option<EquipmentStep>, bool)> = self
            .chargers
            .iter()
            .filter_map(|c| {
                let step = self
                    .world
                    .as_ref()
                    .map_or(Ok(None), |w| w.charger_step(c.id().as_str()))
                    .ok()?;
                let open = self.charger_open(c.id(), step.as_ref());
                Some((c.id().clone(), step, open))
            })
            .collect();
        let carrying = self.carrying_robots();
        let on_work = self.robots_on_work(inputs);
        for input in inputs.iter().filter(|i| !i.silent) {
            let robot = input.robot_id;
            let source = robot.to_string();
            // A robot standing on an alarm that refuses work is not sent to charge
            // again once the wait is over: it waits for its own alarm to be cleared,
            // most often by a person on the spot, so the wait is not promised then.
            let held = !input.reported_fault.is_clear()
                || input
                    .reported_alarms
                    .iter()
                    .any(ReportedAlarm::refuses_work);
            let again = if held {
                "it is sent to charge again once the robot's own alarm is cleared, to \
                 another charger first"
            } else {
                "it is sent to charge again after a wait, to another charger first"
            };
            let with_variant = |mut params: BTreeMap<String, String>| {
                if held {
                    params.insert("variant".to_owned(), "held".to_owned());
                }
                params
            };

            let alarm = self.stopped_charges.get(&robot).map(|stopped| {
                Alarm::new(
                    CHARGE_STOPPED_CODE,
                    self.held_charge_grade(CHARGE_STOPPED_CODE, &source, input.battery),
                    format!(
                        "the robot stopped its charge on its own safety policy — check its \
                         battery alarms and the charger; {again}"
                    ),
                    &source,
                    now,
                )
                .with_params(with_variant(alarm_params([
                    ("charger", stopped.charger.to_string()),
                    ("wait_s", (stopped.wait_ms / 1000).to_string()),
                ])))
            });
            self.stand_alarm(CHARGE_STOPPED_CODE, &source, alarm);

            let alarm = self.failed_charges.get(&robot).map(|failed| {
                Alarm::new(
                    CHARGE_FAILED_CODE,
                    self.held_charge_grade(CHARGE_FAILED_CODE, &source, input.battery),
                    format!(
                        "the robot's charge cycle failed — check what it failed on and the \
                         charger; {again}"
                    ),
                    &source,
                    now,
                )
                .with_params(with_variant(alarm_params([
                    ("charger", failed.charger.to_string()),
                    ("reason", failed.reason.clone()),
                    ("wait_s", (failed.wait_ms / 1000).to_string()),
                ])))
            });
            self.stand_alarm(CHARGE_FAILED_CODE, &source, alarm);

            let alarm = self.soc_jumps.get(&robot).map(|jump| {
                Alarm::new(
                    CHARGE_SOC_JUMP_CODE,
                    AlarmGrade::Warning,
                    "the robot's charge rose faster than a charger delivers — its charge \
                     reading cannot be trusted; check its battery management. The charge \
                     goes on",
                    &source,
                    now,
                )
                .with_params(alarm_params([
                    ("charger", jump.charger.to_string()),
                    ("from_pct", format!("{:.0}", jump.from * 100.0)),
                    ("to_pct", format!("{:.0}", jump.to * 100.0)),
                    ("within_s", (jump.within_ms / 1000).to_string()),
                ]))
            });
            self.stand_alarm(CHARGE_SOC_JUMP_CODE, &source, alarm);

            let alarm = self.trip_late_alarm(input, now);
            self.stand_alarm(CHARGE_TRIP_LATE_CODE, &source, alarm);

            let unfit = self.unfit_for_chargers(input, &stands, now);
            let named = unfit.is_some() || held;
            self.stand_alarm(CHARGE_HELD_UNFIT_CODE, &source, unfit);

            let alarm = self.charge_waiting_alarm(input, inputs, named, &carrying, &on_work, now);
            self.stand_alarm(CHARGE_WAITING_CODE, &source, alarm);

            let alarm = self.soc_unknown_alarm(input, now);
            self.stand_alarm(SOC_UNKNOWN_CODE, &source, alarm);
        }
    }

    /// The [`SOC_UNKNOWN_CODE`] alarm for `input`'s robot once it has been heard
    /// without its charge for [`SOC_UNKNOWN_AFTER_MS`]. A site with no charger
    /// sends no robot to charge, so there it is not asked for.
    fn soc_unknown_alarm(&mut self, input: &RobotInput, now: u64) -> Option<Alarm> {
        let robot = input.robot_id;
        if !input.heard {
            return None;
        }
        let count = input.handover.charge_said_count;
        let (said, counted) = self.soc_said_at.entry(robot).or_insert((now, count));
        // The same report read again says nothing new. A session opened anew counts
        // from none again.
        if *counted != count {
            if count > 0 {
                *said = now;
            }
            *counted = count;
        }
        let unsaid_ms = now.saturating_sub(*said);
        if input.battery_said || self.chargers.is_empty() || unsaid_ms < SOC_UNKNOWN_AFTER_MS {
            return None;
        }
        Some(Alarm::new(
            SOC_UNKNOWN_CODE,
            AlarmGrade::Warning,
            "the robot does not say its battery charge, so the fleet gives it no new work: it \
             could run flat on the road — check its battery management and charge it by hand \
             until it reads",
            robot.to_string(),
            now,
        ))
    }

    /// How long (sim ms) before `now` `input`'s robot last said its charge, zero when
    /// a report has said it since [`Self::soc_unknown_alarm`] last looked.
    fn charge_unsaid_ms(&self, input: &RobotInput, now: u64) -> u64 {
        let count = input.handover.charge_said_count;
        match self.soc_said_at.get(&input.robot_id) {
            Some((said, counted)) if count == *counted || count == 0 => now.saturating_sub(*said),
            _ => 0,
        }
    }

    /// The robots bound to a mission, which wait for its work to end rather than
    /// for a charger. One with only its update hold to take, or only work that
    /// waits for its charge, is not among them: low, it waits for a charger.
    fn robots_on_work(&self, inputs: &[RobotInput]) -> HashSet<Uuid> {
        let bound: HashSet<Uuid> = self.mission_robot.values().copied().collect();
        let mut on_work = &bound - &self.waiting_on_charge(inputs);
        for robot in self.robots_awaiting_hold() {
            if !self.has_work_out(robot) {
                on_work.remove(&robot);
            }
        }
        on_work
    }

    /// The [`CHARGE_WAITING_CODE`] alarm for `input`'s robot once it has needed
    /// charging with no charge cycle for [`CHARGE_WAITING_AFTER_MS`], unless
    /// another alarm already says why (`named`, a fault or a refused-work alarm
    /// among them), it carries a payload toward its drop, it is on work
    /// (`on_work`, the robots bound to a mission), or it may be sent on no drive
    /// ([`Self::is_stray`], [`may_be_sent`]), which is no want of a charger.
    ///
    /// A robot on work went below the threshold part-way through it: it takes
    /// no new work and is sent to charge once this work ends, so it waits for
    /// its work, not a charger, and the count starts when the work ends.
    ///
    /// It names, as `holders`, the robots with nothing to do that stand on the
    /// chargers it could charge at: they found nowhere to go, or stay (see
    /// [`Self::send_charged_to_wait`]), and this is the one alarm of it. Or they cannot be
    /// told to move, and it says why (see [`Self::say_who_is_stuck`]).
    fn charge_waiting_alarm(
        &mut self,
        input: &RobotInput,
        inputs: &[RobotInput],
        named: bool,
        carrying: &HashSet<Uuid>,
        on_work: &HashSet<Uuid>,
        now: u64,
    ) -> Option<Alarm> {
        let robot = input.robot_id;
        let waits = input.battery.is_finite()
            && input.battery <= self.low_soc
            && !input.tripped
            && !named
            && !self.charge_assignments.contains_key(&robot)
            && !self.remembers_payload(robot)
            && !carrying.contains(&robot)
            && !on_work.contains(&robot)
            && !self.is_stray(robot)
            && may_be_sent(input)
            && !self.stopped_charges.contains_key(&robot)
            && !self.failed_charges.contains_key(&robot)
            && !self.off_graph.contains(&robot)
            && !self.stranded.contains(&robot);
        if !waits {
            self.charge_waiting_since.remove(&robot);
            return None;
        }
        let since = *self.charge_waiting_since.entry(robot).or_insert(now);
        if now.saturating_sub(since) < CHARGE_WAITING_AFTER_MS {
            return None;
        }
        let source = robot.to_string();
        let mut params = alarm_params([
            ("battery", format!("{:.0}", input.battery * 100.0)),
            ("waiting_s", (now.saturating_sub(since) / 1000).to_string()),
        ]);
        let (variant, message) = if self.chargers.is_empty() {
            (
                "no_charger",
                "the robot needs charging and the fleet has no charger; add a charger to \
                 the site or charge the robot by hand",
            )
        } else if self.stopping {
            (
                "stopped",
                "the robot needs charging and the solution is stopped, so the fleet sends no \
                 robot to charge; start the solution or charge the robot by hand",
            )
        } else if let Some((charger, _)) = self.handed.get(&robot) {
            params.insert("charger".to_owned(), charger.to_string());
            (
                "handed",
                "the robot needs charging and waits for the charger another robot gave up to it",
            )
        } else if self.wait_moves.contains_key(&robot) || self.park_moves.contains_key(&robot) {
            (
                "moving_aside",
                "the robot needs charging and is moving aside or to a wait node; it is called \
                 back to charge once a charger is free",
            )
        } else {
            (
                "no_free_charger",
                "the robot needs charging and every charger it fits is taken; it is sent to \
                 the first one freed",
            )
        };
        params.insert("variant".to_owned(), variant.to_owned());
        let busy = self.busy_robots();
        let idle = |other: &RobotInput| {
            Self::park_candidate(other, &busy)
                || !busy.contains(&other.robot_id) && self.why_stuck(other).is_some()
        };
        let on_chargers: Vec<&RobotInput> = inputs
            .iter()
            .filter(|other| !self.stopping && other.robot_id != robot && idle(other))
            .filter(|other| self.stands_where_charges(other, input))
            .collect();
        let ids: Vec<Uuid> = on_chargers.iter().map(|other| other.robot_id).collect();
        let mut holders: Vec<String> = on_chargers
            .iter()
            .map(|other| {
                let serial = other.serial_number.clone();
                serial.unwrap_or_else(|| other.robot_id.to_string())
            })
            .collect();
        let mut message = message.to_owned();
        if !holders.is_empty() {
            holders.sort_unstable();
            let holders = holders.join(", ");
            message = format!(
                "{message}; {holders} stand on chargers with nothing to do — move them off"
            );
            params.insert("holders".to_owned(), holders);
        }
        let grade = self.held_charge_grade(CHARGE_WAITING_CODE, &source, input.battery);
        let mut alarm =
            Alarm::new(CHARGE_WAITING_CODE, grade, message, &source, now).with_params(params);
        self.say_who_is_stuck(&mut alarm, &ids, inputs);
        Some(alarm)
    }

    /// The [`CHARGE_TRIP_LATE_CODE`] alarm for `input`'s robot while it is on
    /// its way to its charger and its last judgement found it late (see
    /// [`watch_charge_trip`](Self::watch_charge_trip)).
    fn trip_late_alarm(&self, input: &RobotInput, now: u64) -> Option<Alarm> {
        let robot = input.robot_id;
        let source = robot.to_string();
        let cycle = self.charge_assignments.get(&robot)?;
        if !matches!(cycle.stage, ChargeStage::Dispatching | ChargeStage::EnRoute) {
            return None;
        }
        let (why, eta_s, arrive) = cycle.trip.late?;
        let rate = self.trip_drain(robot);
        let grade = self.held_charge_grade(CHARGE_TRIP_LATE_CODE, &source, input.battery);
        Some(
            Alarm::new(
                CHARGE_TRIP_LATE_CODE,
                grade,
                "the robot is late on its way to charge and no free charger is reached sooner \
                 — clear its way to the charger",
                &source,
                now,
            )
            .with_params(alarm_params([
                ("reason", why.as_str().to_owned()),
                ("charger", cycle.charger.to_string()),
                ("eta_s", format!("{eta_s:.0}")),
                ("arrive_pct", format!("{:.0}", arrive * 100.0)),
                ("drain_pct_h", format!("{:.0}", rate * 3_600_000.0 * 100.0)),
                (
                    "stand_pct_h",
                    format!(
                        "{:.0}",
                        self.stand_drains.get(&robot).copied().unwrap_or(rate)
                            * 3_600_000.0
                            * 100.0
                    ),
                ),
            ])),
        )
    }

    /// The [`CHARGE_HELD_UNFIT_CODE`] alarm for `input`'s robot when it needs
    /// charging and no charger of `stands` — each charger, its step and whether
    /// its stand is [open](Self::charger_open) — can take it. Where none
    /// [takes](Self::charger_takes) its model, that is what is said; of those
    /// that do, a robot fitted for a charger yet kept from every one is barred either by the docks or, when
    /// every charger it fits stands where no robot may be sent, by where they
    /// stand; the alarm says which rather than send someone to refit it. One that
    /// just booted is not judged until it has had the time to say what it has
    /// fitted, nor any while the fleet stops or is stopped: it sends none to charge, and
    /// the roster that says what they are fitted with is withdrawn.
    fn unfit_for_chargers(
        &self,
        input: &RobotInput,
        stands: &[(ChargerId, Option<EquipmentStep>, bool)],
        now: u64,
    ) -> Option<Alarm> {
        let robot = input.robot_id;
        let needs = !self.stopping
            && input.battery.is_finite()
            && input.battery <= self.low_soc
            && !self.remembers_payload(robot)
            && !self.charge_assignments.contains_key(&robot)
            && !stands.is_empty()
            && !self.announcing_soon(robot);
        if !needs {
            return None;
        }
        let fitting: Vec<bool> = stands
            .iter()
            .filter(|(id, step, _)| self.charger_fits(input, id, step.as_ref()))
            .map(|(.., open)| *open)
            .collect();
        if fitting.contains(&true) {
            return None;
        }
        let mut taking = stands
            .iter()
            .filter(|(id, ..)| self.charger_takes(input, id))
            .peekable();
        let none_takes = taking.peek().is_none();
        let docks_bar = taking.any(|(_, step, _)| self.charger_equipped(input, step.as_ref()));
        let source = robot.to_string();
        let grade = self.held_charge_grade(CHARGE_HELD_UNFIT_CODE, &source, input.battery);
        let mut params = alarm_params([("battery", format!("{:.0}", input.battery * 100.0))]);
        let message = if none_takes {
            params.insert("variant".to_owned(), "model".to_owned());
            "the robot needs charging and no charger takes its model — add the model to the \
             robot models a charger type charges, in the equipment type master data, and \
             promote the solution again; a robot whose model the fleet does not know is taken \
             by no listing charger, so register it in the solution's roster"
        } else if !fitting.is_empty() {
            params.insert("variant".to_owned(), "closed".to_owned());
            "the robot needs charging and no charger can take it — every charger it fits \
             stands on a node switched off, drawn no-stop or inside a safety zone; switch the \
             node on or redraw it, or move the charger"
        } else if docks_bar {
            params.insert("variant".to_owned(), "dock".to_owned());
            "the robot needs charging and no charger fits it — its model cannot drive into \
             and out of the dock of any charger it is fitted for; check the postures the \
             chargers' entry and back links are drawn with against how the robot drives"
        } else {
            "the robot needs charging and no charger fits it — it lacks a charge contactor \
             or the PIO module the chargers' protocol asks for; fit it or correct the roster"
        };
        Some(Alarm::new(CHARGE_HELD_UNFIT_CODE, grade, message, &source, now).with_params(params))
    }

    /// Watches `robot_id`'s charge for progress at `soc`, `now_ms`: notes a jump
    /// of [`SOC_JUMP`] within [`SOC_JUMP_WINDOW_MS`], and returns whether the
    /// charge has gone [`CHARGE_NOT_RISING_MS`] without rising by
    /// [`CHARGE_RISE_MIN`] below [`CHARGE_WATCH_BELOW_SOC`]. An unreadable
    /// `SoC` is not judged.
    ///
    /// While the robot does not say its charge, `input` carries the last one it
    /// said: a charge nobody can see rise is ended at any level once it has gone
    /// unsaid for the same time, or one last heard just short of its target would
    /// hold the charger for good. See ADR-114.
    pub(super) fn watch_charge_progress(&mut self, input: &RobotInput, now_ms: u64) -> bool {
        let (robot_id, soc) = (input.robot_id, input.battery);
        if !soc.is_finite() {
            return false;
        }
        let unseen =
            !input.battery_said && self.charge_unsaid_ms(input, now_ms) >= CHARGE_NOT_RISING_MS;
        let Some(cycle) = self.charge_assignments.get_mut(&robot_id) else {
            return false;
        };
        let mut jumped = None;
        // A base older than the window, kept across readings that could not be
        // judged, is no base for a jump: the window is read before the rise.
        match cycle.jump_from {
            Some((at, _)) if now_ms.saturating_sub(at) >= SOC_JUMP_WINDOW_MS => {
                cycle.jump_from = Some((now_ms, soc));
            }
            Some((at, from)) if soc - from >= SOC_JUMP => {
                jumped = Some(SocJump {
                    charger: cycle.charger.clone(),
                    from,
                    to: soc,
                    within_ms: now_ms.saturating_sub(at),
                });
                cycle.jump_from = Some((now_ms, soc));
                cycle.jumped = true;
            }
            Some(_) => {}
            None => cycle.jump_from = Some((now_ms, soc)),
        }
        let stalled = match cycle.rise_from {
            Some((_, from)) if soc >= from + CHARGE_RISE_MIN => {
                cycle.rise_from = Some((now_ms, soc));
                false
            }
            Some((at, _)) => {
                (soc < CHARGE_WATCH_BELOW_SOC || unseen)
                    && now_ms.saturating_sub(at) >= CHARGE_NOT_RISING_MS
            }
            None => {
                cycle.rise_from = Some((now_ms, soc));
                false
            }
        };
        if let Some(jump) = jumped {
            tracing::warn!(
                robot = %robot_id, charger = %jump.charger, from = jump.from, to = jump.to,
                within_ms = jump.within_ms,
                "a charging robot's SoC rose faster than a charger delivers",
            );
            self.soc_jumps.insert(robot_id, jump);
        }
        stalled
    }

    /// Reads each robot's drain off the charger from its `SoC` over at least
    /// [`DRAIN_READ_AFTER_MS`], standing as well as driving: a robot drains
    /// while it waits too. A robot at its charge cycle's charger, one not
    /// heard, or one whose `SoC` rose, fell faster than any battery drains
    /// (noted as [`SOC_FELL_CODE`], unless it stands at a charger) or cannot be
    /// read starts its reading again.
    ///
    /// Each reading also says how much of it the robot moved. One it stood
    /// through reads what it drains standing; one it drove through for
    /// [`DRAIN_DRIVE_SHARE`] or more reads what it drains driving, the
    /// standing part taken out. Driving drains several times what standing
    /// does, so a robot that stood long would otherwise set off on a reading
    /// that leaves the drive out.
    ///
    /// How far it moved is taken from one report to the next, not from one
    /// tick to the next: a robot that reports less often than the fleet ticks
    /// keeps its last position in between, and would read as standing there.
    /// A robot whose reports carry no arrival mark is taken as heard each tick.
    pub(super) fn read_drain(&mut self, inputs: &[RobotInput]) {
        let now = self.clock.sim_time_ms();
        let mut fell = Vec::new();
        for input in inputs {
            let robot = input.robot_id;
            let at_charger = self.charge_assignments.get(&robot).is_some_and(|cycle| {
                matches!(cycle.stage, ChargeStage::Docking | ChargeStage::Charging)
            });
            if at_charger || input.silent || !input.battery_said {
                self.drain_from.remove(&robot);
                continue;
            }
            let fresh = DrainReading {
                at: now,
                from: input.battery,
                last_ms: now,
                last_xy: input.place(),
                last_heard: input.handover.heard_wall_ms,
                moving_ms: 0,
            };
            let Some(reading) = self.drain_from.get_mut(&robot) else {
                self.drain_from.insert(robot, fresh);
                continue;
            };
            if input.battery > reading.from {
                *reading = fresh;
                continue;
            }
            if fell_faster_than_drains(reading.from - input.battery, now.saturating_sub(reading.at))
            {
                fell.push((robot, reading.from, input.battery, input.clone()));
                *reading = fresh;
                continue;
            }
            let heard = input.handover.heard_wall_ms;
            if heard.is_none() || heard != reading.last_heard {
                let step_ms = now.saturating_sub(reading.last_ms);
                let moved = input
                    .place()
                    .zip(reading.last_xy)
                    .map_or(0.0, |(now, last)| (now.0 - last.0).hypot(now.1 - last.1));
                #[allow(
                    clippy::cast_precision_loss,
                    reason = "a step between reports is seconds of ms, far inside f64's exact range"
                )]
                let step_secs = step_ms as f64 / 1000.0;
                if step_ms > 0 && moved >= DRAIN_MOVING_MPS * step_secs {
                    reading.moving_ms += step_ms;
                }
                reading.last_ms = now;
                reading.last_xy = input.place();
                reading.last_heard = heard;
            }
            let elapsed = now.saturating_sub(reading.at);
            if elapsed < DRAIN_READ_AFTER_MS {
                continue;
            }
            #[allow(
                clippy::cast_precision_loss,
                reason = "a reading spans minutes of ms, far inside f64's exact range"
            )]
            let (rate, moving) = (
                (reading.from - input.battery) / elapsed as f64,
                reading.moving_ms as f64 / elapsed as f64,
            );
            *reading = fresh;
            // Half the last reading and half this one: one window does not
            // undo what the readings before it saw.
            let blend = |rates: &mut HashMap<Uuid, f64>, rate: f64| {
                let blended = rates.get(&robot).map_or(rate, |last| (last + rate) / 2.0);
                rates.insert(robot, blended);
            };
            blend(&mut self.drain_rates, rate);
            if moving < DRAIN_STAND_SHARE {
                blend(&mut self.stand_drains, rate);
            } else if moving >= DRAIN_DRIVE_SHARE {
                let standing = self.stand_drains.get(&robot).copied().unwrap_or(0.0);
                let driving = ((rate - standing * (1.0 - moving)) / moving).max(rate);
                blend(&mut self.drive_drains, driving);
            }
        }
        for (robot, from, to, input) in fell {
            // Left at a charger once its cycle is over, the robot is on the
            // charger still: its reading starts again, and no fall off one is
            // noted. Looked at only for a fall, which is rare.
            if self.stands_at_a_charger(&input) {
                continue;
            }
            self.note_event(
                &robot.to_string(),
                SOC_FELL_CODE,
                "Caution",
                format!(
                    "the robot's charge fell from {:.0} % to {:.0} % off the charger, faster than \
                     any battery drains — a battery swap, a correction of its battery management \
                     or a reset; its drain is read again from here",
                    from * 100.0,
                    to * 100.0
                ),
                alarm_params([
                    ("from_pct", format!("{:.0}", from * 100.0)),
                    ("to_pct", format!("{:.0}", to * 100.0)),
                ]),
            );
        }
    }

    /// Whether `input`'s robot stands where it would charge at one of the
    /// chargers ([`Self::charger_stand`], [`Self::stands_on`]).
    fn stands_at_a_charger(&self, input: &RobotInput) -> bool {
        self.chargers.iter().any(|c| {
            let step = self
                .world
                .as_ref()
                .and_then(|w| w.charger_step(c.id().as_str()).ok().flatten());
            let (node, xy) = self.charger_stand(c.id(), step.as_ref());
            self.stands_on(input, node.as_deref(), xy)
        })
    }

    /// The rate (`SoC` per sim ms) `robot` is taken to drain at on its way to
    /// a charger: what it drains driving once read, until then the rate read
    /// either way or [`DRAIN_RATE_DEFAULT`], whichever is more.
    fn trip_drain(&self, robot: Uuid) -> f64 {
        self.drive_drains.get(&robot).copied().unwrap_or_else(|| {
            self.drain_rates
                .get(&robot)
                .copied()
                .unwrap_or(DRAIN_RATE_DEFAULT)
                .max(DRAIN_RATE_DEFAULT)
        })
    }

    /// Keeps the top speed each heard robot reports while it lasts the way
    /// ([`trip_tops`](Self::trip_tops)): one held down for the robot's
    /// warning fields or by the fleet's flow cap lifts of itself and keeps the
    /// one before; a robot that reports none lets its own go.
    pub(super) fn read_trip_tops(&mut self, inputs: &[RobotInput]) {
        for input in inputs {
            if input.silent || input.drive.top_passing {
                continue;
            }
            match input.drive.top {
                Some(top) => {
                    self.trip_tops.insert(input.robot_id, top);
                }
                None => {
                    self.trip_tops.remove(&input.robot_id);
                }
            }
        }
    }

    /// How many times longer than its route's time `input`'s robot takes,
    /// driving slower than its drive grade's cruise by the top speed that
    /// lasts its way ([`read_trip_tops`](Self::read_trip_tops)), as a robot
    /// low on battery does; 1 where it has none or one at or above the
    /// cruise.
    pub(super) fn trip_pace(&self, input: &RobotInput) -> f64 {
        let Some(world) = self.world.as_ref() else {
            return 1.0;
        };
        let cruise = world.travel(&Reach::of(input)).cruise_mps;
        match self.trip_tops.get(&input.robot_id) {
            Some(&top) if top > 0.0 && top < cruise => cruise / top,
            _ => 1.0,
        }
    }

    /// Judges `input`'s robot on its way to its charger every
    /// [`TRIP_CHECK_MS`] and returns the stops to send.
    ///
    /// The trip is late when the robot would reach its charger below
    /// [`TRIP_ARRIVE_FLOOR_SOC`] ([`arrival_soc`]: its route at what it drains
    /// driving, [`Self::trip_drain`], and the time its pace
    /// ([`Self::trip_pace`]) and [`TRIP_SLACK`] for traffic add at what it
    /// drains standing), or when it has gone [`TRIP_STALL_MS`] without getting
    /// [`TRIP_STALL_GAIN_S`] closer. A trip judged short stays short until the
    /// robot would arrive with [`TRIP_ARRIVE_CLEAR_SOC`]. A late
    /// robot is sent to a free charger it reaches clearly sooner, if there is
    /// one; a short one at [`CHARGE_HELD_DANGER_SOC`] or below may take the
    /// charger of a robot with more to spare. Otherwise it keeps its charger,
    /// and [`CHARGE_TRIP_LATE_CODE`] says so. A robot not heard, or one no
    /// route takes to the charger, is left to the watches that judge those.
    /// See ADR-085.
    pub(super) fn watch_charge_trip(
        &mut self,
        robot_id: Uuid,
        input: &RobotInput,
        inputs: &[RobotInput],
    ) -> Vec<InterruptIntent> {
        let now = self.clock.sim_time_ms();
        let Some(cycle) = self.charge_assignments.get(&robot_id) else {
            return Vec::new();
        };
        if cycle
            .trip
            .checked_ms
            .is_some_and(|at| now.saturating_sub(at) < TRIP_CHECK_MS)
            || input.silent
            || !input.battery.is_finite()
        {
            return Vec::new();
        }
        let Some(node) = cycle.dock_node.clone() else {
            return Vec::new();
        };
        let Some(weighed) = self.time_to(input, &node) else {
            return Vec::new();
        };
        // What the robot has on arriving and whether it gets closer go by the
        // drive alone: what congestion adds, such as the charge left at a dock
        // beside the way, is no time the trip is sure to take. The drive is the
        // route the robot was given, which a way round makes longer than the
        // quickest. Another charger is weighed against this one as chargers are
        // picked, with it.
        let eta = self
            .route_drive_secs(input, &node)
            .or_else(|| self.drive_time_to(input, &node))
            .unwrap_or(weighed);
        // The stall watch keeps to the route's time, which a change of pace
        // does not move; what the robot has on arriving, and what another
        // charger gains it, go by its pace.
        let pace = self.trip_pace(input);
        let paced_eta = eta * pace;
        let drive = self.trip_drain(robot_id);
        // Until its standing drain is read, the added time is costed as driven.
        let stand = self.stand_drains.get(&robot_id).copied().unwrap_or(drive);
        let arrive = arrival_soc(input.battery, drive, stand, eta, pace);
        let Some(cycle) = self.charge_assignments.get_mut(&robot_id) else {
            return Vec::new();
        };
        let trip = &mut cycle.trip;
        trip.checked_ms = Some(now);
        let floor = if matches!(trip.late, Some((TripLate::Short, ..))) {
            TRIP_ARRIVE_CLEAR_SOC
        } else {
            TRIP_ARRIVE_FLOOR_SOC
        };
        let stalled = match trip.best {
            Some((_, best)) if eta <= best - TRIP_STALL_GAIN_S => {
                trip.best = Some((now, eta));
                false
            }
            Some((at, _)) => now.saturating_sub(at) >= TRIP_STALL_MS,
            None => {
                trip.best = Some((now, eta));
                false
            }
        };
        let late = if arrive < floor {
            Some(TripLate::Short)
        } else if stalled {
            Some(TripLate::Stalled)
        } else {
            None
        };
        trip.late = late.map(|why| (why, paced_eta, arrive));
        let Some(why) = late else {
            return Vec::new();
        };
        let charger = cycle.charger.clone();
        if let Some((sooner, _, sooner_eta)) = self.pick_free_charger(input, inputs)
            && clearly_sooner(sooner_eta * pace, weighed * pace)
        {
            tracing::warn!(
                robot = %robot_id, %charger, %sooner, eta_s = weighed, sooner_s = sooner_eta,
                reason = why.as_str(),
                "a robot late on its way to charge is sent to a charger it reaches sooner",
            );
            return self.give_up_trip(robot_id).into_iter().collect();
        }
        if why == TripLate::Short && input.battery <= CHARGE_HELD_DANGER_SOC {
            let mut stops = self.hand_over_charger(input, inputs, Some(weighed));
            if !stops.is_empty() {
                stops.extend(self.give_up_trip(robot_id));
                return stops;
            }
        }
        Vec::new()
    }

    /// Ends `robot_id`'s charge cycle on its way to the charger with no wait,
    /// and returns the stop to send: the drive is cancelled, the cycle ends
    /// once the robot answers, as a released charge does, and the robot queues
    /// again at once with this charger passed over while another is free. Its
    /// route stays until it answers, so traffic still gates it while it
    /// stops. A cancel already sent to send the trip round or to give way is
    /// answered as this one: the trip is over either way, and its charger may
    /// already be handed to another robot.
    pub(super) fn give_up_trip(&mut self, robot_id: Uuid) -> Option<InterruptIntent> {
        let now = self.clock.sim_time_ms();
        let cycle = self.charge_assignments.get_mut(&robot_id)?;
        cycle.stage = ChargeStage::Releasing;
        cycle.releasing_since_ms = Some(now);
        cycle.trip.late = None;
        let (charger, nav_task) = (cycle.charger.clone(), cycle.nav_task);
        self.reroute_cancels.remove(&nav_task);
        self.yield_cancels.remove(&nav_task);
        let _ = self.command_charger(&charger, ChargeCommand::Idle);
        self.trip_left.insert(robot_id, charger);
        Some(InterruptIntent {
            robot_id,
            interrupt: Interrupt::CancelTask { task_id: nav_task },
        })
    }
}

impl TripLate {
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::Short => "short",
            Self::Stalled => "stalled",
        }
    }
}

#[cfg(test)]
mod tests;
