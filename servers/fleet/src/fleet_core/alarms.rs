//! Alarms and robot watches: raising and clearing alarms, and a robot's readiness,
//! comms, clock, emergency-stop latch and restarts.

use super::{
    Alarm, AlarmCode, AlarmGrade, AlarmOrigin, AlarmRecovery, AlarmTransition,
    BREAKER_TRIPPED_CODE, BTreeMap, CAPABILITY_MISSING_CODE, CLOCK_OFF_CODE, COMMS_LOST_CODE,
    CONTRACT_UNSUPPORTED_CODE, COUNTERS_UNTAKEN_CODE, ClockLevel, DECK_MISMATCH_CODE,
    ESTOP_LATCH_NOT_SAVED_CODE, ESTOP_LATCH_UNREAD_CODE, FleetCore, HashMap, HashSet, HistorySink,
    LEDGER_STALLED_CODE, LINK_WEAK_CODE, LOAD_TYPE_UNLISTED_CODE, LinkMedium, MISMATCH_CODE,
    Mission, MissionId, PAYLOAD_MISMATCH_CODE, POSITION_IMPLAUSIBLE_CODE, PayloadJudgement,
    ProbeEvent, ROBOT_NOT_ANNOUNCED_CODE, Readiness, ReportedAlarm, RobotInput, SYSTEM_RESET_CODE,
    SYSTEM_RESET_REFUSED_CODE, SignalWatch, UTC_OFFSET_MISMATCH_CODE, Unready, Uuid,
    WEAK_LINK_MARGIN_DB, WireAlarmCategory, WireAlarmGrade, WireAlarmRecovery, alarm_params,
    order_alarm,
};

/// How many system resets, refused and taken, the fleet remembers having noted,
/// so a report a robot's frames repeat is noted once. A robot repeats a refusal
/// for [`crate::snapshot::BRIEF_ALARM_HOLD`] and an ending until its process
/// ends, so a short memory is enough.
const SYSTEM_RESETS_SEEN_CAP: usize = 256;

impl FleetCore {
    /// The fleet's judgement of what `robot` reports against what the fleet
    /// holds, for the fanout; `None` before the first. See [`crate::readiness`].
    #[must_use]
    pub fn readiness_of(&self, robot: Uuid) -> Option<&Readiness> {
        self.readiness.get(&robot)
    }

    /// Note a one-off fact about the fleet itself (source `fleet`), such as a
    /// run that ended unclean: on the timeline, not counted as an alarm, since
    /// nothing would clear it. See ADR-079.
    pub fn note_fleet_event(
        &mut self,
        code: &str,
        message: String,
        params: BTreeMap<String, String>,
    ) {
        self.note_event("fleet", code, order_alarm::FAILED_GRADE, message, params);
    }

    /// Raise a `Warning` about the fleet itself (source `fleet`) that stands
    /// while its condition lasts, or clear it with `None`.
    pub fn stand_fleet_alarm(
        &mut self,
        code: &str,
        text: Option<(String, BTreeMap<String, String>)>,
    ) {
        self.stand_fleet_alarm_at(AlarmGrade::Warning, code, text);
    }

    /// As [`Self::stand_fleet_alarm`], at `grade`.
    pub fn stand_fleet_alarm_at(
        &mut self,
        grade: AlarmGrade,
        code: &str,
        text: Option<(String, BTreeMap<String, String>)>,
    ) {
        let now = self.clock.sim_time_ms();
        let alarm = text.map(|(message, params)| {
            Alarm::new(code, grade, message, "fleet", now).with_params(params)
        });
        self.stand_alarm(code, "fleet", alarm);
    }

    /// Raise an alarm about `robot` (source = its id) that stands while a
    /// condition the runtime watches lasts, or clear it with `None`.
    pub fn stand_robot_alarm(
        &mut self,
        code: &str,
        robot: Uuid,
        grade: AlarmGrade,
        text: Option<(String, BTreeMap<String, String>)>,
    ) {
        let now = self.clock.sim_time_ms();
        let source = robot.to_string();
        let alarm = text.map(|(message, params)| {
            Alarm::new(code, grade, message, &source, now).with_params(params)
        });
        self.stand_alarm(code, &source, alarm);
    }

    /// Notes each system reset a robot reports it refused, once per robot, boot
    /// and refusal, and each it reports it took, once per robot and boot.
    pub(super) fn note_system_resets(&mut self, inputs: &[RobotInput]) {
        for input in inputs {
            let robot = input.robot_id;
            for heard in &input.system_reset_refusals {
                let key = (robot, heard.boot_id.clone(), heard.refusal.seq);
                if self.refusals_seen.contains(&key) {
                    continue;
                }
                if self.refusals_seen.len() == SYSTEM_RESETS_SEEN_CAP {
                    self.refusals_seen.pop_front();
                }
                self.refusals_seen.push_back(key);
                let reason = heard.refusal.reason.name();
                tracing::info!(%robot, reason, "the robot refused a system reset asked for at its panel");
                self.note_event(
                    &robot.to_string(),
                    SYSTEM_RESET_REFUSED_CODE,
                    "Caution",
                    format!("the robot refused a system reset asked for at its panel: {reason}"),
                    alarm_params([("variant", reason.to_owned())]),
                );
            }
            if !input.ending_for_system_reset {
                continue;
            }
            let key = (robot, input.handover.report.boot_id.clone());
            if self.resets_seen.contains(&key) {
                continue;
            }
            if self.resets_seen.len() == SYSTEM_RESETS_SEEN_CAP {
                self.resets_seen.pop_front();
            }
            self.resets_seen.push_back(key);
            tracing::warn!(%robot, "the robot took a system reset asked for at its panel and restarts");
            self.note_event(
                &robot.to_string(),
                SYSTEM_RESET_CODE,
                "Caution",
                "the robot took a system reset asked for at its panel and restarts".to_owned(),
                BTreeMap::new(),
            );
        }
    }

    /// Fold every robot's reported alarm set into the standing `AlarmManager`.
    /// See ADR-054.
    ///
    /// The robot is the authority — its report is the current set, so a code it
    /// no longer names clears. Transitions become `AlarmRaised`/`AlarmCleared`
    /// events; the active set feeds `FleetUpdate.alarms` and the per-robot roster
    /// grade. An empty report is meaningful — it clears the robot's stale alarms.
    pub(super) fn fold_reported_alarms(&mut self, inputs: &[RobotInput]) {
        let now_ms = self.clock.sim_time_ms();
        for input in inputs {
            self.reconcile_robot_alarms(input.robot_id, &input.reported_alarms, now_ms);
        }
    }

    /// Fold one robot's reported alarm set into the standing `AlarmManager` and
    /// emit the resulting transitions as events. See ADR-054.
    ///
    /// `reconcile_source` raises new/changed codes and clears ones the robot no
    /// longer reports; each transition maps to an `AlarmRaised` (raised /
    /// escalated / degraded — all mean "this is active at this grade") or an
    /// `AlarmCleared`. The grade rides the wire as a string (ADR-050), so the
    /// event lane stays decoupled from the domain enum.
    fn reconcile_robot_alarms(&mut self, robot_id: Uuid, reported: &[ReportedAlarm], now_ms: u64) {
        let source = robot_id.to_string();
        let domain: Vec<Alarm> = reported
            .iter()
            .map(|a| to_domain_alarm(&source, a, now_ms))
            .collect();
        for transition in self.alarms.reconcile_source(&source, domain, now_ms) {
            self.emit_alarm_transition(transition);
        }
    }

    /// Turn one [`AlarmTransition`] into its fanout event — `AlarmRaised` for a
    /// raise/escalate/degrade (all mean "active at this grade"), `AlarmCleared`
    /// for a clear. The robot-alarm reconcile and the control-plane mismatch
    /// detector both go through here so they carry `origin` the same way (ADR-055).
    pub(super) fn emit_alarm_transition(&mut self, transition: AlarmTransition) {
        match transition {
            AlarmTransition::Raised(a)
            | AlarmTransition::Escalated { alarm: a, .. }
            | AlarmTransition::Degraded { alarm: a, .. } => {
                let envelope = self.envelope();
                self.append(ProbeEvent::AlarmRaised {
                    envelope,
                    source: a.source.clone(),
                    alarm_code: a.code.to_string(),
                    grade: a.grade.to_string(),
                    message: a.message.clone(),
                    origin: a.origin.as_str().to_owned(),
                    params: a.params.clone(),
                    standing: true,
                });
            }
            AlarmTransition::Cleared { alarm, .. } => {
                let envelope = self.envelope();
                self.append(ProbeEvent::AlarmCleared {
                    envelope,
                    source: alarm.source,
                    alarm_code: alarm.code.to_string(),
                    message: alarm.message,
                    params: alarm.params,
                    grade: Some(alarm.grade.to_string()),
                });
            }
        }
    }

    /// Check each robot's report against the invariant the contract only
    /// *declares* — an alarm that stops the robot (Emergency, Critical) ⟺ `fault` ≠
    /// `None` — and raise/clear a `Control`-origin
    /// [`robot_state_mismatch`](MISMATCH_CODE). Below a stop the robot still runs,
    /// so a slowing or pausing alarm with no fault is consistent. See ADR-055 and
    /// ADR-079 Amendment 8.
    ///
    /// A robot reading healthy while an emergency-stop alarm stands (or a fault
    /// with no alarm to explain it) is a contradiction the control plane must
    /// surface — *"someone check this robot"*. It **coexists** with the adapter
    /// deriving fault from alarms (`from_pb_state`): that keeps operation moving
    /// so an e-stopped robot never reads as Ready; this leaves a separate standing
    /// alarm saying the raw report disagreed with itself. Raise is idempotent (no
    /// event while it already stands); the alarm clears once the report is
    /// consistent again.
    pub(super) fn detect_state_mismatches(&mut self, inputs: &[RobotInput]) {
        let now_ms = self.clock.sim_time_ms();
        for input in inputs {
            let source = input.robot_id.to_string();
            let has_alarms = input.frame_alarms.iter().any(|a| {
                matches!(
                    a.grade,
                    WireAlarmGrade::Emergency | WireAlarmGrade::Critical
                )
            });
            let has_fault = !input.reported_fault.is_clear();
            if has_alarms == has_fault {
                // Report is self-consistent — retire any standing mismatch.
                if let Some(t) = self
                    .alarms
                    .clear(&AlarmCode::new(MISMATCH_CODE), &source, now_ms)
                {
                    self.emit_alarm_transition(t);
                }
                continue;
            }
            let (detail, variant) = if has_alarms {
                (
                    "The robot reported no fault (fault=None) with an alarm that stops it — check it",
                    "alarms_without_fault",
                )
            } else {
                (
                    "The robot reported a fault with no active alarm — check it",
                    "fault_without_alarms",
                )
            };
            let alarm = Alarm::new(MISMATCH_CODE, AlarmGrade::Danger, detail, &source, now_ms)
                .with_recovery(AlarmRecovery::Auto)
                .with_origin(AlarmOrigin::Control)
                .with_params(alarm_params([("variant", variant.to_owned())]));
            if let Some(t) = self.alarms.raise(alarm) {
                self.emit_alarm_transition(t);
            }
        }
    }

    /// Raises [`LEDGER_STALLED_CODE`] while the order ledger is not taking writes
    /// or robot commands wait on it, and clears it once they do not. The tick is
    /// its one owner, so the writer, the check and the command gate never race
    /// one another over it.
    pub fn judge_ledger(&mut self, stalled: bool) {
        let now_ms = self.clock.sim_time_ms();
        let transition = if stalled {
            self.alarms.raise(
                Alarm::new(
                    LEDGER_STALLED_CODE,
                    AlarmGrade::Warning,
                    "the order ledger is not taking writes — new orders are refused and robot \
                     commands for unwritten orders wait; it clears once the fleet database answers",
                    "fleet",
                    now_ms,
                )
                .with_recovery(AlarmRecovery::Auto)
                .with_origin(AlarmOrigin::Control),
            )
        } else {
            self.alarms
                .clear(&AlarmCode::new(LEDGER_STALLED_CODE), "fleet", now_ms)
        };
        if let Some(t) = transition {
            self.emit_alarm_transition(t);
        }
    }

    /// Raises [`ESTOP_LATCH_UNREAD_CODE`] while the stored emergency stop latch
    /// is unread past its grace, and [`ESTOP_LATCH_NOT_SAVED_CODE`] while an
    /// engage or release is not in the fleet database; clears each once it
    /// ends. The tick is their one owner, as with [`Self::judge_ledger`].
    pub fn judge_estop_latch(&mut self, unread: bool, not_saved: bool) {
        for (code, on, message) in [
            (
                ESTOP_LATCH_UNREAD_CODE,
                unread,
                "the stored emergency stop latch cannot be read from the fleet database — no work \
                 is assigned and no robot is resumed until it is; it clears once the latch is read",
            ),
            (
                ESTOP_LATCH_NOT_SAVED_CODE,
                not_saved,
                "an emergency stop engage or release is not saved to the fleet database — a \
                 restart now would not see it; it clears once the fleet database takes it",
            ),
        ] {
            let now_ms = self.clock.sim_time_ms();
            let transition = if on {
                self.alarms.raise(
                    Alarm::new(code, AlarmGrade::Warning, message, "fleet", now_ms)
                        .with_recovery(AlarmRecovery::Auto)
                        .with_origin(AlarmOrigin::Control),
                )
            } else {
                self.alarms.clear(&AlarmCode::new(code), "fleet", now_ms)
            };
            if let Some(t) = transition {
                self.emit_alarm_transition(t);
            }
        }
    }

    /// Raises [`COUNTERS_UNTAKEN_CODE`] while any robot holds counters rows the
    /// Solution has not taken in the thousands, and clears it once none does.
    /// The tick is its one owner, as with [`Self::judge_ledger`].
    pub fn judge_counters_backlog(&mut self, backlog: crate::fleet_core::CountersBacklog) {
        let now_ms = self.clock.sim_time_ms();
        let transition = if backlog.robots > 0 {
            self.alarms.raise(
                Alarm::new(
                    COUNTERS_UNTAKEN_CODE,
                    AlarmGrade::Warning,
                    "robots' counters rows are piling up in the fleet database — the Solution is \
                     not reading them; past the cap the oldest rows are deleted. It clears once \
                     the rows are taken",
                    "fleet",
                    now_ms,
                )
                .with_recovery(AlarmRecovery::Auto)
                .with_origin(AlarmOrigin::Control)
                .with_params(alarm_params([
                    ("robots", backlog.robots.to_string()),
                    ("most", backlog.most.to_string()),
                    ("at_cap", backlog.at_cap.to_string()),
                    ("stale", backlog.stale.to_string()),
                ])),
            )
        } else {
            self.alarms
                .clear(&AlarmCode::new(COUNTERS_UNTAKEN_CODE), "fleet", now_ms)
        };
        if let Some(t) = transition {
            self.emit_alarm_transition(t);
        }
    }

    /// Raises `sink`'s alarm while it is not taking writes and clears it once it
    /// does. The caller decides when a sink is whole again; this only records it.
    pub fn judge_history_sink(&mut self, sink: HistorySink, stalled: bool) {
        let now_ms = self.clock.sim_time_ms();
        let transition = if stalled {
            self.alarms.raise(
                Alarm::new(
                    sink.code(),
                    AlarmGrade::Warning,
                    sink.message(),
                    "fleet",
                    now_ms,
                )
                .with_recovery(AlarmRecovery::Auto)
                .with_origin(AlarmOrigin::Control),
            )
        } else {
            self.alarms
                .clear(&AlarmCode::new(sink.code()), "fleet", now_ms)
        };
        if let Some(t) = transition {
            self.emit_alarm_transition(t);
        }
    }

    /// Judges how each robot is heard: whether at all, and how strongly.
    pub(super) fn watch_links(&mut self, inputs: &[RobotInput]) {
        self.detect_comms_lost(inputs);
        self.detect_weak_links(inputs);
    }

    /// Raises [`COMMS_LOST_CODE`] for every silent robot and clears it for every
    /// robot heard from again steadily. One still settling keeps the alarm as it
    /// stands, so a link flickering at the threshold does not raise and clear it
    /// on every report.
    ///
    /// A robot silent for the danger threshold while it holds work (see
    /// [`Self::holds_while_silent`]) has the alarm turned Danger. Nothing is taken
    /// from it: it may still be driving or carrying, so handing its work or ground
    /// to another robot risks a collision or the same work done twice. A person
    /// decides, by taking the robot off the roster: an order cancelled waits for the robot's
    /// word all the same. Once it holds nothing the alarm falls back to Warning.
    ///
    /// A robot whose last report said it took a system reset is restarting: its
    /// Warning says so. It still stands, since the restart may fail, and work
    /// held past the danger threshold still turns it Danger.
    ///
    /// A robot not heard since the fleet was restarted is named too, once the claim window
    /// has passed, if a way or work is held for it: nothing else says who keeps others off
    /// them. One that only stands where it last did, as one switched off, is not. The way is
    /// the whole route it was sent on, farther than it can have come, so the alarm names it.
    ///
    /// A robot people [carried off](RobotInput::carried_off) is named no longer.
    pub(super) fn detect_comms_lost(&mut self, inputs: &[RobotInput]) {
        let now_ms = self.clock.sim_time_ms();
        let code = AlarmCode::new(COMMS_LOST_CODE);
        let lost: HashSet<Uuid> = inputs
            .iter()
            .filter(|i| i.silent || !i.heard && self.held_for_unheard(i.robot_id, now_ms))
            .filter(|i| !i.carried_off)
            .map(|i| i.robot_id)
            .collect();
        self.silent_since.retain(|robot, _| {
            lost.contains(robot) || inputs.iter().any(|i| i.robot_id == *robot && i.settling)
        });
        let busy = if lost.is_empty() {
            HashSet::new()
        } else {
            self.busy_robots()
        };
        for input in inputs {
            let source = input.robot_id.to_string();
            let transition = if lost.contains(&input.robot_id) {
                let since = *self.silent_since.entry(input.robot_id).or_insert(now_ms);
                let alarm = if now_ms.saturating_sub(since) >= self.comms_danger_after_ms
                    && self.holds_while_silent(input.robot_id, &busy)
                {
                    let after_min = (self.comms_danger_after_ms / 60_000).to_string();
                    Alarm::new(
                        COMMS_LOST_CODE,
                        AlarmGrade::Danger,
                        "no report from the robot past the danger threshold while it holds work — its work and the ground it holds go to no other robot, cancelled or not; if it cannot come back, take it off the roster once it is safe: work with nothing aboard goes to another robot then, and the rest is held for a person",
                        &source,
                        now_ms,
                    )
                    .with_params(alarm_params([
                        ("variant", "holding".to_owned()),
                        ("after_min", after_min),
                    ]))
                } else if input.ending_for_system_reset {
                    Alarm::new(
                        COMMS_LOST_CODE,
                        AlarmGrade::Warning,
                        "no report from the robot since it took a system reset at its panel — it reports again once its agent starts it; if it does not, check its agent and power; its work waits for it",
                        &source,
                        now_ms,
                    )
                    .with_params(alarm_params([("variant", "system_reset".to_owned())]))
                } else if let Some((from, to)) = self.ends_of_way_kept(input) {
                    Alarm::new(
                        COMMS_LOST_CODE,
                        AlarmGrade::Warning,
                        "no report from the robot since the fleet was started — the whole way it was sent on is kept from the others until it is heard; check its power and network, or take it off the roster once it is off the floor",
                        &source,
                        now_ms,
                    )
                    .with_params(alarm_params([
                        ("variant", "way_kept".to_owned()),
                        ("from", from),
                        ("to", to),
                    ]))
                } else {
                    Alarm::new(
                        COMMS_LOST_CODE,
                        AlarmGrade::Warning,
                        "no report from the robot past the offline threshold — check its power and network; its work waits for it, and where it stands is kept from the others until it is heard or is taken off the roster",
                        &source,
                        now_ms,
                    )
                };
                self.alarms.raise(
                    alarm
                        .with_recovery(AlarmRecovery::Auto)
                        .with_origin(AlarmOrigin::Control),
                )
            } else if input.settling {
                None
            } else {
                self.alarms.clear(&code, &source, now_ms)
            };
            if let Some(t) = transition {
                self.emit_alarm_transition(t);
            }
        }
    }

    /// Raises [`LINK_WEAK_CODE`] for each robot whose reports said a signal below the
    /// threshold of its kind of link for as long as the site set, and clears it once one
    /// says more than [`WEAK_LINK_MARGIN_DB`] above it. In between it stays as it stands.
    /// While it stands it names the signal and the place of the latest weak report.
    ///
    /// A robot that said no signal is not judged. One that stops saying it, as an adapter
    /// that cannot be read does now and then, is judged as before for that same time. One
    /// silent, or not yet heard steadily again, has its comms alarm instead.
    fn detect_weak_links(&mut self, inputs: &[RobotInput]) {
        let now = self.clock.sim_time_ms();
        let after_ms = self.link_notes.weak_after_secs.saturating_mul(1_000);
        let lasts = |since: u64| now.saturating_sub(since) >= after_ms;
        self.signals
            .retain(|robot, _| inputs.iter().any(|i| i.robot_id == *robot));
        for input in inputs {
            let (robot, source) = (input.robot_id, input.robot_id.to_string());
            let heard = input.handover.heard_count;
            let last = self.signals.get(&robot).copied();
            if !input.heard || input.silent || input.settling {
                self.signals.remove(&robot);
                self.stand_alarm(LINK_WEAK_CODE, &source, None);
                continue;
            }
            if last.is_some_and(|last| last.heard == heard) {
                continue;
            }
            let Some((medium, dbm)) = input.signal else {
                let Some(last) = last else { continue };
                let since = last.unsaid_since.unwrap_or(now);
                if lasts(since) {
                    self.signals.remove(&robot);
                    self.stand_alarm(LINK_WEAK_CODE, &source, None);
                } else {
                    let unsaid_since = Some(since);
                    let watch = SignalWatch {
                        heard,
                        unsaid_since,
                        ..last
                    };
                    self.signals.insert(robot, watch);
                }
                continue;
            };
            // On another kind of link the signal reads on another scale.
            let last = last.filter(|last| last.medium == medium);
            if last.is_none() {
                self.stand_alarm(LINK_WEAK_CODE, &source, None);
            }
            let threshold = match medium {
                LinkMedium::Cellular => self.link_notes.weak_cellular_dbm,
                LinkMedium::Wifi | LinkMedium::Unknown => self.link_notes.weak_wifi_dbm,
            };
            let weak_since =
                (dbm < threshold).then(|| last.and_then(|last| last.weak_since).unwrap_or(now));
            if weak_since.is_some_and(lasts) {
                let alarm = self.weak_link_alarm(input, medium, dbm, threshold);
                self.stand_alarm(LINK_WEAK_CODE, &source, Some(alarm));
            } else if dbm > threshold.saturating_add(WEAK_LINK_MARGIN_DB) {
                self.stand_alarm(LINK_WEAK_CODE, &source, None);
            }
            let watch = SignalWatch {
                heard,
                medium,
                weak_since,
                unsaid_since: None,
            };
            self.signals.insert(robot, watch);
        }
    }

    /// [`LINK_WEAK_CODE`] for `input`'s robot, naming the node nearest it.
    fn weak_link_alarm(
        &self,
        input: &RobotInput,
        medium: LinkMedium,
        dbm: i32,
        threshold: i32,
    ) -> Alarm {
        let world = self.world.as_ref();
        let near = input
            .place()
            .and_then(|(x, y)| world?.nearest_node_id(x, y))
            .unwrap_or("-");
        let variant = match medium {
            LinkMedium::Cellular => "cellular",
            LinkMedium::Wifi | LinkMedium::Unknown => "wifi",
        };
        Alarm::new(
            LINK_WEAK_CODE,
            AlarmGrade::Warning,
            "the robot's wireless signal is weak where it is — it goes on working, but may drop \
             out of contact there; check the access point or base station that covers the place, \
             and the robot's antenna if the signal is weak everywhere",
            input.robot_id.to_string(),
            self.clock.sim_time_ms(),
        )
        .with_recovery(AlarmRecovery::Auto)
        .with_params(alarm_params([
            ("variant", variant.to_owned()),
            ("node", near.to_owned()),
            ("signal_dbm", dbm.to_string()),
            ("threshold_dbm", threshold.to_string()),
        ]))
    }

    /// The first and the last node of the way a restart keeps for `input`'s robot, not heard
    /// since.
    fn ends_of_way_kept(&self, input: &RobotInput) -> Option<(String, String)> {
        if input.heard {
            return None;
        }
        let mut way = self.way_let(input.robot_id);
        let first = way.next()?;
        Some((first.to_owned(), way.last().unwrap_or(first).to_owned()))
    }

    /// Whether the fleet holds nothing for `robot`: no work it has or may have, no move and
    /// no way it was let drive. Wherever it is, nothing the fleet gave it takes it on. Work
    /// held on it was taken from it, and waits for a person.
    #[must_use]
    pub fn holds_nothing_for(&self, robot: Uuid) -> bool {
        self.holds_but_its_way(robot) && !self.unheard_ways.contains_key(&robot)
    }

    /// The same but for the way it was let drive for a task that is over, which is kept until
    /// it says where it stands: a robot on another map never will.
    #[must_use]
    pub fn holds_but_its_way(&self, robot: Uuid) -> bool {
        let mut bound = self.mission_robot.iter();
        let has_work = bound.any(|(m, of)| *of == robot && !self.held.contains_key(m));
        !has_work
            && !self.robots_sent_out().contains(&robot)
            && !self.routes.contains_key(&robot)
            && !self
                .robots_with_work_waited_for()
                .any(|awaited| awaited == robot)
    }

    /// Whether a silent robot still holds something only it may finish or
    /// give up: work or a move (`busy`, from [`Self::busy_robots`]), a route, the
    /// ground it was let drive over, or work it may have taken unanswered.
    fn holds_while_silent(&self, robot: Uuid, busy: &HashSet<Uuid>) -> bool {
        busy.contains(&robot)
            || self.routes.contains_key(&robot)
            || self.robots_held_for().any(|held| held == robot)
    }

    /// Whether a way or work a restart read back is held for `robot`, not heard since, with
    /// the claim window over at `now`.
    fn held_for_unheard(&self, robot: Uuid, now: u64) -> bool {
        let since = self.unheard_since_restart.get(&robot).copied().flatten();
        since.is_some_and(|since| now.saturating_sub(since) >= self.claim_window_ms)
            && self.robots_held_for().any(|held| held == robot)
    }

    /// Judges each robot by what it announced and reports against what the
    /// fleet holds: the contract, the layout, the clock and the fitted
    /// capabilities. New work and the resumption of held work read it; work a
    /// robot already holds goes on. See [`crate::readiness`].
    pub(super) fn judge_readiness(&mut self, inputs: &[RobotInput]) {
        let layout = self.layout().cloned();
        let tolerance = self.clock_tolerance;
        let now = self.clock.sim_time_ms();
        self.clock_error_since
            .retain(|robot, _| inputs.iter().any(|i| i.robot_id == *robot));
        self.unannounced_since.retain(|robot, _| {
            inputs
                .iter()
                .any(|i| i.robot_id == *robot && i.handover.awaits_announce())
        });
        let reads = |i: &RobotInput| Some((i.robot_id, i.reported_load?));
        self.loads_read = inputs
            .iter()
            .filter(|i| !i.silent)
            .filter_map(reads)
            .collect();
        self.last_read_loaded = inputs
            .iter()
            .filter(|i| i.reported_load == Some(true))
            .map(|i| i.robot_id)
            .collect();
        self.read_decks(inputs);
        let bound = self.bound_missions();
        self.readiness = inputs
            .iter()
            .map(|input| {
                let mut judged = crate::readiness::judge(
                    &input.handover,
                    &input.capabilities,
                    layout.as_ref(),
                    tolerance,
                );
                self.hold_clock_error(input.robot_id, &mut judged, now);
                if judged.unannounced {
                    self.unannounced_since.entry(input.robot_id).or_insert(now);
                }
                let expected = self.expected_payload(input, &bound);
                if expected.is_none() || input.reported_load.is_none() {
                    judged.unjudged.push(crate::readiness::Input::Payload);
                }
                let whole = crate::readiness::judge_payload(expected, input.reported_load);
                // Of a robot that works by slots the whole may read as expected, laden with
                // another payload.
                let one = || self.slot_apart(input.robot_id);
                let one = || one().map(|(_, expected)| Unready::Payload { expected });
                judged.unready.extend(whole.or_else(one));
                (input.robot_id, judged)
            })
            .collect();
    }

    /// Keeps a clock past the error tolerance from holding `robot` back until it
    /// has been so for [`CLOCK_ERROR_HOLDS_AFTER_MS`]: a frame held up on its way
    /// reads as a clock that far off, and Solution resyncs a clock that is.
    fn hold_clock_error(&mut self, robot: Uuid, judged: &mut Readiness, now: u64) {
        let off = judged
            .clock
            .is_some_and(|c| c.level == crate::readiness::ClockLevel::Error);
        if !off {
            self.clock_error_since.remove(&robot);
            return;
        }
        let since = *self.clock_error_since.entry(robot).or_insert(now);
        if now.saturating_sub(since) < crate::readiness::CLOCK_ERROR_HOLDS_AFTER_MS {
            judged
                .unready
                .retain(|u| !matches!(u, crate::readiness::Unready::Clock(_)));
        }
    }

    /// Whether the fleet expects a payload aboard `input`'s robot, to read its
    /// load sensor against; `None` while it has work under way, where the two
    /// part for a moment by design and the work's own evidence speaks (ADR-085).
    ///
    /// A finished order left it carrying, or an order pinned to it waits to
    /// start with a drop: its upstream says the payload is aboard, unless
    /// another comes first (see [`Self::drops_later`]).
    ///
    /// Not known either while an order that names the robot waits to be taken in after
    /// a restart, unless the fleet remembers a payload: it may be the pick a drop
    /// waits for, or the drop of what is aboard. Nor while it reports a mission under
    /// way no robot is bound to yet: after a restart the robot says whose that is, and
    /// this is judged before the fleet takes its word.
    ///
    /// `bound` = [`Self::bound_missions`], read once for every robot of the tick.
    fn expected_payload(
        &self,
        input: &RobotInput,
        bound: &HashMap<Uuid, Vec<usize>>,
    ) -> Option<bool> {
        let robot = input.robot_id;
        if input.reported_task.is_some() || self.held.values().any(|h| h.robot == robot) {
            return None;
        }
        let told = input.reported_mission.map(MissionId::from_uuid);
        if told
            .filter(|id| !self.mission_robot.contains_key(id))
            .and_then(|id| self.missions.of_id(id))
            .is_some_and(Self::under_way)
        {
            return None;
        }
        let mut drop_first = false;
        for mission in bound
            .get(&robot)
            .into_iter()
            .flatten()
            .filter_map(|place| self.missions.get(*place))
        {
            if Self::under_way(mission) {
                return None;
            }
            drop_first |= !self.drops_later(mission)
                && crate::payload_hold::judge(mission, robot, &self.failed_unstarted).judgement
                    == PayloadJudgement::Present;
        }
        if self.remembers_payload(robot) {
            return Some(true);
        }
        (!self.waits_for_restored_order(input)).then_some(drop_first)
    }

    /// Whether an order that names `input`'s robot was accepted before a restart and is
    /// not taken in yet.
    fn waits_for_restored_order(&self, input: &RobotInput) -> bool {
        input.serial_number.as_deref().is_some_and(|serial| {
            self.restored_intake
                .iter()
                .any(|(_, order)| order.pinned_robot() == Some(serial))
        })
    }

    /// Whether `input`'s robot carries what it should to start `mission`, whose turn
    /// has come ([`Self::awaits_turn`]), as far as its load sensor tells: something
    /// for a drop, what the fleet remembers for a pick, and what it expects for other
    /// work. `bound` as in [`Self::expected_payload`].
    pub(super) fn payload_fits(
        &self,
        input: &RobotInput,
        mission: &Mission,
        bound: &HashMap<Uuid, Vec<usize>>,
    ) -> bool {
        if self.awaits_turn(mission) {
            return false;
        }
        let Some(aboard) = input.reported_load else {
            return true;
        };
        if crate::payload_hold::starts_laden(mission) {
            return aboard;
        }
        if crate::payload_hold::hands_over(mission) {
            return aboard == self.remembers_payload(input.robot_id);
        }
        self.expected_payload(input, bound)
            .is_none_or(|expected| expected == aboard)
    }

    /// The missions not ended that are bound to each robot, each by its place
    /// among the missions, in their order.
    pub(super) fn bound_missions(&self) -> HashMap<Uuid, Vec<usize>> {
        let mut bound: HashMap<Uuid, Vec<usize>> = HashMap::new();
        for (place, mission) in self.missions.iter().enumerate() {
            if mission.state().is_terminal() {
                continue;
            }
            if let Some(robot) = self.mission_robot.get(&mission.id()) {
                bound.entry(*robot).or_default().push(place);
            }
        }
        bound
    }

    /// Stands [`BREAKER_TRIPPED_CODE`] on each tripped robot and lets it down on
    /// one whose breaker is clear. A silent robot's too: its breaker count lives in
    /// its session, where only a person clears it while the robot is quiet.
    pub(super) fn signal_breakers(&mut self, inputs: &[RobotInput]) {
        for input in inputs {
            let trips = input.tripped && !self.fails_work_for_the_last_time(input);
            let text = trips.then(|| {
                (
                    "the robot failed its work too many times in a row and is given no new \
                     work, work ordered for it included — find why, then release its breaker"
                        .to_owned(),
                    BTreeMap::new(),
                )
            });
            self.stand_robot_alarm(
                BREAKER_TRIPPED_CODE,
                input.robot_id,
                AlarmGrade::Warning,
                text,
            );
        }
    }

    /// Stands [`POSITION_IMPLAUSIBLE_CODE`] on each robot whose word on where it is does
    /// not add up, and lets it down on one whose place is believed again, or which a person
    /// released. A silent robot's stands until then: the doubt is its last word's.
    pub(super) fn signal_place_doubts(&mut self, inputs: &[RobotInput]) {
        for input in inputs {
            let doubt = input.placing.doubt.as_ref();
            let grade = if doubt.is_some_and(|doubt| doubt.lasting) {
                AlarmGrade::Danger
            } else {
                AlarmGrade::Warning
            };
            let text = doubt.map(|doubt| {
                let what = match doubt.variant {
                    "jumped" => "is farther from its last place than it can drive in the time",
                    "moved" => "is not where it was before it or the fleet started",
                    _ => "moves on while it says it stands",
                };
                let place = |(x, y): (f64, f64)| format!("{x:.1}, {y:.1}");
                let todo = if doubt.lasting {
                    "check its localization, then release it"
                } else {
                    "it is sent nowhere until its place holds"
                };
                (
                    format!("the robot {what} — {todo}"),
                    alarm_params([
                        ("variant", doubt.variant.to_owned()),
                        ("last", place(doubt.from)),
                        ("said", place(doubt.to)),
                        ("times", doubt.times.to_string()),
                    ]),
                )
            });
            self.stand_robot_alarm(POSITION_IMPLAUSIBLE_CODE, input.robot_id, grade, text);
        }
    }

    /// Whether this tick's judgement lets the fleet give `robot` new work.
    pub(super) fn takes_work(&self, robot: Uuid) -> bool {
        self.readiness.get(&robot).is_none_or(Readiness::takes_work)
    }

    /// Raises and clears the alarms of this tick's judgement. A silent robot's
    /// stand as they are: what the fleet holds of it is the last thing it said.
    pub(super) fn signal_readiness(&mut self, inputs: &[RobotInput]) {
        let now = self.clock.sim_time_ms();
        let robots: HashSet<Uuid> = inputs.iter().map(|i| i.robot_id).collect();
        self.clock_frames.retain(|robot, _| robots.contains(robot));
        for input in inputs {
            if input.silent {
                continue;
            }
            let Some(readiness) = self.readiness.get(&input.robot_id).cloned() else {
                continue;
            };
            let source = input.robot_id.to_string();

            let contract = readiness.unready.iter().find_map(|u| match u {
                Unready::Contract(version) => Some(*version),
                _ => None,
            });
            let alarm = contract.map(|version| {
                Alarm::new(
                    CONTRACT_UNSUPPORTED_CODE,
                    AlarmGrade::Warning,
                    "the robot speaks a conduit contract this fleet gives no work to \
                     — update the robot or the fleet so they match",
                    &source,
                    now,
                )
                .with_params(alarm_params([
                    ("contract", version.to_string()),
                    (
                        "accepted",
                        probe_fleet_interface::CONTRACT_VERSION.to_string(),
                    ),
                ]))
            });
            self.stand_alarm(CONTRACT_UNSUPPORTED_CODE, &source, alarm);

            self.signal_clock(input.robot_id, &readiness, &source);

            let alarm = readiness.offset_mismatch.map(|(robot, fleet)| {
                Alarm::new(
                    UTC_OFFSET_MISMATCH_CODE,
                    AlarmGrade::Caution,
                    "the robot keeps local time at another UTC offset than the fleet host \
                     — its logs read off by the difference; set its time zone",
                    &source,
                    now,
                )
                .with_params(alarm_params([
                    ("robot", utc_offset_text(robot)),
                    ("fleet", utc_offset_text(fleet)),
                ]))
            });
            self.stand_alarm(UTC_OFFSET_MISMATCH_CODE, &source, alarm);

            let alarm = (!readiness.missing.is_empty()).then(|| {
                Alarm::new(
                    CAPABILITY_MISSING_CODE,
                    AlarmGrade::Warning,
                    "the roster gives the robot a fitted capability it does not announce \
                     — work that needs it waits; fit it or correct the roster",
                    &source,
                    now,
                )
                .with_params(alarm_params([(
                    "capabilities",
                    readiness.missing.join(", "),
                )]))
            });
            self.stand_alarm(CAPABILITY_MISSING_CODE, &source, alarm);
            self.signal_roster_apart(input, &source);

            let alarm =
                (readiness.unannounced && !self.announcing_soon(input.robot_id)).then(|| {
                    Alarm::new(
                        ROBOT_NOT_ANNOUNCED_CODE,
                        AlarmGrade::Warning,
                        "the robot has booted and has not announced itself in time, so the fleet \
                     cannot tell what it speaks or has fitted — work that needs a fitted \
                     capability waits, and what it restored is not judged. Check its agent \
                     and its connection to the fleet",
                        &source,
                        now,
                    )
                });
            self.stand_alarm(ROBOT_NOT_ANNOUNCED_CODE, &source, alarm);

            let expected = readiness.unready.iter().find_map(|u| match u {
                Unready::Payload { expected } => Some(*expected),
                _ => None,
            });
            let alarm = expected.map(|expected| self.mismatch_alarm(input, expected, now));
            self.stand_alarm(PAYLOAD_MISMATCH_CODE, &source, alarm);
        }
    }

    /// That `input`'s robot reads otherwise than the fleet, which `expected` a payload aboard or
    /// none, with the slot that is of where it works by slots.
    fn mismatch_alarm(&self, input: &RobotInput, expected: bool, now: u64) -> Alarm {
        let variant = if expected { "missing" } else { "unexpected" };
        let mut params = alarm_params([("variant", variant.to_owned())]);
        let slot = self.slot_apart(input.robot_id);
        let slot = slot.filter(|(_, of_slot)| *of_slot == expected);
        params.extend(slot.map(|(slot, _)| ("slot".to_owned(), slot.to_owned())));
        Alarm::new(
            PAYLOAD_MISMATCH_CODE,
            AlarmGrade::Warning,
            "the robot's load sensor disagrees with the payload the fleet expects aboard — it is given no new work until a person settles it",
            input.robot_id.to_string(),
            now,
        )
        .with_params(params)
    }

    /// Raises and clears the alarms of what `input`'s robot says it carries, and in which
    /// slots, against its model as the roster has it.
    fn signal_roster_apart(&mut self, input: &RobotInput, source: &str) {
        let alarm = self.unlisted_loads_alarm(input);
        self.stand_alarm(LOAD_TYPE_UNLISTED_CODE, source, alarm);
        let alarm = self.deck_alarm(input);
        self.stand_alarm(DECK_MISMATCH_CODE, source, alarm);
    }

    /// [`LOAD_TYPE_UNLISTED_CODE`] for `input`'s robot if it handles, by its own word, not
    /// all of the declared payloads that its model takes.
    fn unlisted_loads_alarm(&self, input: &RobotInput) -> Option<Alarm> {
        let announce = input.handover.announce.as_ref()?;
        let listed = announce.load_types.as_ref()?;
        let declared = self.payload_facts.declared.as_ref()?.keys();
        let unlisted: Vec<&str> = declared
            .filter(|payload| self.payload_facts.carries(input.robot_id, payload))
            .filter(|payload| !Self::handles_load(input, payload))
            .map(String::as_str)
            .collect();
        let alarm = Alarm::new(
            LOAD_TYPE_UNLISTED_CODE,
            AlarmGrade::Warning,
            "the robot does not list a payload its model takes by the roster among the loads it \
             handles — work with that payload is not given to it, other work is; add the type \
             to the robot's load sets, or correct what the slots of its model take",
            input.robot_id.to_string(),
            self.clock.sim_time_ms(),
        );
        (!unlisted.is_empty()).then(|| {
            alarm.with_params(alarm_params([
                ("payloads", unlisted.join(", ")),
                ("listed", listed.join(", ")),
            ]))
        })
    }

    /// Raises or clears the clock alarm of `robot` on a new frame, and leaves
    /// it as it stands on the frame already judged.
    ///
    /// The alarm takes a level on two frames in a row. One frame that waited on
    /// its way, such as a retained one met on connecting, reads as a clock off by
    /// that wait, and the next frame says otherwise. Holding the robot back from
    /// work takes one frame, as the next one releases it.
    fn signal_clock(&mut self, robot: Uuid, readiness: &Readiness, source: &str) {
        let Some(reading) = readiness.clock else {
            self.clock_frames.remove(&robot);
            self.stand_alarm(CLOCK_OFF_CODE, source, None);
            return;
        };
        let previous = self.clock_frames.insert(robot, reading);
        if previous.is_some_and(|p| p.heard_ms == reading.heard_ms) {
            return;
        }
        let level = previous.map_or(ClockLevel::Ok, |p| p.level.min(reading.level));
        let (grade, variant) = match level {
            ClockLevel::Ok => {
                self.stand_alarm(CLOCK_OFF_CODE, source, None);
                return;
            }
            ClockLevel::Warn => (AlarmGrade::Caution, "warn"),
            ClockLevel::Error => (AlarmGrade::Warning, "error"),
        };
        let alarm = Alarm::new(
            CLOCK_OFF_CODE,
            grade,
            "the robot's clock stands off the fleet's \
                 — Solution resyncs its host past the error tolerance; still past it \
                 after three minutes, it is given no new work",
            source,
            self.clock.sim_time_ms(),
        )
        .with_params(alarm_params([
            ("variant", variant.to_owned()),
            ("offset_ms", reading.skew_ms.to_string()),
        ]));
        self.stand_alarm(CLOCK_OFF_CODE, source, Some(alarm));
    }

    /// Raises `alarm` for `source` under `code` from the control plane, or
    /// clears what stands there when there is none.
    pub(super) fn stand_alarm(&mut self, code: &str, source: &str, alarm: Option<Alarm>) {
        let now = self.clock.sim_time_ms();
        let transition = match alarm {
            Some(alarm) => self.alarms.raise(alarm.with_origin(AlarmOrigin::Control)),
            None => self.alarms.clear(&AlarmCode::new(code), source, now),
        };
        if let Some(t) = transition {
            self.emit_alarm_transition(t);
        }
    }

    /// The standing active-alarm set across the fleet — what the always-on alarm
    /// panel shows. Borrowed for the wire layer to project into
    /// `FleetUpdate.alarms`. See ADR-054.
    pub fn active_alarms(&self) -> impl Iterator<Item = &Alarm> {
        self.alarms.active_alarms()
    }

    /// The highest active alarm grade for one robot, or `None` if it has none —
    /// the per-robot roster grade. See ADR-054.
    #[must_use]
    pub fn robot_alarm_grade(&self, robot_id: Uuid) -> Option<AlarmGrade> {
        self.alarms.highest_grade_for_source(&robot_id.to_string())
    }
}

/// An offset from UTC in seconds east as a person reads it: `+09:00`.
fn utc_offset_text(seconds: i32) -> String {
    let sign = if seconds < 0 { '-' } else { '+' };
    let minutes = seconds.unsigned_abs() / 60;
    format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60)
}

/// Translate a robot's reported alarm (contract types) into the domain [`Alarm`]
/// the `AlarmManager` holds. See ADR-054.
///
/// The contract carries its own `AlarmGrade`/`AlarmRecovery` (the contract crate
/// takes no `probe-robot` dependency), so the fleet maps them here — one place,
/// so a new grade cannot drift between the two enums unnoticed.
fn to_domain_alarm(source: &str, reported: &ReportedAlarm, now_ms: u64) -> Alarm {
    Alarm::new(
        reported.code.clone(),
        wire_grade_to_domain(reported.grade),
        reported.message.clone(),
        source,
        now_ms,
    )
    .with_recovery(wire_recovery_to_domain(reported.recovery))
    .with_category(category_name(reported.category))
    .with_params(reported.params.clone())
}

/// The wire spelling of a reported alarm's classification; a robot that does not
/// say is filed under `other`, as the contract states (ADR-079 D5).
fn category_name(category: Option<WireAlarmCategory>) -> String {
    serde_json::to_value(category.unwrap_or(WireAlarmCategory::Other))
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| "other".to_owned())
}

// The catch-all repeats an explicit arm's body on purpose: the mapping is total
// today, and the `_` exists only for the `#[non_exhaustive]` future. Merging it
// into that arm would hide which grade the fallback chose.
#[allow(clippy::match_same_arms)]
fn wire_grade_to_domain(grade: WireAlarmGrade) -> AlarmGrade {
    match grade {
        WireAlarmGrade::Caution => AlarmGrade::Caution,
        WireAlarmGrade::Warning => AlarmGrade::Warning,
        WireAlarmGrade::Danger => AlarmGrade::Danger,
        WireAlarmGrade::Emergency => AlarmGrade::Emergency,
        WireAlarmGrade::Critical => AlarmGrade::Critical,
        // The contract enum is `#[non_exhaustive]`; a future grade this fleet
        // build does not know reads as `Warning` — a non-stop caution that still
        // surfaces on the panel rather than being silently dropped or over-stopped.
        _ => AlarmGrade::Warning,
    }
}

// Same reason as `wire_grade_to_domain`: the `_` arm names its fallback.
#[allow(clippy::match_same_arms)]
fn wire_recovery_to_domain(recovery: WireAlarmRecovery) -> AlarmRecovery {
    match recovery {
        WireAlarmRecovery::Auto => AlarmRecovery::Auto,
        WireAlarmRecovery::Manual => AlarmRecovery::Manual,
        WireAlarmRecovery::None => AlarmRecovery::None,
        // `#[non_exhaustive]` — an unknown recovery kind falls back to `Auto`
        // (assume self-clearing rather than sending a person on a false errand).
        _ => AlarmRecovery::Auto,
    }
}

impl HistorySink {
    /// The alarm code standing while this sink is not taking writes.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::RewindTail => "fleet_rewind_tail_stalled",
            Self::Recording => "fleet_recording_stalled",
            Self::OpsIndex => "fleet_ops_index_stalled",
        }
    }

    fn message(self) -> &'static str {
        match self {
            Self::RewindTail => {
                "the live rewind tail (Redis) is not taking frames — the latest minutes cannot \
                 be replayed and readers of the event stream miss this span; the recording and \
                 the order ledger are unaffected. Check Redis memory against the stream's \
                 retention; it clears once the stream takes writes again"
            }
            Self::Recording => {
                "the rewind recording is not taking frames — this span is missing from the \
                 seekable history. Check the segment directory (disk space, permissions); a \
                 recorder stopped by a write error resumes only when the fleet restarts"
            }
            Self::OpsIndex => {
                "the ops history index is not taking events — the daily counts and lists miss \
                 this span. Check the index database file (disk space, permissions); it clears \
                 once events are indexed again"
            }
        }
    }
}

#[cfg(test)]
mod tests;
