use super::super::alarms::{to_domain_alarm, utc_offset_text};
use super::super::tests::{
    cancels, cleared, clocked, comms_lost_alarm, core_with_world, detour_core, driving_to_c,
    event_names, input, nav_mission_to, noted, off_graph_alarm, refusing, silent, standing,
    stop_sent, task_mismatch, through_the_ledger, with_upstream,
};
use super::super::{
    AlarmGrade, AlarmOrigin, BREAKER_TRIPPED_CODE, BTreeMap, CLOCK_OFF_CODE, DEFAULT_TICK_DT_MS,
    FleetCore, LINK_WEAK_CODE, LinkMedium, LinkNotes, MISMATCH_CODE, Overrides, ProbeEvent,
    ReportedAlarm, RobotFaultState, RobotInput, SWITCHED_OFF_PASSED_CODE, SYSTEM_RESET_CODE,
    SYSTEM_RESET_REFUSED_CODE, Uuid, WireAlarmCategory, WireAlarmGrade, WireAlarmRecovery,
};

/// A robot's alarm keeps the class the robot gave it on its way to the panel,
/// and one the robot leaves unsaid is filed under `other`.
#[test]
fn a_reported_alarm_keeps_its_category() {
    use probe_fleet_interface::ReportedAlarm;
    let reported = |category| ReportedAlarm {
        code: "BMS_OVER_TEMPERATURE".into(),
        grade: WireAlarmGrade::Emergency,
        message: "pack too hot".into(),
        recovery: WireAlarmRecovery::Manual,
        blocks_work: None,
        category,
        params: std::collections::BTreeMap::new(),
    };
    let sensor = to_domain_alarm("r1", &reported(Some(WireAlarmCategory::SafetySensor)), 0);
    assert_eq!(sensor.category.as_deref(), Some("safety_sensor"));
    assert_eq!(
        crate::wire::AlarmLive::from_alarm(&sensor)
            .category
            .as_deref(),
        Some("safety_sensor")
    );
    let unsaid = to_domain_alarm("r1", &reported(None), 0);
    assert_eq!(unsaid.category.as_deref(), Some("other"));
}

/// A robot's alarm reaches the panel and its raise event with the params the
/// robot gave it. Reported again at the same grade with other params, it
/// stands with those and raises no second event.
#[test]
fn a_reported_alarm_keeps_its_params() {
    use probe_fleet_interface::ReportedAlarm;
    let late = |count: &str| ReportedAlarm {
        code: "RT_TICKS_LATE".into(),
        grade: WireAlarmGrade::Caution,
        message: String::new(),
        recovery: WireAlarmRecovery::Auto,
        blocks_work: None,
        category: None,
        params: std::collections::BTreeMap::from([(
            "threads".to_owned(),
            format!("control {count}"),
        )]),
    };
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    let mut report = input(robot, 0.0, 0.0, true);
    report.reported_alarms = vec![late("3")];
    core.begin_tick(std::slice::from_ref(&report));
    let raised = |core: &FleetCore| -> Vec<std::collections::BTreeMap<String, String>> {
        core.event_log()
            .events()
            .iter()
            .filter_map(|e| match e {
                ProbeEvent::AlarmRaised {
                    alarm_code, params, ..
                } if alarm_code == "RT_TICKS_LATE" => Some(params.clone()),
                _ => None,
            })
            .collect()
    };
    assert_eq!(raised(&core).len(), 1);
    assert_eq!(raised(&core)[0]["threads"], "control 3");

    report.reported_alarms = vec![late("5")];
    core.begin_tick(std::slice::from_ref(&report));
    assert_eq!(raised(&core).len(), 1, "no second raise");
    let standing = core
        .active_alarms()
        .find(|a| a.code.as_str() == "RT_TICKS_LATE")
        .expect("standing");
    assert_eq!(standing.params["threads"], "control 5");
}

#[test]
fn state_mismatch_raises_and_clears_a_control_alarm() {
    use probe_fleet_interface::ReportedAlarm;
    let estop = || ReportedAlarm {
        code: "estop_activated".into(),
        grade: WireAlarmGrade::Emergency,
        message: "E-stop".into(),
        recovery: WireAlarmRecovery::Manual,
        blocks_work: None,
        category: None,
        params: std::collections::BTreeMap::new(),
    };
    let mut core = core_with_world();
    let robot = Uuid::new_v4();

    // A report that breaks the invariant (ADR-055): an active alarm, but the
    // robot reads healthy (fault = None) — healthy, yet an e-stop alarm.
    let mut inconsistent = input(robot, 0.0, 0.0, true);
    inconsistent.reported_alarms = vec![estop()];
    inconsistent.frame_alarms = vec![estop()];
    inconsistent.reported_fault = RobotFaultState::None;
    core.begin_tick(&[inconsistent]);

    assert!(
        core.active_alarms()
            .any(|a| a.code.as_str() == MISMATCH_CODE
                && a.origin == AlarmOrigin::Control
                && a.source == robot.to_string()),
        "a Control-origin mismatch alarm stands for the robot"
    );
    assert!(
        core.event_log().events().iter().any(|e| matches!(e,
            ProbeEvent::AlarmRaised { alarm_code, origin, .. }
                if alarm_code == MISMATCH_CODE && origin == "Control")),
        "the AlarmRaised event carries origin = Control"
    );

    // A self-consistent later report (alarm AND fault together) retires it.
    let mut consistent = input(robot, 0.0, 0.0, true);
    consistent.reported_alarms = vec![estop()];
    consistent.frame_alarms = vec![estop()];
    consistent.reported_fault = RobotFaultState::EmergencyStop;
    core.begin_tick(&[consistent]);
    assert!(
        !core
            .active_alarms()
            .any(|a| a.code.as_str() == MISMATCH_CODE),
        "the mismatch clears once the report agrees with itself"
    );

    // An alarm below a stop leaves the robot running, so no fault agrees with it.
    let mut paused = input(robot, 0.0, 0.0, true);
    paused.reported_alarms = vec![ReportedAlarm {
        code: "LOCALIZATION_LOST".into(),
        grade: WireAlarmGrade::Danger,
        ..estop()
    }];
    paused.frame_alarms = paused.reported_alarms.clone();
    paused.reported_fault = RobotFaultState::None;
    core.begin_tick(&[paused]);
    assert!(
        !core
            .active_alarms()
            .any(|a| a.code.as_str() == MISMATCH_CODE),
        "a pausing alarm with no fault is consistent"
    );
}

/// An alarm the fleet holds on after the robot dropped it is not what the
/// robot reported with its fault: a robot that clears its e-stop and its
/// fault in one report does not read as one that contradicts itself while
/// the dropped alarm is held.
#[test]
fn an_alarm_held_after_the_robot_dropped_it_is_not_a_mismatch() {
    let estop = ReportedAlarm {
        code: "estop_activated".into(),
        grade: WireAlarmGrade::Emergency,
        message: "E-stop".into(),
        recovery: WireAlarmRecovery::Manual,
        blocks_work: None,
        category: None,
        params: std::collections::BTreeMap::new(),
    };
    let mut core = core_with_world();
    let robot = Uuid::new_v4();

    let mut stopped = input(robot, 0.0, 0.0, true);
    stopped.reported_alarms = vec![estop.clone()];
    stopped.frame_alarms = vec![estop.clone()];
    stopped.reported_fault = RobotFaultState::EmergencyStop;
    core.begin_tick(&[stopped]);

    let mut reset = input(robot, 0.0, 0.0, true);
    reset.reported_alarms = vec![estop];
    reset.reported_fault = RobotFaultState::None;
    core.begin_tick(&[reset]);

    assert!(
        !core
            .active_alarms()
            .any(|a| a.code.as_str() == MISMATCH_CODE),
        "a held alarm is not checked against the fault of a later report"
    );
}

/// A robot reporting work the fleet does not hold is for a person: it is not
/// taken over and not ignored in silence (ADR-051). The alarm clears once the
/// robot no longer reports it.
#[test]
fn a_robot_on_work_the_fleet_does_not_hold_raises_an_alarm() {
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    let mut on_it = input(robot, 0.0, 0.0, false);
    on_it.reported_task = Some(Uuid::new_v4());
    core.begin_tick(&[on_it]);
    assert_eq!(task_mismatch(&core, robot).as_deref(), Some("unknown"));

    core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    assert_eq!(task_mismatch(&core, robot), None);
}

/// A fleet that restarts holds the work a robot may have taken while the
/// robot is only registered again: what stands for it until it reports is
/// not a report of being off the work.
#[test]
fn work_held_across_a_restart_is_not_freed_before_its_robot_reports() {
    let robot = Uuid::new_v4();
    let other = Uuid::new_v4();
    let mut before = core_with_world();
    let _host = with_upstream(&mut before, "MES-HELD");
    let task = before
        .begin_tick(&[input(robot, 0.0, 0.0, true)])
        .dispatches[0]
        .task_uuid;
    before.dispatch_unanswered(task, robot);
    before.finish_tick();

    let mut core = core_with_world();
    core.restore(through_the_ledger(&before, &[]));
    assert_eq!(core.unanswered.get(&task), Some(&robot), "read back");
    let registered = RobotInput {
        heard: false,
        ..input(robot, 0.0, 0.0, false)
    };
    let d = core.begin_tick(&[registered, input(other, 0.0, 0.0, true)]);
    assert!(
        d.dispatches.iter().all(|d| d.task_uuid != task),
        "held for it: {:?}",
        d.dispatches
    );
}

/// Work held for a robot whose dispatch had no answer stays held for it
/// across a restart: the new process waits for that robot to connect and
/// settles the work by its first steady report, which comes after the
/// dispatch. Not heard within the claim window after the hand-over, the
/// robot is named by an alarm and the work stays held, until people take the
/// robot off the roster.
#[test]
fn work_held_for_want_of_an_answer_stays_held_across_a_restart() {
    let robot = Uuid::new_v4();
    let other = Uuid::new_v4();
    let mut before = core_with_world();
    let _host = with_upstream(&mut before, "MES-UNANSWERED");
    let task = before
        .begin_tick(&[input(robot, 0.0, 0.0, true)])
        .dispatches[0]
        .task_uuid;
    before.dispatch_unanswered(task, robot);
    before.finish_tick();
    let restarted = || {
        let mut core = core_with_world();
        core.set_claim_window_ms(1_000);
        core.restore(through_the_ledger(&before, &[]));
        core
    };

    let mut core = restarted();
    let d = core.begin_tick(&[input(other, 0.0, 0.0, true)]);
    assert!(
        d.dispatches.iter().all(|d| d.task_uuid != task),
        "held while its robot has not connected: {:?}",
        d.dispatches
    );
    core.finish_tick();
    let d = core.begin_tick(&[input(robot, 0.0, 0.0, true), input(other, 0.0, 0.0, true)]);
    assert!(
        d.dispatches.iter().any(|d| d.task_uuid == task),
        "heard off it after the restart: out again {:?}",
        d.dispatches
    );

    let mut core = restarted();
    let registered = RobotInput {
        heard: false,
        ..input(robot, 0.0, 0.0, false)
    };
    let both = [registered, input(other, 0.0, 0.0, true)];
    let out = |core: &mut FleetCore| {
        let out = core.begin_tick(&both).dispatches;
        core.finish_tick();
        out.iter().any(|d| d.task_uuid == task)
    };
    assert!(!out(&mut core));
    assert!(comms_lost_alarm(&core, robot).is_none(), "in the window");
    core.set_claim_window_ms(10_000);
    core.clock.advance(5_000).unwrap();
    assert!(!out(&mut core));
    assert!(
        comms_lost_alarm(&core, robot).is_none(),
        "in the window as it is now"
    );
    core.clock.advance(5_000).unwrap();
    assert!(!out(&mut core), "only its robot can say it is off it");
    assert!(comms_lost_alarm(&core, robot).is_some(), "it is named");
    core.robot_taken_off(robot, 0);
    assert!(out(&mut core), "people say the robot is gone");
    assert!(comms_lost_alarm(&core, robot).is_none());
}

/// Work that ended is still known once it leaves memory: a robot reporting
/// it later is told to stop, not taken for a stranger.
#[test]
fn ended_work_is_remembered_after_it_leaves_memory() {
    let mut core = core_with_world();
    let (mission, task) = nav_mission_to("B");
    let mission_uuid = mission.id().as_uuid();
    core.submit_mission(mission).unwrap();
    core.cancel_mission(mission_uuid).unwrap();
    core.retire_finished(&[]);
    assert_eq!(core.robot_of_task(task), None);

    let robot = Uuid::new_v4();
    let mut on_it = input(robot, 0.0, 0.0, false);
    on_it.reported_task = Some(task);
    let decision = core.begin_tick(&[on_it]);
    assert!(stop_sent(&decision, robot, task));
    assert_eq!(task_mismatch(&core, robot), None);
}

/// A robot standing off the route network gets a standing control alarm and
/// no work; once its reported position is back, the alarm clears on its own
/// and the work that waited goes out.
#[test]
fn a_robot_off_the_graph_is_alarmed_and_held_until_it_returns() {
    let mut core = core_with_world();
    let (mission, _) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let robot = Uuid::new_v4();

    // The line world runs along y = 0; 3 m off is past the 1 m default.
    let decision = core.begin_tick(&[input(robot, 5.0, 3.0, true)]);
    assert!(decision.dispatches.is_empty(), "no work from off the graph");
    let alarm = off_graph_alarm(&core, robot).expect("an off-graph alarm stands");
    assert_eq!(alarm.origin, AlarmOrigin::Control);
    assert_eq!(alarm.grade, AlarmGrade::Warning);

    // Back on the link itself: half a metre beside it is on the graph, but a
    // robot there would cross open ground to join the link.
    let decision = core.begin_tick(&[input(robot, 5.0, 0.05, true)]);
    assert!(off_graph_alarm(&core, robot).is_none(), "back on the graph");
    assert_eq!(decision.dispatches.len(), 1, "the waiting work goes out");
}

/// A silent robot gets a standing control alarm and no work; heard from
/// again, the alarm clears on its own and the waiting work goes out.
#[test]
fn a_silent_robot_is_alarmed_and_held_until_it_reports_again() {
    let mut core = core_with_world();
    let (mission, _) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let robot = Uuid::new_v4();

    let decision = core.begin_tick(&[silent(robot)]);
    assert!(decision.dispatches.is_empty(), "no work for a silent robot");
    let alarm = comms_lost_alarm(&core, robot).expect("a comms-lost alarm stands");
    assert_eq!(alarm.origin, AlarmOrigin::Control);
    assert_eq!(alarm.grade, AlarmGrade::Warning);

    let decision = core.begin_tick(&[input(robot, 5.0, 0.0, true)]);
    assert!(comms_lost_alarm(&core, robot).is_none(), "heard from again");
    assert_eq!(decision.dispatches.len(), 1, "the waiting work goes out");
}

/// A robot heard again but not yet steadily keeps its comms alarm and gets
/// no work: a link flickering at the threshold would otherwise clear and
/// raise the alarm on every report and hand work to a robot about to drop.
#[test]
fn a_robot_heard_again_keeps_its_alarm_and_gets_no_work_until_it_settles() {
    let mut core = core_with_world();
    let (mission, _) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let robot = Uuid::new_v4();
    core.begin_tick(&[silent(robot)]);
    assert!(comms_lost_alarm(&core, robot).is_some());

    let mut settling = input(robot, 5.0, 0.0, false);
    settling.settling = true;
    let decision = core.begin_tick(&[settling]);
    assert!(
        comms_lost_alarm(&core, robot).is_some(),
        "cleared on the first report after the silence"
    );
    assert!(decision.dispatches.is_empty(), "work for a settling robot");

    let decision = core.begin_tick(&[input(robot, 5.0, 0.0, true)]);
    assert!(comms_lost_alarm(&core, robot).is_none(), "heard steadily");
    assert_eq!(decision.dispatches.len(), 1, "the waiting work goes out");
}

/// A robot silent past the danger threshold while it holds work has its
/// alarm turned Danger and keeps the work; one that went silent holding
/// nothing stays at Warning however long it is gone.
#[test]
fn a_robot_silent_past_the_danger_threshold_holding_work_is_alarmed_danger() {
    let mut core = core_with_world();
    core.set_comms_danger_after_ms(1_000);
    let (mission, task) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let holder = Uuid::new_v4();
    let idle = Uuid::new_v4();
    let decision = core.begin_tick(&[input(holder, 0.0, 0.0, true), input(idle, 5.0, 0.0, false)]);
    assert_eq!(decision.dispatches.len(), 1, "{decision:?}");
    core.confirm_dispatch(task, holder);
    core.finish_tick();

    let ticks = usize::try_from(1_000 / DEFAULT_TICK_DT_MS).expect("a small count");
    for _ in 0..ticks {
        core.begin_tick(&[silent(holder), silent(idle)]);
        core.finish_tick();
    }
    let grade = |core: &FleetCore, robot| comms_lost_alarm(core, robot).map(|a| a.grade);
    assert_eq!(grade(&core, holder), Some(AlarmGrade::Warning), "early");

    core.begin_tick(&[silent(holder), silent(idle)]);
    core.finish_tick();
    let alarm = comms_lost_alarm(&core, holder).expect("an alarm stands");
    assert_eq!(alarm.grade, AlarmGrade::Danger);
    assert_eq!(
        alarm.params.get("variant").map(String::as_str),
        Some("holding")
    );
    assert_eq!(
        grade(&core, idle),
        Some(AlarmGrade::Warning),
        "holds nothing"
    );
    assert_eq!(core.robot_of_task(task), Some(holder), "the work stays");
}

/// A refused system reset is noted once, with its reason, however many ticks
/// see it; another refusal of the boot, or the same count on a later boot, is
/// a new one. None stands as an alarm.
#[test]
fn a_refused_system_reset_is_noted_once_with_its_reason_and_stands_as_no_alarm() {
    use probe_fleet_interface::SystemResetRefusalReason as Reason;
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    for _ in 0..2 {
        core.begin_tick(&[refusing(robot, "b1", 1, Reason::Moving)]);
        core.finish_tick();
    }
    let notes = noted(&core, SYSTEM_RESET_REFUSED_CODE, robot);
    assert_eq!(notes.len(), 1, "noted once");
    assert_eq!(notes[0]["variant"], "moving");

    core.begin_tick(&[refusing(robot, "b1", 2, Reason::Unknown)]);
    core.finish_tick();
    core.begin_tick(&[refusing(robot, "b2", 1, Reason::NoAgent)]);
    core.finish_tick();
    let variants: Vec<String> = noted(&core, SYSTEM_RESET_REFUSED_CODE, robot)
        .into_iter()
        .map(|mut params| params.remove("variant").unwrap_or_default())
        .collect();
    assert_eq!(variants, ["moving", "unknown", "no_agent"]);
    assert!(
        !core
            .active_alarms()
            .any(|a| a.code.as_str() == SYSTEM_RESET_REFUSED_CODE),
        "no alarm stands"
    );
}

/// A system reset the robot took is noted once per boot however many frames
/// carry its ending, and again for a later boot's. None stands as an alarm.
#[test]
fn a_system_reset_is_noted_once_per_boot() {
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    let on = |boot: &str, ending: bool| {
        let mut said = input(robot, 5.0, 0.0, true);
        said.handover.report.boot_id = Some(boot.to_owned());
        said.ending_for_system_reset = ending;
        said
    };
    core.begin_tick(&[on("b1", false)]);
    core.finish_tick();
    assert!(noted(&core, SYSTEM_RESET_CODE, robot).is_empty());
    for _ in 0..3 {
        core.begin_tick(&[on("b1", true)]);
        core.finish_tick();
    }
    assert_eq!(noted(&core, SYSTEM_RESET_CODE, robot).len(), 1, "once");
    core.begin_tick(&[on("b2", false)]);
    core.finish_tick();
    core.begin_tick(&[on("b2", true)]);
    core.finish_tick();
    assert_eq!(noted(&core, SYSTEM_RESET_CODE, robot).len(), 2, "per boot");
    assert!(
        !core
            .active_alarms()
            .any(|a| a.code.as_str() == SYSTEM_RESET_CODE),
        "no alarm stands"
    );
}

/// A tripped robot is given no work, so an alarm stands on it while the
/// breaker holds and comes down once it is cleared, by a person while the
/// robot is silent too. Heard again, it stays down unless the robot fails anew.
#[test]
fn a_tripped_robot_has_an_alarm_standing_until_its_breaker_clears() {
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    let on = |core: &FleetCore| {
        core.active_alarms()
            .any(|a| a.code.as_str() == BREAKER_TRIPPED_CODE && a.source == robot.to_string())
    };

    core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    assert!(!on(&core));

    let mut tripped = input(robot, 0.0, 0.0, false);
    tripped.tripped = true;
    core.begin_tick(&[tripped.clone()]);
    assert!(on(&core));

    let mut quiet = tripped.clone();
    quiet.silent = true;
    core.begin_tick(std::slice::from_ref(&quiet));
    assert!(on(&core), "silent");
    quiet.tripped = false;
    core.begin_tick(&[quiet]);
    assert!(!on(&core), "released");

    core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    assert!(!on(&core), "heard again");
    core.begin_tick(&[tripped]);
    assert!(on(&core), "it failed its work again");
    core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    assert!(!on(&core));
}

/// A clock past the error tolerance is reported once a second frame agrees,
/// at the level both reach, and clears with a frame inside the tolerance.
/// It does not hold the robot back at once: a frame held up on its way reads
/// as that far off, and Solution resyncs a host that is.
#[test]
fn a_robot_whose_clock_is_off_is_reported_and_keeps_taking_work_at_first() {
    let mut core = core_with_world();
    let (mission, task) = nav_mission_to("M");
    core.submit_mission(mission).unwrap();
    let robot = Uuid::new_v4();

    let first = core.begin_tick(&[clocked(robot, 10_000, 6_000)]);
    core.finish_tick();
    assert_eq!(first.dispatches.len(), 1, "not yet held back");
    assert_eq!(first.dispatches[0].task_uuid, task);
    assert!(
        standing(&core, CLOCK_OFF_CODE, robot).is_none(),
        "one frame"
    );

    core.begin_tick(&[clocked(robot, 11_000, 6_000)]);
    core.finish_tick();
    let alarm = standing(&core, CLOCK_OFF_CODE, robot).expect("two frames");
    assert_eq!(alarm.grade, AlarmGrade::Warning);
    assert_eq!(alarm.params["variant"], "error");
    assert_eq!(alarm.params["offset_ms"], "6000");

    core.begin_tick(&[clocked(robot, 12_000, -2_000)]);
    core.finish_tick();
    let alarm = standing(&core, CLOCK_OFF_CODE, robot).expect("still off");
    assert_eq!(alarm.grade, AlarmGrade::Caution);
    assert_eq!(alarm.params["variant"], "warn");

    core.begin_tick(&[clocked(robot, 13_000, 0)]);
    assert!(standing(&core, CLOCK_OFF_CODE, robot).is_none());
}

/// One frame that waited on its way raises nothing: the next one, on time,
/// says the clock is right.
#[test]
fn one_late_frame_raises_no_clock_alarm() {
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    core.begin_tick(&[clocked(robot, 10_000, -1_500)]);
    core.finish_tick();
    core.begin_tick(&[clocked(robot, 11_000, 20)]);
    core.finish_tick();
    assert!(standing(&core, CLOCK_OFF_CODE, robot).is_none());
    core.begin_tick(&[clocked(robot, 12_000, -1_500)]);
    core.finish_tick();
    assert!(
        standing(&core, CLOCK_OFF_CODE, robot).is_none(),
        "a late frame after one on time"
    );
}

/// `+09:00` for nine hours east, `-03:30` for three and a half west.
#[test]
fn utc_offsets_read_as_a_person_writes_them() {
    assert_eq!(utc_offset_text(32_400), "+09:00");
    assert_eq!(utc_offset_text(-12_600), "-03:30");
    assert_eq!(utc_offset_text(0), "+00:00");
}

/// A robot too near a switched-off link's start to stop short of it drives
/// on: nothing is cancelled, and its passing is noted once.
#[test]
fn a_robot_too_near_a_switched_off_link_drives_on_and_it_is_noted_once() {
    let mut core = detour_core();
    let robot = Uuid::new_v4();
    let task = driving_to_c(&mut core, robot, &input(robot, 0.0, 0.0, true));
    core.take_events();
    // Heading for B, 0.3 m short of it at 1 m/s.
    let near = RobotInput {
        route_next: Some(2),
        reported_executing: Some(task),
        drive: crate::drive_shadow::DriveNow {
            speed: 1.0,
            decel: Some(0.5),
            ..crate::drive_shadow::DriveNow::default()
        },
        ..input(robot, 19.7, 0.0, false)
    };
    core.set_overrides(Overrides::from_wire([("link", "BC", false)]));
    for _ in 0..2 {
        let decision = core.begin_tick(std::slice::from_ref(&near));
        assert!(!cancels(&decision, robot), "{:?}", decision.interrupts);
        core.finish_tick();
    }
    let noted = core
        .take_events()
        .iter()
        .filter(|e| {
            matches!(e, ProbeEvent::AlarmRaised { alarm_code, standing: false, .. }
                if alarm_code == SWITCHED_OFF_PASSED_CODE)
        })
        .count();
    assert_eq!(noted, 1);

    // Standing still at B, it has not set off on B → C: it is turned.
    let standing = RobotInput {
        route_next: Some(3),
        ..input(robot, 20.0, 0.0, false)
    };
    let decision = core.begin_tick(std::slice::from_ref(&standing));
    assert!(cancels(&decision, robot), "{:?}", decision.interrupts);
}

/// A fleet condition stands until it is cleared; a one-off fleet fact is
/// noted and stands as nothing.
#[test]
fn a_fleet_condition_stands_and_a_fleet_fact_is_only_noted() {
    let mut core = core_with_world();
    core.stand_fleet_alarm(
        "fleet_standby_lost",
        Some(("m".to_owned(), BTreeMap::new())),
    );
    assert!(
        core.active_alarms()
            .any(|a| a.code.as_str() == "fleet_standby_lost")
    );
    core.stand_fleet_alarm("fleet_standby_lost", None);
    assert_eq!(core.active_alarms().count(), 0);
    assert!(cleared(&core, "fleet_standby_lost"));

    let text = Some(("m".to_owned(), BTreeMap::new()));
    core.stand_fleet_alarm_at(AlarmGrade::Danger, "fleet_pair_both_drive", text);
    let grades: Vec<_> = core.active_alarms().map(|a| a.grade).collect();
    assert_eq!(grades, [AlarmGrade::Danger]);
    core.stand_fleet_alarm_at(AlarmGrade::Danger, "fleet_pair_both_drive", None);

    core.note_fleet_event("fleet_unclean_stop", "m".to_owned(), BTreeMap::new());
    assert_eq!(core.active_alarms().count(), 0);
    assert!(core.event_log().events().iter().any(|e| matches!(e,
        ProbeEvent::AlarmRaised { alarm_code, standing: false, .. }
            if alarm_code == "fleet_unclean_stop")));
}

/// Robots holding counters rows the Solution has not taken raise
/// `fleet_counters_untaken` with the counts, and it clears once none does.
#[test]
fn untaken_counters_rows_raise_and_clear_their_alarm() {
    use crate::fleet_core::CountersBacklog;
    let mut core = core_with_world();
    core.judge_counters_backlog(CountersBacklog::default());
    assert!(core.active_alarms().next().is_none(), "nothing piled up");

    core.judge_counters_backlog(CountersBacklog {
        robots: 2,
        most: 5_000,
        at_cap: 1,
        stale: false,
    });
    let alarm = core
        .active_alarms()
        .find(|a| a.code.as_str() == super::super::COUNTERS_UNTAKEN_CODE)
        .expect("raised");
    assert_eq!(alarm.grade, AlarmGrade::Warning);
    assert_eq!(alarm.origin, AlarmOrigin::Control);
    assert_eq!(alarm.source, "fleet");
    assert_eq!(alarm.params.get("robots").map(String::as_str), Some("2"));
    assert_eq!(alarm.params.get("most").map(String::as_str), Some("5000"));
    assert_eq!(alarm.params.get("at_cap").map(String::as_str), Some("1"));

    core.judge_counters_backlog(CountersBacklog::default());
    assert!(
        core.active_alarms()
            .all(|a| a.code.as_str() != super::super::COUNTERS_UNTAKEN_CODE),
        "cleared"
    );
    assert!(cleared(&core, super::super::COUNTERS_UNTAKEN_CODE));
}

/// While the alarm stands, new counts replace its params and raise no second
/// event: the manager refreshes an alarm of the same grade without a
/// transition.
#[test]
fn a_standing_untaken_counters_alarm_takes_the_new_counts_without_a_new_event() {
    use crate::fleet_core::CountersBacklog;
    let raised = |core: &super::super::FleetCore| {
        core.event_log()
            .events()
            .iter()
            .filter(|e| {
                matches!(e, ProbeEvent::AlarmRaised { alarm_code, .. }
                    if alarm_code == super::super::COUNTERS_UNTAKEN_CODE)
            })
            .count()
    };
    let mut core = core_with_world();
    core.judge_counters_backlog(CountersBacklog {
        robots: 1,
        most: 1_000,
        at_cap: 0,
        stale: false,
    });
    assert_eq!(raised(&core), 1);
    core.judge_counters_backlog(CountersBacklog {
        robots: 3,
        most: 5_000,
        at_cap: 2,
        stale: false,
    });
    let alarm = core
        .active_alarms()
        .find(|a| a.code.as_str() == super::super::COUNTERS_UNTAKEN_CODE)
        .expect("still standing");
    assert_eq!(alarm.params.get("robots").map(String::as_str), Some("3"));
    assert_eq!(alarm.params.get("most").map(String::as_str), Some("5000"));
    assert_eq!(alarm.params.get("at_cap").map(String::as_str), Some("2"));
    assert_eq!(raised(&core), 1, "no second raise event");
}

/// Counts carried over from the last count that succeeded say so, so the
/// console can tell them from counts of now.
#[test]
fn untaken_counters_counts_from_a_failed_count_are_marked_stale() {
    use crate::fleet_core::CountersBacklog;
    let mut core = core_with_world();
    let stale_of = |core: &super::super::FleetCore| {
        core.active_alarms()
            .find(|a| a.code.as_str() == super::super::COUNTERS_UNTAKEN_CODE)
            .and_then(|a| a.params.get("stale").cloned())
    };
    let backlog = CountersBacklog {
        robots: 1,
        most: 1_500,
        at_cap: 0,
        stale: false,
    };
    core.judge_counters_backlog(backlog);
    assert_eq!(stale_of(&core).as_deref(), Some("false"));
    core.judge_counters_backlog(CountersBacklog {
        stale: true,
        ..backlog
    });
    assert_eq!(stale_of(&core).as_deref(), Some("true"));
}

/// The next report of `robot`, over `medium` with a signal of `dbm`.
fn over_link(last: &mut RobotInput, signal: Option<(LinkMedium, i32)>) -> RobotInput {
    last.handover.heard_count += 1;
    last.signal = signal;
    last.clone()
}

/// Has `core` hear `robot` once each second for `secs` seconds with `signal`.
fn hears_for(
    core: &mut FleetCore,
    robot: &mut RobotInput,
    signal: Option<(LinkMedium, i32)>,
    secs: u64,
) {
    for _ in 0..secs * 1_000 / DEFAULT_TICK_DT_MS {
        core.begin_tick(&[over_link(robot, signal)]);
    }
}

/// A signal below its link's threshold for the time the site set stands one Warning
/// that names the link, the signal and the place; it holds within the margin and
/// clears above it. A shorter dip raises none, and nothing is asked of the robot.
#[test]
fn a_signal_weak_for_a_while_stands_a_warning_until_it_is_clear_of_the_threshold() {
    for (medium, threshold, variant) in [
        (LinkMedium::Wifi, -75, "wifi"),
        (LinkMedium::Cellular, -110, "cellular"),
    ] {
        let id = Uuid::new_v4();
        let mut core = core_with_world();
        let mut robot = input(id, 0.0, 0.0, true);
        let said = |dbm: i32| Some((medium, dbm));

        hears_for(&mut core, &mut robot, said(threshold - 1), 9);
        hears_for(&mut core, &mut robot, said(threshold), 1);
        hears_for(&mut core, &mut robot, said(threshold - 1), 9);
        assert!(
            standing(&core, LINK_WEAK_CODE, id).is_none(),
            "{variant}: dips"
        );

        hears_for(&mut core, &mut robot, said(threshold - 1), 2);
        let alarm = standing(&core, LINK_WEAK_CODE, id).expect("weak for ten seconds");
        assert_eq!(alarm.grade, AlarmGrade::Warning);
        assert_eq!(alarm.params["variant"], variant);
        assert_eq!(alarm.params["signal_dbm"], (threshold - 1).to_string());
        assert_eq!(alarm.params["threshold_dbm"], threshold.to_string());
        assert_eq!(alarm.params["node"], "A");

        hears_for(&mut core, &mut robot, said(threshold + 5), 20);
        assert!(
            standing(&core, LINK_WEAK_CODE, id).is_some(),
            "{variant}: in the margin"
        );
        let raised = event_names(&core)
            .iter()
            .filter(|name| **name == "AlarmRaised")
            .count();
        assert_eq!(raised, 1, "{variant}: raised once");
        hears_for(&mut core, &mut robot, said(threshold + 6), 1);
        assert!(
            standing(&core, LINK_WEAK_CODE, id).is_none(),
            "{variant}: clear of it"
        );
    }
}

/// A robot that says no signal is not judged. One that leaves it out for a moment is
/// judged as before, and its alarm goes once it has not said it for as long as the
/// alarm took to stand. On another kind of link the count starts anew.
#[test]
fn a_signal_not_said_raises_nothing_and_ends_the_alarm_only_after_a_while() {
    let id = Uuid::new_v4();
    let mut core = core_with_world();
    let mut robot = input(id, 0.0, 0.0, true);
    hears_for(&mut core, &mut robot, None, 30);
    assert!(standing(&core, LINK_WEAK_CODE, id).is_none(), "never said");

    let weak = Some((LinkMedium::Wifi, -85));
    hears_for(&mut core, &mut robot, weak, 6);
    hears_for(&mut core, &mut robot, None, 1);
    hears_for(&mut core, &mut robot, weak, 6);
    assert!(
        standing(&core, LINK_WEAK_CODE, id).is_some(),
        "one report short"
    );
    hears_for(&mut core, &mut robot, None, 9);
    assert!(
        standing(&core, LINK_WEAK_CODE, id).is_some(),
        "not said for a while"
    );
    hears_for(&mut core, &mut robot, None, 3);
    assert!(
        standing(&core, LINK_WEAK_CODE, id).is_none(),
        "said no more"
    );

    hears_for(&mut core, &mut robot, weak, 11);
    assert!(standing(&core, LINK_WEAK_CODE, id).is_some());
    let cellular = Some((LinkMedium::Cellular, -115));
    hears_for(&mut core, &mut robot, cellular, 9);
    assert!(
        standing(&core, LINK_WEAK_CODE, id).is_none(),
        "another link"
    );
    hears_for(&mut core, &mut robot, cellular, 2);
    assert!(standing(&core, LINK_WEAK_CODE, id).is_some());
}

/// The last report of a robot that has gone quiet says nothing new, however long it is
/// read: the alarm neither comes of it nor stands beside the comms alarm. Heard again,
/// the robot is judged once its reports come steadily.
#[test]
fn a_robot_out_of_contact_has_its_comms_alarm_and_no_weak_signal_beside_it() {
    let id = Uuid::new_v4();
    let mut core = core_with_world();
    let mut robot = input(id, 0.0, 0.0, true);
    let weak = Some((LinkMedium::Wifi, -85));
    let tick = |core: &mut FleetCore, robot: &RobotInput, secs: u64| {
        for _ in 0..secs * 1_000 / DEFAULT_TICK_DT_MS {
            core.begin_tick(std::slice::from_ref(robot));
        }
    };
    hears_for(&mut core, &mut robot, weak, 1);
    tick(&mut core, &robot, 30);
    assert!(
        standing(&core, LINK_WEAK_CODE, id).is_none(),
        "one report is no while"
    );

    hears_for(&mut core, &mut robot, weak, 11);
    assert!(standing(&core, LINK_WEAK_CODE, id).is_some());
    robot.silent = true;
    robot.available = false;
    tick(&mut core, &robot, 1);
    assert!(comms_lost_alarm(&core, id).is_some());
    assert!(
        standing(&core, LINK_WEAK_CODE, id).is_none(),
        "the comms alarm says it"
    );

    robot.silent = false;
    robot.settling = true;
    hears_for(&mut core, &mut robot, weak, 20);
    assert!(comms_lost_alarm(&core, id).is_some());
    assert!(
        standing(&core, LINK_WEAK_CODE, id).is_none(),
        "still settling"
    );
    robot.settling = false;
    hears_for(&mut core, &mut robot, weak, 11);
    assert!(comms_lost_alarm(&core, id).is_none());
    assert!(standing(&core, LINK_WEAK_CODE, id).is_some());
}

/// A fleet started again holds no weak-signal alarm of the run before: the robot has it
/// again once its reports to this run said a weak signal for as long.
#[test]
fn a_weak_signal_alarm_does_not_outlive_a_restart() {
    let id = Uuid::new_v4();
    let weak = Some((LinkMedium::Wifi, -85));
    let mut core = core_with_world();
    let mut robot = input(id, 0.0, 0.0, true);
    hears_for(&mut core, &mut robot, weak, 11);
    assert!(standing(&core, LINK_WEAK_CODE, id).is_some());

    let kept = through_the_ledger(&core, std::slice::from_ref(&robot));
    let mut next = core_with_world();
    next.restore(kept);
    let registered = RobotInput {
        heard: false,
        signal: None,
        ..robot.clone()
    };
    next.begin_tick(&[registered]);
    assert!(
        standing(&next, LINK_WEAK_CODE, id).is_none(),
        "not heard yet"
    );
    hears_for(&mut next, &mut robot, weak, 9);
    assert!(
        standing(&next, LINK_WEAK_CODE, id).is_none(),
        "counted anew"
    );
    hears_for(&mut next, &mut robot, weak, 2);
    assert!(standing(&next, LINK_WEAK_CODE, id).is_some());
}

/// The thresholds and the time are the site's, read on the next report.
#[test]
fn the_weak_signal_alarm_goes_by_what_the_site_set() {
    let id = Uuid::new_v4();
    let mut core = core_with_world();
    let mut robot = input(id, 0.0, 0.0, true);
    let said = Some((LinkMedium::Wifi, -70));
    hears_for(&mut core, &mut robot, said, 20);
    assert!(
        standing(&core, LINK_WEAK_CODE, id).is_none(),
        "above the default"
    );
    core.set_link_notes(LinkNotes {
        weak_wifi_dbm: -65,
        weak_after_secs: 3,
        ..LinkNotes::default()
    });
    hears_for(&mut core, &mut robot, said, 4);
    assert!(standing(&core, LINK_WEAK_CODE, id).is_some());
    core.set_link_notes(LinkNotes::default());
    hears_for(&mut core, &mut robot, Some((LinkMedium::Wifi, -69)), 1);
    assert!(standing(&core, LINK_WEAK_CODE, id).is_none());
}
