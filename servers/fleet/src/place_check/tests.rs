use super::{
    COUNTED_FOR, Known, MOVES_FOR, NEW_PLACE_AFTER, PlaceCheck, PlaceMotion, Placing, SETTLES,
    Said, Stretch,
};
use std::time::{Duration, Instant};

/// A robot whose reports come once a second, made as they come unless a test says so.
struct Heard {
    check: PlaceCheck,
    began: Instant,
    /// Seconds since the first report.
    at_s: f64,
    said: Said<'static>,
}

impl Heard {
    /// Checked from its first word, last known on `known`.
    fn first(known: Known) -> Self {
        let mut check = PlaceCheck::default();
        check.check_first();
        check.was_on(known, NEW_PLACE_AFTER);
        Self {
            check,
            began: Instant::now(),
            at_s: 0.0,
            said: Said {
                speed: Some(0.0),
                automatic: true,
                top_mps: Some(1.5),
                ..Said::default()
            },
        }
    }

    /// Believed at `x`, for longer than anything here counts.
    fn standing_at(x: f64) -> Self {
        let mut heard = Self::first(at(x));
        assert_eq!(heard.says(x).unsure, None);
        heard.at_s += COUNTED_FOR.as_secs_f64();
        assert_eq!(heard.says(x).unsure, None);
        heard
    }

    /// Its report a second later, from `x`.
    fn says(&mut self, x: f64) -> Placing {
        self.at_s += 1.0;
        self.said.at = Some((x, 0.0));
        self.hear()
    }

    fn hear(&mut self) -> Placing {
        let now = self.began + Duration::from_secs_f64(self.at_s);
        self.check.take(&self.said, now)
    }

    /// The seconds until it is believed while it says `x`, and the doubts that stood.
    fn until_believed(&mut self, x: f64) -> (f64, Vec<&'static str>) {
        let from = self.at_s;
        let mut doubts = Vec::new();
        for _ in 0..200 {
            let placing = self.says(x);
            doubts.extend(placing.doubt.map(|doubt| doubt.variant));
            if placing.unsure.is_none() {
                doubts.dedup();
                return (self.at_s - from, doubts);
            }
            assert_eq!(placing.unsure, Some((x, 0.0)), "both places are kept");
        }
        panic!("never believed at {x}: {doubts:?}");
    }
}

fn at(x: f64) -> Known {
    Known {
        place: Some((x, 0.0)),
        ..Known::default()
    }
}

fn along(way: &[Stretch]) -> Known {
    Known {
        way: way.to_vec(),
        ..Known::default()
    }
}

const NEW: f64 = NEW_PLACE_AFTER.as_secs_f64();

#[test]
fn a_place_too_far_to_drive_to_is_not_believed_and_the_way_back_is() {
    let mut robot = Heard::standing_at(0.0);
    let away = robot.says(30.0);
    assert_eq!(away.unsure, Some((30.0, 0.0)));
    let doubt = away.doubt.expect("it stands");
    assert_eq!(
        (doubt.variant, doubt.from, doubt.to, doubt.lasting),
        ("jumped", (0.0, 0.0), (30.0, 0.0), false)
    );
    assert_eq!(away.motion, PlaceMotion::Stands, "a jump is no move");
    let back = robot.says(0.1);
    assert_eq!(back.unsure, None);
    assert!(back.doubt.is_some(), "it is told of for a while");
    robot.says(0.0);
    assert_eq!(robot.says(0.0).doubt, None);
}

/// A robot says a wrong place and then another. The second is near enough to have been
/// driven to since the fleet last believed it, which was long ago: that is no way back.
#[test]
fn a_second_wrong_place_is_no_way_back() {
    let mut booted = Heard::standing_at(0.0);
    booted.said.boot = Some("one");
    booted.says(0.0);
    booted.at_s += 40.0;
    booted.said.boot = Some("two");
    booted.said.at_work = true;
    assert!(booted.says(20.0).unsure.is_some());
    assert!(booted.says(55.0).unsure.is_some(), "it booted");
    let (took, _) = booted.until_believed(55.0);
    assert!(took >= NEW - 5.0, "{took}");

    let mut wandered = Heard::standing_at(0.0);
    for second in 0..20_u32 {
        let slid = wandered.says(30.0 + 0.5 * f64::from(second));
        assert!(slid.unsure.is_some(), "{second}");
    }
    assert!(wandered.says(12.0).unsure.is_some(), "it slid for long");

    let mut lost = Heard::standing_at(0.0);
    lost.said.at = None;
    lost.said.at_work = true;
    lost.at_s += 40.0;
    lost.hear();
    assert!(lost.says(80.0).unsure.is_some());
    assert!(lost.says(50.0).unsure.is_some(), "it had lost its place");
}

/// One that drives comes back further on its way than where it left it.
#[test]
fn a_robot_that_drives_is_believed_again_as_its_place_is_back_on_its_way() {
    let mut robot = Heard::standing_at(0.0);
    (robot.said.at_work, robot.said.speed) = (true, Some(1.5));
    for second in 1..=30_u32 {
        let x = 1.5 * f64::from(second);
        let away = second % 14 == 7;
        let placing = robot.says(if away { x + 30.0 } else { x });
        assert_eq!(placing.unsure.is_some(), away, "{second}");
    }
}

/// People set the robot's place anew, or it was wrong before.
#[test]
fn a_place_it_jumped_to_is_believed_once_it_holds() {
    let mut robot = Heard::standing_at(0.0);
    let (took, doubts) = robot.until_believed(30.0);
    assert!(
        (SETTLES.as_secs_f64()..=SETTLES.as_secs_f64() + 1.0).contains(&took),
        "{took}"
    );
    assert_eq!(doubts, ["jumped"]);
    assert_eq!(robot.says(30.0).doubt, None);
}

/// A robot that stands holds its place: one that slides on has not found itself.
#[test]
fn a_place_that_wanders_is_not_believed_before_it_holds() {
    let mut robot = Heard::standing_at(0.0);
    for second in 0..20_u32 {
        let slid = robot.says(30.0 + 0.5 * f64::from(second));
        assert!(slid.unsure.is_some(), "{second}");
    }
    let (took, _) = robot.until_believed(40.0);
    assert!(took <= SETTLES.as_secs_f64() + 1.0, "{took}");
}

#[test]
fn a_place_that_keeps_jumping_is_believed_again_only_once_a_person_has_seen_to_it() {
    let mut robot = Heard::standing_at(0.0);
    for _ in 0..3 {
        robot.says(30.0);
        robot.says(0.0);
    }
    for _ in 0..100 {
        let placing = robot.says(0.0);
        assert!(placing.unsure.is_some());
        assert!(placing.doubt.expect("it stands").lasting);
    }
    robot
        .check
        .trust_again(robot.began + Duration::from_secs_f64(robot.at_s));
    let (took, doubts) = robot.until_believed(0.0);
    assert!(took <= SETTLES.as_secs_f64() + 1.0, "{took}");
    assert!(doubts.is_empty(), "{doubts:?}");
}

/// The wireless held the reports back, and they arrive within a moment.
#[test]
fn reports_that_arrive_in_a_bunch_are_judged_by_when_they_were_made() {
    let mut robot = Heard::standing_at(0.0);
    robot.said.speed = Some(1.5);
    robot.said.made_ms = Some(1_000_000);
    robot.says(0.0);
    for second in 1..=8_u32 {
        robot.said.made_ms = Some(1_000_000 + i64::from(second) * 1_000);
        robot.said.at = Some((1.5 * f64::from(second), 0.0));
        robot.at_s += 0.01;
        assert_eq!(robot.hear().unsure, None, "{second}");
    }
}

/// A clock set back, or one that stands still, leaves the time between arrivals.
#[test]
fn a_robots_clock_that_goes_back_makes_no_jump_of_its_drive() {
    let mut robot = Heard::standing_at(0.0);
    robot.said.speed = Some(1.5);
    for second in 1..=8_u32 {
        robot.said.made_ms = Some(1_000_000 - i64::from(second) * 60_000);
        assert_eq!(robot.says(1.5 * f64::from(second)).doubt, None, "{second}");
    }
}

/// Nothing the fleet knew speaks for the place: the robot is new, or was moved while it was
/// off. What it says first may be wrong, and holds as well as a right one.
#[test]
fn a_robot_not_where_it_was_known_is_believed_after_a_minute() {
    for (known, doubt) in [(Known::default(), vec![]), (at(50.0), vec!["moved"])] {
        let mut robot = Heard::first(known);
        let (took, doubts) = robot.until_believed(0.0);
        assert!((NEW..=NEW + 5.0).contains(&took), "{took}");
        assert_eq!(doubts, doubt);

        // The place of its first half minute was wrong.
        let mut robot = Heard::first(robot.check.known.clone());
        for _ in 0..30 {
            assert_eq!(robot.says(20.0).unsure, Some((20.0, 0.0)));
        }
        let (took, doubts) = robot.until_believed(0.0);
        assert!((NEW - 31.0..=NEW).contains(&took), "{took}");
        assert!(doubts.is_empty(), "a robot that starts finds itself");
    }
}

/// A robot believed since it booted loses its place and finds itself again within its first
/// minute. Where it stood it is believed as soon as that holds; elsewhere it may have taken a
/// wrong place, and is heard for the whole minute.
#[test]
fn a_robot_that_finds_itself_again_where_it_stood_is_not_heard_for_the_whole_minute() {
    for (place, soon) in [(0.0, true), (0.6, true), (30.0, false)] {
        let mut robot = Heard::first(at(0.0));
        for _ in 0..5 {
            assert_eq!(robot.says(0.0).unsure, None);
        }
        robot.said.at = None;
        robot.at_s += 1.0;
        robot.hear();
        let (took, _) = robot.until_believed(place);
        assert_eq!(took <= SETTLES.as_secs_f64() + 1.0, soon, "{place}: {took}");
        assert!(soon || took > 50.0, "{place}: {took}");
    }
}

/// The fleet alone was started again, or the robot booted where it stood, or it came to the
/// end of the way it was on.
#[test]
fn a_robot_where_it_was_known_is_believed_at_once() {
    let way = [((0.0, 0.0), (10.0, 0.0)), ((10.0, 0.0), (10.0, 10.0))];
    for (known, place) in [
        (at(5.0), (5.4, 0.0)),
        (along(&way), (4.0, 0.3)),
        (along(&way), (10.0, 10.0)),
    ] {
        let mut robot = Heard::first(known);
        robot.said.at = Some(place);
        let heard = robot.hear();
        assert_eq!((heard.unsure, heard.doubt), (None, None), "{place:?}");
    }
}

/// A robot first heard at its work may have the wrong place as well as any other: what the
/// fleet knew of it is asked, and it is not stopped to be looked at where that speaks for it
/// or nothing is known.
#[test]
fn a_robot_first_heard_at_work_is_measured_by_where_it_was_known() {
    let way = [((0.0, 0.0), (30.0, 0.0))];
    for (known, says, believed) in [
        (Known::default(), 3.0, true),
        (along(&way), 20.0, true),
        (at(3.0), 3.2, true),
        (along(&way), 45.0, false),
        (at(50.0), 3.0, false),
    ] {
        let case = format!("{known:?}, says {says}");
        let mut robot = Heard::first(known);
        (robot.said.at_work, robot.said.speed) = (true, Some(1.0));
        let heard = robot.says(says);
        assert_eq!(heard.unsure.is_none(), believed, "{case}");
        let doubt = heard.doubt.map(|doubt| doubt.variant);
        assert_eq!(doubt, (!believed).then_some("moved"), "{case}");
        // It need not stand still for it, and waits no longer than any other.
        let drives_on = (1..=70).any(|second| {
            let on = robot.says(0.5_f64.mul_add(f64::from(second), says));
            on.unsure.is_none()
        });
        assert!(drives_on, "{case}");
    }
}

#[test]
fn a_robot_that_booted_is_checked_against_where_it_was() {
    for (says, takes_a_minute) in [(0.2, false), (9.0, true)] {
        let mut robot = Heard::first(at(0.0));
        robot.said.boot = Some("one");
        for _ in 0..70 {
            assert_eq!(robot.says(0.0).unsure, None);
        }
        // Off for long enough to have driven there, which a robot that is off does not.
        robot.at_s += 300.0;
        robot.said.boot = Some("two");
        robot.said.at = None;
        assert_eq!(robot.hear().unsure, None);
        let (took, doubts) = robot.until_believed(says);
        assert_eq!(took >= NEW, takes_a_minute, "{says}: {took}");
        assert_eq!(doubts.contains(&"moved"), takes_a_minute);
    }
}

/// The robot is started again before it is believed anywhere, as by a person called to it.
/// What the fleet knew of it from before stands, and the boot does not start its word over.
#[test]
fn a_robot_that_boots_again_unbelieved_is_still_checked_against_where_it_was() {
    let way = [((50.0, 0.0), (90.0, 0.0))];
    for known in [at(50.0), along(&way)] {
        let mut robot = Heard::first(known);
        robot.said.boot = Some("one");
        assert!(robot.says(0.0).unsure.is_some());
        robot.at_s += 20.0;
        robot.said.boot = Some("two");
        let again = robot.says(0.0);
        assert_eq!(again.unsure, Some((0.0, 0.0)));
        assert_eq!(again.doubt.expect("it stands").variant, "moved");
        assert_ne!(again.stands, Some((0.0, 0.0)), "it is known elsewhere");
        assert_eq!(robot.says(50.5).unsure, None, "it is back");
    }
}

/// The robot is started again before it is believed where it says it is, and does not find its
/// place for a while: it may stand there still, however often it is started. The next place it
/// says takes over from that one.
#[test]
fn where_an_unbelieved_robot_said_it_was_is_kept_past_its_boots_until_it_says_another() {
    for told in [true, false] {
        for (then, unsure) in [(20.0, Some((20.0, 0.0))), (0.2, None)] {
            let mut robot = Heard::standing_at(0.0);
            robot.said.boot = Some("one");
            robot.says(0.0);
            assert_eq!(robot.says(50.0).unsure, Some((50.0, 0.0)));
            for boot in ["two", "three"] {
                robot.at_s += 20.0;
                if told {
                    robot.said.boot = Some(boot);
                } else {
                    robot.said.untold_boots += 1;
                }
                robot.said.at = None;
                for _ in 0..2 {
                    let lost = robot.hear();
                    assert_eq!(lost.unsure, Some((50.0, 0.0)), "{boot}, told: {told}");
                    assert_eq!(lost.stands, Some((0.0, 0.0)));
                }
            }
            assert_eq!(robot.says(then).unsure, unsure, "told: {told}");
            robot.said.at = None;
            assert_eq!(robot.hear().unsure, unsure, "told: {told}");
        }
    }
}

/// One heard again on the way it was let drive drove there, whether it booted since or not.
#[test]
fn a_robot_heard_again_on_the_way_it_was_let_drive_is_believed_at_once() {
    for (says, believed) in [(20.0, true), (45.0, false)] {
        for boots in ["told", "untold", "none"] {
            let mut robot = Heard::standing_at(0.0);
            robot.said.boot = Some("one");
            robot.says(0.0);
            robot.check.is_let_drive(vec![((0.0, 0.0), (30.0, 0.0))]);
            robot.at_s += 60.0;
            match boots {
                "told" => robot.said.boot = Some("two"),
                "untold" => robot.said.untold_boots += 1,
                _ => {}
            }
            let case = format!("{says}, boots: {boots}");
            assert_eq!(robot.says(says).unsure.is_none(), believed, "{case}");
        }
    }
}

/// One that may not have booted is on a task the fleet does not know the way of: to hold it
/// for a minute would stop it, for all that is known.
#[test]
fn a_robot_that_may_have_booted_goes_on_with_its_task() {
    for (boots, believed) in [(false, true), (true, false)] {
        let mut robot = Heard::standing_at(0.0);
        robot.said.boot = Some("one");
        robot.says(0.0);
        robot.said.at_work = true;
        robot.at_s += 20.0;
        robot.said.untold_boots += 1;
        if boots {
            robot.said.boot = Some("two");
        }
        assert_eq!(robot.says(12.0).unsure.is_none(), believed, "{boots}");
    }
}

/// More is known of where it was once it is believed: its own word is newer.
#[test]
fn a_robot_believed_already_is_not_doubted_for_what_was_known_before() {
    let mut robot = Heard::standing_at(0.0);
    assert!(!robot.check.was_on(at(50.0), NEW_PLACE_AFTER));
    assert_eq!(robot.says(0.0).doubt, None);
    assert_eq!(robot.says(0.0).unsure, None);
}

/// It drove on, or was driven by hand, while nobody heard it.
#[test]
fn a_robot_heard_again_where_it_can_have_driven_to_is_believed() {
    let mut robot = Heard::standing_at(0.0);
    robot.said.at_work = true;
    robot.at_s += 20.0;
    let there = robot.says(25.0);
    assert_eq!((there.unsure, there.doubt), (None, None));
    // With no task nothing took it anywhere: it is to hold there.
    robot.said.at_work = false;
    robot.at_s += 20.0;
    assert_eq!(robot.says(25.0).unsure, None, "it came to its end unheard");
    robot.at_s += 20.0;
    let (took, doubts) = robot.until_believed(0.0);
    assert!(took <= SETTLES.as_secs_f64() + 1.0, "{took}");
    assert!(doubts.is_empty(), "{doubts:?}");
}

/// What the robot says of its speed and what its places show, together.
#[test]
fn a_robot_moves_by_its_places_whatever_speed_it_says() {
    let cases = [
        (0.5, Some(0.5), PlaceMotion::Moves, None),
        (0.5, None, PlaceMotion::MovesUnsaid, None),
        (
            0.5,
            Some(0.0),
            PlaceMotion::MovesUnsaid,
            Some("speed_disagrees"),
        ),
        (0.0, Some(0.5), PlaceMotion::Stands, None),
        (0.0, Some(0.0), PlaceMotion::Stands, None),
    ];
    for (goes, speed, motion, doubt) in cases {
        let mut robot = Heard::standing_at(0.0);
        robot.said.speed = speed;
        let mut last = Placing::default();
        for second in 1..=5_u32 {
            last = robot.says(goes * f64::from(second));
        }
        assert_eq!(last.motion, motion, "{goes} {speed:?}");
        assert_eq!(last.doubt.map(|d| d.variant), doubt, "{goes} {speed:?}");
    }
    // Pushed by hand, or of a make that says no speed of its own on any drive.
    for (automatic, at_work) in [(false, false), (true, true)] {
        let mut robot = Heard::standing_at(0.0);
        (robot.said.automatic, robot.said.at_work) = (automatic, at_work);
        for second in 1..=30_u32 {
            assert_eq!(robot.says(0.8 * f64::from(second)).doubt, None);
        }
    }
}

/// One that says it stands all the way goes as fast as its places show, once that is no last
/// metre of a robot that stopped, on its work or not and however often it reports. As it
/// stops, or says its speed, that is over.
#[test]
fn a_robot_that_says_it_stands_is_as_fast_as_its_places_show() {
    for (goes, every_s, at_work) in [(1.0, 1.0, false), (1.0, 0.1, true), (0.4, 0.5, true)] {
        let case = format!("{goes} m/s, a report every {every_s} s");
        let mut robot = Heard::standing_at(0.0);
        robot.said.at_work = at_work;
        let (mut x, mut steps, mut read) = (0.0, 0, Vec::new());
        let mut hears = |robot: &mut Heard, mps: f64| {
            robot.at_s += every_s;
            x += mps * every_s;
            robot.said.at = Some((x, 0.0));
            robot.hear().steps_mps
        };
        for _ in 0..40 {
            let mps = hears(&mut robot, goes);
            steps += 1;
            read.extend(mps);
            assert!(mps.is_none() || steps >= 3, "{case}: after {steps}");
        }
        assert!(read.len() > 20, "{case}: {read:?}");
        let off = |mps: &f64| (mps - goes).abs() > 0.25 * goes;
        assert!(!read.iter().any(off), "{case}: {read:?}");
        let mut left = Some(0.0);
        let stands_from = robot.at_s + MOVES_FOR.as_secs_f64();
        while robot.at_s <= stands_from {
            left = hears(&mut robot, 0.0);
        }
        assert_eq!(left, None, "{case}: it stands");
        robot.said.speed = Some(goes);
        for _ in 0..10 {
            assert_eq!(hears(&mut robot, goes), None, "{case}: it says so");
        }
    }
}

/// Reports held up on the way arrive in one moment, and one that sets off after it stood took
/// that step since its last report, not since it came to stand: it goes no faster than it can,
/// and no slower than it does.
#[test]
fn the_speed_of_a_step_is_read_over_the_time_it_took() {
    let mut robot = Heard::standing_at(0.0);
    let mut hears = |x: f64, after_s: f64| {
        robot.at_s += after_s;
        robot.said.at = Some((x, 0.0));
        robot.hear().steps_mps
    };
    for step in 1..=3 {
        hears(0.15 * f64::from(step), 1.0);
    }
    let in_a_bunch = hears(0.6, 0.001).expect("it says that it stands");
    assert!(in_a_bunch <= 1.5, "{in_a_bunch}");
    for _ in 0..60 {
        hears(0.6, 1.0);
    }
    let sets_off = hears(1.4, 1.0).expect("its word is known for wrong");
    assert!((sets_off - 0.8).abs() < 0.01, "{sets_off}");
}

/// The place of a robot that stands wanders by hours: that is no drive it keeps quiet about.
#[test]
fn a_standing_robot_whose_place_wanders_does_not_disagree_with_its_word() {
    let mut robot = Heard::standing_at(0.0);
    for wandered in 1..=6 {
        for _ in 0..600 {
            let placing = robot.says(0.11 * f64::from(wandered));
            assert_eq!(placing.doubt, None, "{wandered}");
        }
    }
}

/// Its place not known, a robot is known to move by its own word: its speed where it says
/// one, or else that it drives.
#[test]
fn a_robot_whose_place_does_not_tell_moves_by_its_word() {
    for (speed, drives, motion) in [
        (Some(0.0), false, PlaceMotion::Stands),
        (Some(1.0), true, PlaceMotion::Stands),
        (None, true, PlaceMotion::MovesUnsaid),
        (None, false, PlaceMotion::Stands),
    ] {
        let mut robot = Heard::standing_at(0.0);
        (robot.said.speed, robot.said.drives) = (speed, drives);
        assert_eq!(robot.says(30.0).motion, motion, "not believed, {speed:?}");
        robot.said.at = None;
        assert_eq!(robot.hear().motion, motion, "not localized, {speed:?}");
    }
}

/// One that just stopped says it stands in the report that shows its last metre.
#[test]
fn a_robot_that_starts_and_stops_does_not_disagree_with_itself() {
    let mut robot = Heard::standing_at(0.0);
    let mut x = 0.0;
    for _ in 0..50 {
        for speed in [1.0, 1.0, 0.0, 0.0] {
            robot.said.speed = Some(speed);
            x += if speed > 0.0 { 1.0 } else { 0.0 };
            let placing = robot.says(x);
            assert_eq!((placing.doubt, placing.steps_mps), (None, None));
        }
        robot.said.speed = Some(0.0);
        x += 0.4;
        let placing = robot.says(x);
        assert_eq!((placing.doubt, placing.steps_mps), (None, None));
    }
}
