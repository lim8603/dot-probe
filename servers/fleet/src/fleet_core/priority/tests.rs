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
        .change_priority(&upstreams("second"), Urgent, PrioritySetBy::Upstream)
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
    core.change_priority(&upstreams("out"), High, PrioritySetBy::Upstream)
        .expect("it waits");
    assert_eq!(went(&tick(&mut core, &inputs)), ["out"]);

    assert_eq!(
        core.change_priority(&upstreams("out"), Urgent, PrioritySetBy::Person),
        Err(PriorityRefusal::Assigned)
    );
    let again = core
        .change_priority(&upstreams("out"), High, PrioritySetBy::Upstream)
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
        core.change_priority(key, Urgent, PrioritySetBy::Upstream)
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

    core.change_priority(&upstreams("low"), Low, PrioritySetBy::Person)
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
    core.change_priority(&upstreams("second"), High, PrioritySetBy::Person)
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
