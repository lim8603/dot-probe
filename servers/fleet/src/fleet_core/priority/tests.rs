use super::super::tests::{
    core_with_service_points, input, run_dispatches, through_the_ledger, with_serial,
};
use super::super::{DispatchIntent, FleetCore, RobotInput, Uuid};
use super::{OrderKey, PriorityRefusal};
use crate::order::{OrderPriority, OrderSource, PrioritySetBy};
use probe_host_interface::{HostOrder, HostSystem};

/// A core taking the simulator's orders `(id, priority)`, moves to `A`.
fn core_with(orders: &[(&str, OrderPriority)]) -> (FleetCore, crate::host_queue::QueuedHost) {
    let mut core = core_with_service_points();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    for (id, priority) in orders {
        host.submit(HostOrder::moving(*id, "A").with_priority(*priority));
    }
    (core, host)
}

fn upstreams(external_id: &str) -> OrderKey {
    OrderKey::External {
        source: OrderSource::OrderSimulator,
        external_id: external_id.to_owned(),
    }
}

/// One tick; returns what went out, each taken by its robot.
fn tick(core: &mut FleetCore, inputs: &[RobotInput]) -> Vec<DispatchIntent> {
    let decision = core.begin_tick(inputs);
    for d in &decision.dispatches {
        core.confirm_dispatch(d.task_uuid, d.robot_id);
    }
    core.finish_tick();
    decision.dispatches
}

fn went(sent: &[DispatchIntent]) -> Vec<&str> {
    sent.iter()
        .filter_map(|d| d.spec.external_id.as_deref())
        .collect()
}

fn priority_of(core: &FleetCore, external_id: &str) -> (OrderPriority, PrioritySetBy) {
    let record = core
        .orders()
        .iter()
        .find(|r| r.external_id() == external_id)
        .expect("held");
    (record.order().spec().priority, record.priority_by())
}

#[test]
fn a_waiting_order_made_urgent_goes_first() {
    use OrderPriority::{Normal, Urgent};
    let (mut core, _) = core_with(&[("first", Normal), ("second", Normal)]);
    let robot = Uuid::new_v4();
    tick(&mut core, &[input(robot, 10.0, 0.0, false)]);

    let change = core
        .change_priority(&upstreams("second"), Urgent, PrioritySetBy::Upstream, None)
        .expect("it waits");
    assert!(change.changed);
    assert_eq!((change.from, change.to), (Normal, Urgent));
    assert_eq!(
        priority_of(&core, "second"),
        (Urgent, PrioritySetBy::Upstream)
    );
    let sent = run_dispatches(&mut core, &[input(robot, 10.0, 0.0, true)]);
    assert_eq!(went(&sent), ["second", "first"]);
}

/// An order a robot has is out of the queue: a change is refused and leaves it
/// as it was, but asking for what it has is answered as done, so a request sent
/// again after its order went out is not told it failed.
#[test]
fn an_assigned_order_keeps_its_priority() {
    use OrderPriority::{High, Normal, Urgent};
    let (mut core, _) = core_with(&[("out", Normal)]);
    let inputs = [input(Uuid::new_v4(), 10.0, 0.0, true)];
    tick(&mut core, &[input(inputs[0].robot_id, 10.0, 0.0, false)]);
    core.change_priority(&upstreams("out"), High, PrioritySetBy::Upstream, None)
        .expect("it waits");
    assert_eq!(went(&tick(&mut core, &inputs)), ["out"]);

    assert_eq!(
        core.change_priority(&upstreams("out"), Urgent, PrioritySetBy::Person, None),
        Err(PriorityRefusal::Assigned)
    );
    let again = core
        .change_priority(&upstreams("out"), High, PrioritySetBy::Upstream, None)
        .expect("in effect already");
    assert!(!again.changed);
    assert_eq!(priority_of(&core, "out"), (High, PrioritySetBy::Upstream));
}

/// An upstream reaches only its own orders, and an order that ended is told
/// apart from one never heard of.
#[test]
fn a_change_names_an_order_that_is_there_to_change() {
    use OrderPriority::{Normal, Urgent};
    let (mut core, _) = core_with(&[("mine", Normal)]);
    let robot = Uuid::new_v4();
    tick(&mut core, &[input(robot, 10.0, 0.0, false)]);
    let ask = |core: &mut FleetCore, key: &OrderKey| {
        core.change_priority(key, Urgent, PrioritySetBy::Upstream, None)
            .map(|c| c.changed)
    };
    let theirs = OrderKey::External {
        source: OrderSource::Mes,
        external_id: "mine".to_owned(),
    };
    assert_eq!(ask(&mut core, &theirs), Err(PriorityRefusal::Unknown));
    assert_eq!(
        ask(&mut core, &OrderKey::Id(Uuid::new_v4())),
        Err(PriorityRefusal::Unknown)
    );
    run_dispatches(&mut core, &[input(robot, 10.0, 0.0, true)]);
    assert_eq!(
        ask(&mut core, &upstreams("mine")),
        Err(PriorityRefusal::Ended)
    );
}

/// Orders that name the same robot wait for it by urgency too.
#[test]
fn orders_naming_one_robot_go_by_urgency() {
    use OrderPriority::{Normal, Urgent};
    let (mut core, host) = core_with(&[]);
    for (id, priority) in [("first", Normal), ("second", Normal), ("urgent", Urgent)] {
        host.submit(
            HostOrder::moving(id, "A")
                .with_priority(priority)
                .pinned_to(Some("R-1".to_owned())),
        );
    }
    let robot = with_serial(input(Uuid::new_v4(), 10.0, 0.0, true), "R-1");
    let sent = run_dispatches(&mut core, &[robot]);
    assert_eq!(went(&sent), ["urgent", "first", "second"]);
}

/// As a site leaves it, waiting changes nothing.
#[test]
fn waiting_raises_nothing_unless_the_site_asks() {
    let (mut core, _) = core_with(&[("low", OrderPriority::Low)]);
    for _ in 0..50 {
        tick(&mut core, &[input(Uuid::nil(), 10.0, 0.0, false)]);
    }
    assert_eq!(
        priority_of(&core, "low"),
        (OrderPriority::Low, PrioritySetBy::Order)
    );
    assert!(core.take_priority_raises().is_empty());
}

/// Where the site asks, an order goes up a level each time it has waited out
/// the policy's time, stops at the most urgent, and is marked as raised by
/// waiting. A level a person sets starts its wait anew.
#[test]
fn waiting_raises_an_order_level_by_level() {
    use OrderPriority::{High, Low, Normal, Urgent};
    let (mut core, _) = core_with(&[("low", Low)]);
    let idle = [input(Uuid::new_v4(), 10.0, 0.0, false)];
    tick(&mut core, &idle);
    let start = core.clock.sim_time_ms();
    tick(&mut core, &idle);
    let step = core.clock.sim_time_ms() - start;
    core.site.raise_after_ms = Some(10 * step);

    let mut seen = Vec::new();
    for _ in 0..60 {
        tick(&mut core, &idle);
        seen.extend(core.take_priority_raises());
    }
    let levels: Vec<_> = seen.iter().map(|r| (r.from, r.to)).collect();
    assert_eq!(levels, [(Low, Normal), (Normal, High), (High, Urgent)]);
    assert_eq!(priority_of(&core, "low"), (Urgent, PrioritySetBy::Waiting));

    core.change_priority(&upstreams("low"), Low, PrioritySetBy::Person, None)
        .expect("it waits");
    for _ in 0..9 {
        tick(&mut core, &idle);
    }
    assert_eq!(priority_of(&core, "low"), (Low, PrioritySetBy::Person));
    for _ in 0..2 {
        tick(&mut core, &idle);
    }
    assert_eq!(priority_of(&core, "low"), (Normal, PrioritySetBy::Waiting));
}

/// With urgent orders coming in without end, a low one never goes unless the
/// site has waiting raise it.
#[test]
fn a_low_order_gets_its_turn_among_urgent_ones() {
    use OrderPriority::{Low, Urgent};
    for (raise, goes) in [(false, false), (true, true)] {
        let (mut core, host) = core_with(&[("low", Low)]);
        let robot = input(Uuid::new_v4(), 10.0, 0.0, true);
        host.submit(HostOrder::moving("u", "A").with_priority(Urgent));
        core.site.raise_after_ms = raise.then_some(1);
        let mut all = Vec::new();
        for round in 0..8 {
            for n in 0..20 {
                host.submit(HostOrder::moving(format!("u-{round}-{n}"), "A").with_priority(Urgent));
            }
            all.extend(run_dispatches(&mut core, std::slice::from_ref(&robot)));
        }
        assert_eq!(went(&all).contains(&"low"), goes, "raise = {raise}");
    }
}

/// A restart brings back the priority a waiting order was given, who set it,
/// and how long it had waited at it.
#[test]
fn a_restart_keeps_a_changed_priority_and_the_wait() {
    use OrderPriority::{High, Normal, Urgent};
    let (mut core, _) = core_with(&[("first", Normal), ("second", Normal)]);
    let robot = Uuid::new_v4();
    let idle = [input(robot, 10.0, 0.0, false)];
    tick(&mut core, &idle);
    core.change_priority(&upstreams("second"), High, PrioritySetBy::Person, None)
        .expect("it waits");
    for _ in 0..30 {
        tick(&mut core, &idle);
    }
    let stood = |core: &FleetCore| {
        core.orders()
            .iter()
            .find(|r| r.external_id() == "second")
            .expect("held")
            .stood_at_level_ms(core.clock.sim_time_ms())
    };
    // The wall clock hardly moves in a test, so the wait is written as of now.
    let now = core.clock_reading();
    core.orders.anchor_all_clocks(now);
    let waited = stood(&core);
    assert!(waited > 0);

    let mut after = core_with_service_points();
    after.restore(through_the_ledger(&core, &idle));
    assert_eq!(priority_of(&after, "second"), (High, PrioritySetBy::Person));
    assert!(stood(&after) >= waited, "the wait goes on");
    after.site.raise_after_ms = Some(waited);
    tick(&mut after, &idle);
    assert_eq!(
        priority_of(&after, "second"),
        (Urgent, PrioritySetBy::Waiting)
    );
}

/// A request sent again after its answer was lost undoes nothing a person set
/// since, after a restart too; a new request does.
#[test]
fn a_request_sent_again_leaves_what_changed_since() {
    use OrderPriority::{High, Normal, Urgent};
    let (mut core, _) = core_with(&[("o", Normal)]);
    let idle = [input(Uuid::new_v4(), 10.0, 0.0, false)];
    tick(&mut core, &idle);
    let upstream = |core: &mut FleetCore, request: &str| {
        core.change_priority(
            &upstreams("o"),
            High,
            PrioritySetBy::Upstream,
            Some(request),
        )
        .expect("it waits")
        .changed
    };
    assert!(upstream(&mut core, "m1"));
    core.change_priority(&upstreams("o"), Urgent, PrioritySetBy::Person, None)
        .expect("it waits");
    assert!(!upstream(&mut core, "m1"), "carried out before");
    assert_eq!(priority_of(&core, "o"), (Urgent, PrioritySetBy::Person));

    let mut after = core_with_service_points();
    after.restore(through_the_ledger(&core, &idle));
    assert!(!upstream(&mut after, "m1"), "the restart remembers");
    assert_eq!(priority_of(&after, "o"), (Urgent, PrioritySetBy::Person));
    assert!(upstream(&mut after, "m2"), "a new request");
    assert_eq!(priority_of(&after, "o"), (High, PrioritySetBy::Upstream));
}

/// A dispatch the robot has yet to answer may be running already: its order is
/// out of the queue, whether the runtime still awaits the answer or gave it up.
#[test]
fn an_order_whose_dispatch_awaits_its_answer_is_assigned() {
    use OrderPriority::{Low, Normal, Urgent};
    let robot = Uuid::new_v4();
    let free = [input(robot, 10.0, 0.0, true)];
    for gave_up in [false, true] {
        let (mut core, _) = core_with(&[("o", Low)]);
        let sent = core.begin_tick(&free).dispatches[0].task_uuid;
        core.finish_tick();
        if gave_up {
            core.dispatch_unanswered(sent, robot);
        } else {
            core.set_awaited_answers([(sent, robot)].into());
        }
        core.site.raise_after_ms = Some(0);
        core.begin_tick(&free);
        assert_eq!(
            core.change_priority(&upstreams("o"), Urgent, PrioritySetBy::Person, None),
            Err(PriorityRefusal::Assigned),
            "gave up = {gave_up}"
        );
        assert_eq!(priority_of(&core, "o"), (Low, PrioritySetBy::Order));
        core.dispatch_not_taken(sent, robot);
        core.set_awaited_answers([].into());
        core.unanswered.clear();
        core.change_priority(&upstreams("o"), Normal, PrioritySetBy::Person, None)
            .expect("it waits again");
    }
}

/// An order naming its robot whose first drive was taken back to go another way
/// is still that robot's work: it goes on before a more urgent order that names
/// the same robot.
#[test]
fn a_named_drive_sent_another_way_stays_ahead_of_a_new_urgent_order() {
    use OrderPriority::{Normal, Urgent};
    let named = |id: &str, priority| {
        HostOrder::moving(id, "A")
            .with_priority(priority)
            .pinned_to(Some("R-1".to_owned()))
    };
    let (mut core, host) = core_with(&[]);
    host.submit(named("under-way", Normal));
    let robot = Uuid::new_v4();
    let free = [with_serial(input(robot, 10.0, 0.0, true), "R-1")];
    let sent = tick(&mut core, &free);
    assert_eq!(went(&sent), ["under-way"]);
    let drive = sent[0].task_uuid;
    core.find_task_mut(drive).expect("held").go_again();
    core.task_robot.remove(&drive);
    core.end_route(robot, drive);
    host.submit(named("urgent", Urgent));

    assert_eq!(went(&tick(&mut core, &free)), ["under-way"]);
    assert_eq!(
        core.change_priority(&upstreams("under-way"), Urgent, PrioritySetBy::Person, None),
        Err(PriorityRefusal::Assigned)
    );
}

/// The wait goes by the rate the clock had: time a paused fleet stood does not
/// count, whether it resumed or died paused, and the downtime does.
#[test]
fn a_wait_counts_at_the_rate_the_clock_had() {
    use super::super::tests::{fake_wall, set_wall};
    let idle = [input(Uuid::new_v4(), 10.0, 0.0, false)];
    let stood = |core: &FleetCore| core.orders()[0].stood_at_level_ms(core.clock.sim_time_ms());
    for paused in [false, true] {
        let (mut core, _) = core_with(&[("o", OrderPriority::Low)]);
        core.set_wall_clock(fake_wall);
        core.set_rate(4.0).expect("a rate");
        set_wall(10_000);
        tick(&mut core, &idle);
        let before = stood(&core);
        if paused {
            core.pause().expect("it runs");
        }
        let snapshot = through_the_ledger(&core, &idle);
        set_wall(11_000);
        let mut after = core_with_service_points();
        after.set_wall_clock(fake_wall);
        after.restore(snapshot);
        let expected = if paused { before } else { before + 4_000 };
        assert_eq!(stood(&after), expected, "paused = {paused}");
    }
}

/// An update waiting for its busy robot waits like any other order.
#[test]
fn an_update_order_is_raised_by_waiting_too() {
    use probe_host_interface::OrderIntent;
    let (mut core, host) = core_with(&[]);
    host.submit(HostOrder::from_intent(
        "SW",
        OrderIntent::SoftwareUpdate {
            release_id: "rel-9".to_owned(),
            robots: vec!["R-1".to_owned()],
        },
    ));
    let busy = [with_serial(input(Uuid::new_v4(), 10.0, 0.0, false), "R-1")];
    tick(&mut core, &busy);
    core.site.raise_after_ms = Some(1);
    tick(&mut core, &busy);
    assert_eq!(
        priority_of(&core, "SW"),
        (OrderPriority::High, PrioritySetBy::Waiting)
    );
}

/// Work waits to be given to a robot until something of it goes to one. Between two of its
/// steps it is that robot's, and held it waits for a person. Work an order names a robot for
/// waits until that robot has something of it.
#[test]
fn work_waits_for_a_robot_until_one_has_something_of_it() {
    use super::super::refused_cancels::tests::{Run, core_of};
    use super::super::{EndReason, HeldOutcome, LadenCancel};
    use probe_host_interface::HostStepKind::{Drop, Pick};

    let steps = [(Pick, "P-SRC"), (Drop, "P-DST")];
    let mut run = Run::of(core_of(LadenCancel::RefuseContinue, true), &steps);
    let busy = |run: &mut Run| {
        let input = RobotInput {
            available: false,
            ..run.input()
        };
        run.core.begin_tick(&[input]);
        run.core.finish_tick();
    };
    busy(&mut run);
    let waits = |run: &Run| run.core.awaits_robot(&run.core.missions()[0]);
    assert!(waits(&run), "the robot there is busy");

    let id = run.core.missions()[0].id();
    run.until("navigate", 1);
    assert!(!waits(&run), "on its way");
    run.does_it();
    busy(&mut run);
    let out = |run: &Run| {
        run.core.missions()[0]
            .dag()
            .tasks()
            .iter()
            .any(FleetCore::is_out)
    };
    assert!(!out(&run), "nothing of it is out");
    assert!(!waits(&run), "it stands between two steps");

    let (cause, outcome) = (EndReason::TaskFailed, HeldOutcome::MissionFailed);
    run.until("drop", 1);
    run.core.try_hold(id, cause, outcome).expect("it may carry");
    assert!(!waits(&run), "held");

    let (mut core, host) = core_with(&[]);
    host.submit(HostOrder::moving("named", "A").pinned_to(Some("R-1".to_owned())));
    let robot = |available| with_serial(input_of(available), "R-1");
    tick(&mut core, &[robot(false)]);
    assert!(core.awaits_robot(&core.missions()[0]), "its robot is busy");
    tick(&mut core, &[robot(true)]);
    assert!(!core.awaits_robot(&core.missions()[0]));
}

/// Work being cancelled waits for no robot any more, though its order is not over until another
/// robot has let go of its part.
#[test]
fn work_being_cancelled_waits_for_no_robot() {
    use probe_host_interface::OrderIntent;
    let (mut core, host) = core_with(&[]);
    host.submit(HostOrder::from_intent(
        "SW",
        OrderIntent::SoftwareUpdate {
            release_id: "rel-9".to_owned(),
            robots: vec!["R-1".to_owned(), "R-2".to_owned()],
        },
    ));
    let robots = [
        with_serial(input(Uuid::from_u128(1), 10.0, 0.0, true), "R-1"),
        with_serial(input(Uuid::from_u128(2), 0.0, 0.0, false), "R-2"),
    ];
    let sent = tick(&mut core, &robots);
    assert_eq!(sent.len(), 1, "{sent:?}");
    core.confirm_dispatch(sent[0].task_uuid, sent[0].robot_id);
    let waiting = |core: &FleetCore| {
        let missions = core.missions().iter();
        missions.filter(|m| core.awaits_robot(m)).count()
    };
    assert_eq!(waiting(&core), 1, "the other robot is busy");

    host.cancel_request("SW", "m-1");
    let mut robots = robots;
    robots[0].available = false;
    robots[0].reported_task = Some(sent[0].task_uuid);
    robots[0].reported_executing = Some(sent[0].task_uuid);
    tick(&mut core, &robots);
    assert!(!core.missions().is_empty(), "a robot has part of it still");
    assert_eq!(waiting(&core), 0);
}

/// The one robot of a site, idle or not.
fn input_of(available: bool) -> RobotInput {
    input(Uuid::from_u128(1), 10.0, 0.0, available)
}
