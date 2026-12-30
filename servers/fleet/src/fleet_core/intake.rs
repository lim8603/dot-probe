//! Order intake: taking orders from the host and the console, judging them, and
//! rejecting or expiring them.

use super::{
    BTreeMap, CancelKind, Dock, EndReason, Ending, FleetAlarmText, FleetCore, HeldOutcome,
    HostOrder, HostOrderState, HostWithdrawal, Interrupt, InterruptIntent, LadenCancel, Located,
    Mission, MissionId, Order, OrderId, OrderIntent, OrderRecord, OrderSource, OrderSpec,
    OrderStatusReport, OrderStep, PortMap, ProbeEvent, ProcessOutcome, RejectionReason, RobotInput,
    StepKind, TemplateError, UNREADABLE_ORDERS_CODE, Uuid, WorldContext, alarm_params, capability,
    order_alarm, plan_missions,
};
use std::cmp::Reverse;

/// What an order asks of the one robot that runs it.
pub(super) struct Asks<'a> {
    capabilities: Vec<&'static str>,
    /// The docks it drives into.
    docks: Vec<Dock>,
    /// The payload type it names.
    payload: Option<&'a str>,
    /// Whether it takes a payload on: one that only puts down has it aboard.
    takes_in: bool,
}

impl FleetCore {
    /// Accept and start a mission.
    ///
    /// # Errors
    /// Returns the domain error if the mission cannot transition to `Running`.
    pub fn submit_mission(&mut self, mut mission: Mission) -> Result<(), crate::FleetDomainError> {
        mission.start()?;
        let event = ProbeEvent::MissionStarted {
            envelope: self.envelope(),
            mission_id: mission.id().to_string(),
        };
        self.append(event);
        self.missions.push(mission);
        Ok(())
    }

    /// Accept an upstream order: record it, convert it to missions, start them.
    ///
    /// Emits `OrderReceived` at the instant the fleet takes ownership — that
    /// timestamp is the fleet's own clock reading and every later duration is
    /// measured from it, so it is recorded before any conversion work.
    ///
    /// # Errors
    /// Propagates the domain error if conversion or mission start fails.
    pub fn submit_order(
        &mut self,
        order: Order,
        external_id: impl Into<String>,
    ) -> Result<Vec<MissionId>, crate::FleetDomainError> {
        let order_id = order.id();
        let event = ProbeEvent::OrderReceived {
            envelope: self.envelope(),
            order_id: order_id.to_string(),
            source: order.source().as_wire().to_owned(),
        };
        self.append(event);

        let ports = self
            .world
            .as_ref()
            .map_or_else(PortMap::default, |w| w.ports().clone());
        let missions = plan_missions(&order, &ports)?;
        // Stamp the exposure deadline from the declared payload type's limit
        // before the order moves into the manager. The arrival clock the deadline
        // is measured from is this fleet's own reading — the same instant
        // `OrderReceived` was appended above.
        let deadline_ms = self.order_deadline(&order);
        self.orders.accept(order, external_id, deadline_ms);
        self.orders.anchor_clocks(order_id, self.clock_reading());

        let mut mission_ids = Vec::with_capacity(missions.len());
        for mission in missions {
            mission_ids.push(mission.id());
            self.submit_mission(mission)?;
        }
        self.orders.link(order_id, mission_ids.clone())?;
        Ok(mission_ids)
    }

    /// The absolute sim-time by which `order` must finish, or `None` when its
    /// payload type is not declared or declares no exposure limit.
    ///
    /// An order that names no payload type, itself or by its job template, has
    /// nothing to over-expose, so it is never given a deadline. Measured from
    /// **now** — the fleet's clock at intake, the authority for every derived
    /// duration.
    fn order_deadline(&self, order: &Order) -> Option<u64> {
        let payload_type = order.spec().payload_type()?;
        let secs = self.payload_facts.max_exposure_secs(payload_type)?;
        Some(
            self.clock
                .sim_time_ms()
                .saturating_add(secs.saturating_mul(1_000)),
        )
    }

    /// Orders the fleet is carrying, and finished ones not yet retired.
    #[must_use]
    pub fn orders(&self) -> &[OrderRecord] {
        self.orders.records()
    }

    /// Orders already retired, newest last, for the console's order lane: a
    /// finished order does not vanish from it the moment the ledger holds it.
    pub fn recent_orders(&self) -> impl Iterator<Item = &OrderRecord> {
        self.recent.iter()
    }

    /// Boundary kind to domain kind — the port must not depend on this crate.
    pub(super) fn host_step_kind(kind: probe_host_interface::HostStepKind) -> StepKind {
        use probe_host_interface::HostStepKind;
        match kind {
            HostStepKind::Pick => StepKind::Pick,
            HostStepKind::Drop => StepKind::Drop,
            HostStepKind::WorkInstruction => StepKind::WorkInstruction,
            HostStepKind::Move => StepKind::Move,
        }
    }

    /// Boundary step to domain step.
    fn host_step(step: probe_host_interface::HostOrderStep) -> OrderStep {
        OrderStep::new(Self::host_step_kind(step.kind), step.target)
    }

    /// The order aggregate under the id the intake already wrote to the ledger
    /// (ADR-077), or a fresh one when the order came in without it.
    pub(super) fn new_order(source: OrderSource, spec: OrderSpec, minted: Option<Uuid>) -> Order {
        let order = Order::new(source, spec);
        match minted {
            Some(id) => order.with_id(OrderId::from_uuid(id)),
            None => order,
        }
    }

    /// The order aggregate for `host_order`'s intent alone (no steps, no pin).
    pub(super) fn order_from_host(source: OrderSource, host_order: &HostOrder) -> Order {
        let spec = OrderSpec::from_intent(host_order.intent.clone())
            .with_priority(host_order.priority)
            .with_extra_json(host_order.extra_json.clone())
            .with_payload_id(host_order.payload_id.clone())
            .with_template_payload_type(host_order.template_payload_type.clone());
        Self::new_order(source, spec, host_order.order_id)
    }

    /// Close an order the fleet took in but could not stand up as `Failed`, so
    /// it is recorded and reported rather than left silent (ADR-077).
    pub(super) fn fail_intake(
        &mut self,
        order: Order,
        external_id: &str,
        detail: String,
    ) -> ProcessOutcome {
        tracing::warn!("order {external_id} failed at intake: {detail}");
        let order_id = order.id();
        if !self
            .orders
            .records()
            .iter()
            .any(|r| r.order().id() == order_id)
        {
            self.orders.accept(order, external_id, None);
        }
        if let Err(e) = self.orders.fail_unstarted(order_id) {
            tracing::warn!("order {external_id} could not be closed as failed: {e}");
        }
        let event = ProbeEvent::OrderFailed {
            envelope: self.envelope(),
            order_id: order_id.to_string(),
            error: detail.clone(),
            end_reason: None,
        };
        self.append(event);
        ProcessOutcome::Failed { order_id, detail }
    }

    /// Capabilities **one** robot must have for this sequence to be runnable.
    ///
    /// Read from the same place the planner reads it
    /// ([`StepKind::action_capability`]), so admission cannot come to a
    /// different conclusion than allocation.
    ///
    /// Navigation is always in: the first step always plans a drive (nothing is
    /// standing at its target yet). An order that names no steps therefore needs
    /// navigation alone.
    pub(super) fn required_capabilities(
        steps: &[probe_host_interface::HostOrderStep],
    ) -> Vec<&'static str> {
        let mut needed = vec![capability::NAVIGATION];
        for step in steps {
            if let Some(cap) = Self::host_step_kind(step.kind).action_capability()
                && !needed.contains(&cap)
            {
                needed.push(cap);
            }
        }
        needed
    }

    /// Drain the upstream system's pending orders and take them in — or refuse
    /// them, saying why (ADR-034).
    ///
    /// A failing upstream is logged and retried next tick: the tick must not
    /// stop because the system above us did.
    pub(super) fn intake_orders(&mut self, inputs: &[RobotInput]) {
        // Before the handover an order would be judged on a world and roster
        // that are not there yet; it stays queued until they are.
        if self.awaiting_handover {
            return;
        }
        // Accepted before a restart, so taken in before anything newer, and only
        // once the fleet can judge it: `FleetNotReady`, or `PositionUnknown` of
        // robots yet to report, would be the restart's timing, not the order's
        // fault. A console order has no upstream to report to, the same as when
        // it was entered.
        let restored = if self.ready_to_judge(inputs) && self.may_judge_restored(inputs) {
            std::mem::take(&mut self.restored_intake)
        } else {
            Vec::new()
        };
        for (source, host_order) in restored {
            let external_id = host_order.external_id.clone();
            let outcome = self.process_order_on_admission_world(source, host_order, inputs);
            if source != OrderSource::Console {
                self.report_outcome(&external_id, &outcome);
            }
        }
        if !self.received_before_restart.is_empty() {
            self.put_in_order_received();
        }
        let dt_ms = self.clock.tick_interval_ms();
        let (polled, source) = {
            let Some(host) = self.host.as_mut() else {
                return;
            };
            host.advance(dt_ms);
            // The source is the one the adapter declared, not one read per message.
            // Trusting each message would let a simulator call itself the MES, and the
            // ledger's source would become a self-report rather than evidence.
            let source = OrderSource::from(host.system());
            match host.poll_orders() {
                Ok(orders) => (orders, source),
                Err(e) => {
                    tracing::warn!("order poll failed: {e}");
                    return;
                }
            }
        };
        for host_order in polled {
            // The intake hands a ledger order on again when a resend finds it
            // unfinished, as its first hand-on may have been lost. One already
            // here is the same order, not a new one under a taken id: it is left
            // as it is, and nothing is reported for it.
            if host_order
                .order_id
                .is_some_and(|id| self.holds_order_id(id))
            {
                continue;
            }
            // Report the fate back to the upstream that polled us — the seam the
            // console path does **not** cross (see [`process_order`](Self::process_order)).
            // Keep the id: `process_order` consumes the order.
            let external_id = host_order.external_id.clone();
            let outcome = self.process_order_on_admission_world(source, host_order, inputs);
            self.report_outcome(&external_id, &outcome);
        }
    }

    /// Judge one inbound order and, if admitted, stand it up — the shared body
    /// behind both the host-drain loop ([`intake_orders`](Self::intake_orders))
    /// and the console command ([`submit_console_order`](Self::submit_console_order)),
    /// so an order typed at the console and one polled from order-sim are
    /// admitted by the very same rules and written to the ledger in one place.
    ///
    /// Records and the events the live view reads happen here for both callers;
    /// the upstream **status report** does not — that is the host-drain path's
    /// alone ([`report_outcome`](Self::report_outcome)), because a console order
    /// has no upstream to notify (the operator reads the returned
    /// [`ProcessOutcome`] directly).
    pub(super) fn process_order(
        &mut self,
        source: OrderSource,
        mut host_order: HostOrder,
        inputs: &[RobotInput],
    ) -> ProcessOutcome {
        // A job template keeps its steps outside the order, so expand them **before**
        // admission and planning. Once filled in, admission's capability check reads
        // the steps, and from there on the order takes the same path as one whose
        // upstream supplied the steps. The payload type its orders carry comes with them,
        // and is judged as a transport's. An unknown template or an unbound slot closes
        // as a rejection rather than flowing on as a silently empty plan.
        let expansion = match &host_order.intent {
            OrderIntent::JobTemplate {
                template_id,
                bindings,
            } => Some((
                self.templates.expand(template_id, bindings),
                self.templates.payload_type(template_id).map(str::to_owned),
            )),
            _ => None,
        };
        if let Some((result, payload_type)) = expansion {
            host_order.template_payload_type = payload_type;
            match result {
                Ok(steps) => host_order.steps = steps,
                Err(err) => {
                    let reason = match err {
                        TemplateError::Unknown => RejectionReason::UnknownJobTemplate,
                        TemplateError::Unbound { .. } => RejectionReason::UnboundTemplateBinding,
                    };
                    return self.reject_order(source, &host_order, reason);
                }
            }
        }
        // Admission, planning and the actions all read the places by the names the
        // site knows them by; a refusal keeps the order as the upstream wrote it.
        let named = self.with_canonical_places(&host_order);
        if let Err(reason) = self.admit(&named, inputs) {
            // Reject before building anything: the ledger records only the intent
            // (no steps, no pin).
            return self.reject_order(source, &host_order, reason);
        }
        host_order = named;
        // A software update is one independent mission per robot (Order:Mission 1:N),
        // each driving its robot to the nearest service point and holding it there.
        // The general path that expands transport steps cannot build that shape, so it
        // has its own path (pinned before dispatch, then park and hold).
        if matches!(host_order.intent, OrderIntent::SoftwareUpdate { .. }) {
            return self.intake_software_update(source, &host_order, inputs);
        }
        // If the order names a robot, bind the missions to it as soon as they stand. Waiting for `mission_robot` to fill at the first
        // dispatch would let any robot take the work in between and make the pin
        // meaningless. The name (serial) is resolved to a session id here and
        // pre-bound below. `admit` already rejects an unresolved robot, so a named
        // robot is `Some` here.
        let pinned = host_order
            .pinned_robot()
            .and_then(|serial| Self::resolve_robot(serial, inputs));
        let HostOrder {
            external_id,
            intent,
            priority,
            extra_json,
            steps,
            order_id: minted,
            payload_id,
            template_payload_type,
            ..
        } = host_order;
        // The intent crosses over whole, so a new order kind needs no change here.
        let spec = OrderSpec::from_intent(intent)
            .with_priority(priority)
            .with_extra_json(extra_json)
            .with_payload_id(payload_id)
            .with_template_payload_type(template_payload_type)
            .with_steps(steps.into_iter().map(Self::host_step).collect());
        let order = Self::new_order(source, spec, minted);
        let order_id = order.id();
        match self.submit_order(order.clone(), external_id.clone()) {
            Ok(mission_ids) => {
                // Pre-bind the named robot to the missions. With the entry already filled,
                // the later `or_insert` in `confirm_dispatch` is a no-op — dispatch does not
                // move the binding (the order chose the pin).
                if let Some(robot_id) = pinned {
                    for mission_id in &mission_ids {
                        self.mission_robot.entry(*mission_id).or_insert(robot_id);
                        self.named_missions.insert(*mission_id);
                    }
                }
                ProcessOutcome::Accepted {
                    order_id,
                    mission_ids,
                }
            }
            Err(e) => self.fail_intake(
                order,
                &external_id,
                format!("order could not be taken in: {e}"),
            ),
        }
    }

    /// Take one order the operator entered at the console and return what
    /// happened, synchronously.
    ///
    /// The same `process_order` as an upstream order, but
    /// stamped [`OrderSource::Console`] and with no upstream status report — the
    /// operator gets the verdict as the return value, and the console's live view
    /// shows the order (or its rejection) from the records `process_order` wrote.
    pub fn submit_console_order(
        &mut self,
        host_order: HostOrder,
        inputs: &[RobotInput],
    ) -> ProcessOutcome {
        self.process_order_on_admission_world(OrderSource::Console, host_order, inputs)
    }

    /// Judge an incoming order against the fleet's own world (ADR-034).
    ///
    /// The order of the checks is the meaning: what cannot be answered comes
    /// first (no world → nothing else is knowable), then the request's own
    /// properties, then the load guard, and only then the world queries that
    /// cost something.
    ///
    /// Only the **upstream** path is judged. [`submit_order`](Self::submit_order)
    /// stays unguarded: that is an operator or a test saying "take this", and
    /// admission is the answer to "should we", not "can we".
    /// Whether an order can be judged at all: a world, at least one robot, and
    /// not stopping for its solution (stopped, nothing is taken until the next
    /// solution starts). Otherwise the verdict is `FleetNotReady`.
    fn ready_to_judge(&self, inputs: &[RobotInput]) -> bool {
        self.world.is_some() && !self.stopping && !self.awaiting_handover && !inputs.is_empty()
    }

    /// `order` with every place it names written by the id the site knows it by,
    /// under the site's `order_targets` option.
    fn with_canonical_places(&self, order: &HostOrder) -> HostOrder {
        let mut order = order.clone();
        let Some(world) = self.world.as_ref() else {
            return order;
        };
        let naming = self.site.order_targets;
        let name = |place: &str| world.canonical_place(place, naming).to_owned();
        match &mut order.intent {
            OrderIntent::Transport {
                origin,
                destination,
                ..
            } => {
                *origin = name(origin.as_str());
                *destination = name(destination.as_str());
            }
            OrderIntent::Move { destination, .. } => *destination = name(destination.as_str()),
            _ => {}
        }
        for step in &mut order.steps {
            step.target = name(step.target.as_str());
        }
        order
    }

    /// The places of `steps` must all be somewhere a robot can stand now, and
    /// each must be reachable from the one before it: the order runs them in
    /// sequence. Every place is asked before any route, the verdicts' order.
    fn judge_step_places(
        world: &WorldContext,
        steps: &[probe_host_interface::HostOrderStep],
    ) -> Result<(), RejectionReason> {
        let nodes = steps
            .iter()
            .map(|step| world.place_node(&step.target))
            .collect::<Option<Vec<_>>>()
            .ok_or(RejectionReason::DestinationUnavailable)?;
        for leg in nodes.windows(2) {
            if leg[0] != leg[1] && world.route(leg[0], leg[1]).is_err() {
                return Err(RejectionReason::NoRoute);
            }
        }
        Ok(())
    }

    /// Refuses an order that moves a robot into a dock, by a port or a contact
    /// node, in a step or, without steps, as its destination. A move goes to a
    /// place, never into a dock: a robot goes into one only through a pick or drop
    /// at its port, with the handshake. See ADR-094.
    fn judge_moves(world: &WorldContext, order: &HostOrder) -> Result<(), RejectionReason> {
        let into_dock = |place: &str| world.dock_at(place).is_some();
        let into = if order.steps.is_empty() {
            matches!(&order.intent, OrderIntent::Move { destination, .. } if into_dock(destination))
        } else {
            order
                .steps
                .iter()
                .any(|s| Self::host_step_kind(s.kind) == StepKind::Move && into_dock(&s.target))
        };
        if into {
            return Err(RejectionReason::MoveIntoDock);
        }
        Ok(())
    }

    fn admit(&self, order: &HostOrder, inputs: &[RobotInput]) -> Result<(), RejectionReason> {
        let Some(world) = self.world.as_ref().filter(|_| self.ready_to_judge(inputs)) else {
            return Err(RejectionReason::FleetNotReady);
        };
        // A refused order was never taken, so re-issuing its id is the
        // upstream's valid next move — only orders we took count. With a ledger
        // the intake answers a taken id before the tick (a resend of the same
        // order gets its first receipt); this covers volatile intake, which keeps
        // no content to compare.
        if self.orders.holds(&order.external_id) {
            return Err(RejectionReason::ExternalIdConflict);
        }
        if self.orders.live_count() >= self.max_live_orders {
            return Err(RejectionReason::QueueOverflow);
        }
        // Either endpoint missing is the same fault: the order names a place
        // this world does not have. An endpoint may name a **port**, which
        // resolves to the contact node the robot stands on — routing stays node to
        // node either way.
        //
        // Steps, when the order has them, are what runs — the intent's endpoints
        // are not — so they are what is judged; a job template reaches here already
        // expanded into steps. Without steps each kind asks something different. A
        // transport needs both ends and a route between them, but a move has **one
        // destination** — with no origin there is nothing to ask "no route" about
        // (the robot starts from wherever it is now).
        let judged_by_steps = !order.steps.is_empty();
        if judged_by_steps {
            Self::judge_step_places(world, &order.steps)?;
        }
        match &order.intent {
            OrderIntent::Transport {
                origin,
                destination,
                ..
            } if !judged_by_steps => {
                let (Some(origin), Some(destination)) =
                    (world.place_node(origin), world.place_node(destination))
                else {
                    return Err(RejectionReason::DestinationUnavailable);
                };
                if world.route(origin, destination).is_err() {
                    return Err(RejectionReason::NoRoute);
                }
            }
            OrderIntent::Move { destination, .. } => {
                if !judged_by_steps && world.place_node(destination).is_none() {
                    return Err(RejectionReason::DestinationUnavailable);
                }
            }
            OrderIntent::SoftwareUpdate { robots, .. } => {
                // Every target robot needs a safe place to stand: if a named robot is not
                // in the fleet (`UnknownRobot`) or no service point is reachable from it
                // (`NoServicePoint`), the order does not start. The same resolver as intake
                // uses builds the missions, so the verdict and the build cannot disagree.
                Self::resolve_sw_update_targets(world, robots, inputs)?;
            }
            // A transport with steps and a job template were judged on their steps above.
            _ => {}
        }
        Self::judge_moves(world, order)?;
        // A named robot that is not in the fleet is refused. Silently handing the
        // work to any robot would make the pin meaningless while the ledger claims
        // it was honoured. With no robot named, the fleet chooses.
        if let Some(serial) = order.pinned_robot()
            && Self::resolve_robot(serial, inputs).is_none()
        {
            return Err(RejectionReason::UnknownRobot);
        }
        let mut handed_over = false;
        for step in &order.steps {
            Self::judge_direction(world, step)?;
            let kind = Self::host_step_kind(step.kind);
            // The first pick or drop being a drop means the payload is already
            // aboard a robot. Which one only the upstream knows (ADR-035 A2-4).
            if kind == StepKind::Drop && !handed_over && order.pinned_robot().is_none() {
                return Err(RejectionReason::DropWithoutRobot);
            }
            handed_over |= matches!(kind, StepKind::Pick | StepKind::Drop);
        }
        // A type the solution does not declare is refused. See ADR-086.
        let asks = Self::asks_of(world, order);
        if asks.payload.is_some_and(|p| self.payload_facts.unknown(p)) {
            return Err(RejectionReason::UnknownPayloadType);
        }
        // A named robot runs it alone, so it alone is judged: another robot that
        // could is no reason to give the work to one that cannot.
        let pinned = order.pinned_robot();
        if !inputs
            .iter()
            .filter(|robot| {
                pinned.is_none_or(|serial| robot.serial_number.as_deref() == Some(serial))
            })
            .any(|robot| self.meets(&asks, robot))
        {
            return Err(RejectionReason::NoCapableRobot);
        }
        // Not "the robot for this order" — allocation has not happened yet.
        // If nobody knows where they are, nobody can be routed from anywhere.
        if !Self::any_says_its_place(inputs) {
            return Err(RejectionReason::PositionUnknown);
        }
        Ok(())
    }

    /// Whether what `inputs` say of the robots' places is enough to judge the restored orders by:
    /// one says where it is, or none is left to report. One of the roster that is switched off
    /// never does, and is waited for no longer than any robot after a restart.
    fn may_judge_restored(&mut self, inputs: &[RobotInput]) -> bool {
        if self.restored_intake.is_empty()
            || Self::any_says_its_place(inputs)
            || inputs.iter().all(|robot| robot.heard)
        {
            return true;
        }
        let now = self.clock.sim_time_ms();
        let since = *self.restored_unplaced_since.get_or_insert(now);
        now.saturating_sub(since) >= self.claim_window_ms
    }

    /// Whether any robot says where it is. One whose place is still checked does, and is sent
    /// nowhere before.
    fn any_says_its_place(inputs: &[RobotInput]) -> bool {
        let mut robots = inputs.iter();
        robots.any(|robot| robot.localized || robot.placing.settling)
    }

    /// Refuses a pick or drop of `step` at a port that moves payloads only the other way.
    pub(super) fn judge_direction(
        world: &WorldContext,
        step: &probe_host_interface::HostOrderStep,
    ) -> Result<(), RejectionReason> {
        let kind = Self::host_step_kind(step.kind);
        let hands_over = matches!(kind, StepKind::Pick | StepKind::Drop);
        if hands_over && !world.port_takes(&step.target, kind == StepKind::Pick) {
            return Err(RejectionReason::PortDirectionMismatch);
        }
        Ok(())
    }

    /// What `order` asks of the robot that runs it: one robot must field all of it, not one
    /// each. A mission's legs cannot be split across robots (`mission_robot`), so "someone
    /// can drive, someone else can lift" is not an answer to whether this can run.
    pub(super) fn asks_of<'a>(world: &WorldContext, order: &'a HostOrder) -> Asks<'a> {
        let mut capabilities = Self::required_capabilities(&order.steps);
        for step in &order.steps {
            // Only a pick or a drop runs the port's handshake; a work instruction
            // at the same port does not, as dispatch and `mission_pio` agree.
            let kind = Self::host_step_kind(step.kind);
            let hands_over = matches!(kind, StepKind::Pick | StepKind::Drop);
            if let Some(pio) = world.pio_capability_of(&step.target).filter(|_| hands_over)
                && !capabilities.contains(&pio)
            {
                capabilities.push(pio);
            }
        }
        Asks {
            capabilities,
            docks: Self::order_docks(world, order),
            payload: order.payload_type(),
            takes_in: (order.steps.iter())
                .any(|step| Self::host_step_kind(step.kind) == StepKind::Pick),
        }
    }

    /// Whether `robot` can do all of `asks`: a robot whose model cannot drive one of the docks,
    /// or that does not carry the payload, cannot, nor one with no slot that does for both.
    pub(super) fn meets(&self, asks: &Asks<'_>, robot: &RobotInput) -> bool {
        self.meets_through(asks, robot, None)
    }

    /// [`Self::meets`], with the payload in `slot` already where that is known: no other lets it
    /// out.
    pub(super) fn meets_through(
        &self,
        asks: &Asks<'_>,
        robot: &RobotInput,
        slot: Option<&str>,
    ) -> bool {
        let through_a_slot = || match slot {
            Some(slot) => self.named_slot_works(robot, slot, &asks.docks),
            None => self.has_a_slot_for(robot, asks.payload, &asks.docks, asks.takes_in),
        };
        let mut capabilities = asks.capabilities.iter();
        capabilities.all(|cap| robot.capabilities.has(cap))
            && Self::drives_docks(robot, asks.docks.iter())
            && asks
                .payload
                .is_none_or(|p| self.payload_facts.carries(robot.robot_id, p))
            && through_a_slot()
    }

    /// Record a refused order and emit `OrderRejected`, returning the verdict.
    ///
    /// The row is kept rather than dropped: a refusal the operator cannot see
    /// is indistinguishable from an order that never arrived. No `OrderReceived`
    /// is emitted — the fleet never took ownership. Telling the **upstream** why
    /// is the caller's ([`report_outcome`](Self::report_outcome)); a console
    /// order has none, so this stays report-free and returns the reason instead.
    pub(super) fn reject_order(
        &mut self,
        source: OrderSource,
        host_order: &HostOrder,
        reason: RejectionReason,
    ) -> ProcessOutcome {
        // Reject before building anything: the ledger records only the intent
        // (no steps, no pin).
        let order = Self::order_from_host(source, host_order);
        let order_id = order.id();
        // No deadline: a rejected order is terminal at once (never started), so
        // the exposure clock never runs.
        self.orders
            .accept(order.clone(), host_order.external_id.as_str(), None);
        if let Err(e) = self.orders.reject(order_id, reason) {
            return self.fail_intake(
                order,
                &host_order.external_id,
                format!("order could not be refused: {e}"),
            );
        }
        let event = ProbeEvent::OrderRejected {
            envelope: self.envelope(),
            order_id: order_id.to_string(),
            reason: reason.name().to_string(),
        };
        self.append(event);
        ProcessOutcome::Rejected { order_id, reason }
    }

    /// Drain the upstream's cancellations and act on them (ADR-034).
    ///
    /// One of an order whose payload is, or may be, aboard a robot is refused unless it is
    /// to be taken ([`Self::on_cancel_of`]); any other withdraws the order.
    ///
    /// Returns the `CancelTask` interrupts the I/O layer must deliver — a
    /// withdrawn order whose robots keep driving is not withdrawn.
    pub(super) fn intake_cancellations(&mut self) -> Vec<InterruptIntent> {
        let mut asked = std::mem::take(&mut self.waiting_withdrawals);
        if let Some(host) = self.host.as_mut() {
            match host.poll_cancellations() {
                Ok(ids) => asked.extend(ids),
                Err(e) => tracing::warn!("cancellation poll failed: {e}"),
            }
        }
        // A second withdrawal of a held order may end its hold without a person, so those of
        // one order arriving in a tick (one restored and sent again) count once. Refused,
        // each request is answered.
        let mut of_order: BTreeMap<String, Vec<HostWithdrawal>> = BTreeMap::new();
        for request in asked {
            let requests = of_order.entry(request.external_id.clone()).or_default();
            if !requests.contains(&request) {
                requests.push(request);
            }
        }
        let mut asked: Vec<(String, Vec<HostWithdrawal>)> = of_order.into_iter().collect();
        // The last received first: what a drop puts down is told by what came before
        // it, which must not be gone yet.
        asked.sort_by_cached_key(|(external_id, _)| {
            let mut records = self.orders.records().iter();
            Reverse(
                records.position(|r| {
                    r.external_id() == external_id && !r.order().state().is_terminal()
                }),
            )
        });
        let mut interrupts = Vec::new();
        for (external_id, requests) in asked {
            let Some((order_id, missions)) = self
                .orders
                .records()
                .iter()
                .find(|r| r.external_id() == external_id && !r.order().state().is_terminal())
                .map(|r| (r.order().id(), r.missions().to_vec()))
            else {
                // A cancellation for an order that is unknown or already
                // finished is not an error: the upstream's view lags ours by
                // design. One whose order has yet to be taken in waits for it.
                if self.awaits_intake(&external_id) {
                    self.waiting_withdrawals.extend(requests);
                }
                continue;
            };
            let payload = self.payload_kept_by(&missions);
            if let Some(judged) = payload {
                if self.awaiting_handover {
                    // Whether it is refused is for its payload's type or the site to say,
                    // and the handover brings both.
                    self.waiting_withdrawals.extend(requests);
                    continue;
                }
                let on_cancel = self.on_cancel_of(order_id);
                if on_cancel != LadenCancel::AcceptHold {
                    self.refuse_withdrawal(order_id, &missions, &requests, &judged, on_cancel);
                    continue;
                }
            }
            interrupts.extend(self.withdraw_order(
                order_id,
                &external_id,
                missions,
                EndReason::UpstreamCancel,
            ));
        }
        interrupts
    }

    /// Whether the core holds the order under ledger id `order_id`, taken in or
    /// restored and waiting to be.
    fn holds_order_id(&self, order_id: Uuid) -> bool {
        self.orders
            .records()
            .iter()
            .any(|r| r.order().id().as_uuid() == order_id)
            || self
                .restored_intake
                .iter()
                .any(|(_, o)| o.order_id == Some(order_id))
    }

    /// Whether an order under `external_id` may still be on its way into the
    /// core: until the handover no order is taken in, and a restored one waits
    /// until the fleet can judge it.
    fn awaits_intake(&self, external_id: &str) -> bool {
        self.awaiting_handover
            || self
                .restored_intake
                .iter()
                .any(|(_, order)| order.external_id == external_id)
    }

    /// Hold the missions of an order ending for `cause` whose robot may carry
    /// the payload, and cancel the rest of its work; the order stays open until
    /// the held missions resume or are settled. `None` when nothing was held:
    /// the caller ends the order as before.
    pub(super) fn hold_order(
        &mut self,
        missions: &[MissionId],
        cause: EndReason,
        outcome: HeldOutcome,
    ) -> Option<Vec<InterruptIntent>> {
        let to_intent = |(robot_id, task_id): (Uuid, Uuid)| InterruptIntent {
            robot_id,
            interrupt: Interrupt::CancelTask { task_id },
        };
        let mut interrupts = Vec::new();
        let mut held = false;
        for mission in missions {
            if let Some(pairs) = self.try_hold(*mission, cause, outcome) {
                held = true;
                interrupts.extend(pairs.into_iter().map(to_intent));
            }
        }
        if !held {
            return None;
        }
        for mission in missions {
            if self.held.contains_key(mission) {
                continue;
            }
            if let Ok(pairs) = self.withdraw_mission(*mission) {
                interrupts.extend(pairs.into_iter().map(to_intent));
            }
        }
        Some(interrupts)
    }

    /// Withdraw a live order: held if its robot may carry the payload, waiting for its
    /// robots while any may have some of it ([`Self::wait_for_robots`]), and ended
    /// otherwise. Returns the interrupts to deliver. One that waits already stays as it
    /// is, but that the upstream's word is carried out with it. So does one held already,
    /// until its robot is off the work with nothing aboard ([`Self::end_withdrawn_holds`]).
    pub(super) fn withdraw_order(
        &mut self,
        order_id: OrderId,
        external_id: &str,
        missions: Vec<MissionId>,
        cause: EndReason,
    ) -> Vec<InterruptIntent> {
        if cause == EndReason::UpstreamCancel {
            self.note_withdrawn_upstream(&missions);
        }
        // An install may be running on a robot held for its update, so a
        // withdrawal leaves that hold: the order's other work ends, and the order
        // stays open until the install's outcome or a person ends the hold.
        let (installing, rest): (Vec<_>, Vec<_>) = self
            .missions
            .iter()
            .filter(|m| missions.contains(&m.id()) && !m.state().is_terminal())
            .map(|m| (m.id(), Self::stands_for_update(m)))
            .partition(|(_, stands)| *stands);
        if !installing.is_empty() {
            tracing::warn!(
                "order {external_id} is withdrawn while a robot is held for its update: the hold stands"
            );
            let rest = rest.into_iter();
            return rest
                .flat_map(|(mission_id, _)| self.take_away_alone(mission_id, cause))
                .collect();
        }
        if self.all_withdrawn(&missions) {
            return Vec::new();
        }
        if missions.iter().any(|m| self.held.contains_key(m)) {
            return self.withdraw_held(&missions, cause);
        }
        let stage = self.stage_of(&missions);
        if let Some(interrupts) =
            self.hold_order(&missions, cause, HeldOutcome::Cancelled { stage })
        {
            return interrupts;
        }
        if let Some(interrupts) = self.wait_for_robots(&missions, cause) {
            return interrupts;
        }
        self.end_cancelled(order_id, external_id, missions, cause, None)
    }

    /// End an order as cancelled for `cause`, its missions with it, and tell the upstream,
    /// with its payload at `place`, or where the missions' progress says when none is
    /// given. Returns the interrupts to deliver.
    pub(super) fn end_cancelled(
        &mut self,
        order_id: OrderId,
        external_id: &str,
        missions: Vec<MissionId>,
        cause: EndReason,
        place: Option<Located>,
    ) -> Vec<InterruptIntent> {
        let mut interrupts = Vec::new();
        // Only the fleet knows whether a robot took the work. The order's own
        // state cannot tell: intake plans and links in one call, so
        // `Received` never lasts a tick.
        let kind = self.stage_of(&missions);
        let carrier = missions
            .iter()
            .find_map(|m| self.mission_robot.get(m))
            .filter(|_| kind == CancelKind::InFlight)
            .copied();
        if self.orders.cancel(order_id, kind).is_err() {
            return Vec::new();
        }
        let event = ProbeEvent::OrderCancelled {
            envelope: self.envelope(),
            order_id: order_id.to_string(),
            kind: kind.name().to_string(),
            robot_id: carrier.map(|id| id.to_string()),
            end_reason: Some(cause.code()),
        };
        self.append(event);

        // Taken before the loop consumes `missions`: the report names the
        // legs that existed when the withdrawal landed, which is what the
        // upstream needs to reconcile what it had already been told.
        let mission_uuids = missions.iter().map(MissionId::as_uuid).collect();
        let place = place.unwrap_or_else(|| self.order_place(&missions));

        // Planned-but-undispatched missions must go too, or the order is
        // withdrawn while its work is still queued. The order is already
        // terminal, so those missions resolving cannot re-resolve it into
        // `Failed`.
        for mission_id in missions {
            match self.withdraw_mission(mission_id) {
                Ok(pairs) => {
                    interrupts.extend(pairs.into_iter().map(|(robot_id, task_id)| {
                        InterruptIntent {
                            robot_id,
                            interrupt: Interrupt::CancelTask { task_id },
                        }
                    }));
                }
                Err(e) => tracing::warn!("mission cancel for {external_id}: {e}"),
            }
        }

        self.endings.remove(&order_id);
        let sim_time_ms = self.clock.sim_time_ms();
        let (location, grounds) = self.host_payload(&place);
        self.send_report(
            &OrderStatusReport::cancelled(
                external_id,
                order_id.as_uuid(),
                kind.into(),
                sim_time_ms,
            )
            .with_missions(mission_uuids)
            .with_ending(cause.told(), Some(location))
            .with_fleet_reason(Some(cause.code()))
            .with_payload_grounds(grounds),
        );
        interrupts
    }

    /// Expire the live orders whose payload outstayed its exposure limit,
    /// returning the interrupts the I/O layer must deliver — an overdue order
    /// whose robots keep driving is not withdrawn. One a robot may have some of waits for
    /// that robot's word first, as a withdrawn one does, its deadline alarm standing
    /// meanwhile (`signal_order_holds`).
    ///
    /// The shape mirrors [`intake_cancellations`](Self::intake_cancellations):
    /// the trigger differs (the clock, not an upstream request) and the terminal
    /// state differs (`DeadlineExceeded`, not `Cancelled`), but end an order,
    /// interrupt its robots, and report upstream is the same three-step move.
    ///
    /// The `ProbeEvent` lane files this under `OrderFailed` — that lane has no
    /// deadline variant, the same reason a `PartiallyCompleted` order rides out
    /// as `OrderFailed` (see [`release_mission`](Self::release_mission)). The
    /// precise state travels the fanout row and the upstream report, where
    /// `DeadlineExceeded` is distinct. A `Danger` operator alarm is raised
    /// alongside it: an overrun is more urgent than a plain failure because the
    /// payload may be past a quality window.
    pub(super) fn expire_overdue_orders(&mut self) -> Vec<InterruptIntent> {
        let now_ms = self.clock.sim_time_ms();
        let overdue = self.orders.overdue(now_ms);
        let mut interrupts = Vec::new();
        // The last received first, as in `intake_cancellations`.
        for (order_id, external_id, missions) in overdue.into_iter().rev() {
            // A held order waits for its payload to be settled; the deadline
            // alarm was raised when it was held for it, or its hold says why.
            if missions.iter().any(|m| {
                self.held.contains_key(m)
                    || self.redirects.contains_key(m)
                    || self.winding_up.contains_key(m)
            }) || self.all_withdrawn(&missions)
            {
                continue;
            }
            // Held: the deadline alarm stands with the hold (`signal_order_holds`).
            if let Some(held) = self.hold_order(
                &missions,
                EndReason::DeadlineExceeded,
                HeldOutcome::DeadlineExceeded,
            ) {
                interrupts.extend(held);
                continue;
            }
            if let Some(waits) = self.wait_for_robots(&missions, EndReason::DeadlineExceeded) {
                interrupts.extend(waits);
                continue;
            }
            self.note_overdue(order_id, &external_id);
            interrupts.extend(self.end_overdue(order_id, &external_id, missions, None));
        }
        interrupts
    }

    /// Notes on the timeline that an order passed its deadline: for one that ends at once,
    /// with no alarm that stands.
    pub(super) fn note_overdue(&mut self, order_id: OrderId, external_id: &str) {
        self.note_order_event(
            order_id,
            order_alarm::DEADLINE_CODE,
            order_alarm::DEADLINE_GRADE,
            format!("Order {external_id} passed its payload exposure deadline"),
            alarm_params([("order", external_id.to_owned())]),
        );
    }

    /// End an order as overdue, its missions with it, and tell the upstream, with its
    /// payload at `place`, or where the missions' progress says when none is given.
    /// Returns the interrupts to deliver. The deadline alarm is the caller's.
    pub(super) fn end_overdue(
        &mut self,
        order_id: OrderId,
        external_id: &str,
        missions: Vec<MissionId>,
        place: Option<Located>,
    ) -> Vec<InterruptIntent> {
        let mut interrupts = Vec::new();
        if self.orders.expire(order_id).is_err() {
            return interrupts;
        }
        let place = place.unwrap_or_else(|| self.order_place(&missions));
        let event = ProbeEvent::OrderFailed {
            envelope: self.envelope(),
            order_id: order_id.to_string(),
            error: "deadline exceeded".to_string(),
            end_reason: Some(EndReason::DeadlineExceeded.code()),
        };
        self.append(event);

        // Planned-but-undispatched and in-flight missions both go: the order
        // is already terminal, so those missions resolving cannot re-resolve
        // it (`note_mission_finished` skips terminal orders).
        for mission_id in missions {
            self.note_pick_given_up(mission_id);
            match self.withdraw_mission(mission_id) {
                Ok(pairs) => {
                    interrupts.extend(pairs.into_iter().map(|(robot_id, task_id)| {
                        InterruptIntent {
                            robot_id,
                            interrupt: Interrupt::CancelTask { task_id },
                        }
                    }));
                }
                Err(e) => tracing::warn!("mission cancel for overdue {external_id}: {e}"),
            }
        }
        self.endings.remove(&order_id);
        self.report_ended(
            external_id,
            order_id,
            HostOrderState::DeadlineExceeded,
            Some("deadline exceeded".to_string()),
            Some(Ending {
                reason: Some(EndReason::DeadlineExceeded),
                at: place,
                equipment: None,
            }),
        );
        interrupts
    }

    /// The unfinished orders the ledger holds that this fleet could not read: a
    /// `Warning` stands while any is not settled ([`Self::settle_unreadable`]).
    pub fn note_unreadable_orders(&mut self, orders: Vec<Uuid>) {
        self.unreadable = orders;
        self.signal_unreadable();
    }

    pub(super) fn signal_unreadable(&mut self) {
        let open: Vec<Uuid> = self
            .unreadable
            .iter()
            .copied()
            .filter(|order| !self.settled_unreadable.contains(order))
            .collect();
        let text = unreadable_orders_alarm(&open).map(|(_, message, params)| (message, params));
        self.stand_fleet_alarm(UNREADABLE_ORDERS_CODE, text);
    }
}

/// The alarm text for the unfinished orders a restore could not read: they stay
/// in the ledger untouched, and nobody drives them until a person looks. `None`
/// when there are none.
#[must_use]
pub fn unreadable_orders_alarm(unreadable: &[Uuid]) -> Option<FleetAlarmText> {
    if unreadable.is_empty() {
        return None;
    }
    let shown: Vec<String> = unreadable.iter().take(5).map(Uuid::to_string).collect();
    Some((
        UNREADABLE_ORDERS_CODE,
        format!(
            "{} unfinished order(s) in the ledger could not be read by this fleet version and \
             are not driven: {}",
            unreadable.len(),
            shown.join(", ")
        ),
        alarm_params([
            ("count", unreadable.len().to_string()),
            ("orders", shown.join(", ")),
        ]),
    ))
}

#[cfg(test)]
mod tests;
