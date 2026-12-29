//! Waiting for what robots say.

use std::time::Duration;

use probe_fleet_server::FleetRuntime;

/// How long a robot in this process may take over its first report.
const FIRST_REPORT_WITHIN: Duration = Duration::from_secs(20);

/// Waits until each robot of `rt` has reported. An order judged before any has is refused, as
/// nobody knows where a robot is, and on a busy machine the first tick can come sooner.
pub async fn first_reports(rt: &FleetRuntime) {
    tokio::time::timeout(FIRST_REPORT_WITHIN, async {
        while !rt.robot_snapshots().iter().all(|s| s.reported) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("every robot reports");
}
