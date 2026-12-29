//! The Fleet's digital-twin view of a robot. See ADR-015.

use probe_fleet_interface::{
    BUSY, DoorLeftOpen, DriveLimitsReport, EMERGENCY_STOP, EmergencyStopRelease, FAULT,
    HeldRouteReport, INITIALIZING, NO_HANDOVER, NOT_AUTOMATIC, ReleaseHeld, ReportedAlarm,
    RobotFaultState, RobotModeState, RobotRunState, RobotStateUpdated, SelfCheck, SpeedCapHeld,
    SystemResetRefusal, alarm_refusal,
};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::clock;
use crate::drive_shadow::DriveNow;
use crate::health::{HealthGrade, RobotHealthSnapshot};
use crate::place_check::{PlaceDoubt, PlaceMotion, Placing, UNSAID_TOP_MPS};
use crate::robot_handover::HandoverInput;

/// How long an alarm a robot reported and then dropped stays in
/// [`RobotSnapshot::reported_alarms`]. Reports that come between two ticks
/// overwrite each other, and a tick reads only the latest snapshot: held longer
/// than a tick, an alarm a single report carried still reaches the fleet's
/// alarms once, raised and then cleared.
pub const BRIEF_ALARM_HOLD: Duration = Duration::from_secs(1);

/// A system reset a robot refused, with the boot whose frame carried it: the
/// robot counts its refusals per boot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootRefusal {
    /// The boot of the frame that carried it; `None` from a robot that does not
    /// announce itself.
    pub boot_id: Option<String>,
    pub refusal: SystemResetRefusal,
}

/// The latest server-side view of a robot, folded from each state report the session drains.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the lint's remedy is a state enum, and collapsing these into one is \
              exactly the conflation the snapshot keeps apart: localized / paused / \
              field_violation / reported answer four independent questions with \
              four different authors (the robot's localizer, the hold, the \
              scanner, the network). Any enum over them would have to enumerate \
              the product of four axes."
)]
pub struct RobotSnapshot {
    /// Robot identifier (boundary `Uuid`).
    pub robot_id: Uuid,
    /// 2D position x (meters).
    pub x: f64,
    /// 2D position y (meters).
    pub y: f64,
    /// Orientation (radians).
    pub theta: f64,
    /// Whether `x`/`y`/`theta` are resolved against the site map.
    ///
    /// `false` until the robot's first localized report. The fields above are
    /// zeroed placeholders while that holds, and the origin is a real place on
    /// the map, so consumers must read this before drawing the pose.
    pub localized: bool,
    /// Where the robot stood by its last localized report (m): the one place the
    /// fleet knows it by. What it says while not localized does not move it. `None`
    /// until a report was localized. See ADR-103.
    #[serde(skip)]
    pub last_place: Option<(f64, f64)>,
    /// What the fleet makes of the place the latest report gave.
    #[serde(skip)]
    pub placing: Placing,
    /// Linear velocity (m/s).
    pub velocity: f64,
    /// The robot leaves its velocity out: the zero above is nobody's word.
    #[serde(skip)]
    pub velocity_unsaid: bool,
    /// Reported operating mode: what the physical key says.
    ///
    /// Software cannot change this; the selector is lockable by IEC 60204-1
    /// §9.2.3.5. It is the first thing [`is_available`](Self::is_available) reads.
    pub mode: RobotModeState,
    /// What the robot is doing.
    pub run_state: RobotRunState,
    /// Whether the robot is held (interrupt or its own pause flag).
    pub paused: bool,
    /// Reported abnormality.
    pub fault: RobotFaultState,
    /// Who must release the emergency stop, when one is active.
    ///
    /// Invariant: `Some` exactly when [`fault`](Self::fault) is
    /// [`EmergencyStop`](RobotFaultState::EmergencyStop).
    pub estop_release: Option<EmergencyStopRelease>,
    /// Something is in the robot's protective field; the robot does not say what.
    /// **An observation, not an abnormality**: it does not enter any judgement of
    /// the robot's health, and it is not on the wire yet (no screen consumes it).
    pub field_violation: bool,
    /// Whether this robot has ever reported.
    ///
    /// The communication axis, held apart from [`HealthGrade`]: folded into a grade
    /// it would make one value answer both *"is it well"* and *"are we hearing from
    /// it"*, and the roster needs the second on its own.
    pub reported: bool,
    /// Whether a robot that has reported has since been quiet past the fleet's
    /// offline threshold, or its report channel closed.
    ///
    /// The fleet judges this from report age; the robot cannot report it, since
    /// a robot that cannot reach us cannot say so. While it holds, every other
    /// field is the last thing we heard, not the robot's present.
    #[serde(default)]
    pub silent: bool,
    /// Whether a robot heard again after going [`silent`](Self::silent) has not
    /// yet been heard steadily: its reports are read as they come, but it takes
    /// no new work and its comms alarm stands until they have kept coming, so a
    /// link that flickers at the threshold does not hand work to a robot about to
    /// drop again. The session judges it ([`crate::session::RobotSession::judge_silence`]).
    #[serde(default)]
    pub settling: bool,
    /// The time within which the robot's next report is in while nothing is wrong, as its
    /// adapter names it; zero for one that names none, which no threshold is short of.
    /// Until then the robot is not silent, however short the fleet's threshold.
    #[serde(skip)]
    pub reports_within: Duration,
    /// Whether the last report is so old that the charge in it is no longer known: the
    /// robot does not count as silent yet on a site that waits longer for that. The
    /// session judges it.
    #[serde(skip)]
    pub charge_old: bool,
    /// The previous value of each axis, kept so consumers can read a **transition**
    /// rather than only a level.
    ///
    /// Held by the ledger, not by the report: an adapter states current facts and
    /// **history is the receiver's memory**. An adapter that asserted its own past
    /// would be a second source of truth for it. [`apply_state`](Self::apply_state)
    /// moves current into previous on every fold.
    ///
    /// Edges are what several decisions actually need: an emergency stop should
    /// raise an event once (not every poll), and *"the key came back to automatic"*
    /// is not the same fact as *"the key is automatic"*. IEC 60204-1 §9.2.3.5 says
    /// selecting a mode must not by itself start the machine, so resuming work on a
    /// returning key is a decision, not a consequence.
    pub prev_mode: RobotModeState,
    /// Previous [`run_state`](Self::run_state).
    pub prev_run_state: RobotRunState,
    /// Previous [`paused`](Self::paused).
    pub prev_paused: bool,
    /// Previous [`fault`](Self::fault).
    pub prev_fault: RobotFaultState,
    /// Health, replaced as one value on each fold.
    pub health: RobotHealthSnapshot,
    /// The last state of charge the robot said in this boot, kept through reports
    /// without one. See [`known_battery`](Self::known_battery).
    pub last_battery: Option<f64>,
    /// The task this robot is currently executing, if any.
    pub current_task: Option<Uuid>,
    /// The mission the robot reports it is executing. See ADR-051.
    ///
    /// Carried beside [`current_task`](Self::current_task) so the fleet can
    /// reconstruct the `mission_robot` binding on reconnect even when the robot is
    /// momentarily between tasks. Replaced on every fold. `None` when idle or the
    /// adapter does not report it (VDA5050 has no mission concept).
    pub reported_mission: Option<Uuid>,
    /// The task the latest report names as executing, exactly as reported:
    /// `None` when that report named none. Replaced on every fold.
    ///
    /// [`current_task`](Self::current_task) is filled from reports only where it
    /// has a gap and is not cleared by a report of "nothing", so it cannot tell a
    /// robot that came back without its work. See ADR-088.
    #[serde(default)]
    pub reported_executing: Option<Uuid>,
    /// The task the robot answered it takes, until a report it made after that answer is
    /// in: up to then [`reported_executing`](Self::reported_executing) says nothing of it.
    /// The session sets and ends it.
    #[serde(skip)]
    pub answered: Option<Uuid>,
    /// Tasks of its current mission the robot reports it has already finished: the
    /// robot's latest assertion, replaced on every fold.
    ///
    /// The core applies it idempotently each tick to advance the mission frontier.
    /// An adapter that reports task progress on the state stream instead of task
    /// events (conduit) says how far it got only here and in
    /// [`current_task`](Self::current_task); after a fleet restart this is how the
    /// fleet catches up on tasks finished while it was down. See ADR-051.
    pub reported_completed: Vec<Uuid>,
    /// How far along the route of [`reported_executing`](Self::reported_executing)
    /// the robot says it has got, replaced on every fold: the index of the node
    /// it drives to next. `None` when it does not say. See ADR-051.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route_next: Option<u32>,
    /// The release the robot says it holds for that route, replaced on every
    /// fold. `None` when it does not say. See ADR-103 and ADR-113.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<ReleaseHeld>,
    /// What the robot says of the route it holds, replaced on every fold.
    /// `None` when it does not say. See ADR-113.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held_route: Option<HeldRouteReport>,
    /// The flow cap the robot says it holds for that task, replaced on every
    /// fold. `None` when it holds none or does not say. See ADR-103.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_cap: Option<SpeedCapHeld>,
    /// The robot's **current** active-alarm set, the detail behind
    /// [`fault`](Self::fault): the latest report's, and for
    /// [`BRIEF_ALARM_HOLD`] one an earlier report carried that a later one
    /// dropped. The fleet reconciles it into its `AlarmManager` in `begin_tick`.
    /// See ADR-054.
    pub reported_alarms: Vec<ReportedAlarm>,
    /// The alarms the latest report carried.
    #[serde(skip)]
    frame_alarms: Vec<ReportedAlarm>,
    /// Alarms a report carried and a later one dropped, each with when it was
    /// dropped, held for [`BRIEF_ALARM_HOLD`].
    #[serde(skip)]
    brief_alarms: Vec<(ReportedAlarm, Instant)>,
    /// The doors the robot reported it left open in its reports of the last
    /// [`BRIEF_ALARM_HOLD`]. A report carries each on one frame only, and
    /// frames between two ticks overwrite each other: held, one still reaches
    /// a tick. The fleet takes each once. See ADR-102.
    #[serde(skip)]
    pub doors_left_open: Vec<DoorLeftOpen>,
    /// [`doors_left_open`](Self::doors_left_open), each with when it came.
    #[serde(skip)]
    door_reports: Vec<(DoorLeftOpen, Instant)>,
    /// The system resets the robot reported it refused in its reports of the
    /// last [`BRIEF_ALARM_HOLD`], each with the boot of the frame that carried
    /// it, held as [`doors_left_open`](Self::doors_left_open) are. The fleet
    /// notes each once.
    #[serde(skip)]
    pub system_reset_refusals: Vec<BootRefusal>,
    /// [`system_reset_refusals`](Self::system_reset_refusals), each with when it
    /// came.
    #[serde(skip)]
    refusal_reports: Vec<(BootRefusal, Instant)>,
    /// Whether the latest report said the robot took a system reset and its
    /// process is ending, replaced on every fold. A silence that follows it is
    /// the restart.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ending_for_system_reset: bool,
    /// See `RobotStateUpdated::awaits_route`, of the latest report.
    pub awaits_route: bool,
    /// See `RobotStateUpdated::work_left`, of the latest report.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub work_left: bool,
    /// The robot's own load sensor as its latest report gives it: `Some(true)` a
    /// payload on board, `Some(false)` none, `None` not reported. Replaced on
    /// every fold.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load: Option<bool>,
    /// What each slot's own sensor reads as the latest report gives it, on a robot that
    /// works its slots by name. Replaced on every fold. See ADR-114.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slot_loads: Vec<probe_fleet_interface::SlotLoad>,
    /// The last reading of a payload's identifier any report carried. Kept past the
    /// report that drops it: one that comes between two ticks still reaches the
    /// next one, and the fleet takes each once. See ADR-115.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_scan: Option<probe_fleet_interface::ScanReport>,
    /// What the robot checks of itself as its latest report gives it, replaced
    /// on every fold. Shown, never judged: nothing here reads it to keep work
    /// away. See ADR-090.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub self_check: Option<SelfCheck>,
    /// The limits the robot drives by as its latest report gives them, replaced
    /// on every fold. Shown, never judged. See ADR-099.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drive_limits: Option<DriveLimitsReport>,
    /// How far past where its body front comes to rest its forward fields
    /// reach while it slows to stand, m, as its latest report gives it,
    /// replaced on every fold. See ADR-105.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field_stand_reach_m: Option<f64>,
    /// The robot's wireless link as its latest report gives it, replaced on
    /// every fold. Shown and mapped, never used for traffic, assignment or
    /// speed. See ADR-110.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<probe_fleet_interface::LinkSample>,
    /// Whether the robot can be told where it stands; `None` where only asking it would
    /// show. The session asks the adapter.
    #[serde(skip)]
    pub takes_pose: Option<bool>,
    /// The robot's side of the handover: its announcement and the handover
    /// fields of its latest frame. See ADR-088.
    #[serde(default)]
    pub handover: HandoverInput,
}

/// Why a robot cannot be told where it stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PoseBlock {
    /// It cannot be told: a person finds its place at the robot.
    #[serde(rename = "pose_not_supported")]
    NotSupported,
    /// The fleet does not hear it.
    Offline,
}

impl RobotSnapshot {
    /// An initial snapshot for a freshly-registered robot (offline until its
    /// first state report).
    #[must_use]
    pub fn initial(robot_id: Uuid) -> Self {
        Self {
            robot_id,
            x: 0.0,
            y: 0.0,
            theta: 0.0,
            // Never reported — not "standing at the origin".
            localized: false,
            last_place: None,
            placing: Placing::default(),
            velocity: 0.0,
            velocity_unsaid: false,
            // Never reported: we have not been told which way the key is turned,
            // and "not told" must not read as "automatic".
            mode: RobotModeState::Unknown,
            run_state: RobotRunState::Initializing,
            paused: false,
            fault: RobotFaultState::None,
            estop_release: None,
            field_violation: false,
            // Never heard from. Every other field above is a placeholder until
            // this turns true, which is what the roster reads before it reads
            // anything else.
            reported: false,
            silent: false,
            settling: false,
            charge_old: false,
            // Nothing has changed yet, so previous equals current — a consumer
            // reading an edge sees none, which is the truth before the first report.
            prev_mode: RobotModeState::Unknown,
            prev_run_state: RobotRunState::Initializing,
            prev_paused: false,
            prev_fault: RobotFaultState::None,
            health: RobotHealthSnapshot::offline(),
            last_battery: None,
            current_task: None,
            reported_mission: None,
            reported_executing: None,
            answered: None,
            reported_completed: Vec::new(),
            route_next: None,
            release: None,
            held_route: None,
            speed_cap: None,
            reported_alarms: Vec::new(),
            frame_alarms: Vec::new(),
            brief_alarms: Vec::new(),
            doors_left_open: Vec::new(),
            door_reports: Vec::new(),
            system_reset_refusals: Vec::new(),
            refusal_reports: Vec::new(),
            ending_for_system_reset: false,
            awaits_route: false,
            work_left: false,
            load: None,
            slot_loads: Vec::new(),
            last_scan: None,
            self_check: None,
            drive_limits: None,
            field_stand_reach_m: None,
            link: None,
            takes_pose: None,
            reports_within: Duration::ZERO,
            handover: HandoverInput::default(),
        }
    }

    /// Fold a reported state update into the snapshot, recomputing health.
    pub fn apply_state(&mut self, state: &RobotStateUpdated) {
        self.x = state.x;
        self.y = state.y;
        self.theta = state.theta;
        self.localized = state.localized;
        if state.localized {
            self.last_place = Some((state.x, state.y));
        }
        self.velocity = state.velocity;
        self.velocity_unsaid = state.velocity_unsaid;

        // Current becomes previous before the new report lands, so every fold
        // leaves one step of history behind it.
        self.prev_mode = self.mode;
        self.prev_run_state = self.run_state;
        self.prev_paused = self.paused;
        self.prev_fault = self.fault;

        self.mode = state.mode;
        self.run_state = state.run_state;
        self.paused = state.paused;
        self.fault = state.fault;
        self.estop_release = state.estop_release;
        self.field_violation = state.field_violation;
        self.reported = true;
        self.silent = false;
        // Another boot may be on another battery: what the last one said of it
        // does not carry over.
        let boot = &self.handover.report.boot_id;
        if boot.is_some() && *boot != state.handover.boot_id {
            self.last_battery = None;
        }
        self.last_battery = state.battery.or(self.last_battery);
        self.health = RobotHealthSnapshot {
            grade: grade_for(state.fault, self.last_battery),
            battery: state.battery,
        };

        // A fleet restart empties `current_task`: it is set by an accepted dispatch
        // or a `TaskStarted` event, and a robot already mid-task sends neither again.
        // When the report names the task the robot is executing, fill that gap so the
        // fleet can reconstruct the binding on reconnect. **Only a gap**: a task already
        // known is not overwritten, and a lagging report that omits the field does not
        // clear it.
        if self.current_task.is_none()
            && let Some(task) = state.executing_task
        {
            self.current_task = Some(task);
        }
        // Clearing is the `TaskCompleted`/`TaskFailed` events' job
        // (`RobotSession::reconcile`), but a robot that reports completion on the
        // state stream (conduit) never sends `TaskCompleted`: it says a task is done
        // by listing it here. Without this the robot is never offered work again. A
        // task that ends otherwise still arrives as a `TaskFailed` event.
        if let Some(task) = self.current_task
            && state.completed_tasks.contains(&task)
        {
            self.current_task = None;
        }

        // Mission progress the robot asserts, both mirrored from the report: the
        // robot's current claim, so the mission follows it onto its next mission and
        // back to idle. The fleet applies them idempotently, and an empty list simply
        // means "nothing new to reconcile this tick".
        self.reported_mission = state.executing_mission;
        self.reported_executing = state.executing_task;
        self.reported_completed.clone_from(&state.completed_tasks);
        self.route_next = state.route_next;
        self.release = state.release;
        self.held_route.clone_from(&state.held_route);
        self.speed_cap = state.speed_cap;
        self.load = state.load;
        self.slot_loads.clone_from(&state.slot_loads);
        self.last_scan.clone_from(&state.last_scan);
        self.self_check.clone_from(&state.self_check);
        self.drive_limits.clone_from(&state.drive_limits);
        self.field_stand_reach_m = state.field_stand_reach_m;
        self.link.clone_from(&state.link);
        self.ending_for_system_reset = state.ending_for_system_reset;
        self.awaits_route = state.awaits_route;
        self.work_left = state.work_left;
        // The robot's current alarm set is its latest assertion of what is active,
        // and the fleet reconciles it against its `AlarmManager` each tick. An empty
        // list means "no active alarms now", a real fact the reconcile must see (it
        // clears stale ones), once the brief ones are let go.
        let now = clock::now();
        for door in &state.doors_left_open {
            if !self.door_reports.iter().any(|(held, _)| held == door) {
                self.door_reports.push((door.clone(), now));
            }
        }
        for refusal in &state.system_reset_refusals {
            let heard = BootRefusal {
                boot_id: state.handover.boot_id.clone(),
                refusal: *refusal,
            };
            if !self.refusal_reports.iter().any(|(held, _)| *held == heard) {
                self.refusal_reports.push((heard, now));
            }
        }
        self.fold_alarms(&state.alarms, now);
        self.handover.report.clone_from(&state.handover);
    }

    /// Folds `state` as [`apply_state`](Self::apply_state) does, the place it gives
    /// having been checked as `placing`. A place the fleet does not believe is no place
    /// of the robot's: the robot reads as one that is not localized, known where it was
    /// last believed to be.
    pub fn apply_checked(&mut self, state: &RobotStateUpdated, placing: Placing) {
        self.apply_state(state);
        self.place_anew(placing);
    }

    /// Takes `placing` for what the fleet makes of where the robot is from now on.
    pub fn place_anew(&mut self, placing: Placing) {
        if placing.unsure.is_some() {
            self.localized = false;
            self.last_place = placing.stands;
        }
        self.placing = placing;
    }

    /// The most the robot said it can drive (m/s), as its hardware announced it.
    #[must_use]
    pub fn announced_top_mps(&self) -> Option<f64> {
        let hardware = self.handover.announce.as_ref()?.hardware?;
        hardware.axes().speed_mps
    }

    /// How the robot drives now. One that moves and leaves its speed out is taken to be at
    /// the most it can drive, and one that says step after step that it stands at the speed
    /// its places show: read as standing, either would need no way to stop in.
    #[must_use]
    pub fn drives(&self) -> DriveNow {
        let speed = if self.velocity_unsaid && self.placing.motion == PlaceMotion::MovesUnsaid {
            let top = self.announced_top_mps().filter(|top| *top > 0.0);
            top.unwrap_or(UNSAID_TOP_MPS)
        } else {
            let by_its_places = self.placing.steps_mps;
            by_its_places.map_or(self.velocity, |mps| mps.max(self.velocity.abs()))
        };
        DriveNow::of(speed, self.drive_limits.as_ref())
    }

    /// A person is to see to where the robot says it is: the place it gave last is not
    /// believed from now on, rather than from its next report on, which may be a while off.
    pub fn doubt_place(&mut self, doubt: PlaceDoubt) {
        if self.localized {
            self.localized = false;
            self.placing.unsure = Some((self.x, self.y));
            self.placing.settling = true;
        }
        self.placing.doubt = Some(doubt);
    }

    /// Takes `alarms` as the latest report's, holding the ones the report before
    /// it carried and it drops.
    fn fold_alarms(&mut self, alarms: &[ReportedAlarm], now: Instant) {
        let named = |list: &[ReportedAlarm], alarm: &ReportedAlarm| {
            list.iter().any(|a| a.code == alarm.code)
        };
        for gone in &self.frame_alarms {
            let held = self.brief_alarms.iter().any(|(a, _)| a.code == gone.code);
            if !named(alarms, gone) && !held {
                self.brief_alarms.push((gone.clone(), now));
            }
        }
        self.brief_alarms.retain(|(a, _)| !named(alarms, a));
        self.frame_alarms = alarms.to_vec();
        self.expire_brief_alarms(now);
    }

    /// The alarms the latest report carried, without the ones held after a
    /// later report dropped them.
    #[must_use]
    pub fn frame_alarms(&self) -> &[ReportedAlarm] {
        &self.frame_alarms
    }

    /// Lets go of the alarms and door reports held past [`BRIEF_ALARM_HOLD`]
    /// and sets [`reported_alarms`](Self::reported_alarms) to the latest
    /// report's and the held ones. The session calls it on every drain, so a
    /// held alarm ends on time though no report comes.
    pub fn expire_brief_alarms(&mut self, now: Instant) {
        self.brief_alarms
            .retain(|(_, dropped)| now.saturating_duration_since(*dropped) < BRIEF_ALARM_HOLD);
        self.door_reports
            .retain(|(_, came)| now.saturating_duration_since(*came) < BRIEF_ALARM_HOLD);
        self.doors_left_open = self.door_reports.iter().map(|(d, _)| d.clone()).collect();
        self.refusal_reports
            .retain(|(_, came)| now.saturating_duration_since(*came) < BRIEF_ALARM_HOLD);
        self.system_reset_refusals = self
            .refusal_reports
            .iter()
            .map(|(r, _)| r.clone())
            .collect();
        self.reported_alarms.clone_from(&self.frame_alarms);
        for (alarm, _) in &self.brief_alarms {
            self.reported_alarms.push(alarm.clone());
        }
    }

    /// Why the robot cannot be told where it stands now; `None` where it can. Whether it
    /// is driving is not among them: the robot judges that itself.
    #[must_use]
    pub fn pose_blocked(&self) -> Option<PoseBlock> {
        if self.takes_pose == Some(false) {
            Some(PoseBlock::NotSupported)
        } else if self.silent || !self.reported {
            Some(PoseBlock::Offline)
        } else {
            None
        }
    }

    /// Whether the key has just come back to automatic.
    ///
    /// Deliberately **not** wired to anything yet: IEC 60204-1 §9.2.3.5 says mode
    /// selection must not by itself start the machine, so what to do on this edge is
    /// a decision still to be made, and this is the fact that decision will read.
    #[must_use]
    pub fn returned_to_automatic(&self) -> bool {
        self.mode.is_automatic() && !self.prev_mode.is_automatic()
    }

    /// Whether this robot may be assigned work right now: no reason in
    /// [`not_ready`](Self::not_ready).
    ///
    /// **Positive facts, no exception list**: heard from, handed over, started up,
    /// the key on automatic, no fault, hands free, and no alarm the robot says keeps
    /// work away. Every other state simply fails to qualify, so a variant added to a
    /// `#[non_exhaustive]` axis lands on the safe side without anyone remembering to
    /// extend a filter. The robot judges the same at the moment work arrives and has
    /// the last word; this keeps the fleet from sending what it would refuse (ADR-079
    /// Amendment 8).
    ///
    /// The stakes are not convenience. ISO 3691-4 permits personnel detection to
    /// be **overridden in manual and maintenance modes**: a person may be
    /// standing beside that robot with the guards off, and assigning it work
    /// drives it at them.
    ///
    /// A never-reported robot needs no separate check: its mode is
    /// [`Unknown`](RobotModeState::Unknown), which is not automatic. A robot gone
    /// [`silent`](Self::silent) is checked first: what we hold of it is only the
    /// last thing it said.
    ///
    /// # ⚠ This rule is incomplete: it does not look at the load
    ///
    /// **"No task" is not the same fact as "empty hands".** A robot that breaks
    /// down mid-transport, or one an operator stops in the aisle to take the goods
    /// off, loses its task while the load (or the question of where the load went)
    /// stays with it. Force-cancelling a mission clears `current_task` on the
    /// robot's `TaskFailed`, so **today this returns `true` for a robot that may
    /// still be carrying something.**
    ///
    /// The missing fourth term is positive like the other three,
    /// `payload.is_absent()`, where neither `Present` nor `Unknown` qualifies. It
    /// belongs to ADR-035, which is not implemented yet: the judgement
    /// (`PayloadPresence` and its evidence ladder), the release path (an operator
    /// clears it from the console, with an audit trail), and the exception for the
    /// recovery task itself. Its input is missing too: VDA5050 `state.loads` is not
    /// in our state type.
    #[must_use]
    pub fn is_available(&self) -> bool {
        self.not_ready().is_none()
    }

    /// The state of charge as the decision core reads it: the last one the robot
    /// said in this boot, `NaN` before it did.
    ///
    /// A robot that stops saying it keeps its last: read as not known, a low robot
    /// waiting for a charger would be given work again, and a charge under way
    /// would neither end nor be seen not to rise. Whether the latest report says
    /// it is [`health`](Self::health)'s to tell.
    #[must_use]
    pub fn known_battery(&self) -> f64 {
        self.last_battery.unwrap_or(f64::NAN)
    }

    /// Why this robot takes no new work now, the first reason that applies; `None`
    /// when it may. After the fleet's own reasons (silent, settling, not handed
    /// over) the order is the robot's: starting up, mode, fault, busy, alarm, and
    /// last a pose it does not know, which a raised alarm says more about.
    ///
    /// A robot that never announced itself is not held to the handover, and one
    /// that does not report a reason's input reads as it did before that input
    /// existed: what it does not say is not judged.
    ///
    /// What the robot reports against what the fleet holds (its contract,
    /// layout, clock and fitted capabilities) the fleet core judges on top of
    /// this, in [`crate::readiness`].
    #[must_use]
    pub fn not_ready(&self) -> Option<NotReady> {
        self.state_refusal()
            .or_else(|| self.current_task.map(|_| NotReady::Busy))
            .or_else(|| self.blocking_alarm())
            .or_else(|| self.lost_pose())
    }

    /// Why this robot is not fit for new work: [`Self::not_ready`] without the
    /// task it holds, which is no failing of its own and would hide an alarm
    /// that keeps work away.
    #[must_use]
    pub fn unfit(&self) -> Option<NotReady> {
        self.state_refusal()
            .or_else(|| self.blocking_alarm())
            .or_else(|| self.lost_pose())
    }

    /// The first refusal of the fleet's own reasons and of the robot's start,
    /// mode and fault.
    fn state_refusal(&self) -> Option<NotReady> {
        if self.silent {
            return Some(NotReady::Silent);
        }
        if self.settling {
            return Some(NotReady::Settling);
        }
        if self.handover.announce.is_some() && !self.handover.handed_over() {
            return Some(NotReady::NoHandover);
        }
        if self.run_state == RobotRunState::Initializing && self.reported {
            return Some(NotReady::Initializing);
        }
        if !self.mode.is_automatic() {
            return Some(NotReady::NotAutomatic);
        }
        (!self.fault.is_clear()).then_some(NotReady::Fault(self.fault))
    }

    /// A robot that reports it knows no pose: no route can start where it stands.
    fn lost_pose(&self) -> Option<NotReady> {
        (self.reported && !self.localized).then_some(NotReady::NotLocalized)
    }

    /// The highest-graded alarm the robot says keeps work away.
    fn blocking_alarm(&self) -> Option<NotReady> {
        self.reported_alarms
            .iter()
            .filter(|alarm| alarm.refuses_work())
            .max_by_key(|alarm| alarm.grade)
            .map(|alarm| NotReady::Alarm(alarm.code.clone()))
    }
}

/// Why the fleet gives a robot no new work. See [`RobotSnapshot::not_ready`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotReady {
    /// Heard from before and quiet past the offline threshold.
    Silent,
    /// Heard again after a silence, not yet steadily.
    Settling,
    /// Announced itself but has not taken the handover of that boot.
    NoHandover,
    /// Still starting up.
    Initializing,
    /// Not under automatic control.
    NotAutomatic,
    /// The fault axis is set.
    Fault(RobotFaultState),
    /// Holds a task.
    Busy,
    /// An alarm the robot says keeps work away, by its code.
    Alarm(String),
    /// Reports that it knows no pose.
    NotLocalized,
}

impl NotReady {
    /// The reason code, the one the robot gives when it refuses work for the same
    /// reason.
    #[must_use]
    pub fn code(&self) -> String {
        match self {
            Self::Silent => SILENT.to_owned(),
            Self::Settling => SETTLING.to_owned(),
            Self::NoHandover => NO_HANDOVER.to_owned(),
            Self::Initializing => INITIALIZING.to_owned(),
            Self::NotAutomatic => NOT_AUTOMATIC.to_owned(),
            Self::Fault(RobotFaultState::EmergencyStop) => EMERGENCY_STOP.to_owned(),
            Self::Fault(_) => FAULT.to_owned(),
            Self::Busy => BUSY.to_owned(),
            Self::Alarm(code) => alarm_refusal(code),
            Self::NotLocalized => NOT_LOCALIZED.to_owned(),
        }
    }
}

/// The reason code for a robot the fleet no longer hears from.
pub const SILENT: &str = "silent";

/// The reason code for a robot heard again after a silence but not yet steadily.
pub const SETTLING: &str = "settling";

/// The reason code for a robot that reports it knows no pose.
pub const NOT_LOCALIZED: &str = "not_localized";

/// The reason code for a robot that failed its work too often in a row.
pub const CIRCUIT_BREAKER: &str = "circuit_breaker";

/// The reason code for a robot that moved with no order, which no person has seen to yet.
pub const UNCOMMANDED: &str = "uncommanded";

/// Map a robot's reported fault and battery to a Fleet health grade.
///
/// The mode is **not** an input: graded by mode, a robot under a person's hand
/// would read as healthy and idle, and the Fleet would assign it work. Health is
/// about health; whether we may use the robot is [`RobotSnapshot::is_available`].
fn grade_for(fault: RobotFaultState, battery: Option<f64>) -> HealthGrade {
    if fault.is_clear() {
        if battery.is_some_and(|soc| soc < 0.1) {
            HealthGrade::Degraded
        } else {
            HealthGrade::Nominal
        }
    } else {
        HealthGrade::Critical
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn warning(code: &str) -> ReportedAlarm {
        ReportedAlarm {
            code: code.into(),
            grade: probe_fleet_interface::AlarmGrade::Warning,
            message: String::new(),
            recovery: probe_fleet_interface::AlarmRecovery::Auto,
            blocks_work: None,
            category: None,
            params: std::collections::BTreeMap::new(),
        }
    }

    /// An alarm one report carries and the next drops stays in the reported set
    /// for the hold, so a tick that reads only the later report still sees it,
    /// and leaves it after; one the robot keeps reporting stays as long.
    #[test]
    fn an_alarm_one_report_carried_is_held_for_a_tick_to_see() {
        let mut s = RobotSnapshot::initial(Uuid::new_v4());
        let start = Instant::now();
        s.fold_alarms(&[warning("PIO_TIMEOUT_RECEIVE_09"), warning("KEPT")], start);
        s.fold_alarms(&[warning("KEPT")], start);
        let codes = |s: &RobotSnapshot| {
            let mut codes: Vec<String> = s.reported_alarms.iter().map(|a| a.code.clone()).collect();
            codes.sort();
            codes
        };
        assert_eq!(codes(&s), ["KEPT", "PIO_TIMEOUT_RECEIVE_09"]);

        s.expire_brief_alarms(start + BRIEF_ALARM_HOLD.saturating_sub(Duration::from_millis(1)));
        assert_eq!(codes(&s), ["KEPT", "PIO_TIMEOUT_RECEIVE_09"]);
        s.expire_brief_alarms(start + BRIEF_ALARM_HOLD);
        assert_eq!(codes(&s), ["KEPT"]);

        // Reported again, it is the report's, not a held copy beside it.
        s.fold_alarms(&[warning("KEPT"), warning("PIO_TIMEOUT_RECEIVE_09")], start);
        s.fold_alarms(&[warning("KEPT")], start);
        s.fold_alarms(&[warning("KEPT"), warning("PIO_TIMEOUT_RECEIVE_09")], start);
        assert_eq!(codes(&s), ["KEPT", "PIO_TIMEOUT_RECEIVE_09"]);
    }

    /// A door left open that one frame carried is still there for a tick to
    /// read after later frames that do not carry it, taken once however many
    /// frames repeat it, and let go after the hold.
    #[test]
    fn a_door_left_open_one_frame_carried_is_held_for_a_tick_to_see() {
        let mut s = RobotSnapshot::initial(Uuid::new_v4());
        let left = DoorLeftOpen {
            task_id: Uuid::new_v4(),
            equipment_id: "DOOR-1".to_owned(),
            stage: 5,
        };
        let mut frame = state(RobotRunState::Working, 0.9);
        frame.doors_left_open = vec![left.clone()];
        s.apply_state(&frame);
        s.apply_state(&frame);
        s.apply_state(&state(RobotRunState::Working, 0.9));
        assert_eq!(s.doors_left_open, vec![left]);
        s.expire_brief_alarms(Instant::now() + BRIEF_ALARM_HOLD);
        assert!(s.doors_left_open.is_empty());
    }

    /// A refused system reset that one frame carried is still there, with that
    /// frame's boot, for a tick to read after later frames that do not carry it;
    /// held once however many frames repeat it, and let go after the hold. The
    /// ending of a system reset is the latest frame's.
    #[test]
    fn a_system_reset_refusal_is_held_until_a_tick_takes_it() {
        use probe_fleet_interface::SystemResetRefusalReason;
        let mut s = RobotSnapshot::initial(Uuid::new_v4());
        let refusal = SystemResetRefusal {
            seq: 1,
            reason: SystemResetRefusalReason::Moving,
        };
        let mut frame = state(RobotRunState::Navigating, 0.9);
        frame.handover.boot_id = Some("boot-1".to_owned());
        let mut refused = frame.clone();
        refused.system_reset_refusals = vec![refusal];
        s.apply_state(&refused);
        s.apply_state(&refused);
        s.apply_state(&frame);
        let held = BootRefusal {
            boot_id: Some("boot-1".to_owned()),
            refusal,
        };
        assert_eq!(s.system_reset_refusals, vec![held]);
        s.expire_brief_alarms(Instant::now() + BRIEF_ALARM_HOLD);
        assert!(s.system_reset_refusals.is_empty());

        assert!(!s.ending_for_system_reset && !s.work_left);
        let mut ending = frame.clone();
        (ending.ending_for_system_reset, ending.work_left) = (true, true);
        s.apply_state(&ending);
        assert!(s.ending_for_system_reset && s.work_left);
        s.apply_state(&frame);
        assert!(!s.ending_for_system_reset, "the latest frame's");
    }

    /// A normal report: automatic key, no fault, the given run state.
    fn state(run_state: RobotRunState, battery: f64) -> RobotStateUpdated {
        let mut s = RobotStateUpdated::new(Uuid::new_v4(), 1.0, 2.0, 0.5, run_state);
        s.set_battery(battery);
        s
    }

    /// The same report with the key turned somewhere other than automatic.
    fn state_in_mode(mode: RobotModeState, battery: f64) -> RobotStateUpdated {
        let mut s = state(RobotRunState::Idle, battery);
        s.mode = mode;
        s
    }

    /// Every report carries the link as the robot read it then, so one without
    /// a sample is a link not read, not the last sample still standing.
    #[test]
    fn each_report_replaces_the_link_sample() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        let mut with_link = state(RobotRunState::Idle, 0.9);
        with_link.link = Some(probe_fleet_interface::LinkSample {
            medium: probe_fleet_interface::LinkMedium::Wifi,
            signal_dbm: Some(-71),
            ..Default::default()
        });
        snap.apply_state(&with_link);
        assert_eq!(snap.link.as_ref().and_then(|l| l.signal_dbm), Some(-71));
        snap.apply_state(&state(RobotRunState::Idle, 0.9));
        assert_eq!(snap.link, None);
    }

    /// A reading stands for as long as the robot's reports carry it, and is gone with the
    /// first that does not.
    #[test]
    fn each_report_replaces_the_reading_of_the_payload() {
        let read = probe_fleet_interface::ScanReport {
            task_id: Uuid::new_v4(),
            attempt: 1,
            slot: None,
            id: Some("C-1".into()),
            source: None,
            tries: 1,
            moment: probe_fleet_interface::ScanMoment::Seated,
        };
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        let mut with_reading = state(RobotRunState::Idle, 0.9);
        with_reading.last_scan = Some(read.clone());
        snap.apply_state(&with_reading);
        assert_eq!(snap.last_scan, Some(read));
        snap.apply_state(&state(RobotRunState::Idle, 0.9));
        assert_eq!(snap.last_scan, None);
    }

    /// So with what its slots read, as with the load of the whole robot.
    #[test]
    fn each_report_replaces_what_the_slots_read() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        let mut reads = state(RobotRunState::Idle, 0.9);
        let slot = probe_fleet_interface::SlotLoad::new("A1", Some(true));
        reads.slot_loads = vec![slot.clone()];
        snap.apply_state(&reads);
        assert_eq!(snap.slot_loads, [slot]);
        snap.apply_state(&state(RobotRunState::Idle, 0.9));
        assert!(snap.slot_loads.is_empty());
    }

    /// What we hold of a silent robot is only the last thing it said, so it takes
    /// no work until it reports again.
    #[test]
    fn a_silent_robot_is_not_available_until_its_next_report() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        snap.apply_state(&state(RobotRunState::Idle, 0.9));
        assert!(snap.is_available());

        snap.silent = true;
        assert!(!snap.is_available());

        snap.apply_state(&state(RobotRunState::Idle, 0.9));
        assert!(!snap.silent, "a report is the robot heard from again");
        assert!(snap.is_available());
    }

    /// A fleet restart clears `current_task`, and a robot already mid-task does not
    /// re-send `TaskStarted`. A state report naming the task the robot is executing
    /// refills the gap so the fleet can rebuild the binding on reconnect, but it
    /// only fills a gap.
    #[test]
    fn a_reported_executing_task_refills_a_clear_current_task_only() {
        let task = Uuid::new_v4();
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        assert_eq!(snap.current_task, None);

        let mut report = state(RobotRunState::Working, 0.9);
        report.executing_task = Some(task);
        snap.apply_state(&report);
        assert_eq!(
            snap.current_task,
            Some(task),
            "the gap is filled from the report"
        );

        // A later report that omits the field must not clear it — clearing is the
        // completion/failure event's job, not a lagging state poll's.
        let mut quiet = state(RobotRunState::Working, 0.9);
        quiet.executing_task = None;
        snap.apply_state(&quiet);
        assert_eq!(
            snap.current_task,
            Some(task),
            "an omitted field never clears"
        );

        // A report naming a different task must not override the known one.
        let other = Uuid::new_v4();
        let mut moved = state(RobotRunState::Working, 0.9);
        moved.executing_task = Some(other);
        snap.apply_state(&moved);
        assert_eq!(
            snap.current_task,
            Some(task),
            "a known task is never overridden"
        );
    }

    /// A conduit robot emits no task events: it says it finished a task only by
    /// listing it in `completed_tasks`. That report must release the task, or the
    /// robot is never offered work again after its first dispatch.
    #[test]
    fn a_reported_completion_releases_the_current_task() {
        let task = Uuid::new_v4();
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        snap.apply_state(&state(RobotRunState::Idle, 0.9));
        // Set by an accepted dispatch.
        snap.current_task = Some(task);
        assert!(!snap.is_available());

        // A report listing some other task leaves the current one alone.
        let mut unrelated = state(RobotRunState::Working, 0.9);
        unrelated.completed_tasks = vec![Uuid::new_v4()];
        snap.apply_state(&unrelated);
        assert_eq!(snap.current_task, Some(task));

        let mut done = state(RobotRunState::Idle, 0.9);
        done.completed_tasks = vec![task];
        snap.apply_state(&done);
        assert_eq!(snap.current_task, None, "a reported completion releases it");
        assert!(snap.is_available());
    }

    /// `reported_mission` is the robot's current claim, so it follows the robot
    /// onto its next mission and back to idle rather than sticking to the first.
    #[test]
    fn the_reported_mission_mirrors_every_report() {
        let first = Uuid::new_v4();
        let second = Uuid::new_v4();
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());

        let mut report = state(RobotRunState::Working, 0.9);
        report.executing_mission = Some(first);
        snap.apply_state(&report);
        assert_eq!(snap.reported_mission, Some(first));

        report.executing_mission = Some(second);
        snap.apply_state(&report);
        assert_eq!(snap.reported_mission, Some(second), "the next mission");

        let idle = state(RobotRunState::Idle, 0.9);
        snap.apply_state(&idle);
        assert_eq!(snap.reported_mission, None, "an idle report");
    }

    #[test]
    fn initial_is_offline_and_unavailable() {
        let snap = RobotSnapshot::initial(Uuid::new_v4());
        assert_eq!(snap.health.grade, HealthGrade::Offline);
        assert!(!snap.is_available());
    }

    /// A freshly registered robot sits at (0, 0, 0) in the struct, and the origin
    /// is a real place on the map. Without this flag the console cannot tell that
    /// pose apart from a robot genuinely parked there, and the operator's seed pose
    /// loses to a number nobody measured.
    #[test]
    fn initial_is_not_localized() {
        assert!(!RobotSnapshot::initial(Uuid::new_v4()).localized);
    }

    #[test]
    fn reported_state_carries_localization_through() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        let mut report = state(RobotRunState::Idle, 0.9);
        report.localized = false;
        snap.apply_state(&report);
        assert!(!snap.localized);

        report.localized = true;
        snap.apply_state(&report);
        assert!(snap.localized);
    }

    /// Where a robot last said it stood while localized stays through what it says
    /// while it is not, and is none before the first.
    #[test]
    fn what_a_robot_says_not_localized_does_not_move_it() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        let mut report = state(RobotRunState::Idle, 0.9);
        let mut says = |x: f64, localized: bool| {
            report.x = x;
            report.localized = localized;
            snap.apply_state(&report);
            (snap.x, snap.last_place.map(|(x, _)| x))
        };
        assert_eq!(says(0.0, false), (0.0, None));
        assert_eq!(says(7.0, true), (7.0, Some(7.0)));
        assert_eq!(says(0.0, false), (0.0, Some(7.0)));
        assert_eq!(says(8.0, true), (8.0, Some(8.0)));
    }

    /// The placeholder charge of a robot never heard from is not a reading.
    #[test]
    fn the_charge_is_known_only_once_reported() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        assert!(snap.known_battery().is_nan());

        snap.apply_state(&state(RobotRunState::Idle, 0.05));
        assert!((snap.known_battery() - 0.05).abs() < f64::EPSILON);

        // A robot that stops saying it is judged by its last word, and shown as
        // not saying.
        let mut unsaid = state(RobotRunState::Idle, 0.05);
        unsaid.battery = None;
        snap.apply_state(&unsaid);
        assert!((snap.known_battery() - 0.05).abs() < f64::EPSILON);
        assert_eq!(snap.health.grade, HealthGrade::Degraded);
        assert_eq!(snap.health.battery, None);

        // The same boot keeps it, the next one starts not known.
        let on_boot = |boot: &str, battery| {
            let mut frame = state(RobotRunState::Idle, 0.05);
            frame.battery = battery;
            frame.handover.boot_id = Some(boot.to_owned());
            frame
        };
        snap.apply_state(&on_boot("b1", Some(0.05)));
        snap.apply_state(&on_boot("b1", None));
        assert!((snap.known_battery() - 0.05).abs() < f64::EPSILON);
        snap.apply_state(&on_boot("b2", None));
        assert!(snap.known_battery().is_nan());
    }

    #[test]
    fn idle_healthy_robot_is_available() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        snap.apply_state(&state(RobotRunState::Idle, 0.9));
        assert_eq!(snap.health.grade, HealthGrade::Nominal);
        assert!(snap.is_available());
    }

    #[test]
    fn busy_robot_is_unavailable() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        snap.apply_state(&state(RobotRunState::Idle, 0.9));
        snap.current_task = Some(Uuid::new_v4());
        assert!(!snap.is_available());
    }

    #[test]
    fn fault_robot_is_critical() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        let mut report = state(RobotRunState::Idle, 0.9);
        report.fault = RobotFaultState::Fault;
        snap.apply_state(&report);
        assert_eq!(snap.health.grade, HealthGrade::Critical);
        assert!(!snap.is_available());
    }

    #[test]
    fn low_battery_is_degraded_but_available() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        snap.apply_state(&state(RobotRunState::Idle, 0.05));
        assert_eq!(snap.health.grade, HealthGrade::Degraded);
        assert!(snap.is_available());
    }

    // ── work assignment reads the mode ──────────────────────────────

    /// A robot whose key a person turned to manual must get no work: grading it
    /// `Nominal` with no task in hand would make it assignable, and the Fleet would
    /// drive a robot someone is holding.
    ///
    /// ISO 3691-4 permits personnel detection to be overridden in manual and
    /// maintenance modes, so the guards may be off around exactly these robots.
    #[test]
    fn a_robot_under_human_control_gets_no_work() {
        for mode in [
            RobotModeState::Manual,
            RobotModeState::Maintenance,
            RobotModeState::SemiAutomatic,
            RobotModeState::Unknown,
        ] {
            let mut snap = RobotSnapshot::initial(Uuid::new_v4());
            snap.apply_state(&state_in_mode(mode, 0.9));
            assert!(
                !snap.is_available(),
                "{mode:?} must not be assignable — the key is not on automatic"
            );
        }
    }

    /// Positive contrast: the one combination that does qualify still does.
    /// Without this the negative tests above could pass by refusing everything.
    #[test]
    fn an_automatic_idle_robot_still_gets_work() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        snap.apply_state(&state_in_mode(RobotModeState::Automatic, 0.9));
        assert!(snap.is_available());
    }

    /// A maintenance key is not a fault — the roster must not call it one, or a
    /// person walks over to repair a machine that is already being serviced
    /// (ISO 3691-4 `maintenance mode`). It is simply not assignable.
    #[test]
    fn maintenance_is_not_a_fault() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        snap.apply_state(&state_in_mode(RobotModeState::Maintenance, 0.9));
        assert_eq!(snap.health.grade, HealthGrade::Nominal);
        assert!(snap.fault.is_clear());
        assert!(!snap.is_available());
    }

    // ── the safety state ────────────────────────────────────────────

    /// An emergency stop from a real vehicle carries its release authority
    /// into the ledger, and the robot leaves the assignment pool.
    #[test]
    fn an_emergency_stop_is_recorded_with_who_must_release_it() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        let mut report = state(RobotRunState::Idle, 0.9);
        report.fault = RobotFaultState::EmergencyStop;
        report.estop_release = Some(EmergencyStopRelease::Remote);
        snap.apply_state(&report);

        assert_eq!(snap.fault, RobotFaultState::EmergencyStop);
        assert_eq!(snap.estop_release, Some(EmergencyStopRelease::Remote));
        assert!(!snap.is_available());
    }

    /// A person stepping in front of a robot is traffic, not a failure. The fact
    /// is kept; nothing judges with it.
    #[test]
    fn a_field_violation_does_not_take_the_robot_out_of_service() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        let mut report = state(RobotRunState::Idle, 0.9);
        report.field_violation = true;
        snap.apply_state(&report);

        assert!(snap.field_violation);
        assert!(snap.fault.is_clear());
        assert!(snap.is_available());
    }

    /// The communication fact has its own field rather than being readable only as
    /// `HealthGrade::Offline`, a health grade answering a question about the
    /// network.
    #[test]
    fn reporting_is_its_own_fact() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        assert!(!snap.reported);
        snap.apply_state(&state(RobotRunState::Idle, 0.9));
        assert!(snap.reported);
    }

    /// The key turns mid-task, so mode and run state move independently: *"manual
    /// while holding a task"* is a real state (ADR-048) and the snapshot has to be
    /// able to say it.
    #[test]
    fn mode_and_run_state_are_independent() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        let mut report = state(RobotRunState::Working, 0.9);
        report.mode = RobotModeState::Manual;
        snap.apply_state(&report);
        assert_eq!(snap.mode, RobotModeState::Manual);
        assert_eq!(snap.run_state, RobotRunState::Working);
    }

    fn alarm(grade: probe_fleet_interface::AlarmGrade, blocks_work: Option<bool>) -> ReportedAlarm {
        ReportedAlarm {
            code: format!("{grade:?}_CODE"),
            grade,
            message: String::new(),
            recovery: probe_fleet_interface::AlarmRecovery::Auto,
            blocks_work,
            category: None,
            params: std::collections::BTreeMap::new(),
        }
    }

    /// The fleet holds back what the robot would refuse, for the same reason and
    /// under the same code.
    #[test]
    fn work_waits_for_what_the_robot_would_refuse_it_for() {
        use probe_fleet_interface::AlarmGrade;

        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        snap.apply_state(&state(RobotRunState::Initializing, 0.9));
        assert_eq!(snap.not_ready(), Some(NotReady::Initializing));
        assert_eq!(snap.not_ready().unwrap().code(), INITIALIZING);

        let mut slowed = state(RobotRunState::Idle, 0.9);
        slowed.alarms = vec![
            alarm(AlarmGrade::Caution, None),
            alarm(AlarmGrade::Warning, None),
        ];
        snap.apply_state(&slowed);
        assert!(snap.is_available(), "caution and warning let work in");

        let mut paused = slowed.clone();
        paused.alarms.push(alarm(AlarmGrade::Danger, None));
        snap.apply_state(&paused);
        assert_eq!(
            snap.not_ready(),
            Some(NotReady::Alarm("Danger_CODE".into()))
        );
        assert_eq!(snap.not_ready().unwrap().code(), "alarm:Danger_CODE");

        let mut its_word = slowed.clone();
        its_word.alarms = vec![
            alarm(AlarmGrade::Danger, Some(false)),
            alarm(AlarmGrade::Warning, Some(true)),
        ];
        snap.apply_state(&its_word);
        assert_eq!(
            snap.not_ready(),
            Some(NotReady::Alarm("Warning_CODE".into())),
            "the robot's own table wins over the grade"
        );
    }

    /// A robot that announced itself takes work only once it took the handover of
    /// that boot; one that never announces is not held to it.
    #[test]
    fn an_announced_robot_waits_for_its_handover() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        snap.apply_state(&state(RobotRunState::Idle, 0.9));
        assert!(snap.is_available(), "never announced");

        snap.handover.announce = Some(probe_fleet_interface::RobotAnnounce {
            unsaid: Vec::new(),
            robot_id: snap.robot_id,
            boot_id: "boot-1".into(),
            software_version: String::new(),
            contract_version: probe_fleet_interface::CONTRACT_VERSION,
            model: String::new(),
            capabilities: Vec::new(),
            load_types: None,
            announced_at_ms: 0,
            drive: None,
            hardware: None,
            software_features: Vec::new(),
            counters_chain_id: String::new(),
            host_id: String::new(),
            slots: Vec::new(),
        });
        assert_eq!(snap.not_ready(), Some(NotReady::NoHandover));
        snap.handover.report.handover_boot_id = Some("boot-1".into());
        assert!(snap.is_available());
    }

    #[test]
    fn the_fleets_reasons_come_before_the_robots() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        let mut report = state_in_mode(RobotModeState::Manual, 0.9);
        report.run_state = RobotRunState::Initializing;
        snap.apply_state(&report);
        assert_eq!(snap.not_ready(), Some(NotReady::Initializing));
        snap.silent = true;
        assert_eq!(snap.not_ready(), Some(NotReady::Silent));
    }

    /// A robot that says it knows no pose takes no work, and says so; an alarm
    /// that keeps work away says more, and comes first.
    #[test]
    fn a_robot_that_knows_no_pose_takes_no_work() {
        use probe_fleet_interface::AlarmGrade;

        let why = |snap: &RobotSnapshot| snap.unfit().map(|reason| reason.code());
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        assert_ne!(
            why(&snap).as_deref(),
            Some("not_localized"),
            "nothing said yet is not judged"
        );

        let mut lost = state(RobotRunState::Idle, 0.9);
        lost.localized = false;
        snap.apply_state(&lost);
        assert_eq!(why(&snap).as_deref(), Some("not_localized"));
        assert!(!snap.is_available());

        lost.alarms = vec![alarm(AlarmGrade::Danger, None)];
        snap.apply_state(&lost);
        assert_eq!(why(&snap).as_deref(), Some("alarm:Danger_CODE"));

        snap.apply_state(&state(RobotRunState::Idle, 0.9));
        snap.expire_brief_alarms(Instant::now() + BRIEF_ALARM_HOLD * 2);
        assert!(snap.is_available(), "it knows its pose again");
    }
}
