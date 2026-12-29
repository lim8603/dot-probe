//! Charging: when a robot goes to charge, which charger it takes, and handing a
//! charger over to another robot.

use crate::order::OrderPriority;
use crate::place_check::off;
use probe_fleet_interface::policy::UrgentRelease;

use super::dispatch::Unsent;
use super::{
    BTreeSet, Bound, CHARGE_FAILED_RETRY_FIRST_MS, CHARGE_HANDED_OVER_CODE, CHARGE_HELD_DANGER_SOC,
    CHARGE_NOT_RISING, CHARGE_RETRY_FIRST_MS, Capabilities, ChargeAssignment, ChargeCommand,
    ChargeStage, ChargeWait, ChargerId, ChargerPort, DispatchIntent, EquipmentStep, FleetCore,
    GiveWay, HANDSHAKE_STOP_MARGIN_MS, HandshakeCause, HandshakeFailure, HashMap, HashSet,
    Interrupt, InterruptIntent, PULLED_OFF_CHARGER_CODE, ParkMove, PathResult, PlanError,
    ProbeEvent, Reach, RobotInput, RobotTaskEvent, RouteProgress, SOC_JUMP, SOC_JUMP_WINDOW_MS,
    TRIP_CHECK_MS, TRIP_SLACK, TRIP_SWITCH_GAIN_S, TRIP_SWITCH_SHARE, TaskBinding, TaskSpec,
    TripLate, TripWatch, UnheardWay, Unworkable, Uuid, WorldContext, WorldError, alarm_params,
    capability, dock_fit, may_be_sent,
};

/// How near (m) a robot stands to a charger with no route node to be on it,
/// where the fleet runs without a world.
const CHARGER_STAND_M: f64 = 0.5;

/// How far (m) a robot that does not say it charges has left the charger, from where it stood
/// as it was asked to or last said so. Pushed about at its contacts it moves less.
const LEFT_CHARGER_M: f64 = 1.0;

/// How many free chargers, the nearest by straight line, are routed to find
/// the one a robot reaches soonest: a farther one is rarely sooner, and each
/// route is a search. More are only where none of these can be gone to.
const CHARGERS_ROUTED: usize = 4;

/// Which of the chargers `soonest` holds the seconds to is gone to: the soonest a
/// route reaches (its seconds finite), before one no route does, and among each
/// one the robot's last charge did not end at (`ended`) before one it did.
fn soonest_to_go_to(soonest: &[f64], ended: impl Fn(usize) -> bool) -> Option<usize> {
    (0..soonest.len()).min_by(|&a, &b| {
        let rank = |i: usize| (!soonest[i].is_finite(), ended(i));
        rank(a)
            .cmp(&rank(b))
            .then_with(|| soonest[a].total_cmp(&soonest[b]))
    })
}

/// How long a charge due to end may be held for the entry node its robot backs
/// out onto before the hold is logged (sim ms): a robot driving through the
/// node clears it within seconds, so one held this long stands there.
const BACK_OUT_HELD_WARN_MS: u64 = 60_000;

/// The longest wait before a robot whose charge keeps being stopped is sent to
/// charge again. See [`CHARGE_STOPPED_CODE`].
const CHARGE_RETRY_MAX_MS: u64 = 30 * 60 * 1000;

/// The longest wait before a robot whose charge cycles keep failing is sent to
/// charge again. See [`CHARGE_FAILED_CODE`].
const CHARGE_FAILED_RETRY_MAX_MS: u64 = 5 * 60 * 1000;

/// How long (sim ms) a charge is watched before its rate is read: sooner, one
/// reading of `SoC` moves the rate by more than the charge does.
const CHARGE_RATE_AFTER_MS: u64 = 30_000;

/// How much more charge (0.0–1.0) a robot on its way to charge must hold than
/// one that needs its charger for it to give the charger up. See
/// [`FleetCore::hand_over_charger`].
const HANDOVER_MARGIN_SOC: f64 = 0.10;

/// How long (sim ms) a charger handed to a robot is held for it. Past that the
/// robot looks again, to another free charger or another hand-over: a charger
/// it cannot start at, with a robot still standing on it, would otherwise
/// keep it waiting while its battery runs out.
const HANDED_HOLD_MS: u64 = 60_000;

impl FleetCore {
    /// Register a charge station the energy policy can reserve.
    #[must_use]
    pub fn with_charger(mut self, charger: Box<dyn ChargerPort>) -> Self {
        self.register_charger(charger);
        self
    }

    /// Register a charge station in place. See [`with_charger`](Self::with_charger).
    pub fn register_charger(&mut self, charger: Box<dyn ChargerPort>) {
        self.chargers.push(charger);
        self.refresh_charger_stands();
        self.assert_charge_commands();
    }

    /// Replace every charge station with `chargers`: a new world brings its own.
    pub fn replace_chargers(&mut self, chargers: Vec<Box<dyn ChargerPort>>) {
        self.chargers = chargers;
        self.refresh_charger_stands();
        self.assert_charge_commands();
    }

    /// Works [`Self::charger_stands`] out again for the world and the chargers
    /// in force.
    pub(super) fn refresh_charger_stands(&mut self) {
        let stands = self
            .chargers
            .iter()
            .map(|c| {
                let step = self
                    .world
                    .as_ref()
                    .and_then(|w| w.charger_step(c.id().as_str()).ok().flatten());
                self.charger_stand(c.id(), step.as_ref())
            })
            .collect();
        self.charger_stands = stands;
    }

    /// Number of registered charge stations.
    #[must_use]
    pub fn charger_count(&self) -> usize {
        self.chargers.len()
    }

    /// Snapshot of every registered charger (id + live readout) — for operator
    /// status and fanout.
    #[must_use]
    pub fn charger_readouts(&self) -> Vec<(ChargerId, probe_charger::ChargerReadout)> {
        self.chargers
            .iter()
            .map(|c| (c.id().clone(), c.readout()))
            .collect()
    }

    /// Robots with an active fleet-managed charge cycle, at any stage
    /// (reserved / navigating to the dock / drawing power).
    ///
    /// The console groups all three as charging: from an operator's view the robot
    /// is committed to charging the moment the policy claims it, and the
    /// synthetic nav task it runs meanwhile is not operator work.
    #[must_use]
    pub fn charging_robots(&self) -> Vec<Uuid> {
        self.charge_assignments.keys().copied().collect()
    }

    /// The robot each charge station is currently working for (reserved,
    /// docking, charging or releasing), keyed by charger id, for the fanout.
    #[must_use]
    pub fn charger_occupants(&self) -> HashMap<String, Uuid> {
        self.charge_assignments
            .iter()
            .map(|(robot_id, a)| (a.charger.to_string(), *robot_id))
            .collect()
    }

    /// Set the energy-policy `SoC` thresholds: charge an idle robot at or below
    /// `low_soc`, stop at `target_soc`. Both are clamped to `[0.0, 1.0]` and
    /// `low_soc` is held strictly below `target_soc`.
    #[must_use]
    pub fn with_energy_policy(mut self, low_soc: f64, target_soc: f64) -> Self {
        self.set_energy_policy(low_soc, target_soc);
        self
    }

    /// Set the energy-policy `SoC` thresholds in place. See
    /// [`with_energy_policy`](Self::with_energy_policy).
    pub fn set_energy_policy(&mut self, low_soc: f64, target_soc: f64) {
        let target = target_soc.clamp(0.0, 1.0);
        // Keep low strictly below target so a charge cycle always makes progress.
        let low = low_soc.clamp(0.0, target).min(target - f64::EPSILON);
        self.low_soc = low.max(0.0);
        self.target_soc = target;
    }

    /// Set the site's charge thresholds from its policy: when an idle robot
    /// goes to charge, when a charge ends, and the least charge a charging
    /// robot is let go at for work no other robot can take, urgent orders apart.
    pub fn set_charge_policy(&mut self, charge: &probe_fleet_interface::policy::Charge) {
        self.set_energy_policy(charge.low_soc, charge.target_soc);
        self.release_for_work_soc = charge.release_for_work_soc.clamp(0.0, 1.0);
        self.release_for_urgent = match charge.release_for_urgent {
            UrgentRelease::Off => None,
            UrgentRelease::Urgent => Some(OrderPriority::Urgent),
            UrgentRelease::High => Some(OrderPriority::High),
        };
        self.release_for_urgent_soc = charge.release_for_urgent_soc.clamp(0.0, 1.0);
    }

    /// The node by the charger `robot` drives to as `task`, when that is its
    /// charge trip still on its way. `None` for any other drive, and for a
    /// trip with no node to route to.
    pub(super) fn charge_trip_to(&self, robot: Uuid, task: Uuid) -> Option<String> {
        self.charge_assignments
            .get(&robot)
            .filter(|a| {
                a.nav_task == task
                    && matches!(a.stage, ChargeStage::Dispatching | ChargeStage::EnRoute)
            })
            .and_then(|a| a.dock_node.clone())
    }

    /// Whether `input`'s robot stands on one of the fleet's chargers: on one of
    /// [`Self::charger_stands`] as [`Self::stands_on`] judges it, the node the
    /// robot stands at read once for all of them.
    pub(super) fn on_a_charger(&self, input: &RobotInput) -> bool {
        let Some((x, y)) = input.place_now() else {
            return false;
        };
        let world = self.world.as_ref();
        let at = world.and_then(|w| w.node_at(x, y));
        self.charger_stands
            .iter()
            .any(|(node, xy)| match (node.as_deref(), world) {
                (Some(node), Some(_)) => at == Some(node),
                _ => (x - xy.0).hypot(y - xy.1) <= CHARGER_STAND_M,
            })
    }

    /// Whether `input`'s robot stands on a charger `other` could charge at.
    pub(super) fn stands_where_charges(&self, input: &RobotInput, other: &RobotInput) -> bool {
        self.chargers.iter().any(|charger| {
            let step = match self.world.as_ref() {
                Some(world) => world.charger_step(charger.id().as_str()),
                None => Ok(None),
            };
            step.is_ok_and(|step| {
                let (node, xy) = self.charger_stand(charger.id(), step.as_ref());
                self.stands_on(input, node.as_deref(), xy)
                    && self.charger_fits(other, charger.id(), step.as_ref())
                    && self.charger_open(charger.id(), step.as_ref())
            })
        })
    }

    /// Fleet-managed charging (housekeeping, distinct from operator missions).
    /// Each tick: advance every in-flight charge cycle, then start a cycle for
    /// any idle, healthy, low-`SoC` robot if a charger is free. The fleet pins the
    /// cycle to *that* robot by dispatching to it directly, bypassing the
    /// scheduler (which would not guarantee the right robot, BR-008).
    ///
    /// Returns the charge dispatches (nav-to-dock / charge) to deliver and any
    /// stop interrupts (a `CancelTask` once a robot reaches target `SoC`).
    pub(super) fn energy_tick(
        &mut self,
        inputs: &[RobotInput],
    ) -> (Vec<DispatchIntent>, Vec<InterruptIntent>) {
        let mut dispatches = Vec::new();
        let mut interrupts = Vec::new();
        self.judge_charger_ports();
        if self.chargers.is_empty() {
            return (dispatches, interrupts);
        }
        // 1) Advance existing assignments. Sorted: `HashMap` iteration order is
        // per-instance random, and the emitted charge events must not depend on
        // it (determinism gate).
        let mut assigned: Vec<Uuid> = self.charge_assignments.keys().copied().collect();
        assigned.sort_unstable();
        for robot_id in assigned {
            // The runtime passes every registered robot each tick,
            // so only a caller that drives the core directly (tests) omits one.
            // The cycle is held.
            let Some(input) = inputs.iter().find(|i| i.robot_id == robot_id) else {
                continue;
            };
            let assignment = self.charge_assignments[&robot_id].clone();
            // A robot whose circuit breaker tripped mid-cycle cannot finish
            // charging: release its charger and abandon the cycle so the station
            // is not stranded `Reserved`. So does one no longer at its charger, which may
            // still hold the charge it took there.
            let left = self.left_its_charger(input);
            if input.tripped || left {
                let _ = self.command_charger(&assignment.charger, ChargeCommand::Idle);
                self.end_charge_cycle(robot_id);
                self.clear_route(robot_id);
                if left && assignment.stage == ChargeStage::Charging {
                    interrupts.push(InterruptIntent {
                        robot_id,
                        interrupt: Interrupt::CancelTask {
                            task_id: assignment.charge_task,
                        },
                    });
                }
                continue;
            }
            match assignment.stage {
                ChargeStage::Dispatching => {
                    let stops = self.watch_charge_trip(robot_id, input, inputs);
                    if !stops.is_empty() {
                        interrupts.extend(stops);
                        continue;
                    }
                    dispatches.extend(self.send_charge_drive(robot_id, &assignment, inputs));
                }
                // Emitted until the robot accepts, but not while its answer is out, as
                // the drive is.
                ChargeStage::Docking if self.sent_unanswered(assignment.charge_task).is_some() => {}
                ChargeStage::Docking => dispatches.push(DispatchIntent {
                    robot_id,
                    task_uuid: assignment.charge_task,
                    spec: self.charge_task_spec(&assignment),
                }),
                ChargeStage::Charging => {
                    let now_ms = self.clock.sim_time_ms();
                    match assignment.charging_from {
                        None => {
                            if let Some(a) = self.charge_assignments.get_mut(&robot_id) {
                                a.charging_from = Some((now_ms, input.battery));
                            }
                        }
                        Some(from) => {
                            if let Some(rate) = charge_rate(from, now_ms, input.battery) {
                                self.charge_rates.insert(robot_id, rate);
                            }
                        }
                    }
                    // Not rising: a failed charge, tried again after a wait at
                    // another charger first (see ADR-085). Target reached: the
                    // completion is recorded. Either way the charger is released
                    // and the robot stopped, once it may back out (see
                    // `Self::may_back_out`); the assignment stays `Releasing`
                    // so the robot's CancelTask event is absorbed by
                    // `apply_charge_event` rather than read as a failure.
                    let not_rising = self.watch_charge_progress(input, now_ms);
                    if (not_rising || input.battery >= assignment.target_soc)
                        && self.may_back_out(robot_id, inputs)
                    {
                        let _ = self.command_charger(&assignment.charger, ChargeCommand::Idle);
                        if let Some(a) = self.charge_assignments.get_mut(&robot_id) {
                            a.stage = ChargeStage::Releasing;
                            a.releasing_since_ms = Some(now_ms);
                        }
                        if not_rising {
                            self.note_failed_charge(
                                robot_id,
                                &assignment.charger,
                                CHARGE_NOT_RISING,
                            );
                        } else {
                            self.charged_in_full(robot_id, &assignment.charger);
                        }
                        interrupts.push(InterruptIntent {
                            robot_id,
                            interrupt: Interrupt::CancelTask {
                                task_id: assignment.charge_task,
                            },
                        });
                    }
                }
                // Releasing waits for the robot to end the charge task, in
                // `apply_charge_event`; one that never does is let go here.
                ChargeStage::Releasing => self.watch_release(robot_id, &assignment, input),
                // EnRoute waits for the arrival, in `apply_charge_event`.
                ChargeStage::EnRoute => {
                    interrupts.extend(self.watch_charge_trip(robot_id, input, inputs));
                }
            }
        }

        // A reserved world swap starts no cycle: it would dock at a charger the new
        // world may not have, and hold the swap back until it ends. A stop starts
        // none either: it would hold the stop back.
        if self.reserved_world.is_some() || self.stopping || self.awaiting_handover {
            return (dispatches, interrupts);
        }
        self.start_charge_cycles(inputs, &mut dispatches, &mut interrupts);
        (dispatches, interrupts)
    }

    /// Starts cycles for idle, healthy, low-`SoC` robots without one, while a
    /// free charger is left. A robot between the legs of a mission, or held,
    /// may carry its payload and does not leave for the charger with it.
    ///
    /// Robots at [`CHARGE_HELD_DANGER_SOC`] or below go first, the lowest
    /// charge first, each to the free charger it reaches soonest; one with no
    /// charger free may take the charger of a robot still on its way to it
    /// ([`hand_over_charger`](Self::hand_over_charger)), and the stops that
    /// sends go to `interrupts`.
    ///
    /// The rest share what is left by arrival: each free charger goes to the
    /// robot that reaches it soonest, at the pace its battery leaves it
    /// ([`trip_pace`](Self::trip_pace)), less the time that robot has already
    /// waited for one. A charger stands idle while its robot drives to it, so
    /// with fewer chargers than robots that need one, handing them out by charge
    /// alone sends each to whichever robot is lowest, across the site, and the
    /// chargers stand idle for most of the trips. The time waited counts second
    /// for second against the drive, so a robot far from every charger waits
    /// at most about as much longer as its drive is longer, and never past
    /// [`CHARGE_HELD_DANGER_SOC`], where it goes first. Ties go by robot id, so
    /// the same robots get the same chargers whatever order they are read in.
    /// See ADR-085.
    ///
    /// A charger whose driver rejects the reservation is passed over for the
    /// rest of the tick, and the robot that picked it picks again: one faulty
    /// charger keeps no robot from the others.
    ///
    /// Policy TP-12.
    fn start_charge_cycles(
        &mut self,
        inputs: &[RobotInput],
        dispatches: &mut Vec<DispatchIntent>,
        interrupts: &mut Vec<InterruptIntent>,
    ) {
        self.settle_handed(inputs);
        let carrying = self.carrying_robots();
        let now = self.clock.sim_time_ms();
        let mut lowest_first: Vec<&RobotInput> = inputs
            .iter()
            .filter(|input| self.may_start_charge(input, &carrying, now))
            .collect();
        lowest_first.sort_by(|a, b| {
            a.battery
                .total_cmp(&b.battery)
                .then_with(|| a.robot_id.cmp(&b.robot_id))
        });
        let (urgent, waiting): (Vec<&RobotInput>, Vec<&RobotInput>) = lowest_first
            .into_iter()
            .partition(|input| input.battery <= CHARGE_HELD_DANGER_SOC);
        let mut refused = HashSet::new();
        for input in urgent {
            // None free that fits this robot — another may fit, or next tick.
            let Some((charger, step)) = self.reserve_free_charger(input, inputs, &mut refused)
            else {
                interrupts.extend(self.hand_over_charger(input, inputs, None));
                continue;
            };
            self.begin_charge_cycle(input, charger, step, inputs, dispatches);
        }
        let mut left: Vec<_> = waiting
            .into_iter()
            .map(|input| {
                (
                    input,
                    self.pick_free_charger_except(input, inputs, &refused),
                )
            })
            .collect();
        loop {
            let first = left
                .iter()
                .enumerate()
                .filter_map(|(at, (input, pick))| {
                    let (_, _, eta_s) = pick.as_ref()?;
                    Some((
                        at,
                        eta_s * self.trip_pace(input) - self.charge_waited_s(input.robot_id, now),
                        input.battery,
                        input.robot_id,
                    ))
                })
                .min_by(|a, b| {
                    a.1.total_cmp(&b.1)
                        .then(a.2.total_cmp(&b.2))
                        .then(a.3.cmp(&b.3))
                });
            let Some((at, ..)) = first else {
                break;
            };
            let (input, pick) = left.swap_remove(at);
            let Some((charger, step, _)) = pick else {
                continue;
            };
            let reserved = self
                .charger(&charger)
                .is_some_and(|c| c.set_desired(ChargeCommand::Reserve).is_ok());
            if reserved {
                self.begin_charge_cycle(input, charger.clone(), step, inputs, dispatches);
            } else {
                refused.insert(charger.clone());
                left.push((
                    input,
                    self.pick_free_charger_except(input, inputs, &refused),
                ));
            }
            for (other, pick) in &mut left {
                if pick.as_ref().is_some_and(|p| p.0 == charger) {
                    *pick = self.pick_free_charger_except(other, inputs, &refused);
                }
            }
        }
    }

    /// Whether `input`'s robot may start a charge cycle now: it is low, idle
    /// and healthy, has none, has no work out and no other move of the fleet's
    /// own, carries nothing, and no wait after an ended charge holds it back.
    /// Work out counts whatever the robot reports: one back from a reboot reads
    /// idle until the fleet has judged the work lost.
    fn may_start_charge(&self, input: &RobotInput, carrying: &HashSet<Uuid>, now: u64) -> bool {
        !(self.charge_assignments.contains_key(&input.robot_id)
            || self.waits_out_a_charge(input.robot_id, now)
            // One that says it carries, with only its update hold to take, is among
            // them and stays: the hold is taken and the robot refuses the install,
            // which calls a person.
            || carrying.contains(&input.robot_id)
            || input.tripped
            || !input.available
            || !may_be_sent(input)
            || self.has_work_out(input.robot_id)
            || self.off_graph.contains(&input.robot_id)
            || self.stranded.contains(&input.robot_id)
            || self.is_stray(input.robot_id)
            || self.park_moves.contains_key(&input.robot_id)
            || self.wait_moves.contains_key(&input.robot_id)
            || self.rejoin_moves.contains_key(&input.robot_id)
            // A non-finite SoC reading (NaN/inf from a malformed driver) is
            // not "low" — `NaN > low_soc` is false, which would otherwise
            // trigger a spurious charge cycle on an unknown battery.
            || !input.battery.is_finite()
            || input.battery > self.low_soc)
    }

    /// Whether `robot` waits out a stopped or failed charge at `now` (sim ms):
    /// it may not be sent to charge before the wait ends, so it is not called
    /// back for a charge either.
    pub(super) fn waits_out_a_charge(&self, robot: Uuid, now: u64) -> bool {
        [&self.stopped_charges, &self.failed_charges]
            .iter()
            .filter_map(|waits| waits.get(&robot))
            .any(|wait| now < wait.next_ms)
    }

    /// Seconds `robot` has needed charging with no charge cycle, as
    /// [`CHARGE_WAITING_CODE`] counts them; zero before that count starts.
    fn charge_waited_s(&self, robot: Uuid, now: u64) -> f64 {
        self.charge_waiting_since.get(&robot).map_or(0.0, |since| {
            f64::from(u32::try_from(now.saturating_sub(*since)).unwrap_or(u32::MAX)) / 1000.0
        })
    }

    /// Whether `input`'s robot was moved off the charger it reached and does not say that it
    /// charges. Before it took the charge it refuses that from anywhere else, and its cycle
    /// would keep the charger from the others until people brought it back. After, one that
    /// was not heard to charge would stand there with no work, and nobody told why, until
    /// the charge is given up for not rising.
    fn left_its_charger(&mut self, input: &RobotInput) -> bool {
        let Some(cycle) = self.charge_assignments.get(&input.robot_id) else {
            return false;
        };
        let there = matches!(cycle.stage, ChargeStage::Docking | ChargeStage::Charging);
        let Some(at) = input.place_now().filter(|_| there) else {
            return false;
        };
        let charges = input.reported_executing == Some(cycle.charge_task);
        let left = !charges
            && match cycle.docked_at {
                Some((x, y)) => (at.0 - x).hypot(at.1 - y) > LEFT_CHARGER_M,
                // Not seen there by this fleet run: it may have been moved since it arrived.
                None => !self.is_at_charger(cycle, at),
            };
        let Some(cycle) = self.charge_assignments.get_mut(&input.robot_id) else {
            return false;
        };
        // It may have driven in to the charger's contacts since it was asked.
        if charges || cycle.docked_at.is_none() && !left {
            cycle.docked_at = Some(at);
        }
        if left {
            tracing::info!(robot = %input.robot_id, charger = %cycle.charger, "the robot is no longer at the charger it was to charge at: the charger is let go, and the robot sent again");
        }
        left
    }

    /// Whether `at` is where a robot stands that is to charge by `cycle`: at the charger, or
    /// in its dock from the entry node on, where one is asked that drives in to the contacts
    /// itself.
    fn is_at_charger(&self, cycle: &ChargeAssignment, at: (f64, f64)) -> bool {
        let world = self.world.as_ref();
        let dock = world.zip(cycle.dock_node.as_deref());
        let place = |node: &str| {
            let node = world?.drawn().get_node(node)?;
            Some((node.position.x, node.position.y))
        };
        let stand = dock.and_then(|(_, node)| place(node));
        let stand = stand.unwrap_or(cycle.dock_xy);
        let entry = dock.and_then(|(world, node)| world.dock_entry(node));
        let way_in = off(at, entry.and_then(place).unwrap_or(stand), stand);
        way_in <= LEFT_CHARGER_M
            || dock.is_some_and(|(world, node)| world.reached(node, at.0, at.1))
    }

    /// Opens a charge cycle for `input`'s robot at `charger`, reserved for it
    /// already: the drive there, or the charge where it stands.
    fn begin_charge_cycle(
        &mut self,
        input: &RobotInput,
        charger: ChargerId,
        step: Option<EquipmentStep>,
        inputs: &[RobotInput],
        dispatches: &mut Vec<DispatchIntent>,
    ) {
        self.handed.remove(&input.robot_id);
        self.trip_left.remove(&input.robot_id);
        let (dock_node, dock_xy) = self.charger_stand(&charger, step.as_ref());
        // On the charger already: it charges there, with no drive. See ADR-095.
        let in_place = self.charges_in_place(input, dock_node.as_deref(), dock_xy, step.as_ref());
        let assignment = ChargeAssignment {
            charger,
            stage: if in_place {
                ChargeStage::Docking
            } else {
                ChargeStage::Dispatching
            },
            nav_task: Uuid::new_v4(),
            charge_task: Uuid::new_v4(),
            target_soc: self.target_soc,
            dock_node,
            dock_xy,
            step,
            releasing_since_ms: None,
            docked_at: input.place_now().filter(|_| in_place),
            charging_from: None,
            for_work: false,
            rise_from: None,
            jump_from: None,
            jumped: false,
            trip: TripWatch::default(),
        };
        let (task_uuid, spec) = if in_place {
            (assignment.charge_task, self.charge_task_spec(&assignment))
        } else {
            let (spec, unsent) = self.charge_nav_spec(&assignment, input.robot_id, inputs);
            match unsent {
                Some(Unsent::NoRoute(why)) => {
                    self.drop_unrouted_charge(input.robot_id, &assignment.charger, &why);
                    return;
                }
                // The cycle stands, its drive sent once the robot may go (see
                // `send_charge_drive`).
                Some(Unsent::NotYet | Unsent::Refused) => {
                    self.charge_assignments.insert(input.robot_id, assignment);
                    return;
                }
                None => {}
            }
            (assignment.nav_task, spec)
        };
        dispatches.push(DispatchIntent {
            robot_id: input.robot_id,
            task_uuid,
            spec,
        });
        let (robot_id, charger, direct) = (
            input.robot_id,
            assignment.charger.clone(),
            assignment.step.is_some(),
        );
        self.charge_assignments.insert(robot_id, assignment);
        if in_place {
            self.reached_charger(robot_id, &charger, direct);
        }
    }

    /// Where a robot stands to charge at `charger`: the contact node of its port
    /// when the robot works the charger over its own PIO, else the charger's own
    /// place and the node nearest it.
    pub(super) fn charger_stand(
        &self,
        charger: &ChargerId,
        step: Option<&EquipmentStep>,
    ) -> (Option<String>, (f64, f64)) {
        match step {
            Some(step) => self.contact_node_dock(step),
            None => self.charger_dock(charger),
        }
    }

    /// Whether `input`'s robot stands on a place: reached `node` (nearest it and
    /// within its arrival radius), or without a world within
    /// [`CHARGER_STAND_M`] of `xy`. What counts for this robot's own moves —
    /// charging where it stands, leaving a charger — since driving is skipped on
    /// it. A robot that does not know where it is stands nowhere.
    pub(super) fn stands_on(&self, input: &RobotInput, node: Option<&str>, xy: (f64, f64)) -> bool {
        let Some((x, y)) = input.place_now() else {
            return false;
        };
        match (node, self.world.as_ref()) {
            (Some(node), Some(world)) => world.reached(node, x, y),
            _ => (x - xy.0).hypot(y - xy.1) <= CHARGER_STAND_M,
        }
    }

    /// Whether `input`'s robot charges where it stands at a charger whose stand is `node`, or
    /// `xy`: it [stands on](Self::stands_on) it, and docked where it runs the charger's `step`
    /// itself. In the dock short of that it comes in again by the entry node, as for any work
    /// there ([`WorldContext::in_its_dock`]).
    fn charges_in_place(
        &self,
        input: &RobotInput,
        node: Option<&str>,
        xy: (f64, f64),
        step: Option<&EquipmentStep>,
    ) -> bool {
        let dock = self.world.as_ref().zip(node).filter(|_| step.is_some());
        self.stands_on(input, node, xy)
            && !dock.is_some_and(|(world, node)| world.in_its_dock(input, node))
    }

    /// Whether `input`'s robot keeps a place from other robots: `node` is one of the
    /// [nodes it keeps](Self::nodes_kept_by), or without a world it is, or says it is,
    /// within [`CHARGER_STAND_M`] of `xy`.
    fn keeps(&self, input: &RobotInput, node: Option<&str>, xy: (f64, f64)) -> bool {
        match (node, self.world.as_ref()) {
            (Some(node), Some(world)) => self.nodes_kept_by(input, world).any(|kept| kept == node),
            _ => places_of(input).any(|(x, y)| (x - xy.0).hypot(y - xy.1) <= CHARGER_STAND_M),
        }
    }

    /// The nodes `input`'s robot keeps from being chosen for another to stand at: the one
    /// nearest it, also where it says it is and is not believed, and those of the way it
    /// may still drive though its task ended (see [`UnheardWay`]), anywhere on which it
    /// may stand. Wider than [`stands_on`](Self::stands_on) on purpose: a robot on its way
    /// onto or off a place still holds it, and so does one that no longer knows where it
    /// is. The rest of a route it drives is not among them: it only passes. See ADR-103.
    pub(super) fn nodes_kept_by<'w>(
        &'w self,
        input: &RobotInput,
        world: &'w WorldContext,
    ) -> impl Iterator<Item = &'w str> {
        let way = self.unheard_ways.get(&input.robot_id);
        places_of(input)
            .filter_map(|(x, y)| world.nearest_node_id(x, y))
            .chain(
                way.into_iter()
                    .flat_map(UnheardWay::driven)
                    .map(String::as_str),
            )
            .chain(self.link_set_off_on(input).map(|(from, _)| from))
    }

    /// The cycle has its robot on the charger: power is asked for and the cycle
    /// waits for the robot to take the charge. A charger the robot works over its
    /// own PIO is asked for power by the protocol, not by the fleet.
    fn reached_charger(&mut self, robot_id: Uuid, charger: &ChargerId, direct: bool) {
        if !direct {
            let _ = self.command_charger(charger, ChargeCommand::Charge);
        }
        if let Some(a) = self.charge_assignments.get_mut(&robot_id) {
            a.stage = ChargeStage::Docking;
        }
        // The nav route has served its purpose; drop it so the parked, charging
        // robot stops taking part in per-hop traffic gating.
        self.clear_route(robot_id);
        let envelope = self.envelope();
        self.append(ProbeEvent::ChargingStarted {
            envelope,
            robot_id: robot_id.to_string(),
            charger_id: charger.to_string(),
        });
    }

    /// Reserve a free charger `input`'s robot fits, commanding it `Reserve`.
    /// Returns its id and the step at its port when the robot works it over its
    /// own PIO, or `None` if none is free. The charger the robot stands on comes
    /// first; then, of the few nearest in a straight line, the one it reaches
    /// soonest by route, which reads what stands in the way. The charger the
    /// robot's last charge stopped at is passed over while another is free.
    ///
    /// A charger is free only if it reports assignable, no active assignment
    /// still references it, **and** no other robot stands on it or on a node
    /// that interferes with its stand, nor charges at one. A robot in
    /// `Releasing` has commanded its charger `Idle` but may still be docked, and
    /// one whose cycle has ended may stay on its charger (ADR-095), so a charger
    /// reporting `Idle` is not enough. A charger whose port cannot be worked
    /// ([`judge_charger_ports`](Self::judge_charger_ports)) or whose stand no
    /// robot may be sent to ([`charger_open`](Self::charger_open)) is passed over.
    ///
    /// A charger whose driver rejects the reservation joins `refused`, and the
    /// next free one is tried.
    fn reserve_free_charger(
        &self,
        input: &RobotInput,
        inputs: &[RobotInput],
        refused: &mut HashSet<ChargerId>,
    ) -> Option<(ChargerId, Option<EquipmentStep>)> {
        loop {
            let (charger, step, _) = self.pick_free_charger_except(input, inputs, refused)?;
            if self
                .charger(&charger)
                .is_some_and(|c| c.set_desired(ChargeCommand::Reserve).is_ok())
            {
                return Some((charger, step));
            }
            refused.insert(charger);
        }
    }

    /// The free charger [`reserve_free_charger`](Self::reserve_free_charger)
    /// would reserve for `input`'s robot, without reserving it: its id, the
    /// step at its port, and the seconds the robot takes to reach it (infinite
    /// where no route reaches any).
    ///
    /// A charger [handed](Self::hand_over_charger) to another robot is not
    /// free. One handed to this robot is the one it takes while the robot that
    /// gave it up still frees it; once freed but not to be started at — a
    /// robot standing on it, its stand closed — any other free one is taken:
    /// the hand-over is for the robot short of charge, never a reason for it
    /// to wait. A charger the robot last gave up on its way to
    /// it is passed over while another is free, as one its last charge ended
    /// at is.
    pub(super) fn pick_free_charger(
        &self,
        input: &RobotInput,
        inputs: &[RobotInput],
    ) -> Option<(ChargerId, Option<EquipmentStep>, f64)> {
        self.pick_free_charger_except(input, inputs, &HashSet::new())
    }

    /// [`pick_free_charger`](Self::pick_free_charger), passing over the chargers
    /// in `refused`: those whose driver rejected a reservation this tick.
    fn pick_free_charger_except(
        &self,
        input: &RobotInput,
        inputs: &[RobotInput],
        refused: &HashSet<ChargerId>,
    ) -> Option<(ChargerId, Option<EquipmentStep>, f64)> {
        // A charger whose stand interferes with a node another robot keeps or
        // charges at is no freer: the robot would stand short of it for as
        // long as the other stays. See ADR-105.
        let partners = self
            .world
            .as_ref()
            .map(|world| world.node_pairs.partners())
            .unwrap_or_default();
        let kept: HashSet<&str> = self.world.as_ref().map_or_else(HashSet::new, |world| {
            inputs
                .iter()
                .filter(|other| other.robot_id != input.robot_id)
                .flat_map(|other| self.nodes_kept_by(other, world))
                .collect()
        });
        let charging_at: HashSet<String> = self
            .charge_assignments
            .iter()
            .filter(|(robot, _)| **robot != input.robot_id)
            .filter_map(|(_, a)| {
                let step = self
                    .world
                    .as_ref()
                    .and_then(|w| w.charger_step(a.charger.as_str()).ok().flatten());
                self.charger_stand(&a.charger, step.as_ref()).0
            })
            .collect();
        let beside_taken = |node: &str| {
            partners
                .get(node)
                .into_iter()
                .flatten()
                .any(|p| kept.contains(p.as_str()) || charging_at.contains(p))
        };
        let mut free: Vec<_> = self
            .chargers
            .iter()
            .filter_map(|c| {
                if refused.contains(c.id())
                    || !c.readout().status.is_assignable()
                    || self.charger_held(c.id(), input.robot_id)
                {
                    return None;
                }
                let step = self
                    .world
                    .as_ref()
                    .map_or(Ok(None), |w| w.charger_step(c.id().as_str()))
                    .ok()?;
                let (node, xy) = self.charger_stand(c.id(), step.as_ref());
                let taken = inputs.iter().any(|other| {
                    other.robot_id != input.robot_id && self.keeps(other, node.as_deref(), xy)
                }) || node.as_deref().is_some_and(beside_taken);
                let here = self.charges_in_place(input, node.as_deref(), xy, step.as_ref());
                (!taken
                    && self.charger_fits(input, c.id(), step.as_ref())
                    && self.charger_open(c.id(), step.as_ref()))
                .then_some((c, step, here, node, xy))
            })
            .collect();
        let ended_at: Vec<&ChargerId> = [&self.stopped_charges, &self.failed_charges]
            .iter()
            .filter_map(|waits| waits.get(&input.robot_id))
            .map(|wait| &wait.charger)
            .chain(self.trip_left.get(&input.robot_id))
            .collect();
        let eta_of = |here: bool, node: Option<&String>| match (here, node) {
            (true, _) => 0.0,
            (false, Some(node)) => self.time_to(input, node).unwrap_or(f64::INFINITY),
            (false, None) => f64::INFINITY,
        };
        if let Some((held, _)) = self.handed.get(&input.robot_id) {
            if let Some(at) = free.iter().position(|f| f.0.id() == held) {
                let (charger, step, here, node, _) = free.swap_remove(at);
                return Some((charger.id().clone(), step, eta_of(here, node.as_ref())));
            }
            if self.charge_assignments.values().any(|a| a.charger == *held) {
                return None;
            }
        }
        // The charger it stands on first; then the one it reaches soonest. The
        // few nearest by straight line are routed, as the rest are rarely
        // sooner and each route is a search. Where a route reaches none of them
        // but those its last charge ended at, the search goes on to the first
        // one that can be gone to, or the robot would try the near ones in turn
        // and never that one.
        let (x, y) = input.place_now()?;
        let line = |xy: (f64, f64)| (xy.0 - x).hypot(xy.1 - y);
        free.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| line(a.4).total_cmp(&line(b.4))));
        let mut soonest: Vec<f64> = Vec::with_capacity(CHARGERS_ROUTED);
        let mut found = false;
        for (charger, _, here, node, _) in &free {
            if found && soonest.len() >= CHARGERS_ROUTED {
                break;
            }
            let eta = eta_of(*here, node.as_ref());
            found |= eta.is_finite() && !ended_at.contains(&charger.id());
            soonest.push(eta);
        }
        let pick = soonest_to_go_to(&soonest, |i| ended_at.contains(&free[i].0.id()))?;
        let eta = soonest[pick];
        let (charger, step, ..) = free.swap_remove(pick);
        Some((charger.id().clone(), step, eta))
    }

    /// Seconds `input`'s robot takes to reach `node` by its quickest route, the
    /// drive to the node it sets off from counted, as work is estimated; `None`
    /// where no route reaches it.
    pub(super) fn time_to(&self, input: &RobotInput, node: &str) -> Option<f64> {
        self.time_to_by(input, node, WorldContext::quickest_route_for)
    }

    /// [`Self::time_to`] with nothing in the way: the seconds the drive takes
    /// ([`WorldContext::drive_route_for`]).
    pub(super) fn drive_time_to(&self, input: &RobotInput, node: &str) -> Option<f64> {
        self.time_to_by(input, node, WorldContext::drive_route_for)
    }

    /// Seconds `input`'s robot takes to drive the rest of the route it was
    /// given, where that route ends at `node`: the straight way to the route
    /// node it drives to next, then the route as it runs, with nothing in the
    /// way. A route sent round robots in the way, or kept off a node, is often
    /// longer than any route a search would pick now, and the robot drives the
    /// one it has. `None` for a robot with no route to `node`.
    pub(super) fn route_drive_secs(&mut self, input: &RobotInput, node: &str) -> Option<f64> {
        if self
            .routes
            .get(&input.robot_id)
            .and_then(|route| route.last())
            .is_none_or(|last| last != node)
        {
            return None;
        }
        let next = match self.route_progress(input)? {
            RouteProgress::Next(next) => next,
            RouteProgress::Unsaid { approaching } => usize::from(!approaching),
        };
        let world = self.world.as_ref()?;
        let route = self.routes.get(&input.robot_id)?;
        let Some(ahead) = route.get(next..).filter(|rest| !rest.is_empty()) else {
            return Some(0.0);
        };
        let travel = world.travel(&Reach::of(input));
        let first = world.graph.get_node(&ahead[0])?;
        let (x, y) = input.place()?;
        let lead = (first.position.x - x).hypot(first.position.y - y);
        let on = world.graph.time_along(ahead, &travel)?;
        Some(lead / travel.cruise_mps + on)
    }

    fn time_to_by(
        &self,
        input: &RobotInput,
        node: &str,
        route: fn(&WorldContext, &str, &str, &Reach) -> Result<PathResult, WorldError>,
    ) -> Option<f64> {
        let world = self.world.as_ref()?;
        let reach = Reach::of(input);
        let travel = world.travel(&reach);
        world
            .exits(input, Bound::To(node))
            .into_iter()
            .filter_map(|(start, lead, _)| {
                let on = if start == node {
                    0.0
                } else {
                    route(world, &start, node, &reach).ok()?.total_cost
                };
                Some(lead / travel.cruise_mps + on)
            })
            .min_by(f64::total_cmp)
    }

    /// Whether `charger` is kept from `robot`: another robot's charge cycle
    /// holds it, or it was [handed](Self::hand_over_charger) to another robot.
    pub(super) fn charger_held(&self, charger: &ChargerId, robot: Uuid) -> bool {
        self.charge_assignments
            .values()
            .any(|a| a.charger == *charger)
            || self
                .handed
                .iter()
                .any(|(taker, (held, _))| *taker != robot && held == charger)
    }

    /// Whether `input`'s robot can charge at `charger`, whose port has it run
    /// `step`: the charger [takes](Self::charger_takes) its model, it is
    /// [fitted](Self::charger_equipped) for it and its model can
    /// [drive into](Self::charger_drivable) the port's dock.
    pub(super) fn charger_fits(
        &self,
        input: &RobotInput,
        charger: &ChargerId,
        step: Option<&EquipmentStep>,
    ) -> bool {
        self.charger_takes(input, charger)
            && self.charger_equipped(input, step)
            && self.charger_drivable(input, step)
    }

    /// Whether `charger`'s type lists `input`'s robot's model, or lists none.
    /// It holds for a charger the fleet commands as for one the robot works.
    pub(super) fn charger_takes(&self, input: &RobotInput, charger: &ChargerId) -> bool {
        self.world
            .as_ref()
            .is_none_or(|w| w.charger_takes(charger.as_str(), input.model_id.as_deref()))
    }

    /// Whether `input`'s robot carries what a charger whose port has it run `step`
    /// asks for: one it works over its own PIO module asks for a charge contactor
    /// and the module the protocol's medium speaks. A charger the fleet commands
    /// fits any robot that has not announced to be without its contactor.
    pub(super) fn charger_equipped(
        &self,
        input: &RobotInput,
        step: Option<&EquipmentStep>,
    ) -> bool {
        let Some(step) = step else {
            let announced = self.readiness.get(&input.robot_id);
            let without = announced
                .is_some_and(|r| r.unfitted.iter().any(|c| c == capability::CHARGE_CONTACTOR));
            return !without;
        };
        let pio = self
            .world
            .as_ref()
            .and_then(|w| w.pio_capability_of(&step.port));
        let fitted = self.usable_capabilities(input);
        fitted.has(capability::CHARGE_CONTACTOR) && pio.is_none_or(|cap| fitted.has(cap))
    }

    /// Whether `input`'s robot's model can drive into the dock of the port a
    /// charger has it run `step` at and back out: a robot sent to one it cannot
    /// drive refuses the charge, and the next charger it is sent to may be the
    /// same kind. Which face meets the charger is not asked: where a model carries
    /// its charge contacts is the robot's own business (see [`dock_fit::can_drive`]).
    /// A charger the fleet commands, one whose port is not in a dock, or a robot
    /// that does not say how it drives asks nothing. See ADR-094.
    fn charger_drivable(&self, input: &RobotInput, step: Option<&EquipmentStep>) -> bool {
        let Some(step) = step else {
            return true;
        };
        let dock = self
            .world
            .as_ref()
            .and_then(|w| w.dock_at(&step.port).map(|(_, dock)| dock));
        let drive = input
            .handover
            .announce
            .as_ref()
            .and_then(|announce| announce.drive.as_ref());
        match (drive, dock) {
            (Some(drive), Some(dock)) => dock_fit::can_drive(drive, &dock),
            _ => true,
        }
    }

    /// Whether `robot` booted and has not yet announced what it has fitted
    /// (see [`Readiness::unannounced`](crate::readiness::Readiness)), within
    /// [`ANNOUNCE_GRACE_MS`](crate::readiness::ANNOUNCE_GRACE_MS) of when it was
    /// first seen so: past that, the work held for it is named.
    pub(super) fn announcing_soon(&self, robot: Uuid) -> bool {
        let now = self.clock.sim_time_ms();
        self.readiness.get(&robot).is_some_and(|r| r.unannounced)
            && self.unannounced_since.get(&robot).is_none_or(|since| {
                now.saturating_sub(*since) < crate::readiness::ANNOUNCE_GRACE_MS
            })
    }

    /// The capabilities `input`'s robot can be given work by: its roster, less the
    /// fitted ones its boot did not announce. A robot not yet judged keeps its
    /// roster. See ADR-088.
    pub(super) fn usable_capabilities(&self, input: &RobotInput) -> Capabilities {
        self.readiness.get(&input.robot_id).map_or_else(
            || input.capabilities.clone(),
            |r| r.capabilities(&input.capabilities),
        )
    }

    /// Lets go of the chargers [handed](Self::hand_over_charger) to robots
    /// that no longer wait for them: started elsewhere, charged enough, gone
    /// from the fleet or out of service, or held [`HANDED_HOLD_MS`] already.
    /// A robot giving up its own trip for the one handed to it still waits.
    fn settle_handed(&mut self, inputs: &[RobotInput]) {
        let low_soc = self.low_soc;
        let now = self.clock.sim_time_ms();
        self.handed
            .retain(|_, (_, since)| now.saturating_sub(*since) < HANDED_HOLD_MS);
        let waiting: HashSet<Uuid> = inputs
            .iter()
            .filter(|input| match self.charge_assignments.get(&input.robot_id) {
                Some(cycle) => cycle.stage == ChargeStage::Releasing,
                None => !input.tripped && input.battery.is_finite() && input.battery <= low_soc,
            })
            .map(|input| input.robot_id)
            .collect();
        self.handed.retain(|robot, _| waiting.contains(robot));
    }

    /// Gives `taker`, which needs a charger more, the charger of a robot still
    /// on its way to one, and returns the stop to send that robot.
    ///
    /// Only a robot at [`CHARGE_HELD_DANGER_SOC`] or below takes one. Of the
    /// robots on their way — not yet at their charger, not short themselves,
    /// holding [`HANDOVER_MARGIN_SOC`] more than `taker` — whose charger
    /// `taker` fits, the one whose charger `taker` reaches soonest gives it up.
    /// A `taker` already on a trip of `within_s` seconds takes one only as a
    /// late robot switches chargers, when it is reached clearly sooner
    /// ([`TRIP_SWITCH_SHARE`], [`TRIP_SWITCH_GAIN_S`]): its new trip is often
    /// late as well, and a few seconds gained would pass it from charger to
    /// charger. The charger is held for `taker` while the other robot frees it;
    /// that robot queues again at once and, with charge to spare, takes the
    /// next free charger. Without this the order robots set off in decides who
    /// charges: one that left at 30 % keeps its charger ahead of one that came
    /// later at 10 %. See ADR-085.
    pub(super) fn hand_over_charger(
        &mut self,
        taker: &RobotInput,
        inputs: &[RobotInput],
        within_s: Option<f64>,
    ) -> Vec<InterruptIntent> {
        let now = self.clock.sim_time_ms();
        if !taker.battery.is_finite()
            || taker.battery > CHARGE_HELD_DANGER_SOC
            || self.handed.contains_key(&taker.robot_id)
            || self
                .handover_checked
                .get(&taker.robot_id)
                .is_some_and(|at| now.saturating_sub(*at) < TRIP_CHECK_MS)
        {
            return Vec::new();
        }
        let Some((x, y)) = taker.place_now() else {
            return Vec::new();
        };
        self.handover_checked.insert(taker.robot_id, now);
        let pace = self.trip_pace(taker);
        let mut givers: Vec<(Uuid, ChargerId, String, f64)> = self
            .charge_assignments
            .iter()
            .filter(|(robot, cycle)| {
                **robot != taker.robot_id
                    && matches!(cycle.stage, ChargeStage::Dispatching | ChargeStage::EnRoute)
                    && !matches!(cycle.trip.late, Some((TripLate::Short, ..)))
                    && self.charger_fits(taker, &cycle.charger, cycle.step.as_ref())
                    && inputs.iter().any(|other| {
                        other.robot_id == **robot
                            && other.battery.is_finite()
                            && other.battery >= taker.battery + HANDOVER_MARGIN_SOC
                    })
            })
            .filter_map(|(robot, cycle)| {
                let line = (cycle.dock_xy.0 - x).hypot(cycle.dock_xy.1 - y);
                Some((
                    *robot,
                    cycle.charger.clone(),
                    cycle.dock_node.clone()?,
                    line,
                ))
            })
            .collect();
        // The few nearest by straight line are routed, as reserving does.
        givers.sort_by(|a, b| a.3.total_cmp(&b.3).then(a.0.cmp(&b.0)));
        let pick = givers
            .into_iter()
            .take(CHARGERS_ROUTED)
            .filter_map(|(robot, charger, node, _)| {
                Some((robot, charger, self.time_to(taker, &node)?))
            })
            .filter(|(.., eta)| {
                within_s.is_none_or(|within| clearly_sooner(*eta * pace, within * pace))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2));
        let Some((giver, charger, eta)) = pick else {
            return Vec::new();
        };
        let Some(stop) = self.give_up_trip(giver) else {
            return Vec::new();
        };
        self.handed.insert(taker.robot_id, (charger.clone(), now));
        tracing::info!(
            %giver, taker = %taker.robot_id, %charger, eta_s = eta,
            "a robot on its way to charge gives its charger up to one that needs it more",
        );
        self.note_event(
            &giver.to_string(),
            CHARGE_HANDED_OVER_CODE,
            "Caution",
            "the robot gave its charger up to a robot lower on charge and queues again".to_owned(),
            alarm_params([
                ("charger", charger.to_string()),
                ("to_robot", taker.robot_id.to_string()),
            ]),
        );
        vec![stop]
    }

    /// Ends `robot`'s charge cycle, however it ends: its trip and its charge are
    /// ended work from now, so a robot still reporting one is told to stop it
    /// and a late report of one is left, not taken for work the fleet does not
    /// know.
    pub(super) fn end_charge_cycle(&mut self, robot: Uuid) {
        if let Some(cycle) = self.charge_assignments.remove(&robot) {
            self.note_ended_tasks([cycle.nav_task, cycle.charge_task]);
        }
        self.back_out_held_since.remove(&robot);
    }

    /// A charge that ended as a charge should, at its target or as its charger
    /// said it was done: recorded as [`Self::charged`], and, one in which no
    /// jump was read, the next normal charge [`super::CHARGE_SOC_JUMP_CODE`] waits
    /// for to clear. A charge let go early for work is not one. See ADR-085.
    fn charged_in_full(&mut self, robot_id: Uuid, charger: &ChargerId) {
        let jumped = self
            .charge_assignments
            .get(&robot_id)
            .is_some_and(|cycle| cycle.jumped);
        self.charged(robot_id, charger);
        if !jumped {
            self.soc_jumps.remove(&robot_id);
        }
    }

    /// Records that `robot_id` charged to the end at `charger`, which settles
    /// what an earlier stopped, failed or pulled-off charge left standing.
    pub(super) fn charged(&mut self, robot_id: Uuid, charger: &ChargerId) {
        let envelope = self.envelope();
        self.append(ProbeEvent::ChargingCompleted {
            envelope,
            robot_id: robot_id.to_string(),
            charger_id: charger.to_string(),
        });
        self.stopped_charges.remove(&robot_id);
        self.failed_charges.remove(&robot_id);
    }

    /// Takes what ended a charge task short of its end, and returns whether it
    /// was one of the two ends noted here. A stop by the robot's safety policy
    /// holds the robot back from charging for a wait ([`CHARGE_STOPPED_CODE`]),
    /// in place of a wait an earlier failure set; a robot people moved off the
    /// charger is noted for the operator ([`PULLED_OFF_CHARGER_CODE`]) and sent
    /// again at once, as people are handling it.
    fn note_charge_end(
        &mut self,
        robot_id: Uuid,
        charger: &ChargerId,
        error: &str,
        handshake: Option<&HandshakeFailure>,
    ) -> bool {
        if error == probe_fleet_interface::CHARGE_STOPPED {
            let wait = self.next_charge_wait(
                self.stopped_charges.get(&robot_id),
                charger,
                error,
                CHARGE_RETRY_FIRST_MS,
                CHARGE_RETRY_MAX_MS,
            );
            tracing::warn!(
                robot = %robot_id,
                %charger,
                wait_s = wait.wait_ms / 1000,
                "the robot stopped its charge on its safety policy: it is sent to charge again after the wait"
            );
            self.stopped_charges.insert(robot_id, wait);
            self.failed_charges.remove(&robot_id);
            return true;
        }
        let moved_off = handshake.is_some_and(|h| h.cause == Some(HandshakeCause::MovedOff));
        if moved_off {
            tracing::warn!(robot = %robot_id, %charger, "people moved the robot off the charger mid-charge");
            self.note_event(
                &robot_id.to_string(),
                PULLED_OFF_CHARGER_CODE,
                "Warning",
                "people moved the robot off the charger while its contacts touched — \
                 take it out of automatic at the charger and let the charger let go before \
                 moving it"
                    .to_owned(),
                alarm_params([("charger", charger.to_string())]),
            );
        }
        moved_off
    }

    /// Holds `robot_id` back from charging for a wait after its charge cycle
    /// failed on `error`. See [`CHARGE_FAILED_CODE`].
    fn note_failed_charge(&mut self, robot_id: Uuid, charger: &ChargerId, error: &str) {
        let wait = self.next_charge_wait(
            self.failed_charges.get(&robot_id),
            charger,
            error,
            CHARGE_FAILED_RETRY_FIRST_MS,
            CHARGE_FAILED_RETRY_MAX_MS,
        );
        tracing::warn!(
            robot = %robot_id,
            %charger,
            %error,
            wait_s = wait.wait_ms / 1000,
            "the robot's charge cycle failed: it is sent to charge again after the wait"
        );
        self.failed_charges.insert(robot_id, wait);
    }

    /// The wait after a charge that ended short at `charger`: `first_ms` after
    /// the first, and twice the `last` one after each further, up to `max_ms`.
    fn next_charge_wait(
        &self,
        last: Option<&ChargeWait>,
        charger: &ChargerId,
        reason: &str,
        first_ms: u64,
        max_ms: u64,
    ) -> ChargeWait {
        let wait_ms = last.map_or(first_ms, |w| (w.wait_ms * 2).min(max_ms));
        ChargeWait {
            charger: charger.clone(),
            reason: reason.to_owned(),
            wait_ms,
            next_ms: self.clock.sim_time_ms() + wait_ms,
        }
    }

    /// Sorts the chargers by whether a cycle can start at their port, for
    /// [`judge_unworkable`](Self::judge_unworkable) to alarm on along with the
    /// held tasks. A charger whose port has the robot run a protocol this world
    /// carries no body for would send the robot in without the handshake the
    /// charger waits for. Each is logged once when it starts to be passed over.
    fn judge_charger_ports(&mut self) {
        let mut unworkable = BTreeSet::new();
        if let Some(world) = &self.world {
            for charger in &self.chargers {
                let id = charger.id().as_str();
                if let Err(Unworkable::Protocol(_)) = world.charger_step(id) {
                    unworkable.insert(id.to_owned());
                }
            }
        }
        for charger in unworkable.difference(&self.unworkable_chargers) {
            tracing::warn!(
                %charger,
                "charger passed over: the world carries no body for the protocol its port runs"
            );
        }
        self.unworkable_chargers = unworkable;
    }

    /// The contact node of a charger's port and its position: where the robot's
    /// drive ends. The robot stops short of it at the entry node when the port
    /// runs a protocol, and the protocol's docking stage drives the entry link.
    /// See ADR-094.
    fn contact_node_dock(&self, step: &EquipmentStep) -> (Option<String>, (f64, f64)) {
        let xy = self
            .world
            .as_ref()
            .and_then(|w| w.graph.get_node(&step.contact_node))
            .map(|n| (n.position.x, n.position.y))
            .unwrap_or_default();
        (Some(step.contact_node.clone()), xy)
    }

    /// Lets go of a cycle whose robot was told to stop once the time the stop
    /// can take has run out, whether or not its answer came.
    ///
    /// The bound follows what the robot was last heard doing: one on the
    /// charge task at a charger it works over its own PIO first runs the
    /// charger's protocol to its end, so it has the longest pass of it; one on
    /// the drive there, or on neither task, answers at once. A margin covers a
    /// slow link and an answer still on its way, so a robot heard on neither
    /// task is not let go before the event that ends the cycle with its reason. Nor is one
    /// that may be on its way to the charger and not say so ([`Self::may_work_unsaid`]),
    /// before it stands: the way it was let drive there is let go with the cycle. One with
    /// no such way drives about without its charge, and is waited for no longer than any
    /// that leaves its work out by a slip ([`Self::drives_unsaid_for_long`]): it is then
    /// told to stand and named, and its charger is another's.
    ///
    /// The charger is released, and both tasks count as ended: the cycle may
    /// have been stopped on its way, with the drive the task to stop. A robot
    /// still on either is told to stop again and then left for a person, as
    /// with any task it keeps after being told to stop.
    fn watch_release(&mut self, robot_id: Uuid, assignment: &ChargeAssignment, input: &RobotInput) {
        let Some(since) = assignment.releasing_since_ms else {
            return;
        };
        let on_charge = input.reported_executing == Some(assignment.charge_task);
        let protocol_ms = if on_charge {
            assignment
                .step
                .as_ref()
                .and_then(|step| step.protocol.as_ref())
                .map_or(0, |p| p.body.longest_pass_s() * 1000)
        } else {
            0
        };
        let on_its_way = || {
            self.may_work_unsaid(input)
                && (self.routes.contains_key(&robot_id) || !self.drives_unsaid_for_long(robot_id))
        };
        if self.clock.sim_time_ms().saturating_sub(since) <= protocol_ms + HANDSHAKE_STOP_MARGIN_MS
            || !input.silent && on_its_way()
        {
            return;
        }
        let kept = on_charge || input.reported_executing == Some(assignment.nav_task);
        if kept {
            tracing::warn!(
                robot = %robot_id,
                charger = %assignment.charger,
                "the robot did not end its charge after being told to stop: the charger is let go"
            );
        } else {
            tracing::info!(
                robot = %robot_id,
                charger = %assignment.charger,
                "the robot is off its charge with no answer to the stop: the charger is let go"
            );
        }
        let _ = self.command_charger(&assignment.charger, ChargeCommand::Idle);
        self.end_charge_cycle(robot_id);
        self.clear_route(robot_id);
    }

    /// The node a charger stands on, if a world is configured, and its world
    /// position: the node of the world as drawn nearest it, switched on or not.
    ///
    /// The robot charges on that node and no other: a node further off is not
    /// where the charger's contacts are. A charger whose node no robot may be
    /// sent to is passed over ([`charger_open`](Self::charger_open)) rather than
    /// another node taken in its place.
    fn charger_dock(&self, charger_id: &ChargerId) -> (Option<String>, (f64, f64)) {
        let Some(charger) = self.charger(charger_id) else {
            return (None, (0.0, 0.0));
        };
        let xy = charger.position();
        let node = self.world.as_ref().and_then(|w| {
            w.design
                .graph
                .nodes()
                .map(|n| ((n.position.x - xy.0).hypot(n.position.y - xy.1), &n.id))
                .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(b.1)))
                .map(|(_, id)| id.clone())
        });
        (node, xy)
    }

    /// Whether a robot may be sent to `charger`'s stand to charge, as
    /// [`WorldContext::charges_on`] judges its node. Without a world, every
    /// charger may.
    pub(super) fn charger_open(&self, charger: &ChargerId, step: Option<&EquipmentStep>) -> bool {
        match (self.charger_stand(charger, step).0, self.world.as_ref()) {
            (Some(node), Some(world)) => world.charges_on(&node),
            _ => true,
        }
    }

    /// Whether `input`'s robot stands at `charger`'s stand or some route takes it
    /// there, other robots left out. Without a world, it does.
    pub(super) fn reaches_charger(
        &self,
        input: &RobotInput,
        charger: &ChargerId,
        step: Option<&EquipmentStep>,
    ) -> bool {
        let (node, xy) = self.charger_stand(charger, step);
        self.world.is_none()
            || self.charges_in_place(input, node.as_deref(), xy, step)
            || node.is_some_and(|node| self.drive_time_to(input, &node).is_some())
    }

    /// Build the nav-to-dock spec for a charge cycle, planning + attaching a
    /// route (and storing it for per-hop gating) when a world is configured, with
    /// why it does not go out beside it: no route reaches the charger
    /// ([`drop_unrouted_charge`](Self::drop_unrouted_charge)), or the way to the
    /// route's first node is held.
    ///
    /// The drive carries the charger's step when the robot runs its protocol, so
    /// the robot stops at the entry node for the handshake. See ADR-094.
    pub(super) fn charge_nav_spec(
        &mut self,
        assignment: &ChargeAssignment,
        robot_id: Uuid,
        inputs: &[RobotInput],
    ) -> (TaskSpec, Option<Unsent>) {
        let mut spec = TaskSpec::new(assignment.nav_task, "navigate")
            .with_param("target_x", serde_json::json!(assignment.dock_xy.0))
            .with_param("target_y", serde_json::json!(assignment.dock_xy.1));
        if let Some(node) = &assignment.dock_node {
            spec = spec.with_target(TaskBinding::node(node.clone()));
        }
        if let Some(step) = &assignment.step {
            spec = spec.with_equipment(step.clone());
        }
        self.try_plan_route(robot_id, spec, inputs)
    }

    /// The drive of `robot_id`'s charge cycle to its charger, emitted until the
    /// robot accepts it: none while its answer is out (see
    /// [`Self::may_send_own_move`]) or the way to its first node is held, and
    /// none where no route reaches the charger, which ends the cycle.
    fn send_charge_drive(
        &mut self,
        robot_id: Uuid,
        assignment: &ChargeAssignment,
        inputs: &[RobotInput],
    ) -> Option<DispatchIntent> {
        if self.sent_unanswered(assignment.nav_task).is_some() {
            return None;
        }
        let (spec, unsent) = self.charge_nav_spec(assignment, robot_id, inputs);
        match unsent {
            Some(Unsent::NoRoute(why)) => {
                self.end_charge_cycle(robot_id);
                self.drop_unrouted_charge(robot_id, &assignment.charger, &why);
                return None;
            }
            Some(Unsent::NotYet | Unsent::Refused) => return None,
            None => {}
        }
        Some(DispatchIntent {
            robot_id,
            task_uuid: assignment.nav_task,
            spec,
        })
    }

    /// Ends a charge cycle whose drive to `charger` no route reaches before
    /// anything goes out for it: the charger is let go and the cycle counts as
    /// failed, so the robot waits and then tries another charger first. A drive
    /// sent without its route would reach the charger by whatever way the robot
    /// takes, through what the world keeps it out of. See
    /// [`CHARGE_FAILED_CODE`].
    fn drop_unrouted_charge(&mut self, robot_id: Uuid, charger: &ChargerId, why: &PlanError) {
        let _ = self.command_charger(charger, ChargeCommand::Idle);
        self.clear_route(robot_id);
        self.note_failed_charge(
            robot_id,
            charger,
            &format!("no route reaches the charger: {why}"),
        );
    }

    /// Build the parked-charge spec. At a charger the robot works over its own
    /// PIO it carries the port's step, bound to the port, and the robot runs the
    /// charger's protocol from the entry node, driving the entry link the layout
    /// the spec names draws. See ADR-094.
    /// At a charger the robot works over its own PIO the robot stays on the
    /// contact once the protocol's signals are down, whatever the site does with
    /// charged robots: its next move leaves by the reverse link. A site that
    /// sends them to a wait node sends one from the charger it stands on, and one
    /// with no free wait node waits on its charger, not on the dock's entry node,
    /// where it would block the way in. See ADR-095.
    fn charge_task_spec(&self, assignment: &ChargeAssignment) -> TaskSpec {
        let mut spec = TaskSpec::new(assignment.charge_task, "charge");
        spec.layout = self.layout_ref();
        match &assignment.step {
            Some(step) => {
                let mut spec = spec
                    .with_target(TaskBinding::Port {
                        equipment_id: Some(step.equipment_id.clone()),
                        port: step.port.clone(),
                    })
                    .with_equipment(step.clone());
                spec.stay_docked = true;
                spec
            }
            // The robot is taken to be there by where it stands: the node it last passed
            // may be another.
            None => match &assignment.dock_node {
                Some(node) => spec.with_target(TaskBinding::node(node.clone())),
                None => spec,
            },
        }
    }

    /// Command a charger by id (interior-mutable `&self`).
    pub(super) fn command_charger(
        &self,
        charger_id: &ChargerId,
        command: ChargeCommand,
    ) -> Result<(), probe_charger::ChargerError> {
        match self.charger(charger_id) {
            Some(c) => c.set_desired(command),
            None => Err(probe_charger::ChargerError::Unavailable(
                charger_id.to_string(),
            )),
        }
    }

    fn charger(&self, charger_id: &ChargerId) -> Option<&dyn ChargerPort> {
        self.chargers
            .iter()
            .find(|c| c.id() == charger_id)
            .map(|boxed| &**boxed)
    }

    pub(super) fn is_charge_task(&self, robot_id: Uuid, task_uuid: Uuid) -> bool {
        self.charge_assignments
            .get(&robot_id)
            .is_some_and(|a| a.nav_task == task_uuid || a.charge_task == task_uuid)
    }

    /// Whether `task` is one the fleet drives `robot_id` with outside any
    /// mission: a step of its charge cycle, its park move before a swap, its
    /// move to a wait node, or its rejoin.
    pub(super) fn is_own_task(&self, robot_id: Uuid, task: Uuid) -> bool {
        self.is_charge_task(robot_id, task)
            || [&self.park_moves, &self.wait_moves, &self.rejoin_moves]
                .iter()
                .any(|moves| moves.get(&robot_id).is_some_and(|park| park.task == task))
    }

    /// Fold a charge-task event into the energy state machine (arrival at the
    /// dock → command Charge; nav/charge failure or the stop ack → release +
    /// drop the assignment). Synthetic charge tasks never enter the mission
    /// stream, so these events are absorbed here.
    pub(super) fn apply_charge_event(&mut self, event: &RobotTaskEvent) {
        let robot_id = event.robot_id();
        let task_id = event.task_id();
        let Some(assignment) = self.charge_assignments.get(&robot_id) else {
            return;
        };
        let charger = assignment.charger.clone();
        let nav_task = assignment.nav_task;
        let direct = assignment.step.is_some();
        let assignment = assignment.clone();
        let driving = matches!(
            assignment.stage,
            ChargeStage::Dispatching | ChargeStage::EnRoute
        );

        match event {
            // Arrived at the dock → start delivering power and park the cycle.
            // Only once: the arrival a robot repeats in its state frames is the
            // same arrival.
            RobotTaskEvent::TaskCompleted { .. } if task_id == nav_task && !driving => {}
            RobotTaskEvent::TaskCompleted { .. } if task_id == nav_task => {
                self.reached_charger(robot_id, &charger, direct);
            }
            // Let go to go round robots in its way, or to give way to them:
            // nothing of the charge failed. A trip given up meanwhile is
            // released instead.
            RobotTaskEvent::TaskFailed { error, .. }
                if task_id == nav_task
                    && driving
                    && error == probe_fleet_interface::CANCELLED
                    && self.reroute_cancels.contains_key(&task_id) =>
            {
                self.charge_trip_sent_round(robot_id, task_id);
            }
            RobotTaskEvent::TaskFailed { error, .. }
                if task_id == nav_task
                    && driving
                    && error == probe_fleet_interface::CANCELLED
                    && self.yield_cancels.contains_key(&task_id) =>
            {
                self.charge_trip_gives_way(robot_id, &assignment);
            }
            // Called off by the fleet's side with no note of why, as after a restart: the
            // trip is still wanted (see [`Self::called_off_and_forgot`]).
            RobotTaskEvent::TaskFailed { error, .. }
                if task_id == nav_task
                    && driving
                    && !self.switched_off_cancels.contains(&task_id)
                    && self.is_wanted_back(task_id, error) =>
            {
                self.charge_trip_sent_round(robot_id, task_id);
            }
            // The robot freed itself (the stop ack, or a nav/charge failure):
            // release the charger and end the cycle. A completion the fleet
            // decided on was recorded when it told the robot to stop; one the
            // charger decided on (it reported done) is recorded here.
            RobotTaskEvent::TaskFailed { .. } | RobotTaskEvent::TaskCompleted { .. } => {
                // The robot may be done before its answer to the charge is read.
                if matches!(event, RobotTaskEvent::TaskCompleted { .. })
                    && task_id == assignment.charge_task
                    && matches!(
                        assignment.stage,
                        ChargeStage::Docking | ChargeStage::Charging
                    )
                {
                    self.charged_in_full(robot_id, &charger);
                }
                // A failure answering the fleet's own stop is the end it asked for.
                if let RobotTaskEvent::TaskFailed {
                    error, handshake, ..
                } = event
                {
                    let noted = task_id == assignment.charge_task
                        && self.note_charge_end(robot_id, &charger, error, handshake.as_ref());
                    let steered = self.switched_off_cancels.remove(&task_id);
                    if !noted && !steered && assignment.stage != ChargeStage::Releasing {
                        let reason = failed_charge_reason(error, handshake.as_ref());
                        self.note_failed_charge(robot_id, &charger, &reason);
                    }
                }
                let _ = self.command_charger(&charger, ChargeCommand::Idle);
                self.end_charge_cycle(robot_id);
                self.clear_route(robot_id);
            }
            // Started / progress events for synthetic charge tasks are
            // absorbed — as is any future event kind (`RobotTaskEvent` is
            // `#[non_exhaustive]`, see ADR-019): only completion/failure
            // moves the charge state machine.
            _ => {}
        }
    }

    /// Takes `robot`'s answer to the cancel that sends its charge trip `task`
    /// round robots standing in its way (see [`Self::reroute_blocked`]): it
    /// keeps its charger, and the trip goes out again under a new task id, its
    /// route kept off their nodes. A late copy of the answer finds the old id
    /// ended. So does a trip called off with no note of why, by any way. See ADR-103.
    fn charge_trip_sent_round(&mut self, robot: Uuid, task: Uuid) {
        let off = self.reroute_cancels.remove(&task).unwrap_or_default();
        tracing::info!(%robot, %task, "the robot let its charge trip go for the fleet: it goes out again");
        let again = Uuid::new_v4();
        if let Some(cycle) = self.charge_assignments.get_mut(&robot) {
            cycle.nav_task = again;
            cycle.stage = ChargeStage::Dispatching;
        }
        self.reroutes.insert(again, off);
        self.note_ended_tasks([task]);
        self.clear_route(robot);
    }

    /// Takes `robot`'s answer to the cancel that makes it give way off its
    /// charge trip (see [`Self::give_way`]): the cycle ends as no failed
    /// charge and the charger is let go, and the robot moves to the node it
    /// gives way at as a move to a wait node, its route kept off the nodes the
    /// robots it faced hold. It is sent to charge again once that move has
    /// ended, to whichever charger is free then. See ADR-103.
    fn charge_trip_gives_way(&mut self, robot: Uuid, cycle: &ChargeAssignment) {
        let Some(GiveWay { node, off }) = self.yield_cancels.remove(&cycle.nav_task) else {
            return;
        };
        tracing::info!(%robot, task = %cycle.nav_task, %node, "the robot let its charge trip go to give way");
        let _ = self.command_charger(&cycle.charger, ChargeCommand::Idle);
        self.end_charge_cycle(robot);
        self.clear_route(robot);
        let aside = Uuid::new_v4();
        self.reroutes.insert(aside, off);
        self.wait_moves.insert(
            robot,
            ParkMove {
                task: aside,
                node,
                accepted: false,
                keeps_off_ends: false,
                aside: true,
            },
        );
    }

    /// Whether the fleet may end `robot`'s charge now: no other robot holds
    /// the entry node of the dock it charges in. While it charges, that node is
    /// kept clear and others drive through it. From when the charge is told to
    /// end until the robot lets the task go, it holds the node, though it stays
    /// at the contact node and drives out only on the fleet's next move: ended
    /// while another robot drives through, both would hold the node. Held, the
    /// charge goes on and is judged again next tick; one held past
    /// [`BACK_OUT_HELD_WARN_MS`] is logged. A robot not charging in a dock may
    /// always end. See ADR-103.
    fn may_back_out(&mut self, robot: Uuid, inputs: &[RobotInput]) -> bool {
        let Some(entry) = self.charging_dock_entry(robot) else {
            self.back_out_held_since.remove(&robot);
            return true;
        };
        let holders = self
            .holds_of_others(robot, inputs)
            .holders_of(&entry, robot);
        if holders.is_empty() {
            self.back_out_held_since.remove(&robot);
            return true;
        }
        let now = self.clock.sim_time_ms();
        let since = *self.back_out_held_since.entry(robot).or_insert(now);
        if now.saturating_sub(since) >= BACK_OUT_HELD_WARN_MS
            && now.saturating_sub(since) < BACK_OUT_HELD_WARN_MS + self.tick_interval_ms()
        {
            tracing::warn!(
                %robot, entry = %entry, ?holders, held_s = now.saturating_sub(since) / 1000,
                "a charge due to end is held: another robot holds the entry node the robot backs out onto",
            );
        }
        false
    }

    /// Takes back the charge cycle task `robot` came back without, if `task`
    /// is one, and says whether it was. A drive to the charger goes out again
    /// under a new id, the charger kept, as a trip sent round does. A charge
    /// lost at the charger ends the cycle: the charger is told to stand idle
    /// before anything else, for the robot that rebooted on it is part way
    /// through a handshake it cannot pick up, and the energy policy starts a
    /// fresh cycle from where the robot stands.
    pub(super) fn lost_charge(&mut self, robot: Uuid, task: Uuid) -> bool {
        let Some(cycle) = self
            .charge_assignments
            .get(&robot)
            .filter(|cycle| cycle.out() == Some(task))
            .cloned()
        else {
            return false;
        };
        if task == cycle.nav_task {
            tracing::warn!(%robot, %task, "the robot came back without its drive to charge: it is sent again");
            if let Some(cycle) = self.charge_assignments.get_mut(&robot) {
                cycle.nav_task = Uuid::new_v4();
                cycle.stage = ChargeStage::Dispatching;
            }
            if let Some(off) = self.reroutes.remove(&task) {
                let again = self.charge_assignments[&robot].nav_task;
                self.reroutes.insert(again, off);
            }
            self.note_ended_tasks([task]);
        } else {
            tracing::warn!(%robot, %task, charger = %cycle.charger, "the robot came back without its charge: the charger is let go and the charge starts afresh");
            let _ = self.command_charger(&cycle.charger, ChargeCommand::Idle);
            self.end_charge_cycle(robot);
        }
        self.clear_route(robot);
        true
    }
}

/// The reason a failed charge is recorded with: the robot's `error`, and for a
/// failed handshake with the charger, its cause after a colon
/// (`handshake:no_signal`), so the operator reads what to look at rather than
/// only that the handshake failed. See [`CHARGE_FAILED_CODE`].
fn failed_charge_reason(error: &str, handshake: Option<&HandshakeFailure>) -> String {
    let cause = handshake
        .and_then(|h| h.cause)
        .and_then(|cause| serde_json::to_value(cause).ok())
        .and_then(|name| name.as_str().map(str::to_owned));
    match cause {
        Some(cause) => format!("{error}:{cause}"),
        None => error.to_owned(),
    }
}

/// The rate (`SoC` per sim ms) a charge that began at `from` (sim ms, `SoC`)
/// has gone at by `now_ms`, at `soc`; `None` before
/// [`CHARGE_RATE_AFTER_MS`] or while it has not risen.
pub(super) fn charge_rate(from: (u64, f64), now_ms: u64, soc: f64) -> Option<f64> {
    let elapsed = now_ms.saturating_sub(from.0);
    let risen = soc - from.1;
    #[allow(
        clippy::cast_precision_loss,
        reason = "a charge lasts hours of ms at most, far inside f64's exact range"
    )]
    (elapsed >= CHARGE_RATE_AFTER_MS && risen > 0.0).then(|| risen / elapsed as f64)
}

/// Whether `SoC` falling by `fell` over `over_ms` (sim ms) is faster than any
/// battery drains: by [`SOC_JUMP`] or more, at [`SOC_JUMP`] per
/// [`SOC_JUMP_WINDOW_MS`] or faster. The same fall over a long silence is drain.
pub(super) fn fell_faster_than_drains(fell: f64, over_ms: u64) -> bool {
    #[allow(
        clippy::cast_precision_loss,
        reason = "a reading spans minutes of ms, far inside f64's exact range"
    )]
    let (rate, jump_rate) = (
        fell / over_ms.max(1) as f64,
        SOC_JUMP / SOC_JUMP_WINDOW_MS as f64,
    );
    fell >= SOC_JUMP && rate >= jump_rate
}

/// Whether a charger reached in `sooner_s` is clearly sooner than one reached
/// in `within_s` ([`TRIP_SWITCH_SHARE`], [`TRIP_SWITCH_GAIN_S`]). Both are the
/// time the robot takes at its pace: a robot held down drives the gain longer
/// than the route's time says.
pub(super) fn clearly_sooner(sooner_s: f64, within_s: f64) -> bool {
    sooner_s <= within_s * TRIP_SWITCH_SHARE && sooner_s <= within_s - TRIP_SWITCH_GAIN_S
}

/// The `SoC` a robot is taken to reach a charger with whose route takes
/// `eta_s` seconds at its cruise: the route at what it drains driving
/// (`drive`, per sim ms), and the rest of the trip, the route's time stretched
/// by its `pace` and by [`TRIP_SLACK`] for traffic, at what it drains standing
/// (`stand`).
///
/// A battery drains for the way driven, and the time a slower pace or a wait
/// adds costs what the robot draws standing: charged at the driving rate, the
/// estimate came out about twice what trips spent and raised the alarm on
/// robots that arrived with plenty.
pub(super) fn arrival_soc(soc: f64, drive: f64, stand: f64, eta_s: f64, pace: f64) -> f64 {
    let route_ms = eta_s * 1000.0;
    let added_ms = route_ms * (pace * TRIP_SLACK - 1.0).max(0.0);
    soc - drive * route_ms - stand * added_ms
}

impl ChargeAssignment {
    /// The cycle's task the robot took and is to be on now: the drive once it
    /// is accepted, the charge once that is. `None` while a dispatch waits to
    /// be taken, or while the robot frees itself from a charge it was told to
    /// stop, whose own watch lets the charger go.
    pub(super) fn out(&self) -> Option<Uuid> {
        match self.stage {
            ChargeStage::EnRoute => Some(self.nav_task),
            ChargeStage::Charging => Some(self.charge_task),
            ChargeStage::Dispatching | ChargeStage::Docking | ChargeStage::Releasing => None,
        }
    }
}

/// Where `input`'s robot stands and, where that is not believed, says it stands.
fn places_of(input: &RobotInput) -> impl Iterator<Item = (f64, f64)> {
    input.place().into_iter().chain(input.placing.unsure)
}

#[cfg(test)]
mod tests;
