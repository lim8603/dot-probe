use super::super::refused_cancels::tests::Run;
use super::super::tests::{
    alarm_on, core_on_line, core_with_world, crossing, full_fidelity, input, line_graph,
    nav_mission_to, release_grew, sent_to, stall_core, stall_ticks, standing, standing_across,
    tick, ticks_in_limit, with_serial,
};
use super::super::{
    AlarmGrade, AlarmRecovery, BTreeMap, DEFAULT_TICK_DT_MS, DRIVE_STALLED_CODE, FleetCore,
    HashMap, Interrupt, LadenCancel, NodeWait, ParkMove, ProbeEvent, ReportedAlarm,
    RobotFaultState, RobotInput, RobotRunState, Uuid, WaitKind, ZoneWait,
};
use super::SENT_OFF_FOR_GOOD;
use probe_fleet_interface::RobotTaskEvent;
use probe_fleet_interface::{AlarmGrade as WireAlarmGrade, AlarmRecovery as WireAlarmRecovery};

/// A robot is not let onto a link across the way another robot was let
/// on, though that one is still far behind: what was let on to it is its
/// own. It waits short of the link, for that robot, and the stall alarm
/// says so. Once the other is past, it is let on. A robot of an outline
/// the table does not know waits all the same. See ADR-103.
#[test]
fn a_robot_is_not_let_on_across_the_way_another_was_let_on() {
    let (mut core, [a, b], inputs) = crossing(-6.0, false);
    let d = core.begin_tick(&inputs);
    assert!(!release_grew(&d, a), "{:?}", d.interrupts);
    assert_eq!(core.releases[&a].until, 0);
    let wait = &core.node_waits[&a];
    assert_eq!(
        wait.kind,
        WaitKind::Shadow(("A0".to_owned(), "A1".to_owned()))
    );
    assert_eq!(
        (wait.node.as_str(), wait.holders.as_slice()),
        ("A1", &[b][..])
    );
    let names = HashMap::new();
    let alarm = core.drive_stall_alarm(a, &names, 0);
    assert_eq!(alarm.params["variant"], "traffic_shadow");
    assert_eq!(alarm.params["link"], "A0 → A1");

    let (mut core, [a, _], mut inputs) = crossing(-6.0, false);
    inputs[0].footprint = None;
    let d = core.begin_tick(&inputs);
    assert!(!release_grew(&d, a), "an unknown outline waits too");

    let (mut core, [a, _], inputs) = crossing(6.0, false);
    let d = core.begin_tick(&inputs);
    assert!(release_grew(&d, a), "past it: {:?}", core.node_waits);
    assert_eq!(core.releases[&a].until, 1);
    assert!(!core.node_waits.contains_key(&a));
}

/// A robot let on whose shadow, the way it covers before it can stand,
/// reaches a body standing across its way is paused and waits short of its
/// next node for that robot. Paused, it is not resumed while the body stands
/// on the way it was let on, though its own shadow is gone; it is resumed
/// once the body is off that way. Farther off, it is not paused. See
/// ADR-103.
#[test]
fn a_robot_whose_shadow_reaches_a_body_on_its_way_is_paused_until_the_way_is_clear() {
    let (mut core, [a, b], mut inputs) = standing_across(-1.5);
    let d = core.begin_tick(&inputs);
    assert!(sent_to(&d, b, &Interrupt::Pause), "{:?}", d.interrupts);
    assert_eq!(core.shadow_paused[&b], [a]);
    let wait = &core.node_waits[&b];
    assert_eq!(
        wait.kind,
        WaitKind::Shadow(("B0".to_owned(), "B1".to_owned()))
    );
    assert_eq!(wait.holders, [a]);

    inputs[1].paused = true;
    inputs[1].drive.speed = 0.0;
    let d = core.begin_tick(&inputs);
    assert!(
        !sent_to(&d, b, &Interrupt::Pause) && !sent_to(&d, b, &Interrupt::Resume),
        "stays paused: {:?}",
        d.interrupts
    );
    assert!(core.shadow_paused.contains_key(&b));

    inputs[0].position = (18.0, 0.0);
    let d = core.begin_tick(&inputs);
    assert!(sent_to(&d, b, &Interrupt::Resume), "{:?}", d.interrupts);
    assert!(core.shadow_paused.is_empty());

    let (mut core, [_, b], inputs) = standing_across(-3.5);
    let d = core.begin_tick(&inputs);
    assert!(
        !sent_to(&d, b, &Interrupt::Pause),
        "far off: {:?}",
        d.interrupts
    );
}

/// A robot traffic lets go as it reaches the stall limit stands a moment
/// longer before it sets off; it is not alarmed then, with no hold left to
/// name: its watch starts over. Standing a whole limit after, it is.
#[test]
fn a_robot_let_go_as_it_reaches_the_stall_limit_starts_its_watch_over() {
    let (mut core, robot) = stall_core();
    let limit = ticks_in_limit();
    let standing = input(robot, 1.0, 0.0, false);
    let inputs = std::slice::from_ref(&standing);

    stall_ticks(&mut core, inputs, limit - 1);
    core.clock.tick().expect("a tick");
    core.watch_drive_stalls(inputs, &[robot]);
    stall_ticks(&mut core, inputs, 1);
    assert!(!alarm_on(&core, DRIVE_STALLED_CODE, robot), "just let go");

    stall_ticks(&mut core, inputs, limit + 1);
    assert!(
        alarm_on(&core, DRIVE_STALLED_CODE, robot),
        "a whole limit after"
    );
}

/// A robot people took off automatic while it works at a place or a door waits
/// for them with its work in hand, and no alarm of its own says so: left there
/// past the limit, it stalls. One whose mode cannot be read is at its work.
#[test]
fn a_robot_left_off_automatic_at_its_work_stalls() {
    let limit = ticks_in_limit();
    for (automatic, mode_unsaid) in [(true, false), (false, true), (false, false)] {
        let (mut core, robot) = stall_core();
        let at_work = RobotInput {
            run_state: RobotRunState::Working,
            automatic,
            mode_unsaid,
            ..input(robot, 1.0, 0.0, false)
        };
        let inputs = std::slice::from_ref(&at_work);
        stall_ticks(&mut core, inputs, limit - 1);
        assert!(!alarm_on(&core, DRIVE_STALLED_CODE, robot), "within it");
        stall_ticks(&mut core, inputs, 2);
        assert_eq!(
            alarm_on(&core, DRIVE_STALLED_CODE, robot),
            !automatic && !mode_unsaid,
            "automatic: {automatic}, unsaid: {mode_unsaid}"
        );

        let back = RobotInput {
            automatic: true,
            mode_unsaid: false,
            ..at_work
        };
        stall_ticks(&mut core, &[back], 1);
        assert!(!alarm_on(&core, DRIVE_STALLED_CODE, robot), "back at work");
    }
}

/// A robot held short of another's node stalls with the node and that
/// robot named, and one held short of a lane with the lane's variant.
#[test]
fn a_stall_short_of_a_node_names_the_node_and_its_holder() {
    let graph = line_graph(10, None);
    let mut core = core_on_line(&graph, Vec::new());
    let (robot, holder) = (Uuid::new_v4(), Uuid::new_v4());
    let names = HashMap::from([(holder, "R-2".to_owned())]);
    for (lane, variant) in [(false, "traffic_node"), (true, "traffic_lane")] {
        core.node_waits.insert(
            robot,
            NodeWait {
                node: "N4".to_owned(),
                holders: vec![holder],
                kind: if lane { WaitKind::Lane } else { WaitKind::Node },
            },
        );
        let alarm = core.drive_stall_alarm(robot, &names, 0);
        assert_eq!(alarm.params["variant"], variant);
        assert_eq!(alarm.params["nodes"], "N4");
        assert_eq!(alarm.params["holders"], "R-2");
        assert!(!alarm.params.contains_key("case"), "{:?}", alarm.params);
    }
}

/// A robot that takes no work hears no word to move either, so a person moves it. The alarm of
/// the robot that waits for it says which it is and what keeps it.
#[test]
fn a_stall_behind_a_robot_that_cannot_be_told_to_move_says_why() {
    type Kept = fn(&mut RobotInput);
    let cases: [(&str, Kept); 8] = [
        ("silent", |r| r.silent = true),
        ("silent", |r| r.heard = false),
        ("circuit_breaker", |r| r.tripped = true),
        ("not_automatic", |r| r.automatic = false),
        ("emergency_stop", |r| {
            r.reported_fault = RobotFaultState::EmergencyStop;
        }),
        ("fault", |r| r.reported_fault = RobotFaultState::Fault),
        ("alarm:VDA5050_NO_FACTSHEET", |r| {
            r.reported_alarms = vec![ReportedAlarm {
                code: "VDA5050_NO_FACTSHEET".to_owned(),
                grade: probe_fleet_interface::AlarmGrade::Warning,
                message: String::new(),
                recovery: probe_fleet_interface::AlarmRecovery::Auto,
                blocks_work: Some(true),
                category: None,
                params: BTreeMap::new(),
            }];
        }),
        ("not_localized", |r| r.localized = false),
    ];
    for (why, kept) in cases {
        let (mut core, [_, waits], mut inputs) = standing_across(-1.5);
        inputs[0] = with_serial(inputs[0].clone(), "R-2");
        inputs[0].last_place = Some(inputs[0].position);
        core.drive_stall_timeout_ms = 1_000;
        for _ in 0..2 + 1_000 / DEFAULT_TICK_DT_MS {
            tick(&mut core, &inputs);
            inputs[1].paused = true;
            inputs[1].drive.speed = 0.0;
        }
        let alarm = standing(&core, DRIVE_STALLED_CODE, waits).expect("it waits");
        assert_eq!(alarm.params["holders"], "R-2");
        assert!(!alarm.params.contains_key("stuck"), "it can be moved");

        kept(&mut inputs[0]);
        inputs[0].available = false;
        tick(&mut core, &inputs);
        let alarm = standing(&core, DRIVE_STALLED_CODE, waits).expect("it waits on");
        assert_eq!(alarm.params["stuck"], format!("R-2 ({why})"));
        assert!(alarm.message.contains("R-2"), "{}", alarm.message);
    }
}

/// A robot held only by idle robots that found no wait node to be moved
/// aside to stalls with its own variant, which clears on its own like the
/// others: the wait ends once one of them takes work or a wait node frees.
/// One held by a robot that can still be moved, or short of a lane, keeps
/// its variant. See ADR-104.
#[test]
fn a_stall_behind_an_idle_robot_with_no_wait_node_says_so() {
    let graph = line_graph(10, None);
    let mut core = core_on_line(&graph, Vec::new());
    let (robot, idle, other) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let names = HashMap::from([(idle, "R-2".to_owned()), (other, "R-3".to_owned())]);
    let wait = |holders: Vec<Uuid>, lane| NodeWait {
        node: "N4".to_owned(),
        holders,
        kind: if lane { WaitKind::Lane } else { WaitKind::Node },
    };
    core.unpushed.insert(idle);

    core.node_waits.insert(robot, wait(vec![idle], false));
    let alarm = core.drive_stall_alarm(robot, &names, 0);
    assert_eq!(alarm.params["variant"], "traffic_no_wait_node");
    assert_eq!(alarm.params["holders"], "R-2");
    assert_eq!(alarm.params["case"], "TC-10");
    assert_eq!(alarm.params["nodes"], "N4");
    assert_eq!(alarm.recovery, AlarmRecovery::Auto, "it ends on its own");

    core.node_waits
        .insert(robot, wait(vec![idle, other], false));
    let alarm = core.drive_stall_alarm(robot, &names, 0);
    assert_eq!(alarm.params["variant"], "traffic_node", "R-3 can be moved");
    assert_eq!(alarm.recovery, AlarmRecovery::Auto);

    core.node_waits.insert(robot, wait(vec![idle], true));
    let alarm = core.drive_stall_alarm(robot, &names, 0);
    assert_eq!(alarm.params["variant"], "traffic_lane");
    assert_eq!(alarm.recovery, AlarmRecovery::Auto);
}

/// Three robots each held short of the next one's node are one ring: each
/// stalls with the ring's variant, the ring named and what each waits for.
/// The ring gone, the stall names its node again.
#[test]
fn a_stall_in_a_ring_of_waits_names_the_ring() {
    let graph = line_graph(10, None);
    let mut core = core_on_line(&graph, Vec::new());
    let robots = [Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()];
    let names: HashMap<Uuid, String> = robots
        .iter()
        .zip(["R-1", "R-2", "R-3"])
        .map(|(id, name)| (*id, name.to_owned()))
        .collect();
    for (i, robot) in robots.iter().enumerate() {
        core.node_waits.insert(
            *robot,
            NodeWait {
                node: format!("N{}", i + 1),
                holders: vec![robots[(i + 1) % 3]],
                kind: WaitKind::Node,
            },
        );
    }
    core.find_wait_rings(&[]);
    let alarm = core.drive_stall_alarm(robots[1], &names, 0);
    assert_eq!(alarm.params["variant"], "traffic_ring");
    assert_eq!(alarm.params["ring"], "R-1, R-2, R-3");
    assert_eq!(
        alarm.params["waits"],
        "R-1 node N1 by R-2; R-2 node N2 by R-3; R-3 node N3 by R-1"
    );

    assert_eq!(alarm.params["case"], "TC-14");
    assert_eq!(alarm.params["nodes"], "N1, N2, N3");

    core.node_waits.remove(&robots[0]);
    core.find_wait_rings(&[]);
    let alarm = core.drive_stall_alarm(robots[1], &names, 0);
    assert_eq!(alarm.params["variant"], "traffic_node");
    assert_eq!(alarm.params["holders"], "R-3");
}

/// Rings no one case fits name none: two robots that may yet have a way round
/// each other, a zone only granted to another, and a ring a protective field
/// closes, which is marked as such.
#[test]
fn a_ring_two_cases_look_alike_in_names_none() {
    let graph = line_graph(10, None);
    let mut core = core_on_line(&graph, Vec::new());
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let names = HashMap::new();
    let node_wait = |node: &str, holder| NodeWait {
        node: node.to_owned(),
        holders: vec![holder],
        kind: WaitKind::Node,
    };
    core.node_waits.insert(a, node_wait("N1", b));
    core.node_waits.insert(b, node_wait("N2", a));
    core.find_wait_rings(&[]);
    assert_eq!(core.traffic_case(a), None, "a way round not ruled out");

    core.node_waits.remove(&a);
    let granted = ZoneWait {
        zone: "Z".to_owned(),
        standing: Vec::new(),
        granted: vec![b],
    };
    core.traffic_waits.insert(a, vec![granted]);
    core.find_wait_rings(&[]);
    let alarm = core.drive_stall_alarm(a, &names, 0);
    assert!(!alarm.params.contains_key("case"), "{:?}", alarm.params);
    assert_eq!(alarm.params["zones"], "Z");
    assert_eq!(alarm.params["nodes"], "N2");

    // Three robots each short of the next one's node are TC-14, but not where
    // a field closes the ring.
    let c = Uuid::new_v4();
    core.traffic_waits.clear();
    core.node_waits.insert(a, node_wait("N1", b));
    core.node_waits.insert(b, node_wait("N2", c));
    core.node_waits.insert(c, node_wait("N3", a));
    core.find_wait_rings(&[]);
    assert_eq!(core.traffic_case(a), Some("TC-14"));
    core.field_waits.insert(a, b);
    let alarm = core.drive_stall_alarm(a, &names, 0);
    assert_eq!(alarm.params["protective_stop"], "true");
    assert!(!alarm.params.contains_key("case"), "{:?}", alarm.params);
}

/// A robot stopped on its field closes a ring in which the drive shadow stopped another beside
/// a link: the ring has the shape of no case, whatever else it looks like.
#[test]
fn a_ring_a_field_closes_beside_a_link_names_no_case() {
    let graph = line_graph(10, None);
    let mut core = core_on_line(&graph, Vec::new());
    let (stopped, near) = (Uuid::new_v4(), Uuid::new_v4());
    let wait = |holder, kind| NodeWait {
        node: "N1".to_owned(),
        holders: vec![holder],
        kind,
    };
    let link = ("N0".to_owned(), "N1".to_owned());
    core.shadow_paused.insert(stopped, vec![near]);
    core.node_waits
        .insert(stopped, wait(near, WaitKind::Shadow(link)));
    core.node_waits.insert(near, wait(stopped, WaitKind::Node));
    core.find_wait_rings(&[]);
    assert_eq!(core.traffic_case(stopped), Some("TC-33"));
    core.field_waits.insert(near, stopped);
    assert_eq!(core.traffic_case(stopped), None);
}

/// Ticks in `n` seconds of the sim clock.
fn seconds(n: usize) -> usize {
    n * ticks_in_limit()
}

/// [`stall_core`], whose alarm stands after one second and rises to `Danger`
/// after three.
fn blocked_core() -> (FleetCore, Uuid) {
    let (mut core, robot) = stall_core();
    core.set_drive_stall_danger_after_ms(3_000);
    (core, robot)
}

fn grade(core: &FleetCore, robot: Uuid) -> Option<AlarmGrade> {
    standing(core, DRIVE_STALLED_CODE, robot).map(|alarm| alarm.grade)
}

/// The grades the stall alarm was raised at, and how often it was cleared,
/// since the events were last taken.
fn stall_events(core: &mut FleetCore) -> (Vec<String>, usize) {
    let (mut raised, mut cleared) = (Vec::new(), 0);
    for event in core.take_events() {
        match event {
            ProbeEvent::AlarmRaised {
                alarm_code, grade, ..
            } if alarm_code == DRIVE_STALLED_CODE => raised.push(grade),
            ProbeEvent::AlarmCleared { alarm_code, .. } if alarm_code == DRIVE_STALLED_CODE => {
                cleared += 1;
            }
            _ => {}
        }
    }
    (raised, cleared)
}

#[test]
fn a_stall_that_lasts_past_the_danger_limit_rises_to_danger_once() {
    let (mut core, robot) = blocked_core();
    let held = [input(robot, 1.0, 0.0, false)];
    stall_ticks(&mut core, &held, seconds(2));
    assert_eq!(grade(&core, robot), Some(AlarmGrade::Warning));
    stall_ticks(&mut core, &held, seconds(3));
    assert_eq!(grade(&core, robot), Some(AlarmGrade::Danger));
    let expected = [AlarmGrade::Warning, AlarmGrade::Danger].map(|g| g.to_string());
    assert_eq!(stall_events(&mut core), (expected.to_vec(), 0));
}

/// A robot that drives, stops and creeps on is blocked until it is half a metre
/// from where it stopped: the two centimetres that lower the stall alarm do not
/// start the longer count again.
#[test]
fn a_robot_that_creeps_stays_blocked_until_half_a_metre_on() {
    let (mut core, robot) = blocked_core();
    for x in [0.2, 0.5, 0.8, 1.1] {
        stall_ticks(&mut core, &[input(robot, x, 0.0, false)], 1);
    }
    for step in 0..8 {
        let creeping = input(robot, 1.1 + 0.06 * f64::from(step), 0.0, false);
        stall_ticks(&mut core, &[creeping], seconds(1) / 2);
    }
    assert_eq!(grade(&core, robot), Some(AlarmGrade::Danger), "0.42 m on");

    stall_events(&mut core);
    stall_ticks(&mut core, &[input(robot, 1.56, 0.0, false)], 1);
    assert_eq!(grade(&core, robot), Some(AlarmGrade::Danger), "a creep");
    assert_eq!(stall_events(&mut core), (Vec::new(), 0));

    stall_ticks(&mut core, &[input(robot, 1.65, 0.0, false)], 1);
    assert_eq!(grade(&core, robot), None, "half a metre on");
    stall_ticks(&mut core, &[input(robot, 1.65, 0.0, false)], seconds(2));
    assert_eq!(grade(&core, robot), Some(AlarmGrade::Warning), "afresh");
}

#[test]
fn turning_on_the_spot_is_no_way_made() {
    let (mut core, robot) = blocked_core();
    for step in 0..40 {
        let turning = RobotInput {
            theta: 0.1 * f64::from(step),
            ..input(robot, 1.0, 0.0, false)
        };
        stall_ticks(&mut core, &[turning], 1);
    }
    assert_eq!(grade(&core, robot), Some(AlarmGrade::Danger));
}

/// Traffic letting a robot go starts only the stall limit over.
#[test]
fn a_robot_traffic_lets_go_stays_as_long_blocked() {
    let (mut core, robot) = blocked_core();
    let inputs = [input(robot, 1.0, 0.0, false)];
    stall_ticks(&mut core, &inputs, seconds(2));
    core.clock.tick().expect("a tick");
    core.watch_drive_stalls(&inputs, &[robot]);
    stall_ticks(&mut core, &inputs, seconds(1));
    assert_eq!(grade(&core, robot), Some(AlarmGrade::Danger));
}

#[test]
fn a_robot_a_person_has_taken_over_does_not_rise_to_danger() {
    let (mut core, robot) = blocked_core();
    let by_hand = [RobotInput {
        automatic: false,
        mode_unsaid: false,
        ..input(robot, 1.0, 0.0, false)
    }];
    stall_ticks(&mut core, &by_hand, seconds(5));
    assert_ne!(grade(&core, robot), Some(AlarmGrade::Danger));
}

#[test]
fn a_new_task_and_a_time_unwatched_start_the_blocked_time_over() {
    let (mut core, robot) = blocked_core();
    let inputs = [input(robot, 1.0, 0.0, false)];
    stall_ticks(&mut core, &inputs, seconds(5));
    assert_eq!(grade(&core, robot), Some(AlarmGrade::Danger));
    core.take_route(
        robot,
        Uuid::new_v4(),
        vec!["A".into(), "B".into()],
        (1.0, 0.0),
    );
    stall_ticks(&mut core, &inputs, seconds(2));
    assert_eq!(grade(&core, robot), Some(AlarmGrade::Warning), "a new task");

    let silent = [RobotInput {
        silent: true,
        ..inputs[0].clone()
    }];
    stall_ticks(&mut core, &silent, 1);
    stall_ticks(&mut core, &inputs, seconds(2));
    assert_eq!(grade(&core, robot), Some(AlarmGrade::Warning), "unwatched");
}

/// The alarm of a robot stopped by its software protective field.
fn by_its_field(grade: WireAlarmGrade) -> ReportedAlarm {
    ReportedAlarm {
        code: "SAFETY_FIELD_SW_PROTECTIVE".to_owned(),
        grade,
        message: String::new(),
        recovery: WireAlarmRecovery::Auto,
        blocks_work: None,
        category: None,
        params: BTreeMap::new(),
    }
}

/// A robot that reports its software protective field names its own stop,
/// whatever grade it gives it: the stall alarm does not stand over it, but
/// for a ring of waits no robot can give way in.
#[test]
fn a_robot_stopped_by_its_software_protective_field_stalls_only_in_a_ring() {
    for field_grade in [WireAlarmGrade::Warning, WireAlarmGrade::Danger] {
        let (mut core, robot) = blocked_core();
        let in_field = [RobotInput {
            reported_alarms: vec![by_its_field(field_grade)],
            field_violation: true,
            ..input(robot, 1.0, 0.0, false)
        }];
        stall_ticks(&mut core, &in_field, seconds(5));
        assert_eq!(grade(&core, robot), None, "{field_grade:?}");

        core.traffic_rings.insert(robot, vec![robot]);
        core.rings_with_no_way_aside.insert(vec![robot]);
        core.watch_drive_stalls(&in_field, &[]);
        assert!(
            alarm_on(&core, DRIVE_STALLED_CODE, robot),
            "{field_grade:?}"
        );
    }
}

/// The time a person had the robot is not time it was blocked: given back where
/// it stood, it has as long to set off as any other.
#[test]
fn a_robot_given_back_by_a_person_is_not_at_once_in_danger() {
    let (mut core, robot) = blocked_core();
    let driving = input(robot, 1.0, 0.0, false);
    let by_hand = [RobotInput {
        automatic: false,
        mode_unsaid: false,
        ..driving.clone()
    }];
    stall_ticks(&mut core, &by_hand, seconds(5));
    stall_ticks(&mut core, std::slice::from_ref(&driving), seconds(1));
    assert_ne!(grade(&core, robot), Some(AlarmGrade::Danger));
    stall_ticks(&mut core, &[driving], seconds(3));
    assert_eq!(grade(&core, robot), Some(AlarmGrade::Danger));
}

/// A robot on its way for an order from `A` (0) by `M` (10) to `B` (20), which the fleet calls
/// off now for the last time it takes to be taken to go to and fro, as robots stand in its way.
/// The stall alarm rises to `Danger` after three seconds.
fn sent_off_core() -> (FleetCore, Uuid, Uuid) {
    sent_off_times(SENT_OFF_FOR_GOOD)
}

/// [`sent_off_core`], the work called off `times` times.
fn sent_off_times(times: u32) -> (FleetCore, Uuid, Uuid) {
    let mut core = core_with_world();
    core.set_drive_stall_danger_after_ms(3_000);
    let (mission, work) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let robot = Uuid::new_v4();
    let at = full_fidelity(robot, 0.0);
    tick(&mut core, std::slice::from_ref(&at));
    core.confirm_dispatch(work, robot);
    for _ in 0..times {
        core.change_route(&at_x(robot, 0.0, work), work, for_another());
    }
    (core, robot, work)
}

fn for_another() -> BTreeMap<String, String> {
    BTreeMap::from([("holders".to_owned(), "AMR-2".to_owned())])
}

/// `robot` at `x` on its way to `M` for `task`.
fn at_x(robot: Uuid, x: f64, task: Uuid) -> RobotInput {
    RobotInput {
        available: false,
        route_next: Some(1),
        reported_executing: Some(task),
        ..full_fidelity(robot, x)
    }
}

/// Has the robot drive to and fro for `ticks` ticks, `far` m from `x` and back, and gives
/// whether its stall alarm stands then, by the variant.
fn to_and_fro(core: &mut FleetCore, robot: &RobotInput, far: f64, ticks: usize) -> Option<String> {
    let x = robot.position.0;
    for n in 0..ticks {
        let mut at = robot.clone();
        at.position.0 = if n % 2 == 0 { x } else { x - far };
        core.watch_drive_stalls(std::slice::from_ref(&at), &[]);
        core.clock.advance(DEFAULT_TICK_DT_MS).unwrap();
    }
    let alarm = standing(core, DRIVE_STALLED_CODE, robot.robot_id)?;
    assert_eq!(alarm.grade, AlarmGrade::Danger);
    assert_eq!(alarm.params["limit_s"], "3");
    assert_eq!(alarm.params["holders"], "AMR-2");
    alarm.params.get("variant").cloned()
}

fn ticks_in(ms: u64) -> usize {
    usize::try_from(ms / DEFAULT_TICK_DT_MS).expect("a few ticks") + 1
}

/// A robot the fleet sends off its way again and again, that moves and never comes nearer the
/// end of its work, calls a person once the danger limit is past, and is taken to get on once it
/// has.
#[test]
fn a_robot_whose_work_comes_no_nearer_stalls_however_it_moves() {
    let no_nearer = Some("no_nearer".to_owned());
    let (mut core, robot, work) = sent_off_core();
    let at = |x| at_x(robot, x, work);
    assert_eq!(to_and_fro(&mut core, &at(0.0), 2.0, ticks_in(2_500)), None);
    assert_eq!(
        to_and_fro(&mut core, &at(0.4), 2.0, ticks_in(1_000)),
        no_nearer
    );
    assert_eq!(to_and_fro(&mut core, &at(1.0), 2.0, 2), None, "got on");
    for _ in 0..SENT_OFF_FOR_GOOD {
        core.change_route(&at(1.0), work, for_another());
    }
    assert_eq!(to_and_fro(&mut core, &at(1.0), 2.0, ticks_in(2_500)), None);
    assert_eq!(
        to_and_fro(&mut core, &at(1.0), 2.0, ticks_in(500)),
        no_nearer
    );
}

/// Its time runs on while it is sent off again, for its work and for the move aside itself, and
/// while it drives aside: none of them brings its work nearer.
#[test]
fn a_robot_sent_off_again_and_again_keeps_its_time() {
    let (mut core, robot, work) = sent_off_times(1);
    let mut stood = None;
    for _ in 0..4 {
        let at = at_x(robot, 0.0, work);
        assert_eq!(stood, None, "within the limit");
        stood = to_and_fro(&mut core, &at, 2.0, ticks_in(500));
        core.change_route(&at, work, for_another());
        let aside = Uuid::new_v4();
        core.giving_way.insert(robot, work);
        core.route_heads.get_mut(&robot).unwrap().task = aside;
        // Aside it has less to drive than its work ever had.
        let mut there = at_x(robot, 9.0, aside);
        there.route_next = Some(1);
        core.routes.insert(robot, vec!["A".into(), "M".into()]);
        stood = stood.or(to_and_fro(&mut core, &there, 2.0, ticks_in(300)));
        core.change_route(&there, aside, for_another());
        core.route_heads.get_mut(&robot).unwrap().task = work;
        core.routes
            .insert(robot, ["A", "M", "B"].map(str::to_owned).to_vec());
    }
    assert_eq!(stood.as_deref(), Some("no_nearer"));
    // What it had left to drive aside is no way of its work.
    assert!(core.sent_off[&robot].left_m > 19.0);
}

/// It is not watched so where the fleet sent it off less often, as one that drives a long way
/// round or stands in a queue there, nor once its work has ended or goes elsewhere. Its time
/// starts over while people have the robot.
#[test]
fn a_robot_not_sent_off_or_whose_work_is_over_is_not_taken_to_come_no_nearer() {
    let long = ticks_in(8_000);
    let (mut core, robot, work) = sent_off_times(SENT_OFF_FOR_GOOD - 1);
    assert_eq!(
        to_and_fro(&mut core, &at_x(robot, 0.0, work), 2.0, long),
        None
    );

    let (mut core, robot, work) = sent_off_core();
    core.apply_robot_event(&RobotTaskEvent::TaskCompleted {
        robot_id: robot,
        task_id: work,
    });
    assert_eq!(
        to_and_fro(&mut core, &at_x(robot, 0.0, work), 2.0, long),
        None
    );
    assert!(core.sent_off.is_empty());

    let (mut core, robot, work) = sent_off_core();
    let mission = core.mission_of_task(work).unwrap();
    core.mission_robot.insert(mission, Uuid::new_v4());
    assert_eq!(
        to_and_fro(&mut core, &at_x(robot, 0.0, work), 2.0, long),
        None
    );

    // What it had left to drive was the way to another place.
    let (mut core, robot, work) = sent_off_core();
    core.find_task_mut(work).unwrap().retarget("M");
    let at = at_x(robot, 0.0, work);
    core.change_route(&at, work, for_another());
    assert_eq!(to_and_fro(&mut core, &at, 2.0, long), None);

    let (mut core, robot, work) = sent_off_core();
    let mut by_hand = at_x(robot, 0.0, work);
    by_hand.automatic = false;
    assert_eq!(to_and_fro(&mut core, &by_hand, 2.0, long), None);
    let at = at_x(robot, 0.0, work);
    for _ in 0..SENT_OFF_FOR_GOOD {
        core.change_route(&at, work, for_another());
    }
    let since = to_and_fro(&mut core, &at, 2.0, ticks_in(2_500));
    assert_eq!(since, None, "given back a moment ago");
}

/// A stop of the robot's own, or a time it says nothing, brings its work no nearer: neither how
/// often it was sent off nor its time starts over, and an alarm that stands stays. While it says
/// nothing or is faulted it does not drive, so that is no time of its own to come nearer in.
#[test]
fn a_stop_of_its_own_does_not_start_the_time_of_a_robot_over() {
    type Change = fn(&mut RobotInput);
    let no_nearer = Some("no_nearer".to_owned());
    let cases: [(&str, bool, Change); 3] = [
        ("stops on its protective field", true, |robot| {
            robot.reported_alarms = vec![by_its_field(WireAlarmGrade::Danger)];
        }),
        ("is silent", false, |robot| robot.silent = true),
        ("is faulted", false, |robot| {
            robot.reported_fault = RobotFaultState::Fault;
        }),
    ];
    for (what, counts, change) in cases {
        let (mut core, robot, work) = sent_off_core();
        let at = at_x(robot, 0.0, work);
        let mut stops = at.clone();
        change(&mut stops);
        let half = ticks_in(1_500);
        assert_eq!(to_and_fro(&mut core, &at, 2.0, half), None, "{what}");
        assert_eq!(to_and_fro(&mut core, &stops, 2.0, 1), None, "{what}");
        assert_eq!(to_and_fro(&mut core, &at, 2.0, half), no_nearer, "{what}");
        stall_events(&mut core);
        assert_eq!(to_and_fro(&mut core, &stops, 2.0, 1), no_nearer, "{what}");
        assert_eq!(to_and_fro(&mut core, &at, 2.0, 1), no_nearer, "{what}");
        let events = stall_events(&mut core);
        assert_eq!(events, (Vec::new(), 0), "{what}: it does not come and go");

        let (mut core, robot, work) = sent_off_core();
        let (at, mut stops) = (at_x(robot, 0.0, work), at_x(robot, 0.0, work));
        change(&mut stops);
        let long = to_and_fro(&mut core, &stops, 2.0, ticks_in(8_000));
        assert_eq!(long.is_some(), counts, "{what}");
        let after = to_and_fro(&mut core, &at, 2.0, ticks_in(2_500));
        assert_eq!(after.is_some(), counts, "{what}: back a moment ago");
        let after = to_and_fro(&mut core, &at, 2.0, ticks_in(1_000));
        assert_eq!(after, no_nearer, "{what}");
    }
}

/// Only a robot that let its work go for other robots counts as sent off: not one a cancel did
/// not reach, nor one kept off a way that was switched off, which leaves named the robots it was
/// last sent off for.
#[test]
fn a_cancel_that_did_not_reach_the_robot_or_was_for_no_robot_is_not_counted() {
    let long = ticks_in(8_000);
    let switched_off = || BTreeMap::from([("variant".to_owned(), "link".to_owned())]);
    let (mut core, robot, work) = sent_off_times(1);
    let at = at_x(robot, 0.0, work);
    let cancel = Interrupt::CancelTask { task_id: work };
    for _ in 1..SENT_OFF_FOR_GOOD {
        core.change_route(&at, work, for_another());
        core.interrupt_undelivered(robot, &cancel);
        core.change_route(&at, work, switched_off());
    }
    assert_eq!(to_and_fro(&mut core, &at, 2.0, long), None);
    for _ in 1..SENT_OFF_FOR_GOOD {
        // Lost, a cancel that sends it off for no robot takes none of the others back.
        core.change_route(&at, work, switched_off());
        core.interrupt_undelivered(robot, &cancel);
        core.change_route(&at, work, for_another());
    }
    core.change_route(&at, work, switched_off());
    let stands = to_and_fro(&mut core, &at, 2.0, 2);
    assert_eq!(stands.as_deref(), Some("no_nearer"));
}

/// Sent off again on its way aside, before it got there, a robot is sent off the way of the work
/// it gives way with once more.
#[test]
fn a_robot_sent_off_on_its_way_aside_is_sent_off_its_work() {
    let (mut core, robot, work) = sent_off_times(1);
    let aside = Uuid::new_v4();
    core.giving_way.insert(robot, work);
    let to_m = ParkMove {
        task: aside,
        node: "M".to_owned(),
        accepted: true,
        keeps_off_ends: false,
        aside: true,
    };
    core.wait_moves.insert(robot, to_m);
    core.route_heads.get_mut(&robot).unwrap().task = aside;
    let there = at_x(robot, 0.0, aside);
    for _ in 1..SENT_OFF_FOR_GOOD {
        core.change_route(&there, aside, for_another());
    }
    let stands = to_and_fro(&mut core, &there, 2.0, ticks_in(8_000));
    assert_eq!(stands.as_deref(), Some("no_nearer"));
}

/// Moved back along its way by people, a robot has that way to drive again: it comes nearer all
/// the while it drives, however often it is sent round there. Kept from it from then on it is as
/// any other.
#[test]
fn a_robot_people_moved_back_comes_nearer_from_where_they_left_it() {
    let (mut core, robot, work) = sent_off_times(0);
    core.change_route(&at_x(robot, 9.0, work), work, for_another());
    let mut by_hand = at_x(robot, 0.0, work);
    by_hand.automatic = false;
    assert_eq!(to_and_fro(&mut core, &by_hand, 0.0, 3), None);
    let ticks = ticks_in(6_000);
    let mut x = 0.0;
    for n in 0..ticks {
        x += 8.0 / f64::from(u32::try_from(ticks).expect("a few"));
        let at = at_x(robot, x, work);
        if n % (ticks / 6) == 1 {
            core.change_route(&at, work, for_another());
        }
        assert_eq!(to_and_fro(&mut core, &at, 0.0, 1), None, "{x} m on");
    }
    let at = at_x(robot, x, work);
    for _ in 0..SENT_OFF_FOR_GOOD {
        core.change_route(&at, work, for_another());
    }
    let stands = to_and_fro(&mut core, &at, 2.0, ticks_in(3_000));
    assert_eq!(stands.as_deref(), Some("no_nearer"));
}

/// Its time runs from when it is first sent off its way: not while it drives a long way round for
/// none of the others, once it has come nearer or where the only cancel did not reach it. The
/// time it stood before it was sent off counts, as traffic held it there.
#[test]
fn the_time_a_robot_is_not_sent_off_in_is_none_it_comes_no_nearer_in() {
    let long = ticks_in(8_000);
    let again = |core: &mut FleetCore, at: &RobotInput, work| {
        for _ in 0..SENT_OFF_FOR_GOOD {
            core.change_route(at, work, for_another());
        }
    };
    for undelivered in [false, true] {
        let (mut core, robot, work) = sent_off_times(if undelivered { 1 } else { 4 });
        let mut at = at_x(robot, 0.0, work);
        if undelivered {
            let cancel = Interrupt::CancelTask { task_id: work };
            core.interrupt_undelivered(robot, &cancel);
        } else {
            at.position.0 = 1.0;
            assert_eq!(to_and_fro(&mut core, &at, 0.0, 1), None, "nearer");
        }
        assert_eq!(to_and_fro(&mut core, &at, 2.0, long), None);
        again(&mut core, &at, work);
        let since = to_and_fro(&mut core, &at, 2.0, ticks_in(2_500));
        assert_eq!(since, None, "sent off a moment ago: {undelivered}");
        let since = to_and_fro(&mut core, &at, 2.0, ticks_in(1_000));
        assert_eq!(since.as_deref(), Some("no_nearer"), "{undelivered}");
    }

    let (mut core, robot, work) = sent_off_core();
    let at = at_x(robot, 1.0, work);
    assert_eq!(to_and_fro(&mut core, &at, 0.0, ticks_in(2_000)), None);
    again(&mut core, &at, work);
    let since = to_and_fro(&mut core, &at, 2.0, ticks_in(1_500));
    assert_eq!(since.as_deref(), Some("no_nearer"), "it stood there before");

    // Farther off each time it is sent off, it comes back as near as it was and no nearer.
    let (mut core, robot, work) = sent_off_core();
    let near = at_x(robot, 1.0, work);
    assert_eq!(to_and_fro(&mut core, &near, 0.0, 1), None, "nearer");
    again(&mut core, &at_x(robot, 0.0, work), work);
    let since = to_and_fro(&mut core, &near, 1.0, ticks_in(3_000));
    assert_eq!(since.as_deref(), Some("no_nearer"));
}

/// Held for a person, the work is not on its way any more: the hold says what is to be done.
#[test]
fn a_robot_whose_work_is_held_is_not_taken_to_come_no_nearer() {
    let mut run = Run::new(LadenCancel::AcceptHold);
    run.core.set_drive_stall_danger_after_ms(3_000);
    run.until("pick", 1);
    run.does_it();
    run.until("navigate", 1);
    let (drive, _) = run.on.clone().expect("on its way with the payload");
    let at = run.input();
    for _ in 0..SENT_OFF_FOR_GOOD {
        run.core.change_route(&at, drive, for_another());
    }
    assert!(run.core.sent_off.contains_key(&run.robot));
    run.on = None;
    run.fails(drive, "blocked", None);
    run.tick();
    assert_eq!(run.core.held().len(), 1);
    for _ in 0..ticks_in(4_000) {
        run.tick();
    }
    assert!(run.core.sent_off.is_empty());
    assert!(!alarm_on(&run.core, DRIVE_STALLED_CODE, run.robot));
}
