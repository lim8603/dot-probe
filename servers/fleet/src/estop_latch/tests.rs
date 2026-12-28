use super::*;

const A: Uuid = Uuid::from_u128(0xA);
const B: Uuid = Uuid::from_u128(0xB);

fn admin() -> Person {
    Person {
        sub: "u1".into(),
        role: "administrator".into(),
    }
}

/// A latch of a fleet of the robots `A` and `B`.
fn latch() -> EstopLatch {
    let latch = EstopLatch::default();
    latch.add_robot(A);
    latch.add_robot(B);
    latch
}

fn stop_all(latch: &EstopLatch) -> Uuid {
    let cause = LatchCause::ImmediateStop {
        solution: "s1".into(),
    };
    latch.stop(StopScope::Fleet, cause, admin().into()).0
}

fn stop_one(latch: &EstopLatch, robot: Uuid) -> Uuid {
    let cause = LatchCause::RobotStoppedByPerson;
    latch.stop(StopScope::Robot(robot), cause, admin().into()).0
}

fn stored(scope: StopScope, released: Option<Deed>) -> Stored {
    Stored {
        stops: vec![StoredStop {
            id: Uuid::from_u128(7),
            scope,
            by: StoppedBy::unknown(),
            cause: LatchCause::Unknown,
            since_ms: 7,
            released,
            robots: BTreeSet::from([A, B]),
        }],
        ..Stored::default()
    }
}

fn done(at_ms: u64) -> Deed {
    Deed { by: admin(), at_ms }
}

/// An unread latch holds without being engaged; read, it holds only if a stop
/// was stored.
#[test]
fn an_unread_latch_holds_until_read() {
    let latch = latch();
    assert!(!latch.holds(), "nothing stored to read");
    latch.await_stored();
    assert!(latch.holds() && latch.holds_robot(A) && !latch.is_engaged());
    latch.mark_read();
    assert!(!latch.holds() && !latch.holds_robot(A));

    let latch = EstopLatch::default();
    latch.await_stored();
    latch.restore(stored(StopScope::Fleet, None));
    latch.mark_read();
    assert!(latch.holds() && latch.is_engaged());
}

/// The wait for the stored stops is timed from the first call to wait for
/// them, and ends with the read.
#[test]
fn an_unread_latch_counts_how_long_it_waited() {
    let latch = EstopLatch::default();
    assert_eq!(latch.unread_for(), None);
    latch.await_stored();
    let first = latch.unread_for().expect("waiting");
    std::thread::sleep(Duration::from_millis(5));
    latch.await_stored();
    assert!(latch.unread_for().expect("still waiting") > first);
    latch.mark_read();
    assert_eq!(latch.unread_for(), None);
}

/// A failed write stands until a write goes in.
#[test]
fn a_failed_write_stands_until_one_goes_in() {
    let latch = EstopLatch::default();
    assert!(!latch.is_not_kept());
    latch.note_saved(false);
    assert!(latch.is_not_kept());
    latch.note_saved(true);
    assert!(!latch.is_not_kept());
}

/// A robot is stopped, stands on once released, and is let go by the resume alone.
#[test]
fn a_release_ends_the_stop_and_only_the_resume_the_hold() {
    let latch = latch();
    assert_eq!(latch.stage_of(A), Stage::Clear);
    let id = stop_all(&latch);
    assert_eq!(latch.stage_of(A), Stage::Stopped(1));
    assert_eq!(latch.resume(admin()), Err(ResumeRefused::NotReleased));

    let none = Err(ReleaseRefused::NotEngaged);
    assert_eq!(latch.release(Some(Uuid::nil()), admin()), none);
    latch.release(Some(id), admin()).expect("in force");
    assert_eq!(latch.release(None, admin()), none, "already");
    assert!(!latch.is_engaged());
    assert_eq!(latch.stage_of(A), Stage::Released(1));
    assert!(latch.holds() && latch.holds_robot(A));

    latch.resume(admin()).expect("released");
    assert_eq!(latch.stage_of(A), Stage::Resumed(1));
    assert!(!latch.holds() && !latch.holds_robot(A));
    assert_eq!(latch.resume(admin()), Err(ResumeRefused::NothingReleased));
    latch.went_on(A, 2);
    assert_eq!(latch.stage_of(A), Stage::Resumed(1), "of another stop");
    latch.went_on(A, 1);
    assert_eq!(latch.stage_of(A), Stage::Clear);
    assert_eq!(latch.stage_of(B), Stage::Resumed(1));

    let state = latch.state();
    assert_eq!(state.released.map(|d| d.by), Some(admin()));
    assert_eq!(state.resumed.map(|d| d.by), Some(admin()));
}

/// One robot's stop holds that robot; beside a stop of the fleet, each is released on its
/// own, and a robot stands while either is in force.
#[test]
fn a_stop_of_one_robot_holds_it_alone() {
    let latch = latch();
    let one = stop_one(&latch, A);
    assert_eq!(latch.stage_of(A), Stage::Stopped(1));
    assert_eq!(latch.stage_of(B), Stage::Clear);
    assert!(latch.is_engaged() && !latch.holds() && !latch.state().fleet_stopped());

    let all = stop_all(&latch);
    assert_eq!(latch.stage_of(A), Stage::Stopped(2));
    latch.release(Some(all), admin()).unwrap();
    assert_eq!(latch.stage_of(A), Stage::Stopped(2), "its own stands");
    assert_eq!(latch.stage_of(B), Stage::Released(2));
    latch.resume(admin()).unwrap();
    assert_eq!(latch.stage_of(A), Stage::Stopped(1), "its own stands");
    assert_eq!(latch.stage_of(B), Stage::Resumed(2));
    assert_eq!(latch.resume(admin()), Err(ResumeRefused::NotReleased));
    latch.release(Some(one), admin()).unwrap();
    assert_eq!(latch.stage_of(A), Stage::Released(1));
    latch.resume(admin()).unwrap();
    assert_eq!(latch.stage_of(A), Stage::Resumed(1));
    assert_eq!(latch.stage_of(B), Stage::Resumed(2));
}

/// A stop of the whole fleet in force keeps every robot, also those of a stop released before.
#[test]
fn nobody_is_resumed_under_a_stop_of_the_whole_fleet() {
    let latch = latch();
    let one = stop_one(&latch, A);
    latch.release(Some(one), admin()).unwrap();
    stop_all(&latch);
    assert_eq!(latch.resume(admin()), Err(ResumeRefused::NotReleased));
    assert_eq!(latch.stage_of(A), Stage::Stopped(2));
}

/// A stop set again while one of the same scope is in force is that one, with its first
/// cause; set after a resume, it is another, and nothing is left to go on by the resume.
#[test]
fn a_stop_in_force_keeps_its_first_cause_and_a_later_one_outranks_the_resume() {
    let latch = latch();
    let first = stop_all(&latch);
    let (again, new) = latch.stop(StopScope::Fleet, LatchCause::Unknown, StoppedBy::unknown());
    assert_eq!((again, new), (first, false));
    let cause = latch.state().stops[0].cause.clone();
    assert_eq!(cause.code(), "immediate_stop");

    latch.release(None, admin()).unwrap();
    latch.resume(admin()).unwrap();
    stop_one(&latch, A);
    assert_eq!(latch.stage_of(A), Stage::Stopped(2));
    assert_eq!(latch.stage_of(B), Stage::Resumed(1));
    let all = stop_all(&latch);
    assert_ne!(all, first);
    assert_eq!(latch.stage_of(B), Stage::Stopped(3));
    assert_eq!(latch.state().owed().count(), 0);
}

/// What the database holds comes back at the stage it was left at, is not written again,
/// and undoes nothing this run did.
#[test]
fn what_is_read_back_only_adds_stops() {
    let latch = latch();
    latch.restore(stored(StopScope::Fleet, None));
    assert_eq!(latch.stage_of(A), Stage::Stopped(1));
    assert_eq!(latch.state().stops[0].since_ms, 7);
    assert_eq!(latch.next_unkept(), None, "nothing new to write");
    assert_eq!(latch.take_acts(), [], "nor to tell");
    // Released in this run: the same stop read late does not undo it.
    latch.release(None, admin()).expect("in force");
    latch.restore(stored(StopScope::Fleet, None));
    assert_eq!(latch.stage_of(A), Stage::Released(1));

    let latch = self::latch();
    latch.restore(Stored {
        owed: vec![B],
        released: Some(done(8)),
        resumed: Some(done(9)),
        ..stored(StopScope::Robot(A), Some(done(8)))
    });
    assert_eq!(latch.stage_of(A), Stage::Released(1));
    assert_eq!(latch.stage_of(B), Stage::Resumed(2));
    assert_eq!(latch.state().resumed, Some(done(9)));

    // Another stop set in this run before the read stands beside the stored one.
    let latch = self::latch();
    latch.await_stored();
    stop_one(&latch, A);
    latch.release(None, admin()).unwrap();
    assert_eq!(latch.resume(admin()), Err(ResumeRefused::Unread));
    latch.restore(stored(StopScope::Fleet, None));
    latch.mark_read();
    assert!(matches!(latch.stage_of(A), Stage::Stopped(_)));
    assert!(matches!(latch.stage_of(B), Stage::Stopped(_)));
}

/// Every change waits to be kept on its own, in order, however many come before the
/// writer gets to them.
#[test]
fn every_change_is_kept_in_order() {
    let latch = latch();
    let changes = latch.subscribe();
    let first = stop_all(&latch);
    latch.release(None, admin()).unwrap();
    latch.resume(admin()).unwrap();
    latch.went_on(A, 1);
    latch.went_on(A, 1);
    let second = stop_one(&latch, B);
    assert_eq!(*changes.borrow(), 5);
    latch.kept(2);
    let mut kept = Vec::new();
    while let Some((number, write)) = latch.next_unkept() {
        assert_eq!(number, kept.len() as u64 + 1);
        kept.push(match write {
            LatchWrite::Stopped(stop) => ("stopped", vec![stop.id]),
            LatchWrite::Released { stops, .. } => ("released", stops),
            LatchWrite::Resumed { stops, owed, .. } => {
                assert_eq!(owed, [A, B]);
                ("resumed", stops)
            }
            LatchWrite::WentOn(robot) => ("went on", vec![robot]),
            LatchWrite::Reached { .. } => panic!("no robot came"),
        });
        latch.kept(number);
    }
    let expected = [
        ("stopped", vec![first]),
        ("released", vec![first]),
        ("resumed", vec![first]),
        ("went on", vec![A]),
        ("stopped", vec![second]),
    ];
    assert_eq!(kept, expected);
}

/// The history is handed each stop, each release and the resume once.
#[test]
fn what_was_done_is_told_once() {
    let latch = latch();
    stop_all(&latch);
    stop_all(&latch);
    stop_one(&latch, A);
    latch.release(None, admin()).unwrap();
    latch.resume(admin()).unwrap();
    let told: Vec<&str> = latch
        .take_acts()
        .iter()
        .map(|act| match act {
            LatchAct::Stopped(stop) => stop.scope.name(),
            LatchAct::Released(_) => "released",
            LatchAct::Resumed(_) => "resumed",
        })
        .collect();
    assert_eq!(told, ["fleet", "robot", "released", "released", "resumed"]);
    assert_eq!(latch.take_acts(), []);
}

/// A robot's own stop is released and resumed before the robot is one of the fleet's, as when
/// a restarted fleet has read its stops and no roster yet: once it is, it is still to go on.
#[test]
fn a_robot_that_comes_after_the_resume_is_still_to_go_on() {
    let latch = EstopLatch::default();
    latch.restore(stored(StopScope::Robot(A), None));
    latch.release(None, admin()).unwrap();
    latch.resume(admin()).unwrap();
    latch.add_robot(A);
    latch.add_robot(B);
    assert_eq!(latch.stage_of(A), Stage::Resumed(1));
    assert_eq!(latch.stage_of(B), Stage::Clear);
}

/// Another person who stops what is stopped already is told to the history with that stop. The
/// one who set it, pressing again, is not.
#[test]
fn everyone_who_stops_is_told() {
    let latch = latch();
    let first = stop_one(&latch, A);
    stop_one(&latch, A);
    let another = Person {
        sub: "u2".into(),
        role: "operator".into(),
    };
    let (cause, by) = (LatchCause::RobotStoppedByPerson, another.into());
    let (id, new) = latch.stop(StopScope::Robot(A), cause, by);
    assert_eq!((id, new), (first, false));
    let told: Vec<_> = latch
        .take_acts()
        .into_iter()
        .map(|act| match act {
            LatchAct::Stopped(stop) => (stop.id, stop.by.sub.unwrap()),
            act => panic!("{act:?}"),
        })
        .collect();
    assert_eq!(told, [(first, "u1".to_owned()), (first, "u2".to_owned())]);
}
