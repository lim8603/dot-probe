//! Software update orders: their targets, the update mission, and watching it to
//! its end.

use super::{
    Alarm, AlarmCode, AlarmGrade, AlarmOrigin, AlarmRecovery, FleetCore, HashSet, HostOrder,
    Mission, MissionId, MissionSpec, MissionState, NAVIGATE, OrderIntent, OrderSource, OrderSpec,
    ProbeEvent, ProcessOutcome, Reach, RejectionReason, RobotInput, SOFTWARE_UPDATE,
    SW_UPDATE_FAILED_CODE, SW_UPDATE_OVERDUE_CODE, SW_UPDATE_RESIGNAL_MS, Task, TaskDag, TaskId,
    TaskState, UpdateOutcome, UpdateReadySignal, UpdateWatch, Uuid, WorldContext, alarm_params,
    capability, stands_still,
};

impl FleetCore {
    /// Resolve a software-update order's target robots to `(session id, serial,
    /// park node)` — the robot each serial names and the service point nearest it
    /// by graph distance.
    ///
    /// Used by **both** [`admit`](Self::admit) (to judge) and
    /// [`intake_software_update`](Self::intake_software_update) (to build), so the
    /// verdict and the missions cannot disagree — a target that admit accepted is
    /// a target intake can stand somewhere. `UnknownRobot` if a serial names no
    /// connected robot; `NoServicePoint` if a target cannot reach one.
    pub(super) fn resolve_sw_update_targets(
        world: &WorldContext,
        robots: &[String],
        inputs: &[RobotInput],
    ) -> Result<Vec<(Uuid, String, String)>, RejectionReason> {
        robots
            .iter()
            .map(|serial| {
                let robot_id =
                    Self::resolve_robot(serial, inputs).ok_or(RejectionReason::UnknownRobot)?;
                let input = inputs
                    .iter()
                    .find(|i| i.robot_id == robot_id)
                    .ok_or(RejectionReason::UnknownRobot)?;
                // From each node it can set off for, the service point nearest that
                // node; the one nearest the robot by route wins.
                let park = world
                    .starts(input)
                    .into_iter()
                    .filter_map(|(from, lead)| {
                        let park = world.nearest_service_point(&from, &Reach::of(input))?;
                        let route = if park == from {
                            0.0
                        } else {
                            world
                                .route_for(&from, park, &Reach::of(input))
                                .ok()?
                                .total_cost
                        };
                        Some((lead + route, park.to_owned()))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
                    .map(|(_, park)| park)
                    .ok_or(RejectionReason::NoServicePoint)?;
                Ok((robot_id, serial.clone(), park))
            })
            .collect()
    }

    /// The mission that parks one robot at its service point for a software
    /// update and then **holds** it: a drive to `park`, then a
    /// `software-update` task the fleet takes itself
    /// ([`take_update_hold`](Self::take_update_hold)), which keeps the robot out
    /// of the dispatch pool until Solution reports the install finished
    /// ([`complete_software_update`](Self::complete_software_update)). Pinned to the
    /// robot by the caller, so `allocate_pinned` gives both legs to it and no other
    /// — the shape charging uses, without a second exclusion map.
    fn software_update_mission(release_id: &str, serial: &str, park: &str) -> Mission {
        let nav = Task::new(NAVIGATE)
            .with_target(park)
            .with_capability(capability::NAVIGATION);
        let hold = Task::new(SOFTWARE_UPDATE)
            .with_target(park)
            .with_param("release_id", serde_json::json!(release_id))
            .with_dependency(nav.id());
        #[expect(
            clippy::expect_used,
            reason = "unreachable: two tasks with a single forward dependency cannot form a cycle."
        )]
        let dag = TaskDag::new(vec![nav, hold]).expect("linear two-task DAG is acyclic");
        let source = serde_json::json!({
            "kind": "software_update",
            "release_id": release_id,
            "robot": serial,
            "park": park,
        });
        Mission::new(
            MissionSpec::new(format!("SW update {release_id} → {serial}"))
                .with_name_code(
                    "sw_update_robot",
                    alarm_params([
                        ("release", release_id.to_owned()),
                        ("robot", serial.to_owned()),
                    ]),
                )
                .with_source(source),
            dag,
        )
    }

    /// Take in a software-update order: one **pinned park-and-hold** mission per
    /// target robot (Order:Mission 1:N). The pin is set the moment each mission is
    /// submitted — before the first dispatch — so the tick's `allocate_pinned`
    /// gives that mission's drive (and then its hold) to the named robot only.
    ///
    /// `admit` already proved every target resolves; the re-resolution here
    /// refuses rather than panicking if the world changed between admit and now.
    pub(super) fn intake_software_update(
        &mut self,
        source: OrderSource,
        order: &HostOrder,
        inputs: &[RobotInput],
    ) -> ProcessOutcome {
        let OrderIntent::SoftwareUpdate { release_id, robots } = &order.intent else {
            return self.fail_intake(
                Self::order_from_host(source, order),
                &order.external_id,
                "not a software-update order".to_owned(),
            );
        };
        // Resolved to an owned result so the world borrow ends before the
        // refuse / submit mutations below.
        let resolved = self
            .world
            .as_ref()
            .map(|world| Self::resolve_sw_update_targets(world, robots, inputs));
        let Some(resolved) = resolved else {
            return self.fail_intake(
                Self::order_from_host(source, order),
                &order.external_id,
                "no world to park the robots in".to_owned(),
            );
        };
        let targets = match resolved {
            Ok(targets) => targets,
            Err(reason) => return self.reject_order(source, order, reason),
        };

        let spec = OrderSpec::from_intent(order.intent.clone())
            .with_priority(order.priority)
            .with_extra_json(order.extra_json.clone());
        let aggregate = Self::new_order(source, spec, order.order_id);
        let order_id = aggregate.id();
        let received = ProbeEvent::OrderReceived {
            envelope: self.envelope(),
            order_id: order_id.to_string(),
            source: aggregate.source().as_wire().to_owned(),
        };
        self.append(received);
        // No exposure deadline: a software-update order carries no payload, so
        // there is nothing to over-expose.
        self.orders
            .accept(aggregate, order.external_id.clone(), None);
        self.orders.anchor_clocks(order_id, self.clock_reading());

        let mut mission_ids = Vec::with_capacity(targets.len());
        for (robot_id, serial, park) in &targets {
            let mission = Self::software_update_mission(release_id, serial, park);
            let mission_id = mission.id();
            // Pin before dispatch: bind the robot just before the mission is submitted,
            // so `begin_tick`'s partition sends this mission's tasks to `allocate_pinned` only.
            self.mission_robot.insert(mission_id, *robot_id);
            self.named_missions.insert(mission_id);
            if let Err(e) = self.submit_mission(mission) {
                tracing::warn!("software-update mission for {serial} could not start: {e}");
                self.mission_robot.remove(&mission_id);
                self.named_missions.remove(&mission_id);
                continue;
            }
            mission_ids.push(mission_id);
        }
        if let Err(e) = self.orders.link(order_id, mission_ids.clone()) {
            tracing::warn!(
                "software-update order {} could not link its missions: {e}",
                order.external_id
            );
        }
        ProcessOutcome::Accepted {
            order_id,
            mission_ids,
        }
    }

    /// Binds the update hold `task` to `robot` where it stands: the fleet keeps
    /// the robot itself and sends it nothing. That is at its service point, or
    /// at the charger where a charge it left for first has ended.
    ///
    /// A robot could not keep the hold for the fleet: one holding a task refuses
    /// the install it waits for, and the install restarts the software that
    /// would hold it. The hold waits while the robot rolls or holds work (see
    /// [`Self::names_no_work`]), as readiness tells Solution the robot stands
    /// with nothing to drive, and while it has yet to charge (see
    /// [`Self::waits_for_power`]). A stopping fleet takes none: readiness would
    /// start an install the stop then waits for. See ADR-048.
    pub(super) fn take_update_hold(&mut self, task: Uuid, robot: Uuid, inputs: &[RobotInput]) {
        let mission = self.mission_of_task(task);
        let stands = !self.stopping
            && inputs.iter().any(|input| {
                input.robot_id == robot
                    && stands_still(input)
                    && self.names_no_work(input, mission)
                    && !self.waits_for_power(input)
            });
        if stands {
            self.confirm_dispatch(task, robot);
        }
    }

    /// Whether the update hold waits for `input`'s robot to charge: an install
    /// needs power, the robot is low and the site has a charger it can use and
    /// a route takes it to. The fleet sends no robot with a payload to charge, so
    /// one that carries, or says it does, is held as it is: it refuses the
    /// install, which calls a person.
    ///
    /// So does one whose charge the fleet does not know, until it says it: its
    /// alarm calls a person to it meanwhile.
    fn waits_for_power(&self, input: &RobotInput) -> bool {
        self.charge_unknown(input)
            || self.needs_charging(input)
                && input.reported_load != Some(true)
                && !self.carrying_robots().contains(&input.robot_id)
                && self.chargers.iter().any(|charger| {
                    let step = self
                        .world
                        .as_ref()
                        .map_or(Ok(None), |w| w.charger_step(charger.id().as_str()));
                    step.is_ok_and(|step| {
                        self.charger_fits(input, charger.id(), step.as_ref())
                            && self.charger_open(charger.id(), step.as_ref())
                            && self.reaches_charger(input, charger.id(), step.as_ref())
                    })
                })
    }

    /// Whether `input`'s report leaves its robot free to be held under
    /// `mission`.
    ///
    /// A robot that reports all it runs is taken at its word, but for a
    /// finished task of the mission, the drive it has just ended. Any other may
    /// go on naming its last order after ending it, a charge among them, so a
    /// task the fleet knows ended is no work it holds.
    fn names_no_work(&self, input: &RobotInput, mission: Option<MissionId>) -> bool {
        let Some(running) = input.reported_executing else {
            return true;
        };
        if input.capabilities.has(capability::FULL_FIDELITY_STATE) {
            self.mission_of_task(running) == mission
                && self
                    .find_task(running)
                    .is_some_and(|t| t.state() == TaskState::Completed)
        } else {
            self.reported_task_variant(input.robot_id, running) == Some("ended")
        }
    }

    /// Whether `task` is an update hold, which the fleet keeps itself: no robot
    /// is sent one, so none reports it, loses it or is told to cancel it.
    pub(super) fn is_update_hold(&self, task: Uuid) -> bool {
        self.find_task(task)
            .is_some_and(|t| t.task_type() == SOFTWARE_UPDATE)
    }

    /// Whether only the hold of an update is left of `mission`: its drive is
    /// done and no robot holds any of its work. The fleet keeps the robot, or
    /// will, whatever the robot says of the mission.
    pub(super) fn only_hold_left(mission: &Mission) -> bool {
        let mut open = mission
            .dag()
            .tasks()
            .iter()
            .filter(|t| !t.state().is_terminal())
            .peekable();
        open.peek().is_some() && open.all(|t| t.task_type() == SOFTWARE_UPDATE)
    }

    /// Whether a robot is held under `mission` for its update: the hold is
    /// taken and not ended, so an install may be running on it.
    pub(super) fn stands_for_update(mission: &Mission) -> bool {
        mission.dag().tasks().iter().any(|t| {
            t.task_type() == SOFTWARE_UPDATE
                && matches!(t.state(), TaskState::Dispatched | TaskState::InProgress)
        })
    }

    /// Whether `mission` is an update with only its hold left, and not taken:
    /// readiness has not gone out for it, so no install runs.
    pub(super) fn awaits_hold(mission: &Mission) -> bool {
        !mission.state().is_terminal()
            && Self::only_hold_left(mission)
            && !Self::stands_for_update(mission)
    }

    /// The robots with an update that has only its hold left to take.
    pub(super) fn robots_awaiting_hold(&self) -> HashSet<Uuid> {
        self.missions
            .iter()
            .filter(|m| Self::awaits_hold(m))
            .filter_map(|m| self.mission_robot.get(&m.id()).copied())
            .collect()
    }

    /// The hold the fleet keeps `robot` under for a software update, while it
    /// does.
    #[must_use]
    pub fn update_hold_of(&self, robot: Uuid) -> Option<Uuid> {
        self.task_robot
            .iter()
            .find(|(task, bound)| **bound == robot && self.is_update_hold(**task))
            .map(|(task, _)| *task)
    }

    /// Notes that the readiness signal of `hold` did not go out, so it goes on
    /// a later tick.
    pub(crate) fn signal_not_sent(&mut self, hold: Uuid) {
        if let Some(watch) = self.sw_updates.get_mut(&hold) {
            watch.signaled_ms = None;
        }
    }

    /// The hold task of the software update holding `robot` for `release_id`, if
    /// one holds it now.
    ///
    /// The hold task is the one still occupying the robot. A robot the fleet does
    /// not hold yet has nothing to settle.
    ///
    /// Only the hold task of `ticket`'s id answers, and only while `robot` has it
    /// under a mission for the same release: an outcome for an earlier hold of
    /// the same pair finds nothing. See ADR-084.
    fn held_update(&self, robot: Uuid, release_id: &str, ticket: Uuid) -> Option<Uuid> {
        if self.task_robot.get(&ticket) != Some(&robot) {
            return None;
        }
        self.missions.iter().find_map(|m| {
            if m.state() != MissionState::Running {
                return None;
            }
            let src = &m.spec().source;
            let is_this = src.get("kind").and_then(|v| v.as_str()) == Some("software_update")
                && src.get("release_id").and_then(|v| v.as_str()) == Some(release_id);
            if !is_this {
                return None;
            }
            m.dag()
                .tasks()
                .iter()
                .find(|t| {
                    t.task_type() == SOFTWARE_UPDATE
                        && matches!(t.state(), TaskState::Dispatched | TaskState::InProgress)
                        && t.id().as_uuid() == ticket
                })
                .map(|t| t.id().as_uuid())
        })
    }

    /// Take in how a held software update ended short of an install. Matched on
    /// the ticket, like
    /// [`complete_software_update`](Self::complete_software_update); `false` when
    /// nothing is held for it.
    ///
    /// A failed install keeps the robot held and raises [`SW_UPDATE_FAILED_CODE`]
    /// for a person: the host agent rolled itself back, but what half-ran is for a
    /// person to judge before the robot drives again. A cancelled update cancels
    /// its hold task and mission the way a person cancels any mission, so the
    /// order ends cancelled rather than failed and the robot returns to the pool. Solution repeats an outcome until the fleet answers, so a
    /// repeat changes nothing.
    pub fn settle_software_update(
        &mut self,
        robot: Uuid,
        release_id: &str,
        ticket: Uuid,
        outcome: UpdateOutcome,
    ) -> bool {
        let Some(hold_id) = self.held_update(robot, release_id, ticket) else {
            return false;
        };
        match outcome {
            UpdateOutcome::Failed(reason) => {
                let now_ms = self.clock.sim_time_ms();
                let watch = self
                    .sw_updates
                    .entry(hold_id)
                    .or_insert_with(|| UpdateWatch {
                        signal: UpdateReadySignal {
                            robot_id: robot,
                            release_id: release_id.to_owned(),
                            hold_ticket: hold_id,
                        },
                        since_ms: now_ms,
                        signaled_ms: Some(now_ms),
                        failure: None,
                    });
                watch.failure = Some(reason.clone());
                let source = robot.to_string();
                tracing::warn!(%robot, release = %release_id, %reason, "software update failed: the robot stays held for a person");
                let raised = self.alarms.raise(
                    Alarm::new(
                        SW_UPDATE_FAILED_CODE,
                        AlarmGrade::Warning,
                        "the robot's software update failed and it stays where it stands — install again or cancel the update in Software, update history",
                        &source,
                        now_ms,
                    )
                    .with_params(alarm_params([
                        ("release", release_id.to_owned()),
                        ("reason", reason),
                    ]))
                    .with_recovery(AlarmRecovery::Manual)
                    .with_origin(AlarmOrigin::Control),
                );
                let cleared =
                    self.alarms
                        .clear(&AlarmCode::new(SW_UPDATE_OVERDUE_CODE), &source, now_ms);
                for t in [raised, cleared].into_iter().flatten() {
                    self.emit_alarm_transition(t);
                }
            }
            UpdateOutcome::Cancelled => self.cancel_update(hold_id),
        }
        true
    }

    /// Cancel a held update's hold task and its mission because a person
    /// cancelled the update, the same way [`cancel_mission`](Self::cancel_mission)
    /// cancels any mission: nothing fails. The robot returns to the pool.
    fn cancel_update(&mut self, hold_id: Uuid) {
        self.end_update_watch(hold_id);
        let Some(mission) = self.mission_of_task(hold_id) else {
            return;
        };
        let stage = self.stage_of(&[mission]);
        if self.stop_mission(mission).is_err() {
            return;
        }
        self.release_cancelled_mission(mission, stage);
        tracing::info!(%mission, "software update cancelled: the robot returns to the pool");
    }

    /// Stop watching a held update and lower its alarms.
    fn end_update_watch(&mut self, hold_id: Uuid) {
        let Some(watch) = self.sw_updates.remove(&hold_id) else {
            return;
        };
        let now_ms = self.clock.sim_time_ms();
        let source = watch.signal.robot_id.to_string();
        for code in [SW_UPDATE_FAILED_CODE, SW_UPDATE_OVERDUE_CODE] {
            if let Some(t) = self.alarms.clear(&AlarmCode::new(code), &source, now_ms) {
                self.emit_alarm_transition(t);
            }
        }
    }

    /// How long (sim ms) a held update may go without an outcome before
    /// [`SW_UPDATE_OVERDUE_CODE`] stands.
    pub fn set_sw_update_timeout_ms(&mut self, timeout_ms: u64) {
        self.sw_update_timeout_ms = timeout_ms;
    }

    /// Keep each held update moving: signal readiness for it and again while no
    /// outcome has come, raise [`SW_UPDATE_OVERDUE_CODE`] past the time limit,
    /// and drop the watches whose hold ended. Returns the readiness signals to
    /// send now.
    ///
    /// A hold with no watch, one just bound or brought back by a restart, is
    /// taken up and signalled at once: Solution answers a repeat for an update it
    /// already has by reporting that update's outcome again, so a restarted fleet
    /// learns a failure it forgot.
    pub(super) fn watch_software_updates(&mut self) -> Vec<UpdateReadySignal> {
        let now_ms = self.clock.sim_time_ms();
        self.watch_new_holds(now_ms);

        let ended: Vec<Uuid> = self
            .sw_updates
            .keys()
            .copied()
            .filter(|task| {
                !self
                    .missions
                    .iter()
                    .filter(|m| !m.state().is_terminal())
                    .any(|m| {
                        m.dag()
                            .task(TaskId::from_uuid(*task))
                            .is_some_and(|t| !t.state().is_terminal())
                    })
            })
            .collect();
        for task in ended {
            self.end_update_watch(task);
        }

        let mut resend = Vec::new();
        let mut overdue = Vec::new();
        for watch in self.sw_updates.values_mut() {
            if watch.failure.is_some() {
                continue;
            }
            if watch
                .signaled_ms
                .is_none_or(|at| now_ms.saturating_sub(at) >= SW_UPDATE_RESIGNAL_MS)
            {
                watch.signaled_ms = Some(now_ms);
                resend.push(watch.signal.clone());
            }
            overdue.push((
                watch.signal.robot_id,
                watch.signal.release_id.clone(),
                now_ms.saturating_sub(watch.since_ms) >= self.sw_update_timeout_ms,
            ));
        }
        self.judge_overdue_updates(overdue, now_ms);
        resend
    }

    /// Watch the holds that have no watch yet: one just bound, or one a restart
    /// brought back from the ledger without its watch.
    fn watch_new_holds(&mut self, now_ms: u64) {
        let mut new = Vec::new();
        for mission in self.missions.iter().filter(|m| !m.state().is_terminal()) {
            let source = &mission.spec().source;
            if source.get("kind").and_then(|v| v.as_str()) != Some("software_update") {
                continue;
            }
            for task in mission.dag().tasks() {
                let task_uuid = task.id().as_uuid();
                if task.task_type() != SOFTWARE_UPDATE
                    || !matches!(task.state(), TaskState::Dispatched | TaskState::InProgress)
                    || self.sw_updates.contains_key(&task_uuid)
                {
                    continue;
                }
                let (Some(robot), Some(release)) = (
                    self.task_robot.get(&task_uuid).copied(),
                    task.parameters().get("release_id").and_then(|v| v.as_str()),
                ) else {
                    continue;
                };
                new.push((
                    task_uuid,
                    UpdateWatch {
                        signal: UpdateReadySignal {
                            robot_id: robot,
                            release_id: release.to_owned(),
                            hold_ticket: task_uuid,
                        },
                        since_ms: now_ms,
                        signaled_ms: None,
                        failure: None,
                    },
                ));
            }
        }
        self.sw_updates.extend(new);
    }

    /// Raise [`SW_UPDATE_OVERDUE_CODE`] on each robot whose update is `late`, and
    /// clear it on the others.
    fn judge_overdue_updates(&mut self, updates: Vec<(Uuid, String, bool)>, now_ms: u64) {
        for (robot, release, late) in updates {
            let source = robot.to_string();
            let transition = if late {
                self.alarms.raise(
                    Alarm::new(
                        SW_UPDATE_OVERDUE_CODE,
                        AlarmGrade::Warning,
                        "the robot has waited where it stands past the update time limit with no word from Solution — check Software, update history and the host agent",
                        &source,
                        now_ms,
                    )
                    .with_params(alarm_params([("release", release)]))
                    .with_recovery(AlarmRecovery::Auto)
                    .with_origin(AlarmOrigin::Control),
                )
            } else {
                self.alarms
                    .clear(&AlarmCode::new(SW_UPDATE_OVERDUE_CODE), &source, now_ms)
            };
            if let Some(t) = transition {
                self.emit_alarm_transition(t);
            }
        }
    }

    /// Close the fleet's hold on a robot whose software update Solution finished
    /// installing — the reverse of the readiness signal. The signal handed the
    /// robot to Solution standing and held; this releases that hold so
    /// [`finish_tick`](Self::finish_tick) completes the mission and the robot
    /// returns to the dispatch pool.
    ///
    /// Matched on the ticket the signal carried (the hold task's id) and the
    /// robot and release the hold is for.
    /// `Ok(false)` when nothing is
    /// held for it: a stale or duplicate loopback closes nothing rather than
    /// completing the wrong task.
    ///
    /// # Errors
    /// A message when a matched hold task could not be transitioned to complete
    /// (it was in an unexpected state) — the loopback found the hold but the
    /// task machine refused, which the caller surfaces rather than swallowing.
    pub fn complete_software_update(
        &mut self,
        robot: Uuid,
        release_id: &str,
        ticket: Uuid,
    ) -> Result<bool, String> {
        let Some(hold_id) = self.held_update(robot, release_id, ticket) else {
            return Ok(false);
        };

        // Complete the hold exactly as a robot's `TaskCompleted` would
        // (`apply_robot_event` parity): start it first, as no robot reports the
        // hold started, and note that start so the history has one for every
        // completed task. The next `finish_tick` sees all tasks done, completes
        // the mission, and `release_mission` drops the pin — the robot is back
        // in the pool.
        let task = self
            .find_task_mut(hold_id)
            .ok_or_else(|| "the hold task vanished before it could be released".to_owned())?;
        let started_here = task.state() == TaskState::Dispatched && task.start().is_ok();
        task.complete()
            .map_err(|e| format!("could not release the hold task: {e}"))?;
        if started_here {
            let envelope = self.envelope();
            self.append(ProbeEvent::TaskStarted {
                envelope,
                task_id: hold_id.to_string(),
                robot_id: robot.to_string(),
            });
        }
        self.task_robot.remove(&hold_id);
        self.end_update_watch(hold_id);
        self.clear_route(robot);
        let envelope = self.envelope();
        self.append(ProbeEvent::TaskCompleted {
            envelope,
            task_id: hold_id.to_string(),
            robot_id: robot.to_string(),
        });
        Ok(true)
    }
}

#[cfg(test)]
mod tests;
