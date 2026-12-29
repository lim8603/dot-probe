//! Which crashes the witness lays at the fleet's door.

use serde_json::json;

use super::*;

const LAST_SAID: (f64, f64) = (0.0, 0.0);
const BROUGHT_TO: (f64, f64) = (12.0, 0.0);

/// Two robots, one of which a person brings from [`LAST_SAID`] to [`BROUGHT_TO`].
struct Crash {
    witness: Witness,
    moved: Uuid,
    other: Uuid,
}

/// What the witness makes of two robots in each other.
#[derive(Debug, PartialEq, Eq)]
enum Found {
    Broken,
    Unforeseen,
}

impl Crash {
    fn new() -> Self {
        let crash = Self {
            witness: Witness::default(),
            moved: Uuid::new_v4(),
            other: Uuid::new_v4(),
        };
        crash.witness.step(crash.other, (50.0, 50.0), None);
        crash.says(LAST_SAID, Some(LAST_SAID));
        crash
    }

    /// The robot that is moved says at `at` that it is at `place`.
    fn says(&self, at: (f64, f64), place: Option<(f64, f64)>) {
        let word = Word {
            at: clock::now(),
            place,
        };
        self.witness.step(self.moved, at, Some(word));
    }

    async fn is_brought_there(&self, out_of_reach: bool) {
        tokio::time::advance(Duration::from_secs(1)).await;
        self.witness.is_taken_over(self.moved, out_of_reach);
        tokio::time::advance(Duration::from_secs(1)).await;
        self.witness.step(self.moved, BROUGHT_TO, None);
        self.witness.is_given_back(self.moved);
    }

    /// The fleet sends the robot that is moved by `nodes`, up to the one at `until`.
    fn is_sent(&self, nodes: &[(f64, f64)], until: u32) -> TaskSpec {
        let mut task = TaskSpec::new(Uuid::new_v4(), "navigate");
        task.route = (0..nodes.len()).map(|i| format!("N{i}")).collect();
        task.released_until = Some(until);
        let points = json!(nodes);
        task.parameters.insert("route_points".to_owned(), points);
        self.witness.sent(self.moved, &task);
        task
    }

    /// The two are in each other at `at`.
    fn found_at(&self, at: (f64, f64)) -> Found {
        self.witness.step(self.moved, at, None);
        self.witness.step(self.other, at, None);
        let broken = self.witness.take_broken();
        let unforeseen = self.witness.take_unforeseen();
        match (broken, unforeseen) {
            (Some(_), None) => Found::Broken,
            (None, Some(_)) => Found::Unforeseen,
            both => panic!("one of the two: {both:?}"),
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_robot_brought_elsewhere_out_of_reach_is_unforeseen_there() {
    let crash = Crash::new();
    crash.is_brought_there(true).await;
    assert_eq!(crash.found_at(BROUGHT_TO), Found::Unforeseen);
}

#[tokio::test(start_paused = true)]
async fn one_no_person_brought_there_breaks_the_rule() {
    let crash = Crash::new();
    assert_eq!(crash.found_at(BROUGHT_TO), Found::Broken);
}

#[tokio::test(start_paused = true)]
async fn one_in_reach_as_a_person_took_it_breaks_the_rule() {
    let crash = Crash::new();
    crash.is_brought_there(false).await;
    assert_eq!(crash.found_at(BROUGHT_TO), Found::Broken);
}

/// A word that names no place, or one the fleet does not believe, is a word.
#[tokio::test(start_paused = true)]
async fn one_heard_since_a_person_took_it_breaks_the_rule() {
    for place in [None, Some(BROUGHT_TO), Some(LAST_SAID)] {
        let crash = Crash::new();
        crash.is_brought_there(true).await;
        crash.says(BROUGHT_TO, place);
        assert_eq!(crash.found_at(BROUGHT_TO), Found::Broken, "{place:?}");
    }
}

/// Heard on the way as a person drives it, in reach as the person took it or not, it is
/// brought on from there and left with no word of it. Near where it was heard the fleet had
/// to keep others off.
#[tokio::test(start_paused = true)]
async fn one_last_heard_in_a_persons_hands_is_unforeseen_where_it_is_brought_on_to() {
    for out_of_reach in [false, true] {
        for (left_at, found) in [(BROUGHT_TO, Found::Unforeseen), ((7.2, 0.0), Found::Broken)] {
            let crash = Crash::new();
            crash.witness.is_taken_over(crash.moved, out_of_reach);
            tokio::time::advance(Duration::from_secs(1)).await;
            crash.says((6.0, 0.0), Some((6.0, 0.0)));
            tokio::time::advance(Duration::from_secs(1)).await;
            crash.witness.step(crash.moved, left_at, None);
            crash.witness.is_given_back(crash.moved);
            assert_eq!(crash.found_at(left_at), found, "{out_of_reach} {left_at:?}");
        }
    }
}

#[tokio::test(start_paused = true)]
async fn one_never_heard_breaks_the_rule() {
    let crash = Crash::new();
    crash.witness.seen().heard.clear();
    crash.is_brought_there(true).await;
    assert_eq!(crash.found_at(BROUGHT_TO), Found::Broken);
}

#[tokio::test(start_paused = true)]
async fn one_met_where_it_last_said_it_was_breaks_the_rule() {
    for (far, found) in [
        (0.0, Found::Broken),
        (TOUCH_M - 0.05, Found::Broken),
        (TOUCH_M + 0.05, Found::Unforeseen),
    ] {
        let crash = Crash::new();
        crash.is_brought_there(true).await;
        assert_eq!(crash.found_at((far, 0.0)), found, "{far} m off");
    }
}

/// The fleet cannot tell which of the two places is right, and keeps both from others.
#[tokio::test(start_paused = true)]
async fn one_met_at_either_place_it_said_it_was_breaks_the_rule() {
    let elsewhere = (0.0, 20.0);
    for (met, found) in [
        (LAST_SAID, Found::Broken),
        (elsewhere, Found::Broken),
        (BROUGHT_TO, Found::Unforeseen),
    ] {
        let crash = Crash::new();
        crash.says(LAST_SAID, Some(elsewhere));
        crash.is_brought_there(true).await;
        assert_eq!(crash.found_at(met), found, "met at {met:?}");
    }
}

/// The fleet keeps the way it let a robot onto from others until it hears the end of it.
#[tokio::test(start_paused = true)]
async fn one_met_on_the_way_it_was_let_onto_breaks_the_rule() {
    let nodes = [LAST_SAID, (6.0, 0.0), BROUGHT_TO, (18.0, 0.0)];

    let crash = Crash::new();
    crash.is_sent(&nodes, 1);
    crash.is_brought_there(true).await;
    assert_eq!(crash.found_at(BROUGHT_TO), Found::Unforeseen, "past it");

    let crash = Crash::new();
    let task = crash.is_sent(&nodes, 1);
    let release = Interrupt::Release {
        task_id: task.task_id,
        attempt: task.attempt,
        revision: 1,
        released_until: 2,
        released_beyond_mm: 0,
        route_hash: String::new(),
    };
    crash.witness.told(crash.moved, &release);
    crash.is_brought_there(true).await;
    assert_eq!(crash.found_at(BROUGHT_TO), Found::Broken, "let on to there");

    let crash = Crash::new();
    let task = crash.is_sent(&nodes, 2);
    crash.witness.seen().finished(crash.moved, task.task_id);
    crash.is_brought_there(true).await;
    assert_eq!(crash.found_at(BROUGHT_TO), Found::Unforeseen, "it ended");
}

/// The two stay in each other for a while, and the one is heard again meanwhile.
#[tokio::test(start_paused = true)]
async fn one_heard_only_after_the_crash_is_unforeseen_all_the_same() {
    let crash = Crash::new();
    crash.is_brought_there(true).await;
    crash.witness.step(crash.other, BROUGHT_TO, None);
    crash.says(BROUGHT_TO, Some(BROUGHT_TO));
    assert_eq!(crash.found_at(BROUGHT_TO), Found::Unforeseen);
}
