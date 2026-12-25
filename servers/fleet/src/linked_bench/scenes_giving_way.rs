//! The scenes of a robot told to let its work go so as to give way, with the fleet cut
//! off before what comes of it is settled.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use probe_host_interface::HostOrder;
use probe_vda_robot::message::ActionStatus;

use super::vda::{VdaRobot, VdaSpec};
use super::wire::BenchRobot;
use super::{Bench, Cut, Log, Site};
use crate::clock;
use crate::fleet_core::tests::{link, node, two_way};

/// How long a scene's work may take; far past what any of it needs.
const PATIENCE: Duration = Duration::from_mins(4);
/// How long the fleet is gone at a restart.
const GONE: Duration = Duration::from_secs(2);

/// A lane of one link, `E1` to `E2`, driven both ways, with no way round it: `G` lies
/// past `E2` and `O` past `E1`. The one place to give way at is `W`, off `E2`.
fn lane_with_a_place_aside() -> Site {
    let mut nodes = vec![
        node("E1", 0.0, 0.0),
        node("E2", 6.0, 0.0),
        node("G", 12.0, 0.0),
        node("O", 0.0, -6.0),
        node("W", 6.0, -6.0),
    ];
    nodes[4].service_point = true;
    let links = [
        two_way("E", "E1", "E2").to_vec(),
        two_way("E2W", "E2", "W").to_vec(),
        vec![link("E2G", "E2", "G"), link("E1O", "E1", "O")],
    ];
    Site {
        nodes,
        links: links.concat(),
        policy: "",
    }
}

/// When the fleet is cut off after it told the robot to let its work go.
#[derive(Clone, Copy, Debug)]
enum When {
    /// The cancel is out, and the robot has not got it.
    Asked,
    /// The robot has let go, and the fleet has not heard so.
    LetGo,
    /// The fleet has heard, and is about to send the robot aside, or just did.
    Heard(Cut),
}

/// The cancels `robot` has carried out so far.
fn let_go(robot: &VdaRobot) -> BTreeSet<String> {
    let actions = robot.events().instant_action_states.into_iter();
    actions
        .filter(|a| a.action_type == "cancelOrder" && a.action_status == ActionStatus::Finished)
        .map(|a| a.action_id)
        .collect()
}

/// Two robots stand at the ends of a lane, each with its work past the other, and one
/// is told to let its work go to step aside. Wherever the fleet is cut off from then on,
/// that robot is asked no second time, the other gets by, and both do their work.
#[tokio::test(start_paused = true)]
async fn a_robot_that_gives_way_as_the_fleet_is_cut_off_does_so_once() {
    for when in [
        When::Asked,
        When::LetGo,
        When::Heard(Cut::Written),
        When::Heard(Cut::Sent),
        When::Heard(Cut::Answered),
    ] {
        let log = Log::new();
        let robot = |serial, at| {
            let spec = VdaSpec {
                // Longer than a tick: a tick then falls between what the robot does and
                // the fleet's hearing of it.
                lag: Duration::from_millis(300),
                ..VdaSpec::new(serial, at)
            };
            VdaRobot::new(&spec, &log)
        };
        let (by, aside) = (robot("VDA-A", (0.0, 0.0)), robot("VDA-B", (6.0, 0.0)));
        let robots: Vec<Arc<dyn BenchRobot>> = vec![Arc::new(by.clone()), Arc::new(aside.clone())];
        let mut bench = Bench::new(lane_with_a_place_aside(), robots, log);
        bench.start_fleet().await;
        // At once: left idle, a robot that stands off a wait node is sent to one.
        bench
            .until(PATIENCE, "both robots are heard", |_| {
                [&by, &aside].iter().all(|robot| !robot.heard().is_null())
            })
            .await;
        bench.submit(HostOrder::moving("A-1", "G").pinned_to(Some("VDA-A".to_owned())));
        bench.submit(HostOrder::moving("B-1", "O").pinned_to(Some("VDA-B".to_owned())));
        bench
            .until(PATIENCE, "a robot is told to give way", |b| {
                let marks = b.ledger.fleet_state(aside.id(), "cancel_mark");
                marks.is_some_and(|marks| marks.contains("give_way"))
            })
            .await;
        if !matches!(when, When::Asked) {
            bench
                .until(PATIENCE, "it lets its work go", |_| {
                    !let_go(&aside).is_empty()
                })
                .await;
        }
        match when {
            When::Heard(place) => bench.cut_fleet_at(place).await,
            When::Asked | When::LetGo => bench.cut_fleet(),
        }
        bench.pass(GONE).await;
        bench.start_fleet().await;

        let from = clock::now();
        let mut cancels = let_go(&aside);
        while !(bench.is_completed("A-1") && bench.is_completed("B-1")) {
            if clock::since(from) >= PATIENCE {
                bench.fail(&format!("{when:?}: both orders are done"));
            }
            bench.tick().await;
            cancels.extend(let_go(&aside));
        }
        assert_eq!(cancels.len(), 1, "{when:?}: it gave way once: {cancels:?}");
        assert!(let_go(&by).is_empty(), "{when:?}: the other drove on");
        let alarms: Vec<_> = bench.fleet().active_alarms().cloned().collect();
        assert!(alarms.is_empty(), "{when:?}: {alarms:?}");
    }
}
