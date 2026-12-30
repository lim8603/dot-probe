//! The tick: its start and end, the simulation clock and rate, and the events it
//! hands out.

use super::{
    Arc, ClockReading, DispatchIntent, EndReason, EventLog, FleetCore, HeldOutcome, InitIntent,
    InterruptIntent, Lap, LeftWaiting, Mission, MissionId, MissionState, Phase, ProbeEvent,
    Retirement, RobotInput, TERMINAL_ORDER_RETENTION, TaskState, TickDecision, TickTimes,
    UpdateReadySignal, Uuid,
};

impl FleetCore {
    /// The sim and wall clocks read now.
    pub(super) fn clock_reading(&self) -> ClockReading {
        ClockReading {
            sim_ms: self.clock.sim_time_ms(),
            wall_ms: (self.wall_clock)(),
            rate: self.clock.rate(),
            paused: self.clock.is_paused(),
        }
    }

    /// The recorded event log.
    #[must_use]
    pub fn event_log(&self) -> &EventLog {
        &self.event_log
    }

    /// Take the events recorded since the last take. A long-running consumer
    /// that forwards them takes them, so the log does not grow for the life of
    /// the process.
    pub fn take_events(&mut self) -> Vec<ProbeEvent> {
        self.event_log.take()
    }

    /// The sim-clock tick interval (ms) — the per-tick sim-time step.
    #[must_use]
    pub fn tick_interval_ms(&self) -> u64 {
        self.clock.tick_interval_ms()
    }

    /// The clock playback rate (advisory; the runtime loop paces wall-time by it).
    #[must_use]
    pub fn rate(&self) -> f64 {
        self.clock.rate()
    }

    /// Times the tick's steps into `times` from now on.
    pub fn set_tick_times(&mut self, times: Arc<TickTimes>) {
        self.tick_times = Some(times);
    }

    /// Whether the sim clock is paused (the runtime loop freezes ticking).
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.clock.is_paused()
    }

    /// Set the clock playback rate (e.g. 2.0 = twice real-time).
    ///
    /// # Errors
    /// Propagates [`probe_clock::ClockError`] for a non-positive rate.
    pub fn set_rate(&mut self, rate: f64) -> Result<(), probe_clock::ClockError> {
        self.clock.set_rate(rate)?;
        self.orders.anchor_all_clocks(self.clock_reading());
        Ok(())
    }

    /// Pause the sim clock.
    ///
    /// # Errors
    /// Propagates [`probe_clock::ClockError`] if already paused.
    pub fn pause(&mut self) -> Result<(), probe_clock::ClockError> {
        self.clock.pause()?;
        self.orders.anchor_all_waits(self.clock_reading());
        Ok(())
    }

    /// Resume the sim clock.
    ///
    /// # Errors
    /// Propagates [`probe_clock::ClockError`] if not paused.
    pub fn resume(&mut self) -> Result<(), probe_clock::ClockError> {
        self.clock.resume()?;
        self.orders.anchor_all_clocks(self.clock_reading());
        Ok(())
    }

    /// The decision of a tick on a paused clock: nothing but the handovers.
    fn frozen_tick(&self, inits: Vec<InitIntent>) -> TickDecision {
        TickDecision {
            sim_time_ms: self.clock.sim_time_ms(),
            allocations: 0,
            dispatches: Vec::new(),
            interrupts: Vec::new(),
            signals: Vec::new(),
            released: Vec::new(),
            inits,
        }
    }

    /// The decision's last part, once work is given and idle robots have their
    /// wait nodes: the way cleared, robots called back from waiting and off
    /// their chargers for the work `left` waiting, refused dispatches paced, software
    /// updates watched and each dispatch's load set. Returns the interrupts to
    /// deliver; dispatches and signals are added to those given.
    fn after_allocation(
        &mut self,
        inputs: &[RobotInput],
        left: &LeftWaiting,
        dispatches: &mut Vec<DispatchIntent>,
        signals: &mut Vec<UpdateReadySignal>,
    ) -> Vec<InterruptIntent> {
        let part = Lap::start(self.tick_times.as_ref());
        let mut interrupts = self.clear_the_way(inputs);
        part.end(Phase::AfterClear);
        let part = Lap::start(self.tick_times.as_ref());
        interrupts.extend(self.call_back_from_wait(inputs, left));
        part.end(Phase::AfterCallBack);
        let part = Lap::start(self.tick_times.as_ref());
        interrupts.extend(self.release_charging_for_work(inputs, &left.free));
        part.end(Phase::AfterReleaseCharging);
        let part = Lap::start(self.tick_times.as_ref());
        self.pace_refused(inputs, dispatches);
        signals.extend(self.watch_software_updates());
        for dispatch in dispatches.iter_mut() {
            dispatch.spec.load = self.load_at_start(dispatch.robot_id, dispatch.task_uuid);
            dispatch.spec.payload = self.payload_handled_by(&dispatch.spec);
            dispatch.spec.scan = self.scan_asked(inputs, dispatch.robot_id, &dispatch.spec);
            self.note_sent_out(dispatch.robot_id, &dispatch.spec);
        }
        self.note_what_may_be_held(inputs);
        part.end(Phase::AfterRest);
        #[cfg(test)]
        self.witness_ways_to_end(inputs);
        interrupts
    }

    /// Settles the work taken away and the held work by what this tick's reports say of it,
    /// holds that of loaded robots that are gone, of those that keep refusing it and of those it
    /// cannot go out to, sends on the payloads the site has put away, and ends the orders the
    /// upstream withdrew that nothing is left to wait for. A held robot's load
    /// is read first: it says where the payload of an order ending now is. Then the robots
    /// that go on turn to where their payloads are to go now, and last what is aboard a robot
    /// that held work keeps where it is is held with that. Returns the interrupts to deliver.
    fn settle_work_taken_away(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        let mut interrupts = self.settle_withdrawals(inputs);
        interrupts.extend(self.hold_work_of_robots_gone(inputs));
        self.learn_load_of_holds(inputs);
        self.learn_who_finishes_midway(inputs);
        interrupts.extend(self.end_withdrawn_holds(inputs));
        interrupts.extend(self.hold_those_to_wait(inputs));
        self.put_wrong_payloads_away(inputs);
        self.hold_refused_work(inputs);
        self.hold_blocked_work();
        self.forget_ids_taken_off();
        interrupts.extend(self.turn_to_new_destinations(inputs));
        interrupts.extend(self.hold_what_is_kept(inputs));
        interrupts
    }

    /// Decision half of a tick (ADR-015): advance the clock, fold robot
    /// events into the mission domain (Reconcile), arbitrate per-hop traffic for
    /// robots already en route, then allocate ready tasks to available robots
    /// (Decide), planning a route for each new dispatch. Returns the
    /// [`TickDecision`] for the I/O layer to dispatch and to deliver the gating
    /// interrupts; tasks are *not* marked dispatched until the caller confirms
    /// acceptance via [`confirm_dispatch`](Self::confirm_dispatch).
    pub fn begin_tick(&mut self, inputs: &[RobotInput]) -> TickDecision {
        #[cfg(test)]
        self.witness_ledger(inputs);
        let lap = Lap::start(self.tick_times.as_ref());
        let part = Lap::start(self.tick_times.as_ref());
        self.read_places_now(inputs);
        self.keep_unheard_ways(inputs);
        self.settle_own_moves_unheard(inputs);
        self.settle_unanswered(inputs);
        // Handovers are answered even while the clock is paused: a robot that
        // connects then still learns the fleet's state, and why it is given no
        // work.
        self.judge_readiness(inputs);
        let inits = self.plan_handovers(inputs);
        part.end(Phase::ReportsHandover);
        // Advance sim time by one tick. A paused clock returns `Err` and does
        // not advance: the fleet is frozen — no reconcile, decide, or dispatch
        // this tick (so pause() freezes every driver, not just the serve loop).
        if self.clock.tick().is_err() {
            return self.frozen_tick(inits);
        }

        let part = Lap::start(self.tick_times.as_ref());
        let report_stops = self.reconcile_reports(inputs);
        part.end(Phase::ReportsReconcile);

        let part = Lap::start(self.tick_times.as_ref());
        // Fold each robot's reported alarm set into the standing `AlarmManager`,
        // then check each report against the alarms⟺fault invariant (ADR-055).
        self.fold_reported_alarms(inputs);
        self.watch_doors(inputs);
        self.note_system_resets(inputs);
        self.detect_state_mismatches(inputs);
        part.end(Phase::ReportsAlarms);
        let part = Lap::start(self.tick_times.as_ref());
        // A reserved world goes in before orders enter: they meet the world they
        // run on, and so does the off-graph check.
        self.try_swap_world(inputs);
        self.read_spots(inputs);
        self.detect_off_network(inputs);
        self.watch_links(inputs);
        self.signal_readiness(inputs);
        self.signal_breakers(inputs);
        part.end(Phase::ReportsPlaces);
        lap.end(Phase::CoreReports);

        // Orders enter before anything else this tick, so an order that arrives
        // now can be allocated in the same tick rather than idling one period.
        let lap = Lap::start(self.tick_times.as_ref());
        self.intake_orders(inputs);
        // Withdrawals follow immediately: an order can arrive and be cancelled
        // in the same tick, and the interrupts ride out with this tick's.
        let mut order_interrupts = self.intake_cancellations();
        // Orders whose payload outstayed its exposure limit end here too — the
        // clock advanced above, so the check reads this tick's time. Their
        // interrupts ride out with the withdrawals'.
        order_interrupts.extend(self.expire_overdue_orders());
        lap.end(Phase::CoreOrders);

        let lap = Lap::start(self.tick_times.as_ref());
        self.apply_task_events(inputs);
        self.fail_tripped_robots_work(inputs);
        let mut stop_interrupts = self.end_updates_on_stop();
        stop_interrupts.extend(self.settle_work_taken_away(inputs));
        self.watch_holds(inputs);
        self.signal_orders(inputs);
        lap.end(Phase::CoreEvents);

        // Per-hop traffic gating for robots already moving along a route, after
        // the routes a restart lost are taken back.
        let lap = Lap::start(self.tick_times.as_ref());
        self.take_route_answers(inputs);
        let (mut interrupts, unroutable) = self.restore_routes(inputs);
        interrupts.extend(self.ask_routes(inputs));
        interrupts.extend(self.call_off_moved(inputs));
        lap.end(Phase::CoreRoutes);
        let lap = Lap::start(self.tick_times.as_ref());
        interrupts.extend(self.traffic(inputs));
        lap.end(Phase::Traffic);
        interrupts.extend(self.release_ended_pauses());
        self.keep_standing_pauses(inputs, &mut interrupts);
        interrupts.extend(report_stops);
        interrupts.extend(order_interrupts);
        interrupts.extend(stop_interrupts);

        // Energy policy: advance in-flight charge cycles and start new ones for
        // idle low-`SoC` robots. Runs before allocation so a robot just sent to
        // charge is excluded from operator work this tick.
        let lap = Lap::start(self.tick_times.as_ref());
        self.read_drain(inputs);
        self.read_trip_tops(inputs);
        let (mut dispatches, energy_interrupts) = self.energy_tick(inputs);
        lap.end(Phase::Energy);
        let lap = Lap::start(self.tick_times.as_ref());
        self.signal_charge_held(inputs);
        self.signal_charge_trouble(inputs);
        lap.end(Phase::ChargeSignals);
        interrupts.extend(energy_interrupts);
        // Before a reserved swap, idle robots the new network would leave off the
        // graph are moved onto it, and the swap waits for them.
        let lap = Lap::start(self.tick_times.as_ref());
        dispatches.extend(self.park_for_swap(inputs));
        lap.end(Phase::Park);

        // After traffic has judged this tick, so the reading holds who waits
        // now, and before work is given by it.
        let lap = Lap::start(self.tick_times.as_ref());
        self.weigh_the_way(inputs);
        lap.end(Phase::Congestion);
        let lap = Lap::start(self.tick_times.as_ref());
        let (allocations, left) = self.allocate(inputs, &mut dispatches, unroutable);
        let mut signals = Vec::new();
        lap.end(Phase::Allocate);
        // A robot charged and idle on its charger leaves it, as the site says,
        // after work had its turn: one called back for work takes the work, not
        // another move.
        let given = self.robots_given(&dispatches);
        let lap = Lap::start(self.tick_times.as_ref());
        self.forget_course_changes(inputs);
        self.push_idle_blockers(inputs, &given);
        self.send_idle_to_wait(inputs, &given);
        dispatches.extend(self.send_charged_to_wait(inputs, &given));
        dispatches.extend(self.send_rejoins(inputs, &given));
        lap.end(Phase::WaitNodes);
        let lap = Lap::start(self.tick_times.as_ref());
        interrupts.extend(self.after_allocation(inputs, &left, &mut dispatches, &mut signals));
        // A robot held for its update in this tick had no hold yet when the
        // Resumes above were judged.
        self.keep_standing_pauses(inputs, &mut interrupts);
        lap.end(Phase::CoreAfter);

        TickDecision {
            sim_time_ms: self.clock.sim_time_ms(),
            allocations,
            dispatches,
            interrupts,
            signals,
            released: std::mem::take(&mut self.forgotten),
            inits,
        }
    }

    /// Finish half of a tick: complete any missions whose tasks are all done,
    /// emitting `MissionCompleted`. Returns how many completed.
    pub fn finish_tick(&mut self) -> usize {
        let mut completed = 0;
        let mut resolved: Vec<(MissionId, bool)> = Vec::new();

        let mut failing: Vec<(MissionId, EndReason)> = Vec::new();
        let mut arrived: Vec<MissionId> = Vec::new();
        for i in 0..self.missions.len() {
            let mission = &self.missions[i];
            if mission.state() != MissionState::Running
                || self.held.contains_key(&mission.id())
                || self.withdrawn.contains_key(&mission.id()) && !Self::is_done(mission)
                // It came where the payload was to go first, and goes on from there.
                || self.to_turn.contains(&mission.id()) && mission.is_completable()
                || self.ends_unjudged(mission)
            {
                continue;
            }
            if self.missions[i].is_completable() {
                if self.redirects.contains_key(&self.missions[i].id()) {
                    arrived.push(self.missions[i].id());
                    continue;
                }
                if self.missions[i].complete().is_ok() {
                    completed += 1;
                    let mission_id = self.missions[i].id();
                    self.withdrawn.remove(&mission_id);
                    self.mission_successes
                        .extend(self.mission_robot.get(&mission_id));
                    let event = ProbeEvent::MissionCompleted {
                        envelope: self.envelope(),
                        mission_id: mission_id.to_string(),
                        end_reason: None,
                    };
                    self.append(event);
                    resolved.push((mission_id, true));
                }
                continue;
            }
            // A failed task is never re-offered (`gather_task_views` yields only
            // `Pending` tasks), so `is_completable` can never become true again:
            // the mission would sit `Running` forever and the order behind it
            // could never resolve. Fail it — or hold it, below.
            let cause = self.missions[i]
                .dag()
                .tasks()
                .iter()
                .find(|t| t.state() == TaskState::Failed)
                .map(|t| {
                    self.failure_causes
                        .get(&t.id().as_uuid())
                        .copied()
                        .unwrap_or(EndReason::TaskFailed)
                });
            if let Some(cause) = cause {
                failing.push((self.missions[i].id(), cause));
            }
        }
        for mission_id in arrived {
            self.end_redirected(mission_id);
        }
        // A failed mission whose robot may carry the payload is held, not ended.
        for (mission_id, cause) in failing {
            let held = self
                .try_hold(mission_id, cause, HeldOutcome::MissionFailed)
                .is_some();
            let Some(i) = self.missions.iter().position(|m| m.id() == mission_id) else {
                continue;
            };
            let failed = failed_tasks(&self.missions[i]);
            let tasks: Vec<Uuid> = self.missions[i]
                .dag()
                .tasks()
                .iter()
                .map(|t| t.id().as_uuid())
                .collect();
            for &task in &tasks {
                self.forget_task_notes(task);
            }
            if !held {
                self.note_broke_off(mission_id, cause);
            }
            // Its payload still at the pickup, it goes on with another robot.
            if !held && !self.give_again(mission_id, cause) {
                // Read by the ending's place and its equipment failure.
                self.note_ending(mission_id, cause);
                if self.missions[i].fail().is_ok() {
                    let mission_id = self.missions[i].id();
                    let event = ProbeEvent::MissionFailed {
                        envelope: self.envelope(),
                        mission_id: mission_id.to_string(),
                        error: format!("task failed: {failed}"),
                        end_reason: Some(cause.code()),
                    };
                    self.append(event);
                    resolved.push((mission_id, false));
                }
            }
            for task in &tasks {
                self.handshake_failures.remove(task);
            }
        }

        for (mission_id, ok) in resolved {
            self.release_mission(mission_id, ok);
        }
        if self.retirement == Retirement::ByCount {
            self.orders.retain_recent_terminal(TERMINAL_ORDER_RETENTION);
        }
        // A failed mission is held here, after the tick's own reconcile.
        self.signal_order_holds();
        completed
    }
}

/// The ids of the tasks of `mission` that failed.
fn failed_tasks(mission: &Mission) -> String {
    let tasks = mission.dag().tasks().iter();
    let failed = tasks.filter(|t| t.state() == TaskState::Failed);
    failed
        .map(|t| t.id().to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests;
