use probe_fleet_interface::{
    AlarmGrade, AlarmRecovery, ReportedAlarm, RobotRunState, RobotStateUpdated, StopKeeps,
};

use super::*;

const STANDING: Seen = Seen {
    heard: true,
    stopped: false,
    paused: true,
    automatic: true,
    dated: false,
};
const STOPPED: Seen = Seen {
    stopped: true,
    paused: false,
    ..STANDING
};
const FREE: Seen = Seen {
    paused: false,
    ..STANDING
};

/// The release of one robot over a time the test tells.
struct Asking {
    release: Release,
    now: Instant,
}

impl Asking {
    fn new() -> Self {
        Self {
            release: Release::default(),
            now: Instant::now(),
        }
    }

    fn next(&mut self, stage: Stage, seen: Seen) -> Option<Tell> {
        self.release.next(stage, seen, self.now)
    }

    fn pass(&mut self, time: Duration) -> &mut Self {
        self.now += time;
        self
    }

    fn answers(&mut self, answer: ReleaseAnswer) {
        self.release.receipt = Some(ReleaseReceipt::answered(answer));
    }
}

/// Asked once the stop is released, again while it does not answer, and no more once it let
/// go; what it reports stopped by after that is not the fleet's to release.
#[test]
fn a_robot_is_asked_until_it_lets_go_of_the_stop() {
    let mut asking = Asking::new();
    assert_eq!(asking.next(Stage::Stopped(1), STOPPED), None);
    let released = Stage::Released(1);
    assert_eq!(asking.next(released, STOPPED), Some(Tell::Release));
    assert_eq!(asking.next(released, STOPPED), None, "on its way");
    asking.pass(ASK_AGAIN);
    assert_eq!(asking.next(released, STOPPED), Some(Tell::Release));
    asking.answers(ReleaseAnswer::Taken);
    for stage in [released, Stage::Resumed(1)] {
        for seen in [STANDING, STOPPED] {
            asking.pass(ASK_REFUSED_AGAIN);
            assert_eq!(asking.next(stage, seen), None, "{stage:?} {seen:?}");
        }
    }
    // The next stop of the fleet's is.
    assert_eq!(
        asking.next(Stage::Released(2), STOPPED),
        Some(Tell::Release)
    );
}

/// One that refuses is asked again, seldom: a person may have cleared what kept it.
#[test]
fn a_robot_that_refused_is_asked_again() {
    let mut asking = Asking::new();
    let released = Stage::Released(1);
    asking.next(released, STOPPED);
    asking.answers(ReleaseAnswer::Refused(Some(StopKeeps::EstopInput)));
    asking.pass(ASK_AGAIN);
    assert_eq!(asking.next(released, STOPPED), None);
    asking.pass(ASK_REFUSED_AGAIN);
    assert_eq!(asking.next(released, STOPPED), Some(Tell::Release));
}

/// Let out at the vehicle or never stopped, a robot is held until the resume, unless a
/// person has it. After the resume it is not told to stand.
#[test]
fn a_robot_let_out_early_is_held_until_the_resume() {
    let mut asking = Asking::new();
    let released = Stage::Released(1);
    assert_eq!(asking.next(released, FREE), Some(Tell::Release));
    asking.answers(ReleaseAnswer::Refused(None));
    let by_hand = Seen {
        automatic: false,
        ..FREE
    };
    asking.pass(ASK_AGAIN);
    assert_eq!(asking.next(released, by_hand), None);
    assert_eq!(asking.next(released, FREE), Some(Tell::Hold));
    assert_eq!(asking.next(released, FREE), None, "on its way");
    asking.pass(ASK_AGAIN);
    assert_eq!(asking.next(Stage::Resumed(1), FREE), None);

    let mut asking = Asking::new();
    assert_eq!(asking.next(Stage::Resumed(3), FREE), None);
    assert!(asking.release.so_far().said.is_some(), "nothing to ask");
}

/// A robot not heard is asked once it is, also after the resume, and so is one that stands in
/// a pause when a fleet starts anew.
#[test]
fn a_robot_that_was_away_is_asked_once_it_is_heard() {
    let away = Seen {
        heard: false,
        ..STOPPED
    };
    for seen in [STOPPED, STANDING] {
        let mut asking = Asking::new();
        assert_eq!(asking.next(Stage::Released(1), away), None);
        assert_eq!(asking.next(Stage::Resumed(1), away), None);
        assert_eq!(asking.next(Stage::Resumed(1), seen), Some(Tell::Release));
    }
}

fn robot(change: impl FnOnce(&mut RobotStateUpdated)) -> RobotSnapshot {
    let id = Uuid::from_u128(1);
    let mut state = RobotStateUpdated::new(id, 0.0, 0.0, 0.0, RobotRunState::Idle);
    state.paused = true;
    change(&mut state);
    let mut robot = RobotSnapshot::initial(id);
    robot.apply_state(&state);
    robot
}

fn alarm(code: &str) -> ReportedAlarm {
    ReportedAlarm {
        code: code.to_owned(),
        grade: AlarmGrade::Emergency,
        message: String::new(),
        recovery: AlarmRecovery::Manual,
        blocks_work: None,
        category: None,
        params: std::collections::BTreeMap::new(),
    }
}

fn stopped_by(code: &str) -> RobotSnapshot {
    robot(|r| {
        r.fault = RobotFaultState::EmergencyStop;
        r.paused = false;
        r.alarms = vec![alarm(code)];
    })
}

/// The robot of a released stop as the tick judges it at the time `at` after it was first
/// asked, having `said` what it did a moment ago.
fn judge(
    robot: &RobotSnapshot,
    resumed: bool,
    said: Option<ReleaseAnswer>,
    at: Duration,
) -> Judged {
    let asked = Instant::now();
    let now = asked + at;
    View {
        robot,
        resumed,
        release: Released {
            stop: 1,
            asked: Some(asked),
            said: said.map(|answer| (answer, asked)),
        },
        held_by: None,
        may_go_since: Some(asked),
        now,
    }
    .judge()
}

const SOON: Duration = Duration::from_secs(1);

/// What a person has to see to at the robot keeps it standing before the resume and after it,
/// by its own reason.
#[test]
fn a_robot_a_person_must_go_to_stays_and_says_why() {
    use StandReason as Why;
    let taken = Some(ReleaseAnswer::Taken);
    let refused = |keeps| Some(ReleaseAnswer::Refused(keeps));
    let requested = "ESTOP_REQUESTED";
    let cases: Vec<(RobotSnapshot, Option<ReleaseAnswer>, Duration, Why)> = vec![
        (
            robot(|r| r.mode = RobotModeState::Manual),
            taken,
            SOON,
            Why::NotAutomatic,
        ),
        (
            robot(|r| r.mode = RobotModeState::Maintenance),
            taken,
            SOON,
            Why::NotAutomatic,
        ),
        (
            robot(|r| r.alarms = vec![alarm(PAUSED_AT_ROBOT)]),
            taken,
            SOON,
            Why::PausedAtRobot,
        ),
        (
            robot(|r| r.fault = RobotFaultState::Fault),
            taken,
            SOON,
            Why::Fault,
        ),
        (
            stopped_by(requested),
            refused(Some(StopKeeps::EstopInput)),
            SOON,
            Why::EstopInput,
        ),
        (
            stopped_by(requested),
            refused(Some(StopKeeps::HwProtective)),
            SOON,
            Why::HwProtective,
        ),
        (
            stopped_by(requested),
            refused(Some(StopKeeps::Fault)),
            SOON,
            Why::Fault,
        ),
        // One that does not know the request, and one that does not answer.
        (
            stopped_by(requested),
            refused(None),
            SOON,
            Why::ReleaseRefused,
        ),
        (
            stopped_by(requested),
            None,
            ANSWER_WITHIN,
            Why::ReleaseRefused,
        ),
        // It let go of the fleet's stop and is stopped by something else.
        (stopped_by(requested), taken, SEEN_WITHIN, Why::Fault),
        (
            stopped_by("INTERLOCK_ESTOP_INPUT"),
            taken,
            SEEN_WITHIN,
            Why::EstopInput,
        ),
        (
            stopped_by("VDA5050_EMERGENCY_STOPPED"),
            taken,
            SOON,
            Why::EstopInput,
        ),
    ];
    for (robot, said, at, why) in cases {
        for resumed in [false, true] {
            let judged = judge(&robot, resumed, said, at);
            assert_eq!(judged, Judged::kept(Some(why)), "{said:?} {resumed}");
            assert!(!why.passes());
        }
    }
    let mut away = robot(|_| {});
    away.silent = true;
    for resumed in [false, true] {
        let judged = judge(&away, resumed, taken, SOON);
        assert_eq!(judged, Judged::kept(Some(StandReason::Offline)));
    }
}

/// Before the resume a robot that let go of the stop, or is at it, stands for the resume
/// alone, and nothing may set it going.
#[test]
fn before_the_resume_a_robot_stands_and_nothing_sets_it_going() {
    for (robot, said) in [
        (robot(|_| {}), Some(ReleaseAnswer::Taken)),
        (robot(|r| r.paused = false), Some(ReleaseAnswer::Taken)),
        (
            robot(|r| r.field_violation = true),
            Some(ReleaseAnswer::Taken),
        ),
        (stopped_by("ESTOP_REQUESTED"), None),
        (stopped_by("ESTOP_REQUESTED"), Some(ReleaseAnswer::Taken)),
    ] {
        assert_eq!(judge(&robot, false, said, SOON), Judged::kept(None));
    }
}

/// After the resume a robot is told to go on once it let go of the stop. It counts as
/// standing while something is in its field or the word is on its way, and as going on once
/// it holds no pause; one that never heeds the word is said not to.
#[test]
fn after_the_resume_a_robot_goes_on_by_itself() {
    use StandReason as Why;
    let taken = Some(ReleaseAnswer::Taken);
    let stands = robot(|_| {});
    assert_eq!(
        judge(&stands, true, taken, SOON),
        Judged::goes_on(Why::Traffic)
    );
    assert_eq!(
        judge(&stands, true, None, SOON),
        Judged::kept(Some(Why::Traffic)),
        "not before it let go of the stop"
    );
    assert_eq!(
        judge(&stopped_by("ESTOP_REQUESTED"), true, taken, SOON),
        Judged::kept(Some(Why::Traffic)),
        "its report may be older than its answer"
    );
    assert_eq!(
        judge(&stands, true, taken, ANSWER_WITHIN),
        Judged::goes_on(Why::ReleaseRefused)
    );
    let went_on = Judged {
        reason: None,
        kept: false,
        went_on: true,
    };
    for paused in [true, false] {
        let blocked = robot(|r| {
            r.paused = paused;
            r.field_violation = true;
        });
        for at in [SOON, ANSWER_WITHIN] {
            let judged = judge(&blocked, true, taken, at);
            assert_eq!(judged, Judged::goes_on(Why::FieldOccupied), "{paused}");
        }
    }
    let goes = robot(|r| r.paused = false);
    assert_eq!(judge(&goes, true, taken, SOON), went_on);
    let on_its_way = |velocity| {
        robot(|r| {
            r.paused = false;
            r.field_violation = true;
            r.run_state = RobotRunState::Navigating;
            r.velocity = velocity;
        })
    };
    assert_eq!(judge(&on_its_way(0.3), true, taken, SOON), went_on);
    for stands in [0.0, 0.01, -0.01] {
        assert_eq!(
            judge(&on_its_way(stands), true, taken, SOON),
            Judged::goes_on(Why::FieldOccupied),
            "it took its work up again and its field keeps it where it is: {stands}"
        );
    }
}

/// What only a person ends keeps a robot standing past the clearing of its field: that is the
/// reason said, and nobody waits for it.
#[test]
fn a_pause_a_person_ends_is_not_said_to_pass_with_the_field() {
    let asked = Instant::now();
    let robot = robot(|r| r.field_violation = true);
    let view = View {
        robot: &robot,
        resumed: true,
        release: Released {
            stop: 1,
            asked: Some(asked),
            said: Some((ReleaseAnswer::Taken, asked)),
        },
        held_by: Some(PauseEnds::ByPerson),
        may_go_since: None,
        now: asked + SOON,
    };
    assert_eq!(view.judge(), Judged::goes_on(StandReason::Fault));
}
