//! Property tests of [`SyncOrder`], the rule a robot takes handovers and updates
//! by, under the delivery a network gives: messages of one fleet run reordered,
//! repeated or lost, and updates of an earlier run arriving late.
//!
//! What the robot holds per scope is tracked as the fleet run and generation of
//! the message that set it, so "never steps back" is a comparison: within a run
//! a generation only rises, and a later run starts its generations over.
//!
//! A handover of an earlier run arriving after a later run's is left out: the
//! rule takes any other run's handover as current, since runs carry no order of
//! their own, and only one fleet answers a robot at a time (ADR-081).

use probe_fleet_interface::handover::{InitRobot, RobotSettings, SyncOrder, SyncRobot, SyncScope};
use proptest::prelude::*;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    Layout,
    Settings,
}

/// One message a fleet run sends a robot.
#[derive(Debug, Clone, Copy)]
enum Message {
    /// A handover carrying the run's generations of both scopes.
    Init {
        run: usize,
        layout: u64,
        settings: u64,
    },
    /// An update of one scope.
    Sync {
        run: usize,
        scope: Scope,
        generation: u64,
    },
}

/// What one fleet run does, in its own order.
#[derive(Debug, Clone)]
struct Run {
    /// Where the run's generations start.
    start: (u64, u64),
    /// `None` = a handover of where it stands, `Some(scope)` = an update of it.
    steps: Vec<Option<Scope>>,
}

/// How the network treats one message.
#[derive(Debug, Clone, Copy)]
enum Fate {
    Deliver,
    Twice,
    Lose,
    /// An update held back past the next run's messages.
    Late,
}

#[derive(Debug, Clone)]
struct Case {
    runs: Vec<Run>,
    /// Consumed in order: an order key and a fate per message.
    noise: Vec<(u32, Fate)>,
}

fn epoch(run: usize) -> String {
    format!("run-{run}")
}

/// Each run's messages in the order the fleet sends them, and where each run
/// stands at its end. Every run starts with the handover answering the robot.
fn sent(runs: &[Run]) -> (Vec<Vec<Message>>, Vec<(u64, u64)>) {
    let mut all = Vec::new();
    let mut ends = Vec::new();
    for (run, plan) in runs.iter().enumerate() {
        let (mut layout, mut settings) = plan.start;
        let mut messages = vec![Message::Init {
            run,
            layout,
            settings,
        }];
        for step in &plan.steps {
            messages.push(match step {
                None => Message::Init {
                    run,
                    layout,
                    settings,
                },
                Some(Scope::Layout) => {
                    layout += 1;
                    Message::Sync {
                        run,
                        scope: Scope::Layout,
                        generation: layout,
                    }
                }
                Some(Scope::Settings) => {
                    settings += 1;
                    Message::Sync {
                        run,
                        scope: Scope::Settings,
                        generation: settings,
                    }
                }
            });
        }
        all.push(messages);
        ends.push((layout, settings));
    }
    (all, ends)
}

/// What reaches the robot: each run's messages shuffled, repeated or lost,
/// updates held back to a later run, and last the final run's handover of
/// where it ends, as the fleet sends again until the robot takes it.
fn delivered(case: &Case) -> Vec<Message> {
    let (runs, ends) = sent(&case.runs);
    let mut noise = case.noise.iter().copied().cycle();
    let mut held_back: Vec<Message> = Vec::new();
    let mut out = Vec::new();
    for messages in runs {
        let mut stage: Vec<(u32, Message)> = std::mem::take(&mut held_back)
            .into_iter()
            .map(|m| (noise.next().map_or(0, |n| n.0), m))
            .collect();
        for message in messages {
            let (key, fate) = noise.next().unwrap_or((0, Fate::Deliver));
            match (fate, message) {
                (Fate::Lose, _) => {}
                (Fate::Twice, _) => {
                    stage.push((key, message));
                    stage.push((key.rotate_left(7), message));
                }
                (Fate::Late, Message::Sync { .. }) => held_back.push(message),
                _ => stage.push((key, message)),
            }
        }
        stage.sort_by_key(|(key, _)| *key);
        out.extend(stage.into_iter().map(|(_, m)| m));
    }
    out.extend(held_back);
    let last = ends.len() - 1;
    let (layout, settings) = ends[last];
    out.push(Message::Init {
        run: last,
        layout,
        settings,
    });
    out
}

fn init(run: usize, layout: u64, settings: u64) -> InitRobot {
    InitRobot {
        robot_id: Uuid::nil(),
        boot_id: "boot".into(),
        fleet_epoch: epoch(run),
        reclaim: Vec::new(),
        layout_current: None,
        layout_next: None,
        emergency_stop: false,
        paused: false,
        fleet_clock_ms: 0,
        not_ready: Vec::new(),
        layout_generation: layout,
        robot_settings: None,
        robot_settings_generation: settings,
        robot_settings_hash: String::new(),
    }
}

fn sync(run: usize, scope: Scope, generation: u64) -> SyncRobot {
    SyncRobot {
        robot_id: Uuid::nil(),
        hash: format!("{run}-{generation}"),
        scope: match scope {
            Scope::Layout => SyncScope::Layout {
                current: None,
                next: None,
            },
            Scope::Settings => SyncScope::RobotSettings {
                settings: RobotSettings::default(),
            },
        },
        fleet_epoch: epoch(run),
        generation,
    }
}

fn case() -> impl Strategy<Value = Case> {
    let step = prop_oneof![
        1 => Just(None),
        2 => Just(Some(Scope::Layout)),
        2 => Just(Some(Scope::Settings)),
    ];
    let run = ((0u64..4, 0u64..4), prop::collection::vec(step, 0..10))
        .prop_map(|(start, steps)| Run { start, steps });
    let fate = prop_oneof![
        6 => Just(Fate::Deliver),
        1 => Just(Fate::Twice),
        1 => Just(Fate::Lose),
        1 => Just(Fate::Late),
    ];
    (
        prop::collection::vec(run, 1..4),
        prop::collection::vec((any::<u32>(), fate), 1..64),
    )
        .prop_map(|(runs, noise)| Case { runs, noise })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4_000))]

    /// What the robot holds never goes back to an earlier run or a lower
    /// generation, and it ends on what the last run holds once that run's
    /// handover arrives.
    #[test]
    fn a_robot_never_steps_back_and_ends_on_the_last_run(case in case()) {
        let mut order = SyncOrder::default();
        let mut held: [Option<(usize, u64)>; 2] = [None, None];
        for message in delivered(&case) {
            let before = held;
            match message {
                Message::Init { run, layout, settings } => {
                    let current = order.take_init(&init(run, layout, settings));
                    if current.layout {
                        held[0] = Some((run, layout));
                    }
                    if current.robot_settings {
                        held[1] = Some((run, settings));
                    }
                }
                Message::Sync { run, scope, generation } => {
                    if order.take(&sync(run, scope, generation)) {
                        let slot = usize::from(scope == Scope::Settings);
                        prop_assert!(
                            held[slot].is_some_and(|(r, _)| r == run),
                            "an update of run {run} taken before that run's handover"
                        );
                        held[slot] = Some((run, generation));
                    }
                }
            }
            for slot in 0..2 {
                prop_assert!(
                    before[slot] <= held[slot],
                    "{message:?} took scope {slot} back from {:?} to {:?}",
                    before[slot],
                    held[slot]
                );
            }
        }
        let (_, ends) = sent(&case.runs);
        let last = ends.len() - 1;
        prop_assert_eq!(held[0], Some((last, ends[last].0)));
        prop_assert_eq!(held[1], Some((last, ends[last].1)));
    }
}
