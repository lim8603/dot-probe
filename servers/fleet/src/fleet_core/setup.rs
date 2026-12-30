//! Building the fleet core, its settings and plain accessors.

use super::{
    AlarmManager, BTreeMap, BTreeSet, ClockTolerance, DEFAULT_CLAIM_WINDOW_MS,
    DEFAULT_DRIVE_STALL_DANGER_AFTER_MS, DEFAULT_DRIVE_STALL_TIMEOUT_MS, DEFAULT_LOW_SOC,
    DEFAULT_MAX_LIVE_ORDERS, DEFAULT_OFF_GRAPH_SIZE_FACTOR, DEFAULT_OFF_GRAPH_TOLERANCE_M,
    DEFAULT_PARK_LIMIT_M, DEFAULT_SW_UPDATE_TIMEOUT_MS, DEFAULT_TARGET_SOC, DEFAULT_TICK_DT_MS,
    DeterminismLevel, EventLog, FleetCore, GradeTimes, HandoverTracker, HashMap, HashSet,
    HostInterfacePort, LinkNotes, Mission, MissionBook, OrderManager, PayloadFacts, PlannerPort,
    Retirement, SchedulerPort, SimClock, SitePolicy, TemplateRegistry, TrafficPort,
    UnstartedOnStop, Uuid, WORK_FROM_CHARGE_SOC, congestion,
};

impl FleetCore {
    /// Build a decision core from its three orchestration plugins.
    #[must_use]
    #[allow(clippy::too_many_lines)] // RATIONALE: one linear initializer, a line per field
    pub fn new(
        scheduler: Box<dyn SchedulerPort>,
        planner: Box<dyn PlannerPort>,
        traffic: Box<dyn TrafficPort>,
    ) -> Self {
        Self {
            scheduler,
            planner,
            traffic,
            missions: MissionBook::default(),
            #[cfg(test)]
            ledger_witness: Some(HashMap::new()),
            event_log: EventLog::new(),
            chargers: Vec::new(),
            charger_stands: Vec::new(),
            reserved_world: None,
            unclaimed: None,
            reclaim_held: HashSet::new(),
            reclaim_failed: HashSet::new(),
            claim_window_ms: DEFAULT_CLAIM_WINDOW_MS,
            lost_work_window_ms: DEFAULT_CLAIM_WINDOW_MS,
            off_graph: HashSet::new(),
            stranded: HashSet::new(),
            not_localized_since: HashMap::new(),
            off_graph_default_m: DEFAULT_OFF_GRAPH_TOLERANCE_M,
            off_graph_factor: DEFAULT_OFF_GRAPH_SIZE_FACTOR,
            park_moves: HashMap::new(),
            rejoining: HashSet::new(),
            rejoin_moves: HashMap::new(),
            rejoin_refused: HashSet::new(),
            automatic_since: HashMap::new(),
            released_at: HashMap::new(),
            wait_moves: HashMap::new(),
            wait_retry: HashMap::new(),
            may_step_aside: HashSet::new(),
            park_limit_m: DEFAULT_PARK_LIMIT_M,
            drive_times: GradeTimes::default(),
            busy: congestion::BusyReader::default(),
            stopping: false,
            waits_since_ms: (None, None),
            awaiting_handover: false,
            unstarted_on_stop: UnstartedOnStop::Cancel,
            charge_assignments: HashMap::new(),
            charge_rates: HashMap::new(),
            drain_rates: HashMap::new(),
            stand_drains: HashMap::new(),
            drive_drains: HashMap::new(),
            trip_tops: HashMap::new(),
            drain_from: HashMap::new(),
            trip_left: HashMap::new(),
            handed: BTreeMap::new(),
            handover_checked: HashMap::new(),
            soc_said_at: HashMap::new(),
            charge_waiting_since: HashMap::new(),
            back_out_held_since: HashMap::new(),
            soc_jumps: HashMap::new(),
            stopped_charges: BTreeMap::new(),
            failed_charges: BTreeMap::new(),
            low_soc: DEFAULT_LOW_SOC,
            target_soc: DEFAULT_TARGET_SOC,
            release_for_work_soc: WORK_FROM_CHARGE_SOC,
            release_for_urgent: None,
            release_for_urgent_soc: WORK_FROM_CHARGE_SOC,
            clock: SimClock::new(DeterminismLevel::FullyDeterministic, DEFAULT_TICK_DT_MS),
            world: None,
            overrides: crate::overrides::Overrides::default(),
            overrides_generation: 0,
            routes: HashMap::new(),
            route_heads: HashMap::new(),
            route_known: HashMap::new(),
            paused: HashSet::new(),
            released: BTreeSet::new(),
            hold_mismatch_since: HashMap::new(),
            last_grant: HashMap::new(),
            turn_wait_since: HashMap::new(),
            turn_wait_next: 0,
            releases: HashMap::new(),
            unheard: HashSet::new(),
            unplaced: HashSet::new(),
            place_doubts: HashMap::new(),
            place_doubts_untold: HashSet::new(),
            kept_stopped: super::estops::KeptStopped::default(),
            pose_requests: HashMap::new(),
            said_on: HashMap::new(),
            unheard_ways: HashMap::new(),
            unheard_since_restart: HashMap::new(),
            taken_off: HashMap::new(),
            places_kept: HashMap::new(),
            places_unsure: HashSet::new(),
            places_on: HashMap::new(),
            places_said: HashMap::new(),
            places_now: HashMap::new(),
            new_place_after: crate::place_check::NEW_PLACE_AFTER,
            driving_on: HashSet::new(),
            own_moves_restored: HashMap::new(),
            read_back: HashMap::new(),
            unanswered: HashMap::new(),
            unanswered_doubted: HashSet::new(),
            unanswered_marks: HashMap::new(),
            robot_places: HashMap::new(),
            spots: HashMap::new(),
            shadow_held: HashMap::new(),
            shadow_paused: BTreeMap::new(),
            shadow_head_on: BTreeSet::new(),
            task_robot: HashMap::new(),
            mission_robot: HashMap::new(),
            finish_midway: HashSet::new(),
            kept_for_robot: HashSet::new(),
            mission_successes: Vec::new(),
            given_again: BTreeMap::new(),
            kept_off: BTreeMap::new(),
            all_but: BTreeMap::new(),
            robot_absent_since: HashMap::new(),
            failures_forgiven: Vec::new(),
            held: BTreeMap::new(),
            redirects: BTreeMap::new(),
            settled_unreadable: HashSet::new(),
            unreadable: Vec::new(),
            failure_causes: HashMap::new(),
            handshake_failures: HashMap::new(),
            broke_off: Vec::new(),
            scans_heard: HashMap::new(),
            task_doors: HashMap::new(),
            door_detours: HashMap::new(),
            reroutes: HashMap::new(),
            ways_tried: HashMap::new(),
            ways_to_try: HashMap::new(),
            reroute_cancels: HashMap::new(),
            yield_cancels: HashMap::new(),
            giving_way: HashMap::new(),
            no_way_round: HashSet::new(),
            stopped_since: HashMap::new(),
            stuck_behind_stopped: HashMap::new(),
            rings_with_no_way_aside: BTreeSet::new(),
            take_backs: HashMap::new(),
            stood_in_the_way: HashMap::new(),
            named_missions: HashSet::new(),
            route_costs: HashMap::new(),
            calling_back: HashMap::new(),
            switched_off_cancels: HashSet::new(),
            restored_cancels: HashMap::new(),
            passing_switched_off: HashSet::new(),
            restored_own_routes: HashMap::new(),
            route_asks: HashMap::new(),
            changed_at: HashMap::new(),
            node_wait_since: HashMap::new(),
            yields_undelivered: HashMap::new(),
            speed_caps: HashMap::new(),
            cap_unheeded: HashMap::new(),
            doors_left_seen: std::collections::VecDeque::new(),
            refusals_seen: std::collections::VecDeque::new(),
            resets_seen: std::collections::VecDeque::new(),
            failed_unstarted: HashSet::new(),
            endings: HashMap::new(),
            withdrawn: BTreeMap::new(),
            site: SitePolicy::default(),
            stop_waits_on_held: false,
            sw_updates: BTreeMap::new(),
            sw_update_timeout_ms: DEFAULT_SW_UPDATE_TIMEOUT_MS,
            drive_watch: HashMap::new(),
            sent_off: HashMap::new(),
            traffic_waits: HashMap::new(),
            node_waits: HashMap::new(),
            first_legs: HashMap::new(),
            set_off_asks: HashMap::new(),
            set_off_grants: HashMap::new(),
            node_waits_before: HashMap::new(),
            traffic_rings: HashMap::new(),
            field_waits: HashMap::new(),
            unpushed: HashSet::new(),
            in_the_way_now: BTreeMap::new(),
            field_stopped_since: HashMap::new(),
            gave_way_to_field: HashSet::new(),
            field_held_unmovable: HashMap::new(),
            drive_stall_timeout_ms: DEFAULT_DRIVE_STALL_TIMEOUT_MS,
            drive_stall_danger_after_ms: DEFAULT_DRIVE_STALL_DANGER_AFTER_MS,
            comms_danger_after_ms: u64::try_from(
                crate::comms_config::DEFAULT_DANGER_AFTER.as_millis(),
            )
            .unwrap_or(u64::MAX),
            link_notes: LinkNotes::default(),
            signals: HashMap::new(),
            silent_since: HashMap::new(),
            unroutable: HashSet::new(),
            behind_idle: HashMap::new(),
            unworkable: HashSet::new(),
            unworkable_chargers: BTreeSet::new(),
            refusals: BTreeMap::new(),
            blocked_work: BTreeMap::new(),
            may_be_held_since: BTreeMap::new(),
            offered_refused: HashMap::new(),
            refusing: BTreeSet::new(),
            unequipped: HashSet::new(),
            unannounced_pio: HashSet::new(),
            lost_work: HashMap::new(),
            unsaid_drives: HashMap::new(),
            lost_moves: HashMap::new(),
            routeless_moves: HashMap::new(),
            handovers: HandoverTracker::default(),
            robot_boot: HashMap::new(),
            laden: HashSet::new(),
            loads_read: HashMap::new(),
            decks: HashMap::new(),
            of_one_slot: HashSet::new(),
            slots_read: HashMap::new(),
            read_beside_slots: HashSet::new(),
            slots_left: HashMap::new(),
            learned_since: HashMap::new(),
            last_read_loaded: HashSet::new(),
            never_picked_up: HashSet::new(),
            payload_marks: Vec::new(),
            priority_raises: Vec::new(),
            put_aways: Vec::new(),
            awaited_answers: HashMap::new(),
            held_for_ledger: HashMap::new(),
            confirmed_empty: HashSet::new(),
            aboard_ids: HashMap::new(),
            served: None,
            readiness: HashMap::new(),
            clock_tolerance: ClockTolerance::default(),
            clock_frames: HashMap::new(),
            clock_error_since: HashMap::new(),
            unannounced_since: HashMap::new(),
            task_boot: HashMap::new(),
            forgotten: Vec::new(),
            orders: OrderManager::new(),
            templates: TemplateRegistry::new(),
            payload_facts: PayloadFacts::default(),
            max_live_orders: DEFAULT_MAX_LIVE_ORDERS,
            host: None,
            restored_intake: Vec::new(),
            restored_unplaced_since: None,
            received_before_restart: Vec::new(),
            waiting_withdrawals: Vec::new(),
            to_wait: BTreeSet::new(),
            to_turn: BTreeSet::new(),
            turns_unwritten: HashMap::new(),
            winding_up: BTreeMap::new(),
            retirement: Retirement::ByCount,
            recent: std::collections::VecDeque::new(),
            wall_clock: system_wall_ms,
            ended_tasks: (std::collections::VecDeque::new(), HashSet::new()),
            ended_stops: HashMap::new(),
            uncommanded: HashMap::new(),
            alarms: AlarmManager::new(),
            tick_times: None,
        }
    }

    /// Replace the wall clock (tests pin it).
    /// The fleet's wall clock now, Unix ms.
    #[must_use]
    pub fn wall_ms(&self) -> u64 {
        (self.wall_clock)()
    }

    pub fn set_wall_clock(&mut self, clock: fn() -> u64) {
        self.wall_clock = clock;
    }

    /// Size the live-order intake guard (ADR-034 `QueueOverflow`) to the site —
    /// a large fleet needs more standing orders than the default guard admits.
    /// Zero is rejected at the serve edge, not here.
    pub fn set_max_live_orders(&mut self, limit: usize) {
        self.max_live_orders = limit;
    }

    /// The live-order intake guard in force.
    #[must_use]
    pub fn max_live_orders(&self) -> usize {
        self.max_live_orders
    }

    /// Wire the upstream system this fleet takes orders from. See ADR-006.
    #[must_use]
    pub fn with_host(mut self, host: Box<dyn HostInterfacePort>) -> Self {
        self.set_host(host);
        self
    }

    /// Wire (or replace) the upstream system in place.
    pub fn set_host(&mut self, host: Box<dyn HostInterfacePort>) {
        self.host = Some(host);
    }

    /// How far a robot may stand from the route network: `factor` times its
    /// model's longer side, or `default_m` when the model has no size.
    pub fn set_off_graph_tolerance(&mut self, default_m: f64, factor: f64) {
        self.off_graph_default_m = default_m;
        self.off_graph_factor = factor;
    }

    /// How far (route length on the current world) an idle robot may be moved
    /// before a reserved swap. A robot farther from the new network is left where
    /// it is and meets the off-graph check after the swap.
    pub fn set_park_limit_m(&mut self, limit_m: f64) {
        self.park_limit_m = limit_m;
    }

    /// The off-graph default (m) and factor, and the park limit (m).
    #[cfg(test)]
    pub(crate) fn network_limits(&self) -> (f64, f64, f64) {
        (
            self.off_graph_default_m,
            self.off_graph_factor,
            self.park_limit_m,
        )
    }

    /// How a robot of each drive grade spends time on a route: what dispatches
    /// are routed by and how soon a robot is estimated to reach its work. Holds
    /// for the world in force and every world put in after. See ADR-109.
    pub fn set_drive_times(&mut self, times: GradeTimes) {
        self.drive_times = times;
        if let Some(world) = self.world.as_mut() {
            world.costing.times = times;
        }
        if let Some(reserved) = self.reserved_world.as_mut() {
            reserved.world.costing.times = times;
        }
        self.route_costs.clear();
    }

    /// See [`set_drive_times`](Self::set_drive_times).
    #[must_use]
    pub fn drive_times(&self) -> GradeTimes {
        self.drive_times
    }

    /// The claim window a run starts with, both for the waits after a restart (see
    /// [`set_restart_claim_window_ms`](Self::set_restart_claim_window_ms)) and for a
    /// robot heard that reports being on none of its work or move, which is given this
    /// long (sim time) before that is ended or sent again.
    pub fn set_claim_window_ms(&mut self, window_ms: u64) {
        self.claim_window_ms = window_ms;
        self.lost_work_window_ms = window_ms;
    }

    /// The claim window of the waits a restart leaves: how long (sim time) a restored
    /// mission waits for its robot to reclaim it before it fails, and a way or the
    /// fleet's own moves are kept unremarked for a robot not heard since. A wait already
    /// running goes by the window as it is when looked at. A robot heard speaks for
    /// itself, so how long it is given does not change with this.
    pub(crate) fn set_restart_claim_window_ms(&mut self, window_ms: u64) {
        self.claim_window_ms = window_ms;
    }

    /// The restart window and the one a heard robot is given, ms.
    #[cfg(test)]
    pub(crate) fn claim_windows_ms(&self) -> (u64, u64) {
        (self.claim_window_ms, self.lost_work_window_ms)
    }

    /// How far a robot's clock may stand from the fleet's; the next tick
    /// judges by it.
    pub fn set_clock_tolerance(&mut self, tolerance: ClockTolerance) {
        self.clock_tolerance = tolerance;
    }

    /// Install the job templates a `JobTemplate` order expands into.
    /// Delivered at `InitFleet` and by `SyncFleet`; a whole-snapshot swap, the
    /// same discipline the roster follows. Returns whether the set changed.
    pub fn set_templates(&mut self, templates: TemplateRegistry) -> bool {
        let changed = self.templates != templates;
        self.templates = templates;
        changed
    }

    /// Install the declared payload types and what each robot carries in place.
    /// A transport order's exposure deadline is stamped at intake from the
    /// limit its declared type carries.
    /// Returns whether they changed.
    pub fn set_payload_facts(&mut self, facts: PayloadFacts) -> bool {
        let changed = self.payload_facts != facts;
        self.payload_facts = facts;
        changed
    }

    /// The payload facts in force.
    #[cfg(test)]
    pub(crate) const fn payload_facts(&self) -> &PayloadFacts {
        &self.payload_facts
    }

    /// Replace the planner plugin. It keeps its own graph, so a new world needs a
    /// planner built on that world's graph.
    ///
    /// The routes planned on the old one are let go, each as when its task ends
    /// ([`Self::clear_route`]): a robot that may be driving one with no word of it, as one
    /// that has not answered its dispatch, keeps that way from the others.
    pub fn set_planner(&mut self, planner: Box<dyn PlannerPort>) {
        self.planner = planner;
        let routed: Vec<Uuid> = self.routes.keys().copied().collect();
        for robot in routed {
            self.clear_route(robot);
        }
        self.route_heads.clear();
        self.route_known.clear();
    }

    /// The planned node chain for a robot's in-flight routed task, for the fanout.
    #[must_use]
    pub fn route_of(&self, robot_id: Uuid) -> Option<&[String]> {
        self.routes.get(&robot_id).map(Vec::as_slice)
    }

    /// Active missions.
    #[must_use]
    pub fn missions(&self) -> &[Mission] {
        &self.missions
    }

    /// The robot a task is pinned to **while it is in flight**.
    ///
    /// `None` once the task completes — the pin is removed with it, so
    /// after-the-fact attribution has to come from the task events of the
    /// same tick (event enrichment).
    #[must_use]
    pub fn robot_of_task(&self, task: Uuid) -> Option<Uuid> {
        self.task_robot.get(&task).copied()
    }

    /// Whether `task` is work `robot` drives for the fleet: a task of a
    /// mission in flight on it, or a move of the fleet's own sent to it (to a
    /// wait node, a park node, back onto the network, or to a charger and on
    /// it). A move is no task the fleet pins: asked of one by
    /// [`Self::robot_of_task`] alone, the robot that took it would be told it
    /// is not its own, and the route taken for it let go while the robot
    /// drives it.
    #[must_use]
    pub fn drives_task(&self, task: Uuid, robot: Uuid) -> bool {
        self.task_robot.get(&task) == Some(&robot)
            || [&self.park_moves, &self.wait_moves, &self.rejoin_moves]
                .into_iter()
                .any(|moves| moves.get(&robot).is_some_and(|m| m.task == task))
            || self
                .charge_assignments
                .get(&robot)
                .is_some_and(|a| a.nav_task == task || a.charge_task == task)
    }

    /// How long (sim ms) a robot holding a move may make no progress before
    /// [`DRIVE_STALLED_CODE`] stands.
    pub fn set_drive_stall_timeout_ms(&mut self, timeout_ms: u64) {
        self.drive_stall_timeout_ms = timeout_ms;
    }

    /// Takes both drive-stall limits as `config` holds them now.
    pub fn judge_drive_stalls_by(&mut self, config: &crate::drive_stall_config::DriveStallConfig) {
        self.set_drive_stall_timeout_ms(config.timeout_ms());
        self.set_drive_stall_danger_after_ms(config.danger_after_ms());
    }

    /// How long (sim ms) a robot may stay blocked before its
    /// [`DRIVE_STALLED_CODE`] rises to `Danger`.
    pub fn set_drive_stall_danger_after_ms(&mut self, danger_after_ms: u64) {
        self.drive_stall_danger_after_ms = danger_after_ms;
    }

    /// How long (sim ms) a robot may stay silent holding work before its
    /// [`COMMS_LOST_CODE`] alarm turns Danger.
    pub fn set_comms_danger_after_ms(&mut self, after_ms: u64) {
        self.comms_danger_after_ms = after_ms;
    }

    /// From where on a robot's signal is weak, and how long before [`LINK_WEAK_CODE`]
    /// stands for it.
    pub const fn set_link_notes(&mut self, notes: LinkNotes) {
        self.link_notes = notes;
    }

    /// The site's payload-hold options: the lowest evidence accepted that a
    /// held payload is still aboard (ADR-035; at L3 a cleared cause resumes the
    /// work by itself), whether the upstream hears of a hold, and whether a
    /// graceful stop waits for held missions.
    pub fn set_site_policy(&mut self, policy: SitePolicy) {
        self.site = policy;
    }
}

/// The system clock in Unix ms; 0 for a clock set before the epoch.
fn system_wall_ms() -> u64 {
    u64::try_from(crate::clock::wall_ms()).unwrap_or(0)
}

/// The live-order guard for `robots` when the site sets none: twice the fleet, and
/// never below [`DEFAULT_MAX_LIVE_ORDERS`]. See ADR-043.
#[must_use]
pub const fn default_max_live_orders(robots: usize) -> usize {
    let scaled = robots.saturating_mul(2);
    if scaled > DEFAULT_MAX_LIVE_ORDERS {
        scaled
    } else {
        DEFAULT_MAX_LIVE_ORDERS
    }
}
