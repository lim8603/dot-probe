//! The reporting loop: one tick serves both directions.
//!
//! Each tick reads the host once and sends that one reading both upward and downward:
//!
//! | Direction | What | Why |
//! |---|---|---|
//! | Up | `ReportHealth` stream to Solution | the ledger's `state` and `last_seen_at` are updated only from here |
//! | Down | `PushHostHealth` to managed programs | for their self-protection: they can shed load only if they know the host is struggling |
//!
//! It is read once for consistency, not cost. Separate reads would produce moments when the
//! numbers sent up and down differ, a defect nobody compares the two to notice.
//!
//! # The delegate carries on when cut off
//!
//! The loop runs even when Solution is unreachable, and keeps pushing downward while waiting
//! to reconnect. If losing the link upward also cut the managed programs' self-protection,
//! nobody would know exactly when the host is struggling (ADR-048: finish what was delegated
//! even when cut off).

use std::time::Duration;

use tokio::sync::watch;

use probe_proto::agent as pb;
use probe_proto::agent::agent_reporting_service_client::AgentReportingServiceClient;
use probe_proto::managedsw as mpb;

use crate::control::AgentControl;
use crate::health::{self, HostIndicators};

/// Default reporting interval. The agent sets the interval because Solution does not know
/// better than the agent how often it should speak (the same reason `HealthAck` returns no
/// interval).
pub const DEFAULT_INTERVAL: Duration = Duration::from_secs(15);

/// Wait before reconnecting. Too short storms a dead Solution; too long delays recovery.
pub const RECONNECT_DELAY: Duration = Duration::from_secs(5);

/// The shape the upper axis receives. The totals are not carried.
///
/// Frames go out every few seconds, while totals and core count change only when someone
/// opens the machine. Carrying values of different lifetimes at the same rate turns the
/// difference into standing bandwidth. Solution already holds the spec in its ledger
/// (`sw_instances.host_info`), so one field, `host_info_revision`, is enough to say *what
/// you cached is still right*.
fn host_to_proto(host: &HostIndicators) -> pb::HostIndicators {
    pb::HostIndicators {
        cpu_utilization: host.cpu_utilization,
        memory_used_bytes: host.memory_used_bytes,
        disk_free_bytes: host.disk_free_bytes,
        swap_in_use_ratio: host.swap_in_use_ratio,
        memory_pressure: host.memory_pressure,
        host_uptime_secs: host.host_uptime_secs,
        degraded_reason: host.degraded_reason.clone(),
        host_info_revision: host.host_info_revision.clone(),
    }
}

/// The shape the lower axis receives, built from the same reading as the upward one.
///
/// Totals are carried as is here. That looks asymmetric with the upper axis, but the reason
/// differs: managed programs shed their own load by these numbers. A ratio needs the total,
/// and the lower axis has no way to call `GetHostInfo` (`managed_sw.proto` imports nothing
/// and is the only file a vendor receives).
fn host_to_peer(host: &HostIndicators, request_id: String) -> mpb::HostHealth {
    mpb::HostHealth {
        request_id,
        // The lower-axis contract speaks percent (0 to 100), the upper axis a ratio (0 to 1). The
        // two contracts are written differently, so the conversion happens here and each side keeps
        // its own contract.
        cpu_percent: host.cpu_utilization * 100.0,
        memory_total_bytes: host.memory_total_bytes,
        memory_used_bytes: host.memory_used_bytes,
        disk_total_bytes: host.disk_total_bytes,
        disk_free_bytes: host.disk_free_bytes,
        host_uptime_secs: host.host_uptime_secs,
        swap_in_use_percent: host.swap_in_use_ratio.map(|r| r * 100.0),
        memory_pressure_percent: host.memory_pressure.map(|r| r * 100.0),
    }
}

/// When metrics could not be read, nothing is pushed downward.
///
/// Upward the reason is sent (*reachable, but observation is broken* is information).
/// Downward is different: managed programs shed load by these numbers, and a 0 reads as
/// *the host is idle*, making them take on more. Saying nothing is right when nothing was
/// read.
#[must_use]
pub fn should_push_down(host: &HostIndicators) -> bool {
    host.is_usable()
}

/// Starts the metric sampler on a dedicated OS thread and returns a view of the latest value.
///
/// The `sysinfo` backend is not `Send`: it holds platform handles that cannot cross threads.
/// So it is built inside the thread (a shape that fits anyway: sampling blocks, reporting
/// is async).
///
/// `watch` because only the latest value matters. With a queue, samples would pile up while
/// the sampler is slow and the report would trickle out CPU readings from moments already
/// past.
///
/// # Identity is read once
///
/// `platform()` enumerates NICs and mounts, so calling it every tick is a load in itself.
/// And these values change only when someone opens the machine (more RAM, a new disk, an OS
/// upgrade), which takes power down and restarts the agent with it: they cannot change
/// within a sampler's lifetime. Read once and stamped on every frame.
pub fn spawn_sampler<F, M>(make: F, interval: Duration) -> watch::Receiver<HostIndicators>
where
    F: FnOnce() -> Option<M> + Send + 'static,
    M: probe_system::SystemMonitorPort,
{
    let (tx, rx) = watch::channel(HostIndicators::degraded("no reading yet"));
    std::thread::spawn(move || {
        let Some(mut monitor) = make() else {
            let _ = tx.send(HostIndicators::degraded("no system monitor on this host"));
            return;
        };

        // Empty when unreadable, never a wrong revision. The receiver reads empty as *unknown*,
        // keeps its cache and does not mistake it for a mismatch.
        let revision = match monitor.platform() {
            Ok(info) => crate::hostinfo::revision(&info),
            Err(e) => {
                tracing::warn!(error = %e, "agent: cannot describe this host — frames carry no revision");
                String::new()
            }
        };

        loop {
            let frame =
                health::read_indicators(&mut monitor).with_host_info_revision(revision.clone());
            if tx.send(frame).is_err() {
                return; // The watcher is gone.
            }
            std::thread::sleep(interval);
        }
    });
    rx
}

/// One tick: the latest reading, both directions.
///
/// Returns the frame to separate building from sending: the frame is built and pushed down
/// even while the stream is disconnected.
pub async fn tick(
    control: &AgentControl,
    host: &HostIndicators,
    request_id: &str,
) -> pb::HealthReport {
    if should_push_down(host) {
        let payload = host_to_peer(host, request_id.to_owned());
        for peer in control.peers() {
            // Nothing to do on failure; the next tick sends again. A dead managed program is
            // already reported upward as `Unreachable`.
            let _ = peer.push_host_health(payload.clone()).await;
        }
    }

    pb::HealthReport {
        envelope: None,
        agent_id: control.identity().agent_id.to_string(),
        host_name: control.identity().host_name.clone(),
        host: Some(host_to_proto(host)),
        managed: control.managed_snapshot().await,
        agent_uptime_secs: control.uptime_secs(),
    }
}

/// Connects to Solution and streams frames, reconnecting when cut off.
///
/// Never returns: it runs for the life of the process.
pub async fn run(
    control: std::sync::Arc<AgentControl>,
    host: watch::Receiver<HostIndicators>,
    endpoint: String,
    interval: Duration,
) -> ! {
    let mut sequence: u64 = 0;
    loop {
        // The channel opens lazily. Pushing downward must go on even when not connected, so a
        // connection failure must not stop the loop.
        let channel = match crate::solution_link::endpoint(&endpoint) {
            Ok(ep) => probe_tls::grpc::connect_lazy(&ep),
            Err(e) => {
                tracing::error!(error = %e, %endpoint, "agent: unusable reporting endpoint");
                // A wrong address stays wrong next tick, but the lower axis is kept alive
                // regardless.
                loop {
                    sequence += 1;
                    // Do not hold the guard across an await: `watch` borrows behind a synchronous
                    // lock.
                    let snapshot = host.borrow().clone();
                    let _ = tick(&control, &snapshot, &format!("t-{sequence}")).await;
                    tokio::time::sleep(interval).await;
                }
            }
        };

        let (tx, rx) = tokio::sync::mpsc::channel::<pb::HealthReport>(4);
        let control_for_stream = std::sync::Arc::clone(&control);
        let stream_endpoint = endpoint.clone();
        let sender = tokio::spawn(async move {
            let mut client = AgentReportingServiceClient::new(channel);
            match client
                .report_health(tokio_stream::wrappers::ReceiverStream::new(rx))
                .await
            {
                Ok(ack) => tracing::info!(
                    frames = ack.into_inner().accepted_frames,
                    "agent: reporting stream closed"
                ),
                Err(status) => tracing::warn!(
                    endpoint = %stream_endpoint,
                    code = %status.code(),
                    "agent: reporting stream ended — retrying"
                ),
            }
            drop(control_for_stream);
        });

        // Tick while the stream is alive.
        loop {
            sequence += 1;
            let snapshot = host.borrow().clone();
            let frame = tick(&control, &snapshot, &format!("t-{sequence}")).await;
            if tx.send(frame).await.is_err() {
                // The receiver is gone, so the stream broke. Leave the loop and reconnect.
                break;
            }
            tokio::time::sleep(interval).await;
        }

        drop(tx);
        let _ = sender.await;
        tokio::time::sleep(RECONNECT_DELAY).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usable() -> HostIndicators {
        HostIndicators {
            cpu_utilization: 0.5,
            memory_total_bytes: 16,
            memory_used_bytes: 8,
            ..HostIndicators::default()
        }
    }

    #[test]
    fn a_degraded_reading_is_not_pushed_down() {
        // A managed program receiving 0 reads *the host is idle* and takes on more.
        assert!(!should_push_down(&HostIndicators::degraded("no backend")));
        assert!(should_push_down(&usable()));
    }

    #[test]
    fn swap_and_memory_pressure_go_upward_as_read() {
        let host = HostIndicators {
            swap_in_use_ratio: Some(0.25),
            memory_pressure: Some(0.4),
            ..usable()
        };
        let frame = host_to_proto(&host);
        assert_eq!(frame.swap_in_use_ratio, Some(0.25));
        assert_eq!(frame.memory_pressure, Some(0.4));
        assert_eq!(host_to_proto(&usable()).memory_pressure, None);
    }

    #[test]
    fn swap_and_memory_pressure_go_downward_in_percent_and_stay_absent_when_unknown() {
        // A managed program sheds load on these itself, so it gets them as the upper axis does.
        let host = HostIndicators {
            swap_in_use_ratio: Some(0.25),
            memory_pressure: Some(0.4),
            ..usable()
        };
        let peer = host_to_peer(&host, "r".into());
        assert!((peer.swap_in_use_percent.expect("swap") - 25.0).abs() < 1e-9);
        assert!((peer.memory_pressure_percent.expect("pressure") - 40.0).abs() < 1e-9);
        let unknown = host_to_peer(&usable(), "r".into());
        assert_eq!(unknown.swap_in_use_percent, None);
        assert_eq!(unknown.memory_pressure_percent, None);
    }

    #[test]
    fn the_two_axes_keep_their_own_units() {
        // Ratio upward, percent downward: the contracts say so, and the conversion is here.
        let host = usable();
        assert!((host_to_proto(&host).cpu_utilization - 0.5).abs() < f64::EPSILON);
        assert!((host_to_peer(&host, "r".into()).cpu_percent - 50.0).abs() < f64::EPSILON);
    }

    #[test]
    fn the_degraded_reason_survives_to_the_upper_axis() {
        // The reason is sent upward: *reachable, but observation is broken* is information.
        let proto = host_to_proto(&HostIndicators::degraded("no reading for: cpu"));
        assert_eq!(proto.degraded_reason, "no reading for: cpu");
    }

    #[test]
    fn the_lower_axis_still_gets_the_totals() {
        // Dropping here what the upper axis drops would leave managed programs unable to compute
        // a ratio: without the total, *8 GB in use* could be idle or full.
        let peer = host_to_peer(&usable(), "r".into());
        assert_eq!(peer.memory_total_bytes, 16);
        assert_eq!(peer.memory_used_bytes, 8);
    }

    #[test]
    fn the_revision_rides_even_on_a_degraded_frame() {
        // A broken metric reading and what the machine is are separate facts. If a frame with a
        // reason also lost the identity, the receiver would come to doubt a sound cache.
        let host = HostIndicators::degraded("no backend").with_host_info_revision("cafef00d");
        let proto = host_to_proto(&host);
        assert_eq!(proto.host_info_revision, "cafef00d");
        assert_eq!(proto.degraded_reason, "no backend");
    }

    #[test]
    fn the_sampler_stamps_frames_with_the_revision_even_when_the_reading_fails() {
        use probe_system::stub::StubSystemMonitor;

        let machine = probe_system::PlatformInfo {
            os: "linux".to_owned(),
            arch: "aarch64".to_owned(),
            os_version: Some("6.3.0".to_owned()),
            os_name: Some("Ubuntu".to_owned()),
            host_name: Some("R-110".to_owned()),
            cpu_model: Some("Stub CPU".to_owned()),
            core_count: 8,
            memory_total_bytes: 32,
            disk_total_bytes: 512,
            mac_addresses: vec!["02:00:00:00:00:09".to_owned()],
        };
        let expected = crate::hostinfo::revision(&machine);

        // The queue is empty so `snapshot()` fails, but `platform()` answers. This test pins that
        // the identity is still reported when observation is broken.
        let rx = spawn_sampler(
            move || Some(StubSystemMonitor::erroring(Vec::new()).with_platform(machine)),
            Duration::from_millis(5),
        );

        // The channel starts as *not read yet*, so wait for the first sample.
        let mut frame = rx.borrow().clone();
        for _ in 0..200 {
            if !frame.host_info_revision.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
            frame = rx.borrow().clone();
        }

        assert_eq!(
            frame.host_info_revision, expected,
            "the sampler must stamp the same value GetHostInfo returns"
        );
        assert!(
            !frame.is_usable(),
            "the frame must be one whose reading failed"
        );
    }
}
