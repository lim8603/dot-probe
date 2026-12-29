//! The end of an order: reporting it upstream, its ledger rows, and finished orders
//! leaving memory.

#[cfg(test)]
use super::HashMap;
use super::withdrawals::Withdrawn;
use super::{
    Alarm, AlarmGrade, AlarmOrigin, AlarmRecovery, BTreeMap, CancelKind, ENDED_TASK_RETENTION,
    EndReason, Ending, FleetCore, HashSet, HeldOutcome, Hold, HostOrderState, LedgerStamp, Mission,
    MissionId, OrderId, OrderLedgerRow, OrderOutcome, OrderRecord, OrderState, OrderStatusReport,
    PayloadPlace, ProbeEvent, ProcessOutcome, Redirect, Retirement, RobotInput, SOFTWARE_UPDATE,
    TERMINAL_ORDER_RETENTION, Uuid, alarm_params, order_alarm,
};
use super::{Grounds, Located, PayloadEvidence};
use probe_host_interface::{HostPayloadGrounds, HostPayloadLocation};
use std::borrow::Cow;

/// An order's bindings as its ledger row keeps them: the robot of each mission
/// and task for the robots that cannot recover a binding on their own, the
/// robot of each update hold, which no robot reports, the robot the order
/// named for each of its missions whatever that robot's channel, the holds and
/// redirects of its missions, those taken away that wait for their robots, and why it began
/// to end.
#[derive(Debug, serde::Serialize)]
struct LedgerBindings<'a> {
    missions: BTreeMap<String, String>,
    tasks: BTreeMap<String, String>,
    /// A robot that has not started the work has nothing to report it by, so
    /// the name is kept here rather than left to the robot. Left out when
    /// empty, so the rows of orders that named no robot read as before.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    named: BTreeMap<String, String>,
    holds: BTreeMap<String, &'a Hold>,
    redirects: BTreeMap<String, &'a Redirect>,
    /// The missions taken away and the robots that may still have some of them. Left out
    /// when empty.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    withdrawn: BTreeMap<String, &'a Withdrawn>,
    /// The missions that are to stop and wait for where their payload is to go
    /// ([`FleetCore::to_wait`]). Left out when empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    to_wait: Vec<String>,
    /// The missions whose drive is out to where the payload is not to go any more
    /// ([`FleetCore::to_turn`]). Left out when empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    to_turn: Vec<String>,
    /// The holds that missions went on from, whose order is not wanted any more
    /// ([`FleetCore::winding_up`]). Left out when empty.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    winding_up: BTreeMap<String, &'a Hold>,
    /// How often the missions were given out again, who failed them and who is left out of
    /// them. Left out when empty.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    given_again: BTreeMap<String, &'a super::given_again::GivenAgain>,
    /// Why the order began to end and where its payload was, noted where a
    /// mission of it ended with others still going: no robot reports why
    /// another robot's mission ended. Left out until then.
    #[serde(skip_serializing_if = "Option::is_none")]
    ending: Option<&'a Ending>,
}

/// Feeds what is written to it into a hasher, to hash a value as its JSON with
/// no string built.
struct Hashed<'a>(&'a mut std::collections::hash_map::DefaultHasher);

impl FleetCore {
    /// Every order the core holds, shaped for the ledger (ADR-077). Only the
    /// bindings of robots that cannot rebuild them are kept (see
    /// `self_recovering`).
    #[must_use]
    pub fn order_ledger_rows(&self, inputs: &[RobotInput]) -> Vec<OrderLedgerRow> {
        let self_recovering = Self::self_recovering(inputs);
        self.orders
            .records()
            .iter()
            .map(|record| self.ledger_row(record, &self_recovering))
            .collect()
    }

    /// Those of `orders` the core holds, shaped for the ledger as
    /// [`Self::order_ledger_rows`] shapes them, oldest first.
    #[must_use]
    pub fn order_ledger_rows_of(
        &self,
        inputs: &[RobotInput],
        orders: &HashSet<Uuid>,
    ) -> Vec<OrderLedgerRow> {
        let self_recovering = Self::self_recovering(inputs);
        self.orders
            .records()
            .iter()
            .filter(|record| orders.contains(&record.order().id().as_uuid()))
            .map(|record| self.ledger_row(record, &self_recovering))
            .collect()
    }

    /// Every order the core holds with its [`LedgerStamp`], oldest first: an
    /// order whose stamp is the one it had when its row was last shaped has that
    /// row still, so only the others need shaping again.
    #[must_use]
    pub fn order_ledger_stamps(&self, inputs: &[RobotInput]) -> Vec<(Uuid, LedgerStamp)> {
        use std::hash::{Hash as _, Hasher as _};
        let self_recovering = Self::self_recovering(inputs);
        self.orders
            .records_with_revisions()
            .map(|(record, revision)| {
                let mut missions = std::collections::hash_map::DefaultHasher::new();
                for id in record.missions() {
                    self.missions.revision_of(*id).hash(&mut missions);
                }
                let mut bindings = std::collections::hash_map::DefaultHasher::new();
                let written = serde_json::to_writer(
                    Hashed(&mut bindings),
                    &self.ledger_bindings(record, &self_recovering),
                );
                // Bindings that cannot be written are shaped again every time.
                let bindings =
                    written.map_or_else(|_| revision.wrapping_add(1), |()| bindings.finish());
                let stamp = LedgerStamp {
                    record: revision,
                    missions: missions.finish(),
                    bindings,
                };
                (record.order().id().as_uuid(), stamp)
            })
            .collect()
    }

    /// `record`'s order shaped for the ledger.
    fn ledger_row(&self, record: &OrderRecord, self_recovering: &HashSet<Uuid>) -> OrderLedgerRow {
        let order = record.order();
        let missions: Vec<&Mission> = record
            .missions()
            .iter()
            .filter_map(|id| self.missions.of_id(*id))
            .collect();
        OrderLedgerRow {
            order_id: order.id().as_uuid(),
            external_id: record.external_id().to_owned(),
            source: order.source(),
            state: order.state(),
            cancel_kind: order.cancellation(),
            record: serde_json::to_value(record).unwrap_or_default(),
            missions: serde_json::to_value(&missions).unwrap_or_default(),
            bindings: serde_json::to_value(self.ledger_bindings(record, self_recovering))
                .unwrap_or_default(),
            moves: missions
                .iter()
                .flat_map(|mission| super::payload_moves::moves_of(order, mission))
                .collect(),
        }
    }

    /// The bindings of `record`'s order as its ledger row keeps them.
    fn ledger_bindings(
        &self,
        record: &OrderRecord,
        self_recovering: &HashSet<Uuid>,
    ) -> LedgerBindings<'_> {
        let mission_ids = record.missions();
        let missions = mission_ids
            .iter()
            .filter_map(|id| {
                self.mission_robot
                    .get(id)
                    .filter(|_| {
                        self.kept_for_robot.contains(id)
                            || self.missions.of_id(*id).is_some_and(Self::under_way)
                    })
                    .map(|robot| (id.to_string(), robot.to_string()))
            })
            .collect();
        let tasks = mission_ids
            .iter()
            .filter_map(|id| self.missions.of_id(*id))
            .flat_map(|m| m.dag().tasks())
            .filter_map(|task| {
                let task_id = task.id().as_uuid();
                self.task_robot
                    .get(&task_id)
                    .filter(|robot| {
                        task.task_type() == SOFTWARE_UPDATE || !self_recovering.contains(robot)
                    })
                    .map(|robot| (task_id.to_string(), robot.to_string()))
            })
            .collect();
        let named = mission_ids
            .iter()
            .filter(|id| self.named_missions.contains(id))
            .filter_map(|id| {
                self.mission_robot
                    .get(id)
                    .map(|robot| (id.to_string(), robot.to_string()))
            })
            .collect();
        // Kept whatever the robot: a restart must not unlock a robot that may
        // carry the payload.
        let holds = mission_ids
            .iter()
            .filter_map(|id| self.held.get(id).map(|hold| (id.to_string(), hold)))
            .collect();
        let redirects = mission_ids
            .iter()
            .filter_map(|id| self.redirects.get(id).map(|r| (id.to_string(), r)))
            .collect();
        let withdrawn = mission_ids
            .iter()
            .filter_map(|id| self.withdrawn.get(id).map(|w| (id.to_string(), w)))
            .collect();
        let to_wait = mission_ids.iter().filter(|id| self.to_wait.contains(id));
        let to_turn = mission_ids.iter().filter(|id| self.to_turn.contains(id));
        let winding_up = mission_ids
            .iter()
            .filter_map(|id| self.winding_up.get(id).map(|hold| (id.to_string(), hold)))
            .collect();
        let given_again = mission_ids
            .iter()
            .filter_map(|id| self.given_again.get(id).map(|g| (id.to_string(), g)))
            .collect();
        LedgerBindings {
            missions,
            tasks,
            named,
            holds,
            redirects,
            withdrawn,
            to_wait: to_wait.map(MissionId::to_string).collect(),
            to_turn: to_turn.map(MissionId::to_string).collect(),
            winding_up,
            given_again,
            ending: self.endings.get(&record.order().id()),
        }
    }

    /// Fails where an order's ledger row changed while its stamp stood, read
    /// against the tick before. Every tick of every test of this crate goes
    /// through it, so a way of changing an order that leaves its stamp is found
    /// by whichever test takes that way.
    #[cfg(test)]
    pub(super) fn witness_ledger(&mut self, inputs: &[RobotInput]) {
        let Some(witness) = self.ledger_witness.take() else {
            return;
        };
        let stamps = self.order_ledger_stamps(inputs);
        let rows = self.order_ledger_rows(inputs);
        assert_eq!(stamps.len(), rows.len(), "a stamp for each row");
        let mut now = HashMap::with_capacity(rows.len());
        for ((order, stamp), row) in stamps.into_iter().zip(rows) {
            assert_eq!(order, row.order_id, "stamps and rows in one order");
            if let Some((before, held)) = witness.get(&order)
                && *before == stamp
            {
                assert!(
                    *held == row,
                    "order {order}: its ledger row changed while its stamp stood\nbefore {held:?}\nnow {row:?}"
                );
            }
            now.insert(order, (stamp, row));
        }
        self.ledger_witness = Some(now);
    }

    /// Retire finished orders only once the ledger writer reports them
    /// committed ([`retire_finished`](Self::retire_finished)), instead of by
    /// count. For a core whose order changes go to a ledger.
    pub fn retire_on_commit(&mut self) {
        self.retirement = Retirement::OnCommit;
    }

    /// Let go of what only served work that is over (ADR-077 ⑧).
    ///
    /// With [`retire_on_commit`](Self::retire_on_commit), the finished orders in
    /// `committed` leave (to the console's recent window); the ledger answers for
    /// them from here on. Then every finished mission no held order names leaves
    /// with its robot pins, and so do its task pins.
    ///
    /// Called between ticks, not inside one: a mission that finished in the last
    /// tick has had its events described for the console by then.
    pub fn retire_finished(&mut self, committed: &[Uuid]) {
        if self.retirement == Retirement::OnCommit && !committed.is_empty() {
            let ids: HashSet<Uuid> = committed.iter().copied().collect();
            for record in self.orders.retire(&ids) {
                if self.recent.len() == TERMINAL_ORDER_RETENTION {
                    self.recent.pop_front();
                }
                self.recent.push_back(record);
            }
        }
        let named: HashSet<MissionId> = self
            .orders
            .records()
            .iter()
            .flat_map(|r| r.missions().iter().copied())
            .collect();
        let gone = self
            .missions
            .take_where(|mission| mission.state().is_terminal() && !named.contains(&mission.id()));
        for mission in gone {
            let id = mission.id();
            self.mission_robot.remove(&id);
            self.named_missions.remove(&id);
            self.kept_for_robot.remove(&id);
            self.never_picked_up.remove(&id);
            self.given_again.remove(&id);
            if let Some(unclaimed) = &mut self.unclaimed {
                unclaimed.missions.remove(&id);
            }
            for task in mission.dag().tasks() {
                let task = task.id().as_uuid();
                self.task_robot.remove(&task);
                self.forget_task_notes(task);
                self.note_ended_tasks([task]);
            }
        }
    }

    /// Forget what the fleet noted against `task` while it ran: why it failed,
    /// whether it failed before it started, the links it keeps off for a door
    /// or a switched-off link, the cancels out for it and the robot giving way
    /// for it. A task that ends leaves none of it behind, and one that runs
    /// again under the same id, resumed from a hold, starts without it.
    pub(super) fn forget_task_notes(&mut self, task: Uuid) {
        self.failure_causes.remove(&task);
        self.failed_unstarted.remove(&task);
        self.door_detours.remove(&task);
        self.reroutes.remove(&task);
        self.forget_cancels(task);
        self.giving_way.retain(|_, held| *held != task);
    }

    /// Remember `tasks` as ended work, so a robot still reporting one is told
    /// to stop. The oldest are forgotten past [`ENDED_TASK_RETENTION`]. A
    /// course change one's cancel made stands from now (see
    /// [`Self::settle_course_change`]): forgotten, the task would not keep a
    /// later stop of it from undoing the change.
    pub(super) fn note_ended_tasks(&mut self, tasks: impl IntoIterator<Item = Uuid>) {
        let tasks: Vec<Uuid> = tasks.into_iter().collect();
        for change in self.changed_at.values_mut() {
            if change.by.is_some_and(|by| tasks.contains(&by)) {
                change.by = None;
            }
        }
        let (order, set) = &mut self.ended_tasks;
        for task in tasks {
            if !set.insert(task) {
                continue;
            }
            order.push_back(task);
            if order.len() > ENDED_TASK_RETENTION
                && let Some(old) = order.pop_front()
            {
                set.remove(&old);
            }
        }
    }

    /// Report an order's fate to the upstream that submitted it — the host-drain
    /// path's step, not the console's (a console order's submitter is the human
    /// reading the returned [`ProcessOutcome`], with no host to notify).
    pub(super) fn report_outcome(&mut self, external_id: &str, outcome: &ProcessOutcome) {
        match outcome {
            ProcessOutcome::Accepted { order_id, .. } => {
                self.report_upstream(external_id, *order_id, HostOrderState::Processing, None);
            }
            ProcessOutcome::Rejected { order_id, reason } => {
                let sim_time_ms = self.clock.sim_time_ms();
                self.send_report(&OrderStatusReport::rejected(
                    external_id,
                    order_id.as_uuid(),
                    (*reason).into(),
                    sim_time_ms,
                ));
            }
            ProcessOutcome::Failed { order_id, detail } => {
                self.report_upstream(
                    external_id,
                    *order_id,
                    HostOrderState::Failed,
                    Some(detail.clone()),
                );
            }
        }
    }

    /// Note an order that ended badly: on the timeline **alongside** the
    /// order's `OrderFailed`, with the grade its cause earns and the sentence the
    /// console words, but not counted as an alarm (see [`order_alarm`]).
    pub(super) fn note_order_event(
        &mut self,
        order_id: OrderId,
        code: &str,
        grade: &str,
        message: String,
        params: BTreeMap<String, String>,
    ) {
        self.note_event(&order_id.to_string(), code, grade, message, params);
    }

    /// Appends a one-off fact about `source` as an `AlarmRaised` that does not
    /// stand: the control plane's own judgement, not a robot report (ADR-055).
    pub(super) fn note_event(
        &mut self,
        source: &str,
        code: &str,
        grade: &str,
        message: String,
        params: BTreeMap<String, String>,
    ) {
        let envelope = self.envelope();
        self.append(ProbeEvent::AlarmRaised {
            envelope,
            source: source.to_owned(),
            alarm_code: code.to_owned(),
            grade: grade.to_owned(),
            message,
            origin: AlarmOrigin::Control.as_str().to_owned(),
            params,
            standing: false,
        });
    }

    /// Keeps the alarms that stand on orders for what became of their work.
    pub(super) fn signal_orders(&mut self, inputs: &[RobotInput]) {
        self.signal_order_holds();
        self.signal_work_not_done(inputs);
    }

    /// Stand one alarm per order with a held mission, and the deadline alarm
    /// for one that overran and is held, or waits for its robot's word; clear them once
    /// nothing of the order is held (resumed, settled, withdrawn or sent on) or waits.
    /// A person decides how a hold ends, but no reset releases it, so both read `Auto`.
    pub(super) fn signal_order_holds(&mut self) {
        // order -> (external id, held as a restart suspect, held over its deadline)
        let mut held: BTreeMap<OrderId, (String, bool, bool)> = BTreeMap::new();
        for (mission, hold) in &self.held {
            let Some(record) = self.orders.record_of_mission(*mission) else {
                continue;
            };
            let entry = held
                .entry(record.order().id())
                .or_insert_with(|| (record.external_id().to_owned(), false, false));
            entry.1 |= hold.cause == EndReason::RestartSuspect;
            entry.2 |= hold.cause == EndReason::DeadlineExceeded
                || hold.outcome == HeldOutcome::DeadlineExceeded;
        }
        // Order -> external id.
        let mut overdue_waits: BTreeMap<OrderId, String> = BTreeMap::new();
        for mission in self.overdue_withdrawn() {
            if let Some(record) = self.orders.record_of_mission(mission) {
                overdue_waits.insert(record.order().id(), record.external_id().to_owned());
            }
        }
        let stale: Vec<(String, String)> = self
            .alarms
            .active_alarms()
            .filter(|a| {
                matches!(
                    a.code.as_str(),
                    order_alarm::HELD_CODE | order_alarm::DEADLINE_CODE
                )
            })
            .filter(|a| !held.keys().any(|order| order.to_string() == a.source))
            .filter(|a| {
                a.code.as_str() != order_alarm::DEADLINE_CODE
                    || !overdue_waits.keys().any(|o| o.to_string() == a.source)
            })
            .map(|a| (a.code.to_string(), a.source.clone()))
            .collect();
        for (code, source) in stale {
            self.stand_alarm(&code, &source, None);
        }
        let now = self.clock.sim_time_ms();
        for (order_id, (external_id, restart_suspect, overdue)) in held {
            let source = order_id.to_string();
            let mut params = alarm_params([("order", external_id.clone())]);
            let message = if restart_suspect {
                params.insert("variant".to_owned(), "restart_suspect".to_owned());
                format!(
                    "Order {external_id} was under way when the fleet runs before kept dying — check it, then resume or settle it"
                )
            } else {
                format!(
                    "The robot of order {external_id} stopped while it may carry the payload — resume or settle it"
                )
            };
            let alarm = Alarm::new(
                order_alarm::HELD_CODE,
                AlarmGrade::Warning,
                message,
                &source,
                now,
            )
            .with_params(params)
            .with_recovery(AlarmRecovery::Auto);
            self.stand_alarm(order_alarm::HELD_CODE, &source, Some(alarm));
            let deadline = overdue.then(|| overdue_alarm(&external_id, &source, now));
            self.stand_alarm(order_alarm::DEADLINE_CODE, &source, deadline);
        }
        for (order_id, external_id) in overdue_waits {
            let source = order_id.to_string();
            let alarm = overdue_alarm(&external_id, &source, now);
            self.stand_alarm(order_alarm::DEADLINE_CODE, &source, Some(alarm));
        }
        self.signal_payload_identities();
    }

    /// Report an order's state to the upstream system (best effort).
    pub(super) fn report_upstream(
        &mut self,
        external_id: &str,
        order_id: OrderId,
        state: HostOrderState,
        detail: Option<String>,
    ) {
        self.report_ended(external_id, order_id, state, detail, None);
    }

    /// Report an order's state with why it ended and where its payload is.
    pub(super) fn report_ended(
        &mut self,
        external_id: &str,
        order_id: OrderId,
        state: HostOrderState,
        detail: Option<String>,
        ending: Option<Ending>,
    ) {
        let sim_time_ms = self.clock.sim_time_ms();
        // Read at report time rather than passed in: every caller of this would
        // otherwise have to remember to look the missions up, and the one that
        // forgot would report an order with no legs.
        let mission_ids = self
            .orders
            .missions_of(order_id)
            .iter()
            .map(MissionId::as_uuid)
            .collect();
        let mut report =
            OrderStatusReport::new(external_id, order_id.as_uuid(), state, sim_time_ms)
                .with_missions(mission_ids);
        if let Some(ending) = ending {
            report = self.with_ending_of(report, ending);
        }
        report.detail = detail;
        self.send_report(&report);
    }

    /// `report` saying why its order ended, where its payload is and how that is known,
    /// and the handshake it ended on.
    fn with_ending_of(&self, report: OrderStatusReport, ending: Ending) -> OrderStatusReport {
        let (location, grounds) = self.host_payload(&ending.at);
        report
            .with_fleet_reason(ending.code())
            .with_ending(ending.reason.and_then(EndReason::told), Some(location))
            .with_payload_grounds(grounds)
            .with_equipment_failure(ending.equipment)
    }

    /// `at` as the upstream hears it. For a payload aboard, the node is the one its robot
    /// stands at now, wherever it stood when the payload was found there.
    pub(super) fn host_payload(
        &self,
        at: &Located,
    ) -> (HostPayloadLocation, Option<HostPayloadGrounds>) {
        let node_id = match at.place {
            PayloadPlace::OnRobot { robot } => self.stands_at(robot),
            _ => None,
        };
        let grounds = (node_id.is_some() || at.grounds.is_some()).then(|| HostPayloadGrounds {
            node_id,
            evidence: at.grounds.map(|g| g.evidence.into()),
            known_at_ms: at.grounds.and_then(|g| g.known_at_ms),
        });
        (at.place.clone().into(), grounds)
    }

    /// The route node nearest where `robot` stands now; `None` while that is not known or
    /// no world is in.
    pub(super) fn stands_at(&self, robot: Uuid) -> Option<String> {
        let &(x, y) = self.places_now.get(&robot)?;
        let node = self.world.as_ref()?.nearest_node_id(x, y)?;
        Some(node.to_owned())
    }

    /// Notes where each robot in `inputs` says it stands now.
    pub(super) fn read_places_now(&mut self, inputs: &[RobotInput]) {
        self.places_now.clear();
        let heard = inputs.iter().filter(|i| !i.silent);
        self.places_now
            .extend(heard.filter_map(|i| Some((i.robot_id, i.place_now()?))));
    }

    /// Note why the order of `mission_id` is ending and where its payload is,
    /// unless a reason was noted first: the first cause is why it ended. The
    /// place is judged now, before the mission's tasks are cancelled.
    pub(super) fn note_ending(&mut self, mission_id: MissionId, reason: EndReason) {
        let Some(order_id) = self
            .orders
            .record_of_mission(mission_id)
            .map(|r| r.order().id())
        else {
            return;
        };
        if self.endings.contains_key(&order_id) {
            return;
        }
        let at = self.ending_place(mission_id);
        let equipment = self
            .missions
            .iter()
            .find(|m| m.id() == mission_id)
            .and_then(|m| crate::payload_hold::reported_handshake(m, &self.handshake_failures))
            .map(|(step, report)| crate::payload_hold::host_equipment_failure(step, report));
        self.endings.insert(
            order_id,
            Ending {
                reason: Some(reason),
                at,
                equipment,
            },
        );
    }

    /// Where the payload of `mission_id` is as it ends without being held:
    /// the progress judgement, or the pickup when no robot took it.
    fn ending_place(&self, mission_id: MissionId) -> Located {
        let Some(mission) = self.missions.iter().find(|m| m.id() == mission_id) else {
            return Located::unknown();
        };
        if self.drop_not_aboard(mission) {
            return Located::unknown();
        }
        let robot = self.mission_robot.get(&mission_id).copied();
        let judged = crate::payload_hold::judge_reported(
            mission,
            robot.unwrap_or_else(Uuid::nil),
            &self.failed_unstarted,
            &self.handshake_failures,
            robot.and_then(|robot| self.reads_at_failed_handshake(robot, mission)),
        );
        match judged.at.place {
            PayloadPlace::OnRobot { .. } if robot.is_none() => Located::unknown(),
            _ => judged.at.since(self.wall_ms()),
        }
    }

    /// Where an order's payload is as the order ends without being held: that
    /// of its mission a robot took, else of its first.
    pub(super) fn order_place(&self, missions: &[MissionId]) -> Located {
        let mission = missions
            .iter()
            .find(|m| self.mission_robot.contains_key(m))
            .or_else(|| missions.first());
        mission.map_or_else(
            || {
                let place = PayloadPlace::Origin { target: None };
                Located::by(place, Grounds::now(PayloadEvidence::Progress)).since(self.wall_ms())
            },
            |m| self.ending_place(*m),
        )
    }

    /// Where `mission` [picks](crate::payload_hold::picked_at) its payload and where it
    /// [leaves](crate::payload_hold::put_down_at) it.
    pub(super) fn payload_ends(&self, mission: MissionId) -> (Option<String>, Option<String>) {
        let mission = self.missions.of_id(mission);
        let picked = mission.and_then(crate::payload_hold::picked_at);
        let put_down = mission.and_then(crate::payload_hold::put_down_at);
        (picked.map(str::to_owned), put_down.map(str::to_owned))
    }

    /// Hand one status report to the upstream, saying which payload its order names
    /// and which was read; a dead link is logged, not fatal.
    pub(super) fn send_report(&mut self, report: &OrderStatusReport) {
        let mut report = Cow::Borrowed(report);
        if let Some(identity) = self.payload_identity(report.order_id) {
            report.to_mut().payload_identity = Some(identity);
        }
        let Some(host) = self.host.as_mut() else {
            return;
        };
        if let Err(e) = host.report_status(&report) {
            tracing::warn!("status report for {} failed: {e}", report.external_id);
        }
    }

    /// A mission was cancelled at `stage`: drop its robot binding and, if it was the
    /// last of its order, end the order. An order whose every mission was cancelled
    /// ends cancelled, as when the upstream withdraws it: in flight when any of
    /// them was.
    pub(super) fn release_cancelled_mission(&mut self, mission_id: MissionId, stage: CancelKind) {
        if let Some(hold) = self.winding_up.remove(&mission_id) {
            self.end_wound_up(mission_id, &hold, false);
        }
        let carrier = self.mission_robot.remove(&mission_id);
        if let Some(robot) = carrier {
            self.note_payload_left(mission_id, robot);
        }
        if let Some(outcome) = self
            .orders
            .note_mission_cancelled(mission_id, stage == CancelKind::InFlight)
        {
            self.end_order(mission_id, carrier, &outcome);
        }
    }

    /// Announce and report an order that just ended with its last mission,
    /// `mission_id`; `carrier` is the robot that mission had, for a cancelled
    /// order's event.
    pub(super) fn end_order(
        &mut self,
        mission_id: MissionId,
        carrier: Option<Uuid>,
        outcome: &OrderOutcome,
    ) {
        let ending = self.endings.remove(&outcome.order_id);
        if outcome.state == OrderState::Cancelled {
            let kind = self
                .orders
                .records()
                .iter()
                .find(|r| r.order().id() == outcome.order_id)
                .and_then(|r| r.order().cancellation())
                .unwrap_or(CancelKind::InFlight);
            let event = ProbeEvent::OrderCancelled {
                envelope: self.envelope(),
                order_id: outcome.order_id.to_string(),
                kind: kind.name().to_string(),
                robot_id: carrier
                    .filter(|_| kind == CancelKind::InFlight)
                    .map(|id| id.to_string()),
                end_reason: ending.as_ref().and_then(Ending::code),
            };
            self.append(event);
            let sim_time_ms = self.clock.sim_time_ms();
            let mission_ids = self
                .orders
                .missions_of(outcome.order_id)
                .iter()
                .map(MissionId::as_uuid)
                .collect();
            let mut report = OrderStatusReport::cancelled(
                &outcome.external_id,
                outcome.order_id.as_uuid(),
                kind.into(),
                sim_time_ms,
            )
            .with_missions(mission_ids);
            if let Some(ending) = ending {
                report = self.with_ending_of(report, ending);
            }
            self.send_report(&report);
            return;
        }
        let ending = if outcome.state == OrderState::Completed {
            self.completed_ending(mission_id, carrier, ending)
        } else {
            ending
        };
        let end_reason = ending.as_ref().and_then(Ending::code);
        let order_id = outcome.order_id.to_string();
        let envelope = self.envelope();
        // `ProbeEvent` has no partial-completion variant. A half-done order is
        // filed under `OrderFailed` rather than `OrderCompleted` because the
        // operator must notice that some payload did not move — the exact state
        // still rides the fanout row (`OrderLive.state`).
        let event = match outcome.state {
            OrderState::Completed => ProbeEvent::OrderCompleted {
                envelope,
                order_id,
                end_reason,
            },
            OrderState::PartiallyCompleted => ProbeEvent::OrderFailed {
                envelope,
                order_id,
                error: "partially completed".to_string(),
                end_reason,
            },
            _ => ProbeEvent::OrderFailed {
                envelope,
                order_id,
                error: "all missions failed".to_string(),
                end_reason,
            },
        };
        self.append(event);

        // A failed or partial order is noted with a Warning grade: the operator
        // must notice work that did not complete. A completed order notes none.
        let mut said = alarm_params([("order", outcome.external_id.clone())]);
        let reason = ending.as_ref().and_then(|ending| ending.reason);
        said.extend(self.failed_too_often(outcome.order_id, reason));
        match outcome.state {
            OrderState::Completed => {}
            OrderState::PartiallyCompleted => self.note_order_event(
                outcome.order_id,
                order_alarm::PARTIAL_CODE,
                order_alarm::FAILED_GRADE,
                format!("Order {} was only partly completed", outcome.external_id),
                said,
            ),
            _ => self.note_order_event(
                outcome.order_id,
                order_alarm::FAILED_CODE,
                order_alarm::FAILED_GRADE,
                format!("Order {} failed", outcome.external_id),
                said,
            ),
        }

        let host_state = match outcome.state {
            OrderState::Completed => HostOrderState::Completed,
            OrderState::PartiallyCompleted => HostOrderState::PartiallyCompleted,
            _ => HostOrderState::Failed,
        };
        self.report_ended(
            &outcome.external_id,
            outcome.order_id,
            host_state,
            None,
            ending,
        );
    }

    /// How an order that completed with `mission_id`, run by `carrier`, ended:
    /// as a person settled it, or by the robots, with its payload at the
    /// destination, or aboard when the last handover was a pick.
    fn completed_ending(
        &self,
        mission_id: MissionId,
        carrier: Option<Uuid>,
        ending: Option<Ending>,
    ) -> Option<Ending> {
        ending
            .filter(|e| e.reason == Some(EndReason::SettledByPerson))
            .or_else(|| {
                Some(Ending {
                    reason: None,
                    at: self.left_at(mission_id, carrier),
                    equipment: None,
                })
            })
    }

    /// Where `mission_id`, run by `carrier` to its end, leaves its payload: aboard when the
    /// last handover was a pick, at the destination otherwise.
    pub(super) fn left_at(&self, mission_id: MissionId, carrier: Option<Uuid>) -> Located {
        let place = match carrier {
            Some(robot) if self.last_handover(mission_id) == Some(true) => {
                PayloadPlace::OnRobot { robot }
            }
            _ => PayloadPlace::Destination {
                target: self.payload_ends(mission_id).1,
            },
        };
        self.handed_to(mission_id, place)
    }

    /// `place` as the last pick or drop of `mission_id` bears it out: a pick for a payload
    /// aboard, a drop for one delivered. Where that step says otherwise, or there is none,
    /// the place rests on the work having run its course.
    pub(super) fn handed_to(&self, mission_id: MissionId, place: PayloadPlace) -> Located {
        let kind = match place {
            PayloadPlace::OnRobot { .. } => "pick",
            _ => "drop",
        };
        let step = self.last_handover_step(mission_id);
        let grounds = step.filter(|t| t.task_type() == kind).map_or_else(
            || Grounds::now(PayloadEvidence::Progress),
            Grounds::of_handover,
        );
        Located::by(place, grounds).since(self.wall_ms())
    }
}

impl LedgerStamp {
    /// A stamp unlike that of any other `n`.
    #[cfg(all(test, feature = "serve"))]
    pub(crate) fn numbered(n: u64) -> Self {
        Self {
            record: n,
            missions: 0,
            bindings: 0,
        }
    }
}

/// The alarm of an order that outstayed its payload's exposure limit and is still open.
fn overdue_alarm(external_id: &str, source: &str, now: u64) -> Alarm {
    Alarm::new(
        order_alarm::DEADLINE_CODE,
        AlarmGrade::Danger,
        format!("Order {external_id} passed its payload exposure deadline"),
        source,
        now,
    )
    .with_params(alarm_params([("order", external_id.to_owned())]))
    .with_recovery(AlarmRecovery::Auto)
}

impl std::io::Write for Hashed<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        std::hash::Hasher::write(self.0, bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(all(test, feature = "serve"))]
mod end_reason_tests;
#[cfg(test)]
mod payload_place_tests;
#[cfg(test)]
mod tests;
