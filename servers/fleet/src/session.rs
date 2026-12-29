//! Robot Session: the server-side owner of one robot's interface. See ADR-015.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use probe_fleet_interface::{
    AdapterAck, AdapterError, Capabilities, FleetInterfacePort, InitRobot, Interrupt,
    RobotAnnounce, RobotCounters, RobotFaultState, RobotSettingsReport, RobotStateUpdated,
    RobotTaskEvent, SyncRobot, TaskSpec,
};
use uuid::Uuid;

use crate::clock;
use crate::comms_config::LinkNotes;
use crate::link_drops::LinkDrop;
use crate::place_check::{Known, PlaceCheck, Said, Stretch};
use crate::robot_handover::next_announcement;
use crate::signal_map::{SignalMedium, SignalNote, SignalSaid};
use crate::snapshot::RobotSnapshot;

/// The endings the contract gives a task the fleet stopped: a cancel (withdrawn
/// order, charge release) and an emergency stop. See ADR-052.
const FLEET_ENDINGS: [&str; 2] = [
    probe_fleet_interface::CANCELLED,
    probe_fleet_interface::EMERGENCY_STOP,
];

/// Ended tasks a session remembers, so a state report that was on its way before
/// the ending cannot bring one back.
const ENDED_MEMORY: usize = 32;

/// Owns one robot's [`FleetInterfacePort`], its state and event receivers, and
/// the latest [`RobotSnapshot`].
///
/// The session itself is synchronous. [`FleetRuntime`](crate::runtime::FleetRuntime)
/// wraps each one in a Robot Session Actor, a tokio task that polls it and
/// publishes a report over a `watch` channel. A test that scripts a robot by hand
/// calls [`reconcile`](Self::reconcile) inline from its own tick.
pub struct RobotSession {
    port: Box<dyn FleetInterfacePort>,
    state_rx: Receiver<probe_fleet_interface::RobotStateUpdated>,
    event_rx: Receiver<RobotTaskEvent>,
    /// `None` for an adapter that carries no announcements: its robot is one
    /// without a handover. See ADR-088.
    announce_rx: Option<Receiver<RobotAnnounce>>,
    /// `None` for an adapter that carries no lifetime counters. See ADR-091.
    counters_rx: Option<Receiver<RobotCounters>>,
    /// `None` for an adapter that carries no reports on the settings. See ADR-088.
    settings_rx: Option<Receiver<RobotSettingsReport>>,
    /// The robot's latest report on the settings it was handed.
    settings_report: Option<Arc<RobotSettingsReport>>,
    snapshot: RobotSnapshot,
    /// Task endings in a row that were the robot failing, since it last carried
    /// a mission to its end (the circuit breaker's input). A task completed on
    /// the way, as the drive before a pick, is no success of the work, so only
    /// the fleet's core clears this, through [`Self::reset_failures`], when a
    /// mission the robot carried completes. An ending while the robot reports
    /// an emergency stop is no failure: a person or the safety chain stopped
    /// it, and it ends a task with whatever code its runtime gives the dropped
    /// route.
    consecutive_failures: u32,
    /// The mission tasks and moves among those failures, the oldest first, so that one found
    /// to be the place's fault can be taken off the count ([`Self::forgive_failure`]).
    counted_failures: Vec<Uuid>,
    /// The task the fleet itself ended with an interrupt the robot took. Its
    /// `TaskFailed` with one of [`FLEET_ENDINGS`] is a withdrawal, a charge release
    /// or an emergency stop, not the robot failing, so it does not count toward the
    /// circuit breaker. Any other ending of that task is the robot's own and does.
    ended_by_fleet: Option<Uuid>,
    /// Tasks that ended on this robot, newest last. State and endings arrive on
    /// separate streams, so a report naming one of these is older than its end.
    ended: std::collections::VecDeque<Uuid>,
    /// The attempt of each task the robot took, newest last. A failure report of
    /// an earlier attempt is a late copy: it neither ends the attempt under way
    /// nor counts toward the circuit breaker. See ADR-088.
    attempts: std::collections::VecDeque<(Uuid, u32)>,
    /// Tasks sent whose answer is still to come, with the attempt sent.
    in_flight: Vec<(Uuid, u32)>,
    /// Tasks in flight whose ending came before their answer. Their acceptance
    /// does not make them the robot's current task again.
    ended_in_flight: Vec<Uuid>,
    serial_number: Option<String>,
    /// When the adapter last delivered a report (monotonic). `None` before the first.
    last_heard: Option<Instant>,
    /// The offline threshold the adapter was told last.
    offline_told: Option<Duration>,
    /// The adapter dropped its state sender: no report will ever come again.
    link_closed: bool,
    /// Whether the reports that came by the time of the answer in
    /// [`RobotSnapshot::answered`] are all folded in: one that comes after is later.
    answer_is_last: bool,
    /// Gone silent and not yet heard steadily since. See [`Self::judge_silence`].
    unsteady: bool,
    /// The report the current steady run of reports began with, while `unsteady`.
    steady_from: Option<Instant>,
    /// How often the link was put in doubt, and how far it was heard steadily
    /// since. See [`LinkMarks`].
    link: LinkMarks,
    /// A gap in the reports this long or longer is a link drop.
    link_drop_gap: Duration,
    /// Gaps in the reports since the last [`Self::take_link_drops`].
    link_drops: Vec<LinkDrop>,
    /// The map the fleet runs on.
    map: Option<Arc<str>>,
    /// The one the robot's last place ([`RobotSnapshot::last_place`]) is on; `None` where that
    /// is not known.
    placed_on: Option<Arc<str>>,
    /// Reports for the signal map since the last [`Self::take_signal_notes`].
    signal_notes: Vec<SignalNote>,
    place_check: PlaceCheck,
}

/// Counts that tell whether a robot has been heard steadily since a given doubt
/// on its link, whenever they are read.
///
/// The `settling` flag says so only while it lasts: a reader that looks only
/// now and then can miss the doubt and the steady run after it altogether, and
/// then cannot tell a report from before the doubt from one after. These
/// counts keep it: once `steady` has reached a doubt's number, the robot was
/// heard steadily after that doubt.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LinkMarks {
    /// Doubts put on the link so far ([`RobotSession::doubt_link`]), counted
    /// from 1.
    pub doubted: u64,
    /// The last doubt the robot has been heard steadily since; 0 for none.
    pub steady: u64,
}

impl std::fmt::Debug for RobotSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RobotSession")
            .field("robot_id", &self.snapshot.robot_id)
            .field("consecutive_failures", &self.consecutive_failures)
            .finish_non_exhaustive()
    }
}

impl RobotSession {
    /// Adopt a robot interface, taking its state and event receivers.
    #[must_use]
    pub fn new(port: Box<dyn FleetInterfacePort>) -> Self {
        let robot_id = port.robot_id();
        let state_rx = port.subscribe_state();
        let event_rx = port.subscribe_events();
        let announce_rx = port.subscribe_announce();
        let counters_rx = port.subscribe_counters();
        let mut snapshot = RobotSnapshot::initial(robot_id);
        snapshot.takes_pose = port.takes_pose();
        let settings_rx = port.subscribe_settings();
        Self {
            port,
            state_rx,
            event_rx,
            announce_rx,
            counters_rx,
            settings_rx,
            settings_report: None,
            snapshot,
            consecutive_failures: 0,
            counted_failures: Vec::new(),
            ended_by_fleet: None,
            ended: std::collections::VecDeque::new(),
            attempts: std::collections::VecDeque::new(),
            in_flight: Vec::new(),
            ended_in_flight: Vec::new(),
            serial_number: None,
            last_heard: None,
            offline_told: None,
            link_closed: false,
            answer_is_last: false,
            unsteady: false,
            steady_from: None,
            link: LinkMarks::default(),
            link_drop_gap: Duration::from_secs(LinkNotes::default().link_drop_gap_secs),
            link_drops: Vec::new(),
            map: None,
            placed_on: None,
            signal_notes: Vec::new(),
            place_check: PlaceCheck::default(),
        }
    }

    /// The fleet runs on `map` from now on. A robot that says it stands on another is not
    /// believed there on this one, whenever it said so, and kept from the others there all the
    /// same: this floor may go by another name with it. The snapshot says so before the robot's
    /// next report, which may be a while off. See ADR-103.
    pub fn set_map(&mut self, map: Option<String>) {
        self.map = map.as_deref().map(Arc::from);
        if self.place_check.set_map(map) && self.snapshot.reported {
            let motion = self.snapshot.placing.motion;
            let placing = self.place_check.unplaced_now(motion, clock::now());
            self.snapshot.place_anew(placing);
        }
    }

    /// See [`LinkMarks`].
    #[must_use]
    pub fn link_marks(&self) -> LinkMarks {
        self.link
    }

    /// Attach the master-data serial this robot registers under.
    ///
    /// The serial is what people and orders call the robot. A roster naming the
    /// robot's id takes precedence over this one, at registration and afterwards.
    #[must_use]
    pub fn with_serial_number(mut self, serial_number: impl Into<String>) -> Self {
        self.serial_number = Some(serial_number.into());
        self
    }

    /// Robot identifier.
    #[must_use]
    pub fn robot_id(&self) -> Uuid {
        self.snapshot.robot_id
    }

    /// The master-data serial, when registration supplied one.
    #[must_use]
    pub fn serial_number(&self) -> Option<&str> {
        self.serial_number.as_deref()
    }

    /// The robot's declared capabilities.
    #[must_use]
    pub fn capabilities(&self) -> &Capabilities {
        self.port.capabilities()
    }

    /// The latest server-side snapshot.
    #[must_use]
    pub fn snapshot(&self) -> &RobotSnapshot {
        &self.snapshot
    }

    /// Consecutive task failures since the last success (circuit-breaker input).
    #[must_use]
    pub fn consecutive_failures(&self) -> u32 {
        self.consecutive_failures
    }

    /// Clear the circuit breaker's count: a mission the robot carried completed,
    /// its held work resumed, or a person released it.
    pub fn reset_failures(&mut self) {
        self.consecutive_failures = 0;
        self.counted_failures.clear();
    }

    /// Takes the failure of `task` off the circuit breaker's count, where it is still in it:
    /// the work failed for its place, not for the robot.
    pub fn forgive_failure(&mut self, task: Uuid) {
        if let Some(at) = self.counted_failures.iter().position(|t| *t == task) {
            self.counted_failures.remove(at);
            self.consecutive_failures = self.consecutive_failures.saturating_sub(1);
        }
    }

    /// Has the robot's first place checked too, against where the fleet knows it to have
    /// been (see [`PlaceCheck::check_first`]). For a robot on a floor, whose localizer
    /// may be wrong as it starts.
    #[must_use]
    pub fn with_first_place_checked(mut self) -> Self {
        self.place_check.check_first();
        self
    }

    /// The robot was on `known` when the fleet last knew (see [`PlaceCheck::was_on`]).
    pub fn was_on(&mut self, known: Known, new_place_after: Duration) {
        if let Some(doubt) = &known.doubt {
            self.snapshot.doubt_place(doubt.clone());
        }
        let on = known.map.as_deref().map(Arc::from);
        let taken = self.place_check.was_on(known, new_place_after);
        if taken {
            self.placed_on = on;
        }
        // Held at its own word until now, it is held there from now on.
        if taken && self.snapshot.placing.unsure.is_some() {
            self.snapshot.last_place = self.place_check.stands();
        }
    }

    /// See [`PlaceCheck::set_new_place_after`].
    pub fn set_new_place_after(&mut self, after: Duration) {
        self.place_check.set_new_place_after(after);
    }

    /// The robot is let drive `way` from now on (see [`PlaceCheck::is_let_drive`]).
    pub fn is_let_drive(&mut self, way: Vec<Stretch>) {
        self.place_check.is_let_drive(way);
    }

    /// A person has seen to where the robot says it is (see
    /// [`PlaceCheck::trust_again`]). The snapshot says so before the robot's next report, which
    /// may be a while off: read from it till then, the doubt would be taken up again.
    pub fn trust_place(&mut self) {
        self.place_check.trust_again(clock::now());
        self.snapshot.placing.doubt = None;
    }

    /// When a state report last came in, on the monotonic clock.
    #[must_use]
    pub fn last_heard(&self) -> Option<Instant> {
        self.last_heard
    }

    /// Puts the link in doubt, as a silence does: the robot is `settling` until
    /// its reports have kept coming steadily (see
    /// [`judge_silence`](Self::judge_silence)). For a dispatch that had no
    /// answer: the link may have held it back while staying under the offline
    /// threshold, and the reports already in may predate it reaching the robot.
    pub fn doubt_link(&mut self) {
        self.link.doubted += 1;
        self.unsteady = true;
        self.steady_from = None;
        self.snapshot.settling = !self.snapshot.silent;
    }

    /// Marks the snapshot silent when this robot has reported before and nothing
    /// has come for `offline_after` since, or its report channel closed. The next
    /// report clears it in [`reconcile`](Self::reconcile).
    ///
    /// A robot heard again after a silence is `settling` until its reports have
    /// kept coming for half of `offline_after`, none of them farther apart than
    /// that: a gap that long starts the count again at the next report, so one
    /// report followed by quiet never settles it.
    ///
    /// Neither is shorter than the time the robot itself has its next report in
    /// ([`FleetInterfacePort::reports_within`]): one that keeps to that is heard as
    /// steadily as it ever will be.
    ///
    /// The adapter hears of `offline_after` too, each time it changes: a robot that means to
    /// report less often than that is its to name.
    ///
    /// `now` is monotonic and passed in so a test can step past the threshold.
    pub fn judge_silence(&mut self, now: Instant, offline_after: Duration) {
        if self.offline_told != Some(offline_after) {
            self.offline_told = Some(offline_after);
            self.port.set_offline_after(offline_after);
        }
        let since_heard = self
            .last_heard
            .map(|heard| now.saturating_duration_since(heard));
        let within = self.port.reports_within().unwrap_or_default();
        self.snapshot.reports_within = within;
        let quiet = since_heard.is_some_and(|d| d >= offline_after.max(within));
        let charge_lasts = Duration::from_millis(crate::fleet_core::SOC_UNKNOWN_AFTER_MS);
        self.snapshot.charge_old = since_heard.is_some_and(|d| d >= charge_lasts);
        self.snapshot.silent = self.snapshot.reported && (self.link_closed || quiet);
        let steady_after = (offline_after / 2).max(within);
        if self.snapshot.silent {
            self.unsteady = true;
            self.steady_from = None;
        } else if self.unsteady {
            if since_heard.is_some_and(|d| d >= steady_after) {
                self.steady_from = None;
            } else if self
                .steady_from
                .is_some_and(|from| now.saturating_duration_since(from) >= steady_after)
            {
                self.unsteady = false;
                self.steady_from = None;
                self.link.steady = self.link.doubted;
            }
        }
        self.snapshot.settling = self.unsteady && !self.snapshot.silent;
    }

    /// Folds one report into the snapshot. `answer_was_last` says that it came after the
    /// answer to a dispatch, and so speaks for the robot in its place.
    fn take_state(&mut self, state: &RobotStateUpdated, answer_was_last: bool) {
        if answer_was_last {
            self.snapshot.answered = None;
        }
        let said = Said::of(state, self.snapshot.announced_top_mps());
        let placing = self.place_check.take(&said, clock::now());
        let at = said.at.filter(|_| !placing.elsewhere);
        self.note_link_drop(at, state);
        if at.is_some() && (!placing.settling || placing.at_its_word) {
            self.placed_on.clone_from(&self.map);
        }
        self.note_signal(at.filter(|_| !placing.settling), state);
        self.snapshot.apply_checked(state, placing);
        self.take_completions(&state.completed_tasks);
        self.snapshot.handover.heard_wall_ms = Some(clock::wall_ms());
        self.snapshot.handover.heard_utc_offset_s = Some(local_utc_offset_s());
        self.snapshot.handover.heard_count += 1;
        if state.battery.is_some() {
            self.snapshot.handover.charge_said_count += 1;
        }
        self.snapshot.handover.heard_mono_ms = Some(monotonic_ms());
        if let Some(task) = self.snapshot.current_task
            && self.ended.contains(&task)
        {
            self.snapshot.current_task = None;
        }
        let now = clock::now();
        self.last_heard = Some(now);
        if self.unsteady && self.steady_from.is_none() {
            self.steady_from = Some(now);
        }
    }

    /// Reconcile stage: drain all pending state updates and task events, folding
    /// the state into the snapshot and returning the task events for the core to
    /// apply to its missions.
    ///
    /// Not every adapter emits every task event. The conduit adapter reports progress
    /// and completion on the state stream (`executing_task`, `completed_tasks`) and
    /// only a task that ended otherwise as a `TaskFailed` event; the state lands in
    /// the snapshot ([`RobotSnapshot::current_task`],
    /// [`RobotSnapshot::reported_completed`]) and the core applies it each tick.
    ///
    /// A robot sends its answer to a dispatch ahead of the state that answer led to, but the
    /// two are taken in apart: a report drained by the first call after the answer may have
    /// waited here since before it. One drained by a later call was made after it, and
    /// speaks for the robot in its place ([`RobotSnapshot::answered`]).
    pub fn reconcile(&mut self) -> Vec<RobotTaskEvent> {
        let answer_was_last = std::mem::replace(&mut self.answer_is_last, true);
        loop {
            match self.state_rx.try_recv() {
                Ok(state) => self.take_state(&state, answer_was_last),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.link_closed = true;
                    break;
                }
            }
        }
        self.snapshot.expire_brief_alarms(clock::now());
        self.snapshot.takes_pose = self.port.takes_pose();

        if let Some(announce_rx) = &self.announce_rx {
            while let Ok(announce) = announce_rx.try_recv() {
                self.snapshot.handover.announce = Some(announce);
                self.snapshot.handover.announcement = next_announcement();
            }
        }

        if let Some(report) = self
            .settings_rx
            .as_ref()
            .and_then(|rx| rx.try_iter().last())
        {
            self.settings_report = Some(Arc::new(report));
        }

        let mut events = Vec::new();
        while let Ok(event) = self.event_rx.try_recv() {
            if self.ends_in_flight(&event) {
                self.ended_in_flight.push(event.task_id());
            }
            match &event {
                // A late copy of a report on a task already over (MQTT delivers at
                // least once) says nothing of the task under way now. The core
                // still hears it: a late ending can tell where a held payload is.
                RobotTaskEvent::TaskStarted { task_id, .. }
                | RobotTaskEvent::TaskCompleted { task_id, .. }
                | RobotTaskEvent::TaskFailed { task_id, .. }
                    if self.ended.contains(task_id) => {}
                RobotTaskEvent::TaskStarted { task_id, .. } => {
                    self.snapshot.current_task = Some(*task_id);
                }
                RobotTaskEvent::TaskCompleted { task_id, .. } => {
                    self.snapshot.current_task = None;
                    self.end_answered(*task_id);
                    self.remember_ended(*task_id);
                }
                RobotTaskEvent::TaskFailed {
                    task_id, attempt, ..
                } if self.is_earlier_attempt(*task_id, *attempt) => {}
                RobotTaskEvent::TaskFailed { task_id, error, .. } => {
                    self.snapshot.current_task = None;
                    self.end_answered(*task_id);
                    self.remember_ended(*task_id);
                    let by_fleet = self.ended_by_fleet == Some(*task_id);
                    if by_fleet {
                        self.ended_by_fleet = None;
                    }
                    // States are drained before events, so a stop the robot
                    // reported before this ending is already in the snapshot.
                    // A robot names its own emergency stop as the ending; one on an
                    // older version gives the dropped route's code, which the
                    // snapshot catches unless the stop was already released.
                    let under_estop = self.snapshot.fault == RobotFaultState::EmergencyStop
                        || error == probe_fleet_interface::EMERGENCY_STOP;
                    let fleet_ended = by_fleet && FLEET_ENDINGS.contains(&error.as_str());
                    // Whether it charged enough is the charge cycle's to judge, which waits
                    // before it tries one that ended short again.
                    let own_charge = error == probe_fleet_interface::CHARGE_ENDED;
                    let wanted_back = [
                        probe_fleet_interface::ROUTE_UNKNOWN,
                        probe_fleet_interface::TAKEN_OVER,
                    ]
                    .contains(&error.as_str());
                    if !(fleet_ended || under_estop || own_charge || wanted_back) {
                        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
                        self.counted_failures.push(*task_id);
                    }
                }
                // Progress and any future event kind (`RobotTaskEvent` is
                // `#[non_exhaustive]`) leave the snapshot untouched but are still forwarded.
                _ => {}
            }
            events.push(event);
        }
        events
    }

    /// Sets how long a gap in the reports is a link drop, for the gaps that end
    /// from now on.
    pub const fn set_link_drop_gap(&mut self, gap: Duration) {
        self.link_drop_gap = gap;
    }

    /// Records a link drop when a report ends a gap of `link_drop_gap` or more
    /// since the one before, and longer than the robot itself leaves between
    /// two, with where and how the robot was last heard;
    /// called before the report is folded in, while the snapshot still holds that.
    /// A gap marks a spot on the map: one of a robot that never said where it
    /// stands, or was on another map, is not recorded, and one whose report gives no place
    /// on this map, `at`, is taken to be where it was.
    fn note_link_drop(&mut self, at: Option<(f64, f64)>, state: &RobotStateUpdated) {
        let from = self.snapshot.last_place;
        let from = from.filter(|_| !self.snapshot.placing.elsewhere);
        let (Some(heard), Some(from)) = (self.last_heard, from) else {
            return;
        };
        let gap = clock::since(heard);
        if gap < self.link_drop_gap.max(self.snapshot.reports_within) {
            return;
        }
        let gap_ms = i64::try_from(gap.as_millis()).unwrap_or(i64::MAX);
        self.link_drops.push(LinkDrop {
            robot_id: self.snapshot.robot_id,
            started_wall_ms: clock::wall_ms().saturating_sub(gap_ms),
            duration: gap,
            from,
            to: at.unwrap_or(from),
            link_before: self.snapshot.link.clone(),
            map: self.placed_on.clone(),
            rebooted: self.booted_before(state),
        });
    }

    /// Whether the robot says it started anew between its last report and `state`.
    /// A boot its adapter only guesses at is not one here: a robot out of reach for
    /// long looks the same.
    fn booted_before(&self, state: &RobotStateUpdated) -> bool {
        let last = self.snapshot.handover.report.boot_id.as_ref();
        let boots = last.zip(state.handover.boot_id.as_ref());
        boots.is_some_and(|(last, now)| last != now)
    }

    /// Notes for the signal map what `state` says of the link at `at`, a place
    /// the robot is believed to be at. A robot that says nothing of its link is
    /// noted too: how long robots were heard from a place is what its drops are
    /// measured by.
    fn note_signal(&mut self, at: Option<(f64, f64)>, state: &RobotStateUpdated) {
        let (Some(at), Some(map)) = (at, &self.map) else {
            return;
        };
        let link = state.link.as_ref();
        self.signal_notes.push(SignalNote {
            robot_id: self.snapshot.robot_id,
            wall_ms: clock::wall_ms(),
            map: Arc::clone(map),
            at,
            medium: SignalMedium::of(link),
            said: SignalSaid::Heard {
                signal_dbm: link.and_then(|link| link.signal_dbm),
                quality_db: link.and_then(|link| link.quality_db),
            },
        });
    }

    /// Takes the reports noted for the signal map since the last call, oldest
    /// first. See [`crate::signal_map`].
    pub fn take_signal_notes(&mut self) -> Vec<SignalNote> {
        std::mem::take(&mut self.signal_notes)
    }

    /// Takes the link drops recorded since the last call, oldest first. The
    /// fleet keeps them for the dead-spot map and judges nothing by them.
    /// See ADR-110.
    pub fn take_link_drops(&mut self) -> Vec<LinkDrop> {
        std::mem::take(&mut self.link_drops)
    }

    /// What the robot last said it makes of the settings it was handed. Past the
    /// snapshot, like the counters: the core judges nothing by it.
    #[must_use]
    pub fn settings_report(&self) -> Option<Arc<RobotSettingsReport>> {
        self.settings_report.clone()
    }

    /// Takes the counter rows the robot reported since the last call, oldest
    /// first. The fleet keeps them as a copy and judges nothing by them, so they
    /// go past the snapshot and the core. See ADR-091.
    pub fn take_counters(&mut self) -> Vec<RobotCounters> {
        self.counters_rx
            .as_ref()
            .map(|rx| rx.try_iter().collect())
            .unwrap_or_default()
    }

    /// Sends a task to the robot without waiting for its answer, which comes on
    /// the receipt. Hand the answer to
    /// [`take_dispatch_answer`](Self::take_dispatch_answer) once it is in.
    pub fn send_dispatch(&mut self, spec: &TaskSpec) -> probe_fleet_interface::DispatchReceipt {
        let receipt = self.port.send_dispatch(spec);
        self.in_flight.push((spec.task_id, spec.attempt));
        receipt
    }

    /// Whether `event` ends a task in flight: the attempt sent, not a late copy
    /// of an earlier one's failure. A robot that does not number its attempts
    /// is taken at its word only for a task that has not ended here before.
    fn ends_in_flight(&self, event: &RobotTaskEvent) -> bool {
        let sent = |task: &Uuid| {
            self.in_flight
                .iter()
                .find(|(t, _)| t == task)
                .map(|(_, attempt)| *attempt)
        };
        match event {
            RobotTaskEvent::TaskCompleted { task_id, .. } => sent(task_id).is_some(),
            RobotTaskEvent::TaskFailed {
                task_id, attempt, ..
            } => sent(task_id).is_some_and(|sent| {
                if *attempt == 0 {
                    !self.ended.contains(task_id)
                } else {
                    *attempt >= sent
                }
            }),
            _ => false,
        }
    }

    /// Takes the robot's answer to the dispatch of `spec`, which names the
    /// reason when the robot refuses.
    ///
    /// On acceptance the snapshot's `current_task` is set, so the robot is not offered
    /// work again until a `TaskCompleted` or `TaskFailed` event clears it, or a state
    /// report lists the task as completed.
    ///
    /// The ending of a task can come before the acceptance, as reports and
    /// answers travel apart: such a task stays ended, not the robot's current
    /// task.
    ///
    /// # Errors
    /// Returns the answer's [`AdapterError`].
    pub fn take_dispatch_answer(
        &mut self,
        spec: &TaskSpec,
        answer: Result<AdapterAck, AdapterError>,
    ) -> Result<AdapterAck, AdapterError> {
        if let Some(at) = self.in_flight.iter().position(|(t, _)| *t == spec.task_id) {
            self.in_flight.remove(at);
        }
        let ended_meanwhile = self.ended_in_flight.contains(&spec.task_id);
        self.ended_in_flight.retain(|t| *t != spec.task_id);
        let ack = answer?;
        if ack.is_accepted() {
            if !ended_meanwhile {
                self.snapshot.current_task = Some(spec.task_id);
                self.snapshot.answered = Some(spec.task_id);
                self.answer_is_last = false;
                self.ended.retain(|t| *t != spec.task_id);
            }
            self.attempts.retain(|(t, _)| *t != spec.task_id);
            if self.attempts.len() == ENDED_MEMORY {
                self.attempts.pop_front();
            }
            self.attempts.push_back((spec.task_id, spec.attempt));
        }
        Ok(ack)
    }

    /// Whether a failure of `task` numbered `attempt` is of an earlier attempt
    /// than the one the robot took last. Attempt 0 is a robot that does not
    /// number its reports, never earlier.
    fn is_earlier_attempt(&self, task: Uuid, attempt: u32) -> bool {
        attempt != 0
            && self
                .attempts
                .iter()
                .any(|(t, taken)| *t == task && attempt < *taken)
    }

    /// Forget `task`: the fleet ended it for a robot that no longer holds it.
    ///
    /// The snapshot's current task is cleared only by a report of the task's end,
    /// which a robot that lost the task never sends; left standing, the robot
    /// would read as busy with work it does not have. Remembered as ended, so a
    /// late report of it does not fill the gap again.
    pub fn forget_task(&mut self, task: Uuid) {
        if self.snapshot.current_task == Some(task) {
            self.snapshot.current_task = None;
        }
        self.end_answered(task);
        self.remember_ended(task);
    }

    /// A completion reported on the state stream ends the task here, as a
    /// `TaskCompleted` event does. Only a task this robot took counts, and each
    /// once; a robot lists its completed tasks again in every report.
    fn take_completions(&mut self, completed: &[Uuid]) {
        for task in completed {
            if self.attempts.iter().any(|(t, _)| t == task) && !self.ended.contains(task) {
                self.end_answered(*task);
                self.remember_ended(*task);
            }
        }
    }

    /// `task` ended: the robot's answer that it takes it no longer says it is on it.
    fn end_answered(&mut self, task: Uuid) {
        if self.snapshot.answered == Some(task) {
            self.snapshot.answered = None;
        }
    }

    fn remember_ended(&mut self, task: Uuid) {
        if self.ended.len() == ENDED_MEMORY {
            self.ended.pop_front();
        }
        self.ended.push_back(task);
    }

    /// Hand the robot the fleet's handover for one boot. Returns whether the
    /// adapter took it on its way; only the robot's state frame says it arrived.
    ///
    /// # Errors
    /// Propagates [`AdapterError`] from the underlying interface.
    pub fn init(&mut self, init: &InitRobot) -> Result<bool, AdapterError> {
        Ok(self.port.init(init)?.is_accepted())
    }

    /// Send the robot one scope of what changes while it runs. Returns whether
    /// the adapter took it on its way; only the robot's state frame says it
    /// arrived.
    ///
    /// # Errors
    /// Propagates [`AdapterError`] from the underlying interface.
    pub fn sync(&mut self, sync: &SyncRobot) -> Result<bool, AdapterError> {
        Ok(self.port.sync(sync)?.is_accepted())
    }

    /// Send a command on the robot's lifetime counters, without waiting for its
    /// answer: the receipt holds it, or [`AdapterError::NotConnected`] once the
    /// adapter's deadline passes. See ADR-091.
    pub fn send_counters(
        &mut self,
        command: &probe_fleet_interface::CountersCommand,
    ) -> probe_fleet_interface::CountersReceipt {
        self.port.send_counters(command)
    }

    /// Tell the robot where a person says it stands, without waiting for its answer. See
    /// [`FleetInterfacePort::send_pose`].
    ///
    /// # Errors
    /// Propagates [`AdapterError`] from the underlying interface.
    pub fn send_pose(
        &mut self,
        given: &probe_fleet_interface::PoseGiven,
    ) -> Result<probe_fleet_interface::PoseReceipt, AdapterError> {
        self.port.send_pose(given)
    }

    /// Ask the robot to let go of the fleet's emergency stop and stand on, without waiting for
    /// its answer. See [`FleetInterfacePort::release_stop`].
    ///
    /// # Errors
    /// Propagates [`AdapterError`] from the underlying interface.
    pub fn release_stop(&mut self) -> Result<probe_fleet_interface::ReleaseReceipt, AdapterError> {
        self.port.release_stop()
    }

    /// Send an interrupt (e.g. cancel) to the robot. Returns whether the robot
    /// took it; `false` or an error means it was not carried out.
    ///
    /// # Errors
    /// Propagates [`AdapterError`] from the underlying interface.
    pub fn interrupt(&mut self, interrupt: &Interrupt) -> Result<bool, AdapterError> {
        let accepted = self.port.interrupt(interrupt)?.is_accepted();
        if accepted {
            let ends = match interrupt {
                Interrupt::CancelTask { task_id } => {
                    Some(*task_id).filter(|t| self.snapshot.current_task == Some(*t))
                }
                Interrupt::EmergencyStop => self.snapshot.current_task,
                _ => None,
            };
            if ends.is_some() {
                self.ended_by_fleet = ends;
            }
        }
        Ok(accepted)
    }

    /// Advance any adapter-internal state by `dt_ms` (e.g. step an in-process
    /// simulator). No-op for real I/O-driven adapters. See
    /// [`FleetInterfacePort::advance`].
    pub fn advance(&mut self, dt_ms: u64) {
        self.port.advance(dt_ms);
    }
}

/// The fleet's monotonic clock, ms from this process's first reading of it.
///
/// The first reading is the system's own: a test on a paused clock may be the
/// first to read, and what it stored would hold for every other test.
fn monotonic_ms() -> u64 {
    static FIRST: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let first = *FIRST.get_or_init(Instant::now);
    u64::try_from(clock::since(first).as_millis()).unwrap_or(u64::MAX)
}

/// The fleet host's local offset from UTC now, seconds east. Read per frame, so
/// a daylight-saving change on the host is seen at once.
fn local_utc_offset_s() -> i32 {
    use chrono::Offset;
    chrono::Local::now().offset().fix().local_minus_utc()
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::mpsc::{self, Sender};

    use probe_fleet_interface::{AdapterAck, RobotStateUpdated};

    use super::*;

    impl RobotSession {
        /// Dispatches `spec` and takes the answer at once; whether the robot accepted.
        fn dispatch(&mut self, spec: &TaskSpec) -> Result<bool, AdapterError> {
            let answer = self.port.dispatch(spec);
            Ok(self.take_dispatch_answer(spec, answer)?.is_accepted())
        }
    }

    /// A port that takes everything and lets the test say how each task ended.
    struct Port {
        robot_id: Uuid,
        reports_within: Option<Duration>,
        caps: Capabilities,
        state_rx: Mutex<Option<Receiver<RobotStateUpdated>>>,
        event_rx: Mutex<Option<Receiver<RobotTaskEvent>>>,
    }

    impl FleetInterfacePort for Port {
        fn adapter_id(&self) -> Uuid {
            self.robot_id
        }
        fn robot_id(&self) -> Uuid {
            self.robot_id
        }
        fn capabilities(&self) -> &Capabilities {
            &self.caps
        }
        fn dispatch(&mut self, _task: &TaskSpec) -> Result<AdapterAck, AdapterError> {
            Ok(AdapterAck::Accepted)
        }
        fn interrupt(&mut self, _interrupt: &Interrupt) -> Result<AdapterAck, AdapterError> {
            Ok(AdapterAck::Accepted)
        }
        fn reports_within(&self) -> Option<Duration> {
            self.reports_within
        }
        fn subscribe_state(&self) -> Receiver<RobotStateUpdated> {
            self.state_rx.lock().unwrap().take().unwrap()
        }
        fn subscribe_events(&self) -> Receiver<RobotTaskEvent> {
            self.event_rx.lock().unwrap().take().unwrap()
        }
    }

    fn session() -> (
        RobotSession,
        Sender<RobotTaskEvent>,
        Sender<RobotStateUpdated>,
    ) {
        session_reporting(None)
    }

    /// With a robot that has its next report in only `reports_within` the last.
    fn session_reporting(
        reports_within: Option<Duration>,
    ) -> (
        RobotSession,
        Sender<RobotTaskEvent>,
        Sender<RobotStateUpdated>,
    ) {
        let (state_tx, state_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        let port = Port {
            robot_id: Uuid::new_v4(),
            reports_within,
            caps: Capabilities::new(),
            state_rx: Mutex::new(Some(state_rx)),
            event_rx: Mutex::new(Some(event_rx)),
        };
        (RobotSession::new(Box::new(port)), event_tx, state_tx)
    }

    /// A robot that names how far apart its reports are is judged by that: a gap it always
    /// leaves is no silence, no unsteady link and no drop of it. One that names none is judged
    /// by the site's thresholds alone.
    #[tokio::test(start_paused = true)]
    async fn a_robot_is_judged_by_how_far_apart_it_says_its_reports_are() {
        let offline_after = Duration::from_secs(10);
        for (within, apart, steady, dropped) in [
            (None, 1, true, 0),
            (None, 6, false, 4),
            (Some(7), 6, true, 0),
            (Some(31), 30, true, 0),
        ] {
            let (mut session, _events, states) = session_reporting(within.map(Duration::from_secs));
            session.set_link_drop_gap(Duration::from_secs(3));
            session.doubt_link();
            let run_state = probe_fleet_interface::RobotRunState::Idle;
            let (robot, mut lost) = (session.robot_id(), false);
            for _ in 0..5 {
                let state = RobotStateUpdated::new(robot, 5.0, 0.0, 0.0, run_state);
                states.send(state).unwrap();
                session.reconcile();
                for _ in 0..apart * 5 {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    session.judge_silence(clock::now(), offline_after);
                    lost |= session.snapshot().silent;
                }
            }
            let case = format!("within {within:?}, {apart} s apart");
            assert!(!lost, "{case}");
            if apart >= 6 {
                assert_eq!(!session.snapshot().settling, steady, "{case}");
            }
            assert_eq!(session.take_link_drops().len(), dropped, "{case}");
        }
    }

    /// Sends `session` a report of its robot at 5 m on `map`, and has it take it in.
    fn hears_it_on(
        session: &mut RobotSession,
        states: &Sender<RobotStateUpdated>,
        map: Option<&str>,
    ) {
        let run_state = probe_fleet_interface::RobotRunState::Idle;
        let mut state = RobotStateUpdated::new(session.robot_id(), 5.0, 0.0, 0.0, run_state);
        state.map_id = map.map(str::to_owned);
        states.send(state).unwrap();
        session.reconcile();
    }

    /// Where the robot of `session` is believed to be, and where it says it is and is not.
    type Placed = (Option<(f64, f64)>, Option<(f64, f64)>);

    fn placed(session: &RobotSession) -> Placed {
        let robot = session.snapshot();
        let believed = robot.last_place.filter(|_| robot.localized);
        (believed, robot.placing.unsure)
    }

    const THERE: Option<(f64, f64)> = Some((5.0, 0.0));

    /// A place on another map is not believed on the fleet's, from the first report on. The
    /// robot may stand there all the same, its map being named otherwise. What it says of its
    /// place on a map the fleet has not named, or without naming one, is taken.
    #[test]
    fn a_place_on_another_map_is_not_believed() {
        for (map, on, believed) in [
            (Some("floor"), Some("floor"), true),
            (Some("floor"), Some("upper"), false),
            (Some("floor"), None, true),
            (None, Some("upper"), true),
        ] {
            let (mut session, _events, states) = session();
            session.set_map(map.map(str::to_owned));
            hears_it_on(&mut session, &states, on);
            let at = if believed {
                (THERE, None)
            } else {
                (None, THERE)
            };
            assert_eq!(placed(&session), at, "{on:?} on {map:?}");
            assert_eq!(session.snapshot().last_place, THERE, "{on:?} on {map:?}");
        }
    }

    /// The fleet learns its map, or changes it, after it took the robot's place. A place on
    /// another map is believed no more from then on, before the robot says anything again, and
    /// one of a robot that names no map or the new one stands. Once the robot names the map it
    /// is believed as soon as its place has held.
    #[tokio::test(start_paused = true)]
    async fn a_place_taken_before_the_fleet_changed_its_map_is_judged_by_the_new_one() {
        for before in [None, Some("upper")] {
            for on in [Some("upper"), Some("floor"), None] {
                let (mut session, _events, states) = session();
                session.set_map(before.map(str::to_owned));
                hears_it_on(&mut session, &states, on);
                session.set_map(Some("floor".to_owned()));
                let case = format!("{on:?}, first {before:?}");
                if before.is_some() && on == Some("floor") {
                    assert_eq!(placed(&session), (None, THERE), "{case}");
                } else if on != Some("upper") {
                    assert_eq!(placed(&session), (THERE, None), "{case}");
                    continue;
                }
                assert_eq!(placed(&session), (None, THERE), "{case}");
                hears_it_on(&mut session, &states, on);
                if on == Some("upper") {
                    assert_eq!(placed(&session), (None, THERE), "{case}");
                }
                for _ in 0..4 {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    hears_it_on(&mut session, &states, Some("floor"));
                }
                assert_eq!(placed(&session), (THERE, None), "{case}");
            }
        }
    }

    /// A gap in what is heard of a robot on another map marks no spot on this one.
    #[tokio::test(start_paused = true)]
    async fn a_gap_on_another_map_is_no_dead_spot_here() {
        for (on, drops) in [("upper", 0), ("floor", 1)] {
            let (mut session, _events, states) = session();
            session.set_map(Some("floor".to_owned()));
            session.set_link_drop_gap(Duration::from_secs(3));
            hears_it_on(&mut session, &states, Some(on));
            tokio::time::sleep(Duration::from_secs(5)).await;
            hears_it_on(&mut session, &states, Some(on));
            assert_eq!(session.take_link_drops().len(), drops, "{on}");
        }
    }

    /// Known on the fleet's map, a robot that names another is known there on: it may be at
    /// either place.
    #[test]
    fn a_robot_that_names_another_map_stays_known_where_it_was_on_this_one() {
        let (mut session, _events, states) = session();
        session.set_map(Some("floor".to_owned()));
        hears_it_on(&mut session, &states, Some("floor"));
        let run_state = probe_fleet_interface::RobotRunState::Idle;
        let mut state = RobotStateUpdated::new(session.robot_id(), 90.0, 0.0, 0.0, run_state);
        state.map_id = Some("upper".to_owned());
        states.send(state).unwrap();
        session.reconcile();
        assert_eq!(placed(&session), (None, Some((90.0, 0.0))));
        assert_eq!(session.snapshot().last_place, THERE);
    }

    /// A person releases a robot that says nothing meanwhile: that they were to see to it is
    /// gone at once. Where it stands is not known any better for that.
    #[test]
    fn a_doubt_a_person_released_is_gone_with_no_report_since() {
        let (mut session, _events, states) = session();
        let run_state = probe_fleet_interface::RobotRunState::Idle;
        let state = RobotStateUpdated::new(session.robot_id(), 5.0, 0.0, 0.0, run_state);
        states.send(state).unwrap();
        session.reconcile();
        let doubt = crate::place_check::PlaceDoubt {
            variant: "jumped",
            from: (0.0, 0.0),
            to: (5.0, 0.0),
            times: 3,
            lasting: true,
        };
        let known = Known {
            doubt: Some(doubt.clone()),
            ..Known::default()
        };
        session.was_on(known, Duration::from_mins(1));
        assert_eq!(session.snapshot().placing.doubt, Some(doubt));

        session.trust_place();
        session.reconcile();
        assert_eq!(session.snapshot().placing.doubt, None);
        assert!(!session.snapshot().localized, "its place is to hold first");
        assert_eq!(session.snapshot().placing.unsure, Some((5.0, 0.0)));
    }

    /// The robot's answer that it takes a task is its last word until a report it made after
    /// it is in. One that had come by then, and waited to be folded in, is from before.
    /// The end of the task is a later word, and a refusal says it is on nothing.
    #[test]
    fn an_answer_is_the_robots_word_until_a_later_report() {
        let (mut session, events, states) = session();
        let robot_id = session.robot_id();
        let idle = || {
            let idle = probe_fleet_interface::RobotRunState::Idle;
            RobotStateUpdated::new(robot_id, 0.0, 0.0, 0.0, idle)
        };
        let task = Uuid::new_v4();
        states.send(idle()).unwrap();
        session.reconcile();
        states.send(idle()).unwrap();
        assert!(session.dispatch(&TaskSpec::new(task, "navigate")).unwrap());
        assert_eq!(session.snapshot().answered, Some(task));
        session.reconcile();
        assert_eq!(session.snapshot().answered, Some(task), "from before");
        session.reconcile();
        assert_eq!(session.snapshot().answered, Some(task), "nothing since");
        states.send(idle()).unwrap();
        session.reconcile();
        assert_eq!(session.snapshot().answered, None);

        assert!(session.dispatch(&TaskSpec::new(task, "navigate")).unwrap());
        let failed = RobotTaskEvent::TaskFailed {
            door: None,
            robot_id,
            task_id: task,
            error: "cancelled".into(),
            handshake: None,
            attempt: 0,
        };
        events.send(failed).unwrap();
        session.reconcile();
        assert_eq!(session.snapshot().answered, None, "it ended");

        let refused = AdapterAck::Rejected {
            reason: "busy".into(),
        };
        let spec = TaskSpec::new(Uuid::new_v4(), "navigate");
        session.take_dispatch_answer(&spec, Ok(refused)).unwrap();
        assert_eq!(session.snapshot().answered, None);
    }

    /// A report that lists the task as finished ends the answer to it as an event does, though
    /// it is the first in since that answer. So does the fleet's own forgetting of the task.
    #[test]
    fn an_answer_is_over_once_a_state_or_the_fleet_says_the_task_is() {
        for by_state in [true, false] {
            let (mut session, _events, states) = session();
            let robot_id = session.robot_id();
            let task = Uuid::new_v4();
            assert!(session.dispatch(&TaskSpec::new(task, "navigate")).unwrap());
            assert_eq!(session.snapshot().answered, Some(task));
            if by_state {
                let idle = probe_fleet_interface::RobotRunState::Idle;
                let mut done = RobotStateUpdated::new(robot_id, 0.0, 0.0, 0.0, idle);
                done.completed_tasks = vec![task];
                states.send(done).unwrap();
                session.reconcile();
            } else {
                session.forget_task(task);
            }
            assert_eq!(session.snapshot().answered, None, "by a state: {by_state}");
        }
    }

    /// A copy of the report that ended an earlier task, landing while the robot
    /// runs another, leaves the one under way and the circuit breaker as they
    /// are; the copy still goes to the core, which judges late endings itself.
    /// A late start or completion of the ended task does not touch them either.
    #[test]
    fn a_late_copy_of_an_ended_tasks_report_leaves_the_task_under_way() {
        let (mut s, events, _states) = session();
        let (old, current) = (Uuid::new_v4(), Uuid::new_v4());
        let failed = RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: s.robot_id(),
            task_id: old,
            error: "navigation_failed".into(),
            handshake: None,
            attempt: 1,
        };
        assert!(
            s.dispatch(&TaskSpec::new(old, "navigate").with_attempt(1))
                .unwrap()
        );
        events.send(failed.clone()).unwrap();
        s.reconcile();
        assert!(
            s.dispatch(&TaskSpec::new(current, "navigate").with_attempt(1))
                .unwrap()
        );
        let failures = s.consecutive_failures();

        events.send(failed).unwrap();
        events
            .send(RobotTaskEvent::TaskStarted {
                robot_id: s.robot_id(),
                task_id: old,
            })
            .unwrap();
        events
            .send(RobotTaskEvent::TaskCompleted {
                robot_id: s.robot_id(),
                task_id: old,
            })
            .unwrap();
        let forwarded = s.reconcile();
        assert_eq!(forwarded.len(), 3, "the core still hears them");
        assert_eq!(s.snapshot().current_task, Some(current));
        assert_eq!(s.consecutive_failures(), failures);
    }

    /// Late failure reports of an earlier attempt leave the attempt under way
    /// held and the circuit breaker untouched; a failure of this attempt ends
    /// it and counts.
    #[test]
    fn a_failure_of_an_earlier_attempt_leaves_the_one_under_way() {
        let (mut session, events, _states) = session();
        let task = Uuid::new_v4();
        assert!(
            session
                .dispatch(&TaskSpec::new(task, "drop").with_attempt(2))
                .unwrap()
        );
        let robot_id = session.robot_id();
        let failed = |attempt| RobotTaskEvent::TaskFailed {
            door: None,
            robot_id,
            task_id: task,
            error: "handshake failed".into(),
            handshake: None,
            attempt,
        };
        for _ in 0..3 {
            events.send(failed(1)).unwrap();
        }
        let late = session.reconcile();
        assert_eq!(late.len(), 3, "still handed on: the core leaves them too");
        assert_eq!(session.snapshot().current_task, Some(task));
        assert_eq!(session.consecutive_failures(), 0);

        events.send(failed(2)).unwrap();
        session.reconcile();
        assert_eq!(session.snapshot().current_task, None);
        assert_eq!(session.consecutive_failures(), 1);
    }

    /// Two reports drained together, the first carrying an alarm the second
    /// dropped: the snapshot still names it, so the tick that reads it raises it.
    #[test]
    fn an_alarm_only_an_earlier_report_of_a_drain_carried_is_kept() {
        let (mut session, _events, states) = session();
        let robot_id = session.robot_id();
        let report = |alarms: Vec<probe_fleet_interface::ReportedAlarm>| {
            let mut state = RobotStateUpdated::new(
                robot_id,
                0.0,
                0.0,
                0.0,
                probe_fleet_interface::RobotRunState::Idle,
            );
            state.alarms = alarms;
            state
        };
        let alarm = probe_fleet_interface::ReportedAlarm {
            code: "PIO_TIMEOUT_RECEIVE_09".into(),
            grade: probe_fleet_interface::AlarmGrade::Warning,
            message: String::new(),
            recovery: probe_fleet_interface::AlarmRecovery::Auto,
            blocks_work: None,
            category: None,
            params: std::collections::BTreeMap::new(),
        };
        states.send(report(vec![alarm.clone()])).unwrap();
        states.send(report(Vec::new())).unwrap();
        session.reconcile();
        assert_eq!(session.snapshot().reported_alarms, vec![alarm]);
    }

    /// A task that ends before its acceptance comes in stays ended: the
    /// acceptance does not make it the robot's current task again, and a late
    /// copy of its state does not either.
    #[test]
    fn an_ending_before_the_acceptance_keeps_the_task_ended() {
        let (mut session, events, _states) = session();
        let robot_id = session.robot_id();
        let (done, failed) = (Uuid::new_v4(), Uuid::new_v4());
        for (task, ending) in [
            (
                done,
                RobotTaskEvent::TaskCompleted {
                    robot_id,
                    task_id: done,
                },
            ),
            (
                failed,
                RobotTaskEvent::TaskFailed {
                    door: None,
                    robot_id,
                    task_id: failed,
                    error: "navigation_failed".into(),
                    handshake: None,
                    attempt: 1,
                },
            ),
        ] {
            let spec = TaskSpec::new(task, "navigate").with_attempt(1);
            let _receipt = session.send_dispatch(&spec);
            events
                .send(RobotTaskEvent::TaskStarted {
                    robot_id,
                    task_id: task,
                })
                .unwrap();
            events.send(ending).unwrap();
            assert_eq!(session.reconcile().len(), 2);
            let ack = session
                .take_dispatch_answer(&spec, Ok(AdapterAck::Accepted))
                .unwrap();
            assert!(ack.is_accepted());
            assert_eq!(session.snapshot().current_task, None, "{task} came back");
            events
                .send(RobotTaskEvent::TaskStarted {
                    robot_id,
                    task_id: task,
                })
                .unwrap();
            session.reconcile();
            assert_eq!(session.snapshot().current_task, None, "a late copy");
        }
    }

    /// A task sent again after a failure: a late copy of the earlier attempt's
    /// failure, landing before the new acceptance, does not end the new one.
    #[test]
    fn an_earlier_attempts_failure_in_flight_leaves_the_new_one() {
        let (mut session, events, _states) = session();
        let robot_id = session.robot_id();
        let task = Uuid::new_v4();
        let failed = |attempt| RobotTaskEvent::TaskFailed {
            door: None,
            robot_id,
            task_id: task,
            error: "handshake failed".into(),
            handshake: None,
            attempt,
        };
        assert!(
            session
                .dispatch(&TaskSpec::new(task, "drop").with_attempt(1))
                .unwrap()
        );
        events.send(failed(1)).unwrap();
        session.reconcile();

        let again = TaskSpec::new(task, "drop").with_attempt(2);
        let _receipt = session.send_dispatch(&again);
        events.send(failed(1)).unwrap();
        session.reconcile();
        session
            .take_dispatch_answer(&again, Ok(AdapterAck::Accepted))
            .unwrap();
        assert_eq!(session.snapshot().current_task, Some(task));
    }

    /// Runs a task on the robot and ends it: the fleet's `interrupt` first when
    /// given, then the robot's report that the task failed with `error`.
    fn run_and_end(
        session: &mut RobotSession,
        events: &Sender<RobotTaskEvent>,
        interrupt: Option<fn(Uuid) -> Interrupt>,
        error: &str,
    ) {
        let task_id = Uuid::new_v4();
        assert!(
            session
                .dispatch(&TaskSpec::new(task_id, "navigate"))
                .unwrap()
        );
        if let Some(interrupt) = interrupt {
            assert!(session.interrupt(&interrupt(task_id)).unwrap());
        }
        events
            .send(RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: session.robot_id(),
                task_id,
                error: error.to_owned(),
                handshake: None,
                attempt: 0,
            })
            .unwrap();
        session.reconcile();
        assert_eq!(session.snapshot().current_task, None);
    }

    /// A task the fleet ended for a robot that lost it is forgotten: the robot
    /// reads free again, and a late report naming it does not bring it back.
    #[test]
    fn a_forgotten_task_frees_the_robot_and_stays_forgotten() {
        let (mut session, _events, states) = session();
        let robot = session.robot_id();
        let task = Uuid::new_v4();
        assert!(session.dispatch(&TaskSpec::new(task, "navigate")).unwrap());
        assert_eq!(session.snapshot().current_task, Some(task));

        session.forget_task(task);
        assert_eq!(session.snapshot().current_task, None);

        let mut late = RobotStateUpdated::new(
            robot,
            0.0,
            0.0,
            0.0,
            probe_fleet_interface::RobotRunState::Navigating,
        );
        late.executing_task = Some(task);
        states.send(late).unwrap();
        session.reconcile();
        assert_eq!(session.snapshot().current_task, None);
        assert_eq!(
            session.snapshot().reported_executing,
            Some(task),
            "the raw report is still mirrored"
        );
    }

    /// A state report sent before the task ended can arrive after its ending,
    /// over another stream. It must not bring the ended task back: the robot
    /// has let it go and will never end it again.
    #[test]
    fn a_late_state_does_not_bring_an_ended_task_back() {
        let (mut session, events, states) = session();
        let robot = session.robot_id();
        let task = Uuid::new_v4();
        assert!(session.dispatch(&TaskSpec::new(task, "navigate")).unwrap());
        assert!(
            session
                .interrupt(&Interrupt::CancelTask { task_id: task })
                .unwrap()
        );
        events
            .send(RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: robot,
                task_id: task,
                error: "cancelled".to_owned(),
                handshake: None,
                attempt: 0,
            })
            .unwrap();
        session.reconcile();

        let mut late = RobotStateUpdated::new(
            robot,
            0.0,
            0.0,
            0.0,
            probe_fleet_interface::RobotRunState::Navigating,
        );
        late.executing_task = Some(task);
        states.send(late).unwrap();
        states
            .send(RobotStateUpdated::new(
                robot,
                0.0,
                0.0,
                0.0,
                probe_fleet_interface::RobotRunState::Idle,
            ))
            .unwrap();
        session.reconcile();
        assert_eq!(session.snapshot().current_task, None);

        // The same task given again is the robot's again.
        assert!(session.dispatch(&TaskSpec::new(task, "navigate")).unwrap());
        assert_eq!(session.snapshot().current_task, Some(task));
    }

    /// Taking a cancel is not the fleet causing every ending of that task: a
    /// failure of the robot's own still counts toward the breaker.
    #[test]
    fn taking_a_cancel_does_not_hide_a_real_failure() {
        let (mut session, events, _states) = session();
        for _ in 0..3 {
            run_and_end(
                &mut session,
                &events,
                Some(|task_id| Interrupt::CancelTask { task_id }),
                "blocked",
            );
        }
        assert_eq!(session.consecutive_failures(), 3);
    }

    /// Silence counts from the last report and only for a robot that has
    /// reported: one never heard from is unheard, not lost.
    #[test]
    fn a_robot_quiet_past_the_threshold_reads_silent_until_it_reports() {
        let (mut session, _events, states) = session();
        let threshold = Duration::from_secs(10);
        let robot = session.robot_id();
        let idle = || {
            RobotStateUpdated::new(
                robot,
                0.0,
                0.0,
                0.0,
                probe_fleet_interface::RobotRunState::Idle,
            )
        };

        session.judge_silence(Instant::now() + threshold * 2, threshold);
        assert!(!session.snapshot().silent, "never heard is not silent");

        states.send(idle()).unwrap();
        session.reconcile();
        let heard = Instant::now();
        session.judge_silence(heard + threshold / 2, threshold);
        assert!(!session.snapshot().silent, "within the threshold");
        session.judge_silence(heard + threshold, threshold);
        assert!(session.snapshot().silent, "quiet for the whole threshold");

        states.send(idle()).unwrap();
        session.reconcile();
        assert!(!session.snapshot().silent, "the next report clears it");
        session.judge_silence(Instant::now(), threshold);
        assert!(!session.snapshot().silent);
    }

    /// A robot heard again after a silence settles only once its reports have
    /// kept coming for half the threshold. One report and then quiet starts the
    /// count again, so a link flickering at the threshold never settles it.
    #[test]
    fn a_robot_heard_again_settles_only_on_steady_reports() {
        let (mut session, _events, states) = session();
        let threshold = Duration::from_secs(10);
        let steady = threshold / 2;
        let robot = session.robot_id();
        let report = |session: &mut RobotSession| {
            states
                .send(RobotStateUpdated::new(
                    robot,
                    0.0,
                    0.0,
                    0.0,
                    probe_fleet_interface::RobotRunState::Idle,
                ))
                .unwrap();
            session.reconcile();
        };

        report(&mut session);
        session.judge_silence(Instant::now(), threshold);
        assert!(!session.snapshot().settling, "never silent is not settling");

        session.judge_silence(Instant::now() + threshold, threshold);
        assert!(session.snapshot().silent);
        assert!(!session.snapshot().settling, "silent is not settling");

        report(&mut session);
        let first = Instant::now();
        session.judge_silence(first, threshold);
        assert!(!session.snapshot().silent);
        assert!(session.snapshot().settling, "one report does not settle it");
        assert!(!session.snapshot().is_available());
        assert_eq!(
            session.snapshot().not_ready(),
            Some(crate::snapshot::NotReady::Settling)
        );

        session.judge_silence(first + steady, threshold);
        assert!(!session.snapshot().silent, "a gap below the threshold");
        assert!(
            session.snapshot().settling,
            "settled by one report and a gap of half the threshold"
        );

        report(&mut session);
        let again = Instant::now();
        session.judge_silence(again, threshold);
        assert!(
            session.snapshot().settling,
            "the gap started the count again"
        );
        report(&mut session);
        session.judge_silence(again + steady, threshold);
        assert!(
            !session.snapshot().settling,
            "steady reports for half the threshold settle it"
        );
        assert!(session.snapshot().is_available());
    }

    /// A link put in doubt reads settling at once, though the robot was never
    /// silent, and settles as after a silence: on reports steady for half the
    /// threshold from the first one after the doubt.
    #[test]
    fn a_doubted_link_settles_only_on_steady_reports_after_the_doubt() {
        let (mut session, _events, states) = session();
        let threshold = Duration::from_secs(10);
        let robot = session.robot_id();
        let report = |session: &mut RobotSession| {
            states
                .send(RobotStateUpdated::new(
                    robot,
                    0.0,
                    0.0,
                    0.0,
                    probe_fleet_interface::RobotRunState::Idle,
                ))
                .unwrap();
            session.reconcile();
        };

        report(&mut session);
        session.judge_silence(Instant::now(), threshold);
        session.doubt_link();
        assert!(session.snapshot().settling, "in doubt at once");
        assert_eq!(
            session.link_marks(),
            LinkMarks {
                doubted: 1,
                steady: 0
            }
        );
        session.judge_silence(Instant::now(), threshold);
        assert!(
            session.snapshot().settling,
            "the report from before settles nothing"
        );

        report(&mut session);
        let first = Instant::now();
        session.judge_silence(first, threshold);
        assert!(session.snapshot().settling);
        assert_eq!(session.link_marks().steady, 0);
        report(&mut session);
        session.judge_silence(first + threshold / 2, threshold);
        assert!(!session.snapshot().settling, "steady after the doubt");
        assert_eq!(
            session.link_marks(),
            LinkMarks {
                doubted: 1,
                steady: 1
            },
            "the marks keep it once the flag has cleared"
        );
    }

    /// The link-drop gap of a site that set none.
    const DROP_GAP: Duration = Duration::from_secs(3);

    /// A report after a gap of the link-drop gap or more records a drop from
    /// where and how the robot was last heard to where it is heard again; a
    /// shorter gap records none.
    #[test]
    fn a_report_after_a_gap_records_a_link_drop() {
        let (mut session, _events, states) = session();
        let robot = session.robot_id();
        let at = |x: f64, signal: i32| {
            let mut s = RobotStateUpdated::new(
                robot,
                x,
                0.0,
                0.0,
                probe_fleet_interface::RobotRunState::Idle,
            );
            s.link = Some(probe_fleet_interface::LinkSample {
                signal_dbm: Some(signal),
                ..Default::default()
            });
            s
        };
        states.send(at(1.0, -60)).unwrap();
        session.reconcile();
        states.send(at(2.0, -70)).unwrap();
        session.reconcile();
        assert!(session.take_link_drops().is_empty(), "no gap");

        let past = |gap: Duration| Instant::now().checked_sub(gap + Duration::from_millis(500));
        session.last_heard = past(DROP_GAP);
        states.send(at(6.0, -65)).unwrap();
        session.reconcile();
        let drops = session.take_link_drops();
        assert_eq!(drops.len(), 1);
        let drop = &drops[0];
        assert_eq!(drop.robot_id, robot);
        assert_eq!((drop.from, drop.to), ((2.0, 0.0), (6.0, 0.0)));
        assert!(drop.duration >= DROP_GAP);
        assert_eq!(
            drop.link_before.as_ref().and_then(|l| l.signal_dbm),
            Some(-70),
            "the link as last heard before the gap"
        );
        assert!(session.take_link_drops().is_empty(), "taken once");

        // The site counts a longer gap.
        session.set_link_drop_gap(2 * DROP_GAP);
        for (gap, drops) in [(DROP_GAP, 0), (2 * DROP_GAP, 1)] {
            session.last_heard = past(gap);
            states.send(at(7.0, -65)).unwrap();
            session.reconcile();
            assert_eq!(session.take_link_drops().len(), drops, "{gap:?}");
        }
    }

    /// A gap is marked where the robot last said it stood, not at the origin it
    /// says while it is not localized, and nowhere before it ever said.
    #[test]
    fn a_link_drop_of_a_robot_not_localized_is_marked_where_it_stood() {
        let (mut session, _events, states) = session();
        let robot = session.robot_id();
        let mut hears = |x: f64, localized: bool| {
            session.last_heard = session
                .last_heard
                .and_then(|at| at.checked_sub(DROP_GAP + Duration::from_millis(500)));
            let run = probe_fleet_interface::RobotRunState::Idle;
            let mut state = RobotStateUpdated::new(robot, x, 0.0, 0.0, run);
            state.localized = localized;
            states.send(state).unwrap();
            session.reconcile();
            let drops = session.take_link_drops();
            drops.iter().map(|d| (d.from.0, d.to.0)).collect::<Vec<_>>()
        };
        assert_eq!(hears(0.0, false), []);
        assert_eq!(hears(4.0, true), [], "it never said where it stood");
        assert_eq!(hears(0.0, false), [(4.0, 4.0)]);
        assert_eq!(hears(9.0, true), [(4.0, 9.0)]);
    }

    /// A report is noted for the signal map where the robot is believed to be, on the
    /// map the fleet runs on then: not before there is one, not of a robot that does
    /// not know where it is, or names another map. One that says nothing of its link is
    /// noted with that.
    #[test]
    fn a_report_is_noted_for_the_signal_map_where_the_robot_is_believed() {
        let (mut session, _events, states) = session();
        let robot = session.robot_id();
        let says = |session: &mut RobotSession, localized: bool, map: &str, signal| {
            let run_state = probe_fleet_interface::RobotRunState::Idle;
            let mut state = RobotStateUpdated::new(robot, 5.0, 1.0, 0.0, run_state);
            state.localized = localized;
            state.map_id = Some(map.to_owned());
            state.link = signal;
            states.send(state).unwrap();
            session.reconcile();
            session.take_signal_notes()
        };
        let wifi = || {
            Some(probe_fleet_interface::LinkSample {
                medium: probe_fleet_interface::LinkMedium::Wifi,
                signal_dbm: Some(-71),
                ..Default::default()
            })
        };
        assert_eq!(says(&mut session, true, "floor", wifi()), [], "no map");
        session.set_map(Some("floor".to_owned()));
        let noted = says(&mut session, true, "floor", wifi());
        assert_eq!(noted.len(), 1);
        assert_eq!(
            (noted[0].at, noted[0].medium),
            ((5.0, 1.0), SignalMedium::Wifi)
        );
        assert_eq!(&*noted[0].map, "floor");
        let said = SignalSaid::Heard {
            signal_dbm: Some(-71),
            quality_db: None,
        };
        assert_eq!(noted[0].said, said);
        let mute = says(&mut session, true, "floor", None);
        assert_eq!(mute[0].medium, SignalMedium::Unknown);
        assert_eq!(says(&mut session, false, "floor", wifi()), [], "lost");
        assert_eq!(says(&mut session, true, "upper", wifi()), [], "elsewhere");
        session.set_map(Some("upper".to_owned()));
        assert!(session.take_signal_notes().is_empty(), "no report since");
    }

    /// A drop belongs to the map the robot was last heard on, however the fleet
    /// changed it in the gap, and tells whether the robot was started anew in it.
    #[test]
    fn a_link_drop_names_the_map_it_began_on_and_whether_the_robot_was_off() {
        for (after, rebooted) in [("boot-1", false), ("boot-2", true)] {
            let (mut session, _events, states) = session();
            let robot = session.robot_id();
            let says = |session: &mut RobotSession, boot: &str| {
                let run_state = probe_fleet_interface::RobotRunState::Idle;
                let mut state = RobotStateUpdated::new(robot, 5.0, 1.0, 0.0, run_state);
                state.handover.boot_id = Some(boot.to_owned());
                states.send(state).unwrap();
                session.reconcile();
            };
            session.set_map(Some("floor".to_owned()));
            says(&mut session, "boot-1");
            session.last_heard = Instant::now().checked_sub(2 * DROP_GAP);
            session.set_map(Some("upper".to_owned()));
            says(&mut session, after);
            let drops = session.take_link_drops();
            assert_eq!(drops.len(), 1, "{after}");
            let on = drops[0].map.as_deref();
            assert_eq!(
                (on, drops[0].rebooted),
                (Some("floor"), rebooted),
                "{after}"
            );
        }
    }

    /// A place goes with the map it was believed on. A robot not localized since the fleet
    /// changed its map was last seen on the one before: a drop of its link then marks no spot
    /// of the new one, whether the robot names its map or not.
    #[test]
    fn a_link_drop_of_a_robot_not_placed_on_the_new_map_is_none_of_it() {
        for names in [false, true] {
            let (mut session, _events, states) = session();
            let robot = session.robot_id();
            let hears = |session: &mut RobotSession, on: &str, x: f64, localized: bool| {
                let run_state = probe_fleet_interface::RobotRunState::Idle;
                let mut state = RobotStateUpdated::new(robot, x, 1.0, 0.0, run_state);
                state.localized = localized;
                state.map_id = names.then(|| on.to_owned());
                states.send(state).unwrap();
                session.reconcile();
                let drops = session.take_link_drops();
                let told = |d: &LinkDrop| (d.from.0, d.map.as_deref().map(str::to_owned));
                drops.iter().map(told).collect::<Vec<_>>()
            };
            let quiet = |session: &mut RobotSession| {
                session.last_heard = Instant::now().checked_sub(2 * DROP_GAP);
            };
            let was = |x: f64, map: &str| [(x, Some(map.to_owned()))];

            session.set_map(Some("floor".to_owned()));
            assert_eq!(hears(&mut session, "floor", 5.0, true), []);
            session.set_map(Some("upper".to_owned()));
            assert_eq!(hears(&mut session, "upper", 0.0, false), []);
            quiet(&mut session);
            let drops = hears(&mut session, "upper", 0.0, false);
            assert_eq!(drops, was(5.0, "floor"), "names its map: {names}");
            quiet(&mut session);
            let drops = hears(&mut session, "upper", 7.0, true);
            assert_eq!(drops, was(5.0, "floor"), "names its map: {names}");
        }
    }

    /// A robot whose first place on the map has yet to hold is on it all the same: at its own
    /// word, or where the fleet run before knew it to be.
    #[test]
    fn a_link_drop_of_a_robot_not_believed_yet_is_on_its_map() {
        for (known, from) in [(None, 5.0), (Some((90.0, 0.0)), 90.0)] {
            let (mut session, _events, states) = session();
            session = session.with_first_place_checked();
            session.set_map(Some("floor".to_owned()));
            if known.is_some() {
                let known = Known {
                    place: known,
                    map: Some("floor".to_owned()),
                    ..Known::default()
                };
                session.was_on(known, Duration::from_mins(1));
            }
            hears_it_on(&mut session, &states, Some("floor"));
            assert!(session.snapshot().placing.settling);
            session.last_heard = Instant::now().checked_sub(2 * DROP_GAP);
            hears_it_on(&mut session, &states, Some("floor"));
            let drops = session.take_link_drops();
            let told = drops.iter().map(|d| (d.from.0, d.map.as_deref()));
            assert_eq!(told.collect::<Vec<_>>(), [(from, Some("floor"))]);
        }
    }

    /// An adapter that dropped its sender will never report again; waiting out
    /// the threshold would only keep assigning work to a robot we cannot hear.
    #[test]
    fn a_closed_report_channel_reads_silent_at_once() {
        let (mut session, _events, states) = session();
        let robot = session.robot_id();
        states
            .send(RobotStateUpdated::new(
                robot,
                0.0,
                0.0,
                0.0,
                probe_fleet_interface::RobotRunState::Idle,
            ))
            .unwrap();
        drop(states);
        session.reconcile();
        session.judge_silence(Instant::now(), Duration::from_secs(10));
        assert!(session.snapshot().silent);
    }

    /// Withdrawn orders, charge releases and emergency stops end tasks the robot
    /// did not fail. Counting them would trip the breaker on a healthy robot and
    /// take it off work.
    #[test]
    fn tasks_the_fleet_ended_do_not_count_as_the_robots_failures() {
        let (mut session, events, _states) = session();
        for _ in 0..3 {
            run_and_end(
                &mut session,
                &events,
                Some(|task_id| Interrupt::CancelTask { task_id }),
                "cancelled",
            );
            run_and_end(
                &mut session,
                &events,
                Some(|_| Interrupt::EmergencyStop),
                "emergency_stop",
            );
        }
        assert_eq!(session.consecutive_failures(), 0);
    }

    /// Two reports taken in at once leave only the later one standing. A charge the
    /// earlier one said is still counted as said.
    #[test]
    fn a_charge_said_in_a_report_a_later_one_overtook_is_counted() {
        let (mut session, _events, states) = session();
        let report = |battery| RobotStateUpdated {
            battery,
            ..RobotStateUpdated::new(
                session.robot_id(),
                0.0,
                0.0,
                0.0,
                probe_fleet_interface::RobotRunState::Idle,
            )
        };
        let sent = [report(Some(0.85)), report(None)];
        for state in sent {
            states.send(state).unwrap();
        }
        session.reconcile();
        let snapshot = session.snapshot();
        assert_eq!(snapshot.health.battery, None);
        assert_eq!(snapshot.handover.heard_count, 2);
        assert_eq!(snapshot.handover.charge_said_count, 1);
    }

    /// A site may wait longer for a silent robot than a charge lasts. The last report
    /// read again and again does not say the charge anew.
    #[test]
    fn a_charge_said_long_ago_is_old_before_the_robot_is_silent() {
        let (mut session, _events, states) = session();
        let lasts = Duration::from_millis(crate::fleet_core::SOC_UNKNOWN_AFTER_MS);
        let offline_after = lasts * 2;
        let report = RobotStateUpdated {
            battery: Some(0.85),
            ..RobotStateUpdated::new(
                session.robot_id(),
                0.0,
                0.0,
                0.0,
                probe_fleet_interface::RobotRunState::Idle,
            )
        };
        for _ in 0..2 {
            states.send(report.clone()).unwrap();
            session.reconcile();
            let heard = session.last_heard().unwrap();
            session.judge_silence(heard + lasts / 2, offline_after);
            assert!(!session.snapshot().charge_old, "just said");
            session.judge_silence(heard + lasts, offline_after);
            assert!(session.snapshot().charge_old);
            assert!(!session.snapshot().silent);
        }
    }

    /// A robot that reports completion on the state stream (conduit) never sends
    /// `TaskCompleted`. A task it lists as completed ends there, but a task done
    /// is no work done: a carry whose drive to the pick completes and whose pick
    /// fails, three times over, is three failures in a row. Only a mission
    /// carried to its end clears them, and the fleet's core says when.
    #[test]
    fn a_task_completed_on_the_way_does_not_clear_the_failures() {
        let (mut session, events, states) = session();
        let robot = session.robot_id();
        let completed = |task: Uuid| {
            let mut state = RobotStateUpdated::new(
                robot,
                0.0,
                0.0,
                0.0,
                probe_fleet_interface::RobotRunState::Idle,
            );
            state.completed_tasks = vec![task];
            state
        };
        for _ in 0..3 {
            let drive = Uuid::new_v4();
            assert!(session.dispatch(&TaskSpec::new(drive, "navigate")).unwrap());
            states.send(completed(drive)).unwrap();
            session.reconcile();
            assert_eq!(session.snapshot().current_task, None);
            run_and_end(&mut session, &events, None, "handshake");
        }
        assert_eq!(session.consecutive_failures(), 3);

        session.reset_failures();
        assert_eq!(session.consecutive_failures(), 0);
    }

    /// A failure laid to its place is off the count, once, and leaves the others on it.
    #[test]
    fn a_failure_forgiven_no_longer_counts() {
        let (mut session, events, _states) = session();
        for _ in 0..3 {
            run_and_end(&mut session, &events, None, "path_failed");
        }
        let second = session.counted_failures[1];
        session.forgive_failure(second);
        session.forgive_failure(second);
        session.forgive_failure(Uuid::new_v4());
        assert_eq!(session.consecutive_failures(), 2);
        session.reset_failures();
        run_and_end(&mut session, &events, None, "path_failed");
        session.forgive_failure(second);
        assert_eq!(session.consecutive_failures(), 1, "one of before is gone");
    }

    /// A task listed as completed that was never sent to this robot says
    /// nothing of how its work went here.
    #[test]
    fn a_completion_of_a_task_never_sent_clears_nothing() {
        let (mut session, events, states) = session();
        let robot = session.robot_id();
        run_and_end(&mut session, &events, None, "path_dropped");
        let mut state = RobotStateUpdated::new(
            robot,
            0.0,
            0.0,
            0.0,
            probe_fleet_interface::RobotRunState::Idle,
        );
        state.completed_tasks = vec![Uuid::new_v4()];
        states.send(state).unwrap();
        session.reconcile();
        assert_eq!(session.consecutive_failures(), 1);
    }

    #[test]
    fn a_task_the_robot_gave_up_on_counts() {
        let (mut session, events, _states) = session();
        run_and_end(&mut session, &events, None, "blocked");
        // A cancel the robot never took ends nothing of the fleet's.
        run_and_end(&mut session, &events, None, "cancelled");
        assert_eq!(session.consecutive_failures(), 2);
    }

    /// A robot that says its own emergency stop ended a task is not failing,
    /// whatever its state reads by the time the ending is heard: a stop pressed
    /// and released while its link was down arrives with the robot already
    /// clear again.
    #[test]
    fn an_ending_the_robot_names_as_its_emergency_stop_does_not_count() {
        let (mut session, events, _states) = session();
        for _ in 0..5 {
            run_and_end(&mut session, &events, None, "emergency_stop");
        }
        assert_eq!(session.consecutive_failures(), 0);
    }

    /// Nor does work a robot let go because a person took it over.
    #[test]
    fn work_let_go_for_a_person_does_not_count() {
        let (mut session, events, _states) = session();
        for _ in 0..5 {
            run_and_end(&mut session, &events, None, "taken_over");
        }
        assert_eq!(session.consecutive_failures(), 0);
    }

    /// A robot that charges no fuller than its own limit ends every charge itself, which
    /// is not failing: it must not be shut out of work for it.
    #[test]
    fn a_charge_the_robot_ends_itself_does_not_count() {
        let (mut session, events, _states) = session();
        for _ in 0..5 {
            run_and_end(&mut session, &events, None, "charge_ended");
        }
        assert_eq!(session.consecutive_failures(), 0);
    }

    /// A task that ends while the robot reports an emergency stop was ended by
    /// whoever pressed it, not by the robot failing: however many times a
    /// person stops it, the robot is not shut out of work. Once the stop is
    /// released, an ending counts again.
    #[test]
    fn an_ending_under_the_robots_own_emergency_stop_does_not_count() {
        let (mut session, events, states) = session();
        let robot = session.robot_id();
        let with_fault = |fault| {
            let mut state = RobotStateUpdated::new(
                robot,
                0.0,
                0.0,
                0.0,
                probe_fleet_interface::RobotRunState::Idle,
            );
            state.fault = fault;
            state.estop_release = (fault == probe_fleet_interface::RobotFaultState::EmergencyStop)
                .then_some(probe_fleet_interface::EmergencyStopRelease::Manual);
            state
        };
        states
            .send(with_fault(
                probe_fleet_interface::RobotFaultState::EmergencyStop,
            ))
            .unwrap();
        session.reconcile();
        for _ in 0..5 {
            run_and_end(&mut session, &events, None, "path_dropped");
        }
        assert_eq!(session.consecutive_failures(), 0);

        states
            .send(with_fault(probe_fleet_interface::RobotFaultState::None))
            .unwrap();
        session.reconcile();
        run_and_end(&mut session, &events, None, "path_dropped");
        assert_eq!(session.consecutive_failures(), 1);
    }
}
