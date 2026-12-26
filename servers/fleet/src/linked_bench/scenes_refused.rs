//! The scenes of a withdrawal the fleet refuses since the payload is aboard: the order goes
//! on, or its robot waits, over a restart of the fleet too.

use std::sync::Arc;
use std::time::Duration;

use probe_host_interface::{HostOrder, HostOrderState, HostOrderStep, HostStepKind};
use uuid::Uuid;

use super::robot::{Dials, OurRobot, OurSpec};
use super::scenes::line_with_a_spur;
use super::vda::{VdaRobot, VdaSpec};
use super::wire::BenchRobot;
use super::{Bench, Log, PAST_THE_WINDOW, Site};

/// How long a scene's work may take; far past what any of them needs.
pub(super) const PATIENCE: Duration = Duration::from_mins(4);
/// How long the fleet is gone at a restart.
const GONE: Duration = Duration::from_secs(2);
/// Where the wait node of the site stands, off the way of the order (m).
pub(super) const WAITS_AT: (f64, f64) = (10.0, 5.0);

/// One robot, ours or one of a maker, on its way with the payload of `T-1` from M to D, not
/// yet past the node its wait node lies off.
pub(super) async fn loaded(is_ours: bool, policy: &'static str) -> (Bench, Arc<dyn BenchRobot>) {
    let mut site = line_with_a_spur();
    site.policy = policy;
    loaded_on(site, is_ours).await
}

/// [`loaded`] on `site`, which has the nodes of [`line_with_a_spur`].
pub(super) async fn loaded_on(mut site: Site, is_ours: bool) -> (Bench, Arc<dyn BenchRobot>) {
    let log = Log::new();
    let at = (-5.0, 0.0);
    let robot: Arc<dyn BenchRobot> = if is_ours {
        let spec = OurSpec {
            id: Uuid::new_v4(),
            serial: "OUR-01",
            at,
            lag: Duration::from_millis(100),
            dials: Dials::BeforeThePort,
        };
        Arc::new(OurRobot::new(&spec, &log))
    } else {
        Arc::new(VdaRobot::new(&VdaSpec::new("VDA-01", at), &log))
    };
    for node in site.nodes.iter_mut().filter(|n| n.id == "S") {
        node.service_point = true;
    }
    let mut bench = Bench::new(site, vec![Arc::clone(&robot)], log);
    bench.start_fleet().await;
    let steps = vec![
        HostOrderStep::new(HostStepKind::Pick, "M"),
        HostOrderStep::new(HostStepKind::Drop, "D"),
    ];
    // People load and unload ours.
    let steps = if is_ours { Vec::new() } else { steps };
    bench.submit(HostOrder::new("T-1", "M", "D", "pallet").with_steps(steps));
    bench
        .until(PATIENCE, "the payload is on its way", |_| {
            robot.standing().0 > 2.0
        })
        .await;
    (bench, robot)
}

pub(super) async fn restart(bench: &mut Bench) {
    bench.cut_fleet();
    bench.pass(GONE).await;
    bench.start_fleet().await;
}

pub(super) fn is_at(robot: &Arc<dyn BenchRobot>, (x, y): (f64, f64)) -> bool {
    let at = robot.standing();
    (at.0 - x).hypot(at.1 - y) < 0.1
}

/// The robot goes on with its payload to where it goes. A fleet started since does not judge
/// the withdrawal again, though the payload is off the robot by then.
#[tokio::test(start_paused = true)]
async fn a_refused_withdrawal_leaves_the_order_to_its_end() {
    for is_ours in [false, true] {
        for restarts in [false, true] {
            let (mut bench, robot) = loaded(is_ours, "").await;
            bench.withdraw("T-1");
            bench
                .until(PATIENCE, "it is refused", |b| b.is_refused("T-1"))
                .await;
            assert_eq!(bench.state_of("T-1"), Some(HostOrderState::Processing));
            if restarts {
                restart(&mut bench).await;
            }
            bench
                .until(PATIENCE, "it is done", |b| b.is_completed("T-1"))
                .await;
            assert!(is_at(&robot, (20.0, 0.0)), "{:?}", robot.standing());
            assert_eq!(bench.ledger.refusals_of("T-1"), 1);
        }
    }
}

/// The robot turns off to the wait node, and waits there, held, whatever fleet runs. A person
/// has it go on, and it takes the payload where it goes.
#[tokio::test(start_paused = true)]
async fn a_robot_that_is_to_wait_does_at_the_wait_node() {
    const POLICY: &str = r#"{"payload_hold": {"on_cancel": "refuse_wait"}}"#;
    for is_ours in [false, true] {
        for restarts_at in [None, Some(3.0), Some(9.0)] {
            let (mut bench, robot) = loaded(is_ours, POLICY).await;
            bench.withdraw("T-1");
            bench
                .until(PATIENCE, "it is refused", |b| b.is_refused("T-1"))
                .await;
            if let Some(x) = restarts_at {
                bench
                    .until(PATIENCE, "it has gone on", |_| robot.standing().0 > x)
                    .await;
                restart(&mut bench).await;
            }
            bench
                .until(PATIENCE, "it stands at the wait node", |_| {
                    is_at(&robot, WAITS_AT)
                })
                .await;
            bench.pass(PAST_THE_WINDOW).await;
            assert!(is_at(&robot, WAITS_AT), "{:?}", robot.standing());
            let held = bench.held();
            assert_eq!(held.len(), 1, "{is_ours}, {restarts_at:?}");
            assert!(held[0].can_resume);
            assert_eq!(bench.state_of("T-1"), Some(HostOrderState::Processing));
            restart(&mut bench).await;
            bench.pass(Duration::from_secs(5)).await;
            assert_eq!(bench.held().len(), 1);
            let mission = held[0].mission_id.parse().expect("a mission's id");
            let went_on = bench.fleet().resume_held(mission).await;
            went_on.expect("it is held");
            bench
                .until(PATIENCE, "it is done", |b| b.is_completed("T-1"))
                .await;
            assert_eq!(bench.ledger.refusals_of("T-1"), 1);
        }
    }
}
