//! `ManagedSoftwareService`: the side of order-sim that answers the agent (ADR-048 §5).
//!
//! This exists less because order-sim needs it than to show the contract can be
//! implemented: a third-party vendor must be able to integrate from
//! `proto/managed_sw.proto` alone, and that claim stays a claim until we have done it
//! once ourselves.
//!
//! # What "safe" means here
//!
//! The dangerous moment for order-sim is while published orders are still open. If it
//! dies then, the Fleet holds orders whose issuer has vanished, and the rewind and
//! reconciliation ledger keeps rows with no end. So the verdict rests on one number,
//! the count of orders in flight: not "is it busy" but "does it have something to lose".
//!
//! # Why plaintext on loopback
//!
//! Only the agent on the same host calls this surface. It differs from the upper axis
//! (ADR-041, mTLS) because the audience differs: the lower axis is implemented by third
//! parties, and requiring our CA would turn a three-call integration into a certificate
//! distribution project. The real control is the loopback bind: the surface is
//! unreachable from outside the host.

use std::sync::Arc;

use probe_proto::managedsw as pb;
use probe_proto::managedsw::managed_software_service_server::ManagedSoftwareService;
use tonic::{Request, Response, Status};

/// Name of this simulator in the agent's ledger. Must match `package_name` in
/// `managed.json` character for character: the agent asks by this name and
/// [`ManagedSurface::query_safety`] refuses any other.
pub const PACKAGE_NAME: &str = "order-sim";

/// Default lower-axis port, separate from the upper axis (`ORDER_SIM_GRPC_ADDR`, 21081):
/// sharing a port would drag that port's TLS policy onto this axis. The value sits below
/// the dynamic port range of every OS (Linux 32768+, Windows and macOS 49152+) so it
/// cannot collide with ephemeral ports (ADR-057).
pub const DEFAULT_PEER_PORT: u16 = 21091;

/// What the simulator must expose to answer the agent's questions.
///
/// A trait so [`ManagedSurface`] can be tested without the runner's `Runtime`: the
/// safety verdict is one line, but if that line is wrong the process dies holding
/// orders in flight.
pub trait SafetySource: Send + Sync + 'static {
    /// External ids of orders published but not yet finished.
    fn outstanding(&self) -> Vec<String>;
}

/// This process's lower-axis surface.
pub struct ManagedSurface<S: SafetySource> {
    source: Arc<S>,
    version: String,
}

impl<S: SafetySource> ManagedSurface<S> {
    /// Builds the surface over something that can inspect the simulator state.
    pub fn new(source: Arc<S>) -> Self {
        Self {
            source,
            version: env!("CARGO_PKG_VERSION").to_owned(),
        }
    }
}

/// Suggested interval before asking again. A hint, not a promise: the Fleet decides
/// when orders finish and we cannot know. Sending 0 (no estimate) would make the agent
/// fall back to its own, coarser policy.
const RETRY_HINT_SECS: u32 = 30;

/// Thresholds for a self-protection warning. Integer percentages for accuracy, not
/// taste: byte counts can exceed the `f64` mantissa.
const MEMORY_PRESSURE_PCT: u64 = 90;
const DISK_PRESSURE_PCT: u64 = 5;

/// `part / whole` as a percentage without loss; `None` when the denominator is 0.
///
/// Widens to `u128` because `part * 100` can overflow `u64` (from 184 EB). Floating
/// point is avoided for the same reason: byte counts exceed the `f64` mantissa.
fn percent(part: u64, whole: u64) -> Option<u64> {
    (whole > 0)
        .then(|| u64::try_from(u128::from(part) * 100 / u128::from(whole)).unwrap_or(u64::MAX))
}

#[tonic::async_trait]
impl<S: SafetySource> ManagedSoftwareService for ManagedSurface<S> {
    async fn query_safety(
        &self,
        request: Request<pb::SafetyQuery>,
    ) -> Result<Response<pb::SafetyVerdict>, Status> {
        let query = request.into_inner();

        // As the contract requires, one endpoint serves one piece of software. A different
        // name means the agent's ledger is out of step, and answering "safe" then would be
        // permission to kill some other process.
        if !query.package_name.is_empty() && query.package_name != PACKAGE_NAME {
            return Ok(Response::new(pb::SafetyVerdict {
                request_id: query.request_id,
                safe: false,
                reason: format!(
                    "this endpoint serves `{PACKAGE_NAME}`, not `{}`",
                    query.package_name
                ),
                retry_after_secs: 0,
                ..Default::default()
            }));
        }

        let outstanding = self.source.outstanding();
        let intent = pb::Intent::try_from(query.intent).unwrap_or(pb::Intent::Unspecified);

        // All three intents lose the same thing (disappearing with orders in hand); only the
        // outage length differs, so the verdict is not split. Splitting would make "restart
        // is fine", yet status reports arriving during a restart are lost just the same.
        let verdict = if outstanding.is_empty() {
            pb::SafetyVerdict {
                request_id: query.request_id,
                safe: true,
                ..Default::default()
            }
        } else {
            pb::SafetyVerdict {
                request_id: query.request_id,
                safe: false,
                // An operator reads this verbatim, so it uses people's words, not code's.
                reason: format!("{} order(s) still in flight", outstanding.len()),
                retry_after_secs: RETRY_HINT_SECS,
                reason_code: "orders_in_flight".to_owned(),
                reason_params: [("count".to_owned(), outstanding.len().to_string())]
                    .into_iter()
                    .collect(),
            }
        };

        tracing::info!(
            intent = ?intent,
            outstanding = outstanding.len(),
            safe = verdict.safe,
            "order-sim: safety asked"
        );
        Ok(Response::new(verdict))
    }

    async fn push_host_health(
        &self,
        request: Request<pb::HostHealth>,
    ) -> Result<Response<pb::HostHealthAck>, Status> {
        let health = request.into_inner();

        // Self-protection only goes as far as a warning. Slowing publication here would
        // shake the simulator's reproducibility (seed, hash); that decision belongs to the
        // scenario.
        if let Some(used) = percent(health.memory_used_bytes, health.memory_total_bytes)
            && used > MEMORY_PRESSURE_PCT
        {
            tracing::warn!(
                used_percent = used,
                "order-sim: host memory is tight — publications may start to lag"
            );
        }
        if let Some(free) = percent(health.disk_free_bytes, health.disk_total_bytes)
            && free < DISK_PRESSURE_PCT
        {
            tracing::warn!(free_percent = free, "order-sim: host disk is nearly full");
        }

        Ok(Response::new(pb::HostHealthAck {
            request_id: health.request_id,
            accepted: true,
            preferred_interval_secs: RETRY_HINT_SECS,
        }))
    }

    async fn alive(
        &self,
        request: Request<pb::AliveQuery>,
    ) -> Result<Response<pb::AliveReply>, Status> {
        Ok(Response::new(pb::AliveReply {
            request_id: request.into_inner().request_id,
            // Answering at all means the runner is up: this surface lives in the same process as
            // the publish loop and is not bound during boot.
            ready: true,
            version: self.version.clone(),
            detail: String::new(),
        }))
    }

    /// Left unimplemented on purpose: the agent then kills at once, which is safe here because
    /// `QuerySafety` already held the stop while orders were in flight. It also keeps order-sim
    /// the proof that a vendor may skip this optional call.
    async fn request_stop(
        &self,
        _request: Request<pb::StopRequest>,
    ) -> Result<Response<pb::StopAck>, Status> {
        Err(Status::unimplemented(
            "order-sim stops by being killed once it has nothing in flight",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed(Vec<String>);

    impl SafetySource for Fixed {
        fn outstanding(&self) -> Vec<String> {
            self.0.clone()
        }
    }

    fn surface(outstanding: &[&str]) -> ManagedSurface<Fixed> {
        ManagedSurface::new(Arc::new(Fixed(
            outstanding.iter().map(|s| (*s).to_owned()).collect(),
        )))
    }

    fn ask(package_name: &str, intent: pb::Intent) -> Request<pb::SafetyQuery> {
        Request::new(pb::SafetyQuery {
            request_id: "req-1".to_owned(),
            package_name: package_name.to_owned(),
            intent: intent as i32,
            expected_downtime_secs: 0,
        })
    }

    #[tokio::test]
    async fn idle_is_safe_to_stop() {
        let verdict = surface(&[])
            .query_safety(ask(PACKAGE_NAME, pb::Intent::Stop))
            .await
            .unwrap()
            .into_inner();
        assert!(verdict.safe);
        assert_eq!(verdict.request_id, "req-1", "the id must come back");
    }

    #[tokio::test]
    async fn orders_in_flight_refuse_with_a_reason_an_operator_can_read() {
        let verdict = surface(&["o-1", "o-2", "o-3"])
            .query_safety(ask(PACKAGE_NAME, pb::Intent::Update))
            .await
            .unwrap()
            .into_inner();
        assert!(!verdict.safe);
        assert_eq!(verdict.reason, "3 order(s) still in flight");
        assert_eq!(verdict.retry_after_secs, RETRY_HINT_SECS);
    }

    #[tokio::test]
    async fn a_restart_is_not_treated_as_cheaper_than_a_stop() {
        // Going easy on a restart would still lose the status reports that arrive during it.
        let verdict = surface(&["o-1"])
            .query_safety(ask(PACKAGE_NAME, pb::Intent::Restart))
            .await
            .unwrap()
            .into_inner();
        assert!(!verdict.safe);
    }

    #[tokio::test]
    async fn a_query_for_someone_else_is_refused() {
        // Answering "safe" here would say another process may be killed.
        let verdict = surface(&[])
            .query_safety(ask("vendor-wcs", pb::Intent::Stop))
            .await
            .unwrap()
            .into_inner();
        assert!(!verdict.safe);
        assert!(verdict.reason.contains("vendor-wcs"), "{}", verdict.reason);
    }

    #[tokio::test]
    async fn alive_reports_the_running_version() {
        let reply = surface(&[])
            .alive(Request::new(pb::AliveQuery {
                request_id: "a-1".to_owned(),
            }))
            .await
            .unwrap()
            .into_inner();
        assert!(reply.ready);
        assert_eq!(reply.version, env!("CARGO_PKG_VERSION"));
    }

    #[tokio::test]
    async fn host_health_is_acknowledged_with_a_preferred_interval() {
        let ack = surface(&[])
            .push_host_health(Request::new(pb::HostHealth {
                request_id: "h-1".to_owned(),
                cpu_percent: 12.0,
                memory_total_bytes: 16_000_000_000,
                memory_used_bytes: 8_000_000_000,
                disk_total_bytes: 500_000_000_000,
                disk_free_bytes: 200_000_000_000,
                host_uptime_secs: 3600,
                swap_in_use_percent: None,
                memory_pressure_percent: None,
            }))
            .await
            .unwrap()
            .into_inner();
        assert!(ack.accepted);
        assert_eq!(ack.preferred_interval_secs, RETRY_HINT_SECS);
    }
}
