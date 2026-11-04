//! `ManagedSoftwareService`: the fleet's side of the agent's lower axis
//! (ADR-048).
//!
//! Plaintext on loopback, like order-sim's: only the agent on this host calls it,
//! and the loopback bind is the control.

use std::sync::Arc;
use std::time::Duration;

use probe_proto::managedsw as pb;
use probe_proto::managedsw::managed_software_service_server::ManagedSoftwareService;
use tokio::sync::watch;
use tonic::{Request, Response, Status};

use crate::runtime::RunState;
use crate::wire::BootPhase;

/// Package name the agent asks by, unless `FLEET_PACKAGE_NAME` names another.
pub const DEFAULT_PACKAGE_NAME: &str = "fleet";

/// Lower-axis address when `FLEET_PEER_ADDR` is unset (ADR-057 range).
pub const DEFAULT_PEER_ADDR: &str = "127.0.0.1:21062";

/// Suggested wait before asking again while work runs.
const RETRY_HINT_SECS: u32 = 30;

/// Refusal code while work runs or robots charge; values `missions` and `charging`.
pub const BUSY_CODE: &str = "fleet_busy";

/// Host pressure worth a warning; integer percentages because byte counts can
/// exceed the `f64` mantissa.
const MEMORY_PRESSURE_PCT: u64 = 90;
const DISK_PRESSURE_PCT: u64 = 5;

/// A request to run the shutdown sequence. The first one wins; its grace is how
/// long the asker waits before it kills (`None` = an OS signal, no one waiting).
#[derive(Clone)]
pub struct ShutdownRequest {
    tx: Arc<watch::Sender<Option<Asked>>>,
}

/// One ask for the shutdown sequence.
#[derive(Clone, Copy)]
struct Asked {
    grace: Option<Duration>,
}

impl Default for ShutdownRequest {
    fn default() -> Self {
        Self {
            tx: Arc::new(watch::channel(None).0),
        }
    }
}

impl ShutdownRequest {
    /// Ask for the sequence. False when it was already asked for.
    #[must_use]
    pub fn request(&self, grace: Option<Duration>) -> bool {
        self.tx.send_if_modified(|asked| {
            if asked.is_some() {
                return false;
            }
            *asked = Some(Asked { grace });
            true
        })
    }

    /// Wait for the first ask; returns its grace.
    pub async fn requested(&self) -> Option<Duration> {
        let mut asked = self.tx.subscribe();
        loop {
            if let Some(Asked { grace }) = *asked.borrow_and_update() {
                return grace;
            }
            // The sender lives in `self`, so the channel cannot close under us.
            let _ = asked.changed().await;
        }
    }
}

/// This process's lower-axis surface.
pub struct ManagedSurface {
    package_name: String,
    status: watch::Receiver<RunState>,
    shutdown: ShutdownRequest,
    version: String,
}

impl ManagedSurface {
    /// The surface over the run's published state.
    #[must_use]
    pub fn new(
        package_name: String,
        status: watch::Receiver<RunState>,
        shutdown: ShutdownRequest,
    ) -> Self {
        Self {
            package_name,
            status,
            shutdown,
            version: env!("CARGO_PKG_VERSION").to_owned(),
        }
    }

    fn other_package(&self, asked: &str) -> Option<String> {
        (!asked.is_empty() && asked != self.package_name).then(|| {
            format!(
                "this endpoint serves `{}`, not `{asked}`",
                self.package_name
            )
        })
    }
}

/// `part / whole` as a percentage without loss; `None` when `whole` is 0.
fn percent(part: u64, whole: u64) -> Option<u64> {
    (whole > 0)
        .then(|| u64::try_from(u128::from(part) * 100 / u128::from(whole)).unwrap_or(u64::MAX))
}

#[tonic::async_trait]
impl ManagedSoftwareService for ManagedSurface {
    /// Safe only when nothing runs or charges: the orders are in
    /// the ledger either way, but a stop leaves robots at the end of the path they
    /// were given and drops the traffic reservations. The way to empty the fleet
    /// is the solution's graceful stop; held work does not count.
    async fn query_safety(
        &self,
        request: Request<pb::SafetyQuery>,
    ) -> Result<Response<pb::SafetyVerdict>, Status> {
        let query = request.into_inner();
        if let Some(reason) = self.other_package(&query.package_name) {
            return Ok(Response::new(pb::SafetyVerdict {
                request_id: query.request_id,
                safe: false,
                reason,
                retry_after_secs: 0,
                ..Default::default()
            }));
        }
        let (under_way, charging) = {
            let state = self.status.borrow();
            (state.under_way, state.charging)
        };
        let safe = under_way == 0 && charging == 0;
        tracing::info!(under_way, charging, safe, "fleet: safety asked");
        Ok(Response::new(pb::SafetyVerdict {
            request_id: query.request_id,
            safe,
            reason: if safe {
                String::new()
            } else {
                format!(
                    "{under_way} mission(s) under way, {charging} robot(s) charging — stop the solution first"
                )
            },
            retry_after_secs: if safe { 0 } else { RETRY_HINT_SECS },
            reason_code: if safe {
                String::new()
            } else {
                BUSY_CODE.to_owned()
            },
            reason_params: if safe {
                std::collections::HashMap::new()
            } else {
                [
                    ("missions".to_owned(), under_way.to_string()),
                    ("charging".to_owned(), charging.to_string()),
                ]
                .into_iter()
                .collect()
            },
        }))
    }

    async fn push_host_health(
        &self,
        request: Request<pb::HostHealth>,
    ) -> Result<Response<pb::HostHealthAck>, Status> {
        let health = request.into_inner();
        if let Some(used) = percent(health.memory_used_bytes, health.memory_total_bytes)
            && used > MEMORY_PRESSURE_PCT
        {
            tracing::warn!(used_percent = used, "fleet: host memory is tight");
        }
        if let Some(free) = percent(health.disk_free_bytes, health.disk_total_bytes)
            && free < DISK_PRESSURE_PCT
        {
            tracing::warn!(free_percent = free, "fleet: host disk is nearly full");
        }
        Ok(Response::new(pb::HostHealthAck {
            request_id: health.request_id,
            accepted: true,
            preferred_interval_secs: 0,
        }))
    }

    /// Ready from the handover wait on: the process is up and its ledger restored.
    /// Holding `ready` until serving would read a fleet waiting for a stopped
    /// Solution as a failed install and roll it back. A standby too old to read
    /// the ledger is not ready: installed, it would never take over. One left
    /// to a person to promote is: its install is sound, and a rollback would
    /// not bring its database level.
    async fn alive(
        &self,
        request: Request<pb::AliveQuery>,
    ) -> Result<Response<pb::AliveReply>, Status> {
        let phase = self.status.borrow().phase;
        let detail = serde_json::to_value(phase)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();
        Ok(Response::new(pb::AliveReply {
            request_id: request.into_inner().request_id,
            ready: !matches!(phase, BootPhase::Stopping | BootPhase::StandbyIncompatible),
            version: self.version.clone(),
            detail,
        }))
    }

    async fn request_stop(
        &self,
        request: Request<pb::StopRequest>,
    ) -> Result<Response<pb::StopAck>, Status> {
        let request = request.into_inner();
        if let Some(detail) = self.other_package(&request.package_name) {
            return Ok(Response::new(pb::StopAck {
                request_id: request.request_id,
                accepted: false,
                detail,
            }));
        }
        let grace =
            (request.grace_secs > 0).then(|| Duration::from_secs(request.grace_secs.into()));
        let first = self.shutdown.request(grace);
        tracing::info!(
            grace_secs = request.grace_secs,
            first,
            "fleet: asked to stop"
        );
        Ok(Response::new(pb::StopAck {
            request_id: request.request_id,
            accepted: true,
            detail: String::new(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn surface(state: RunState) -> (ManagedSurface, ShutdownRequest) {
        let shutdown = ShutdownRequest::default();
        let (_tx, rx) = watch::channel(state);
        // The sender may drop: a watch receiver keeps the last value.
        (
            ManagedSurface::new("fleet".to_owned(), rx, shutdown.clone()),
            shutdown,
        )
    }

    fn query(package: &str) -> Request<pb::SafetyQuery> {
        Request::new(pb::SafetyQuery {
            request_id: "r".to_owned(),
            package_name: package.to_owned(),
            intent: pb::Intent::Stop as i32,
            expected_downtime_secs: 0,
        })
    }

    #[tokio::test]
    async fn a_fleet_with_work_under_way_or_charging_holds_the_stop() {
        for (under_way, charging) in [(2, 0), (0, 1)] {
            let (surface, _) = surface(RunState {
                under_way,
                charging,
                ..RunState::default()
            });
            let verdict = surface
                .query_safety(query("fleet"))
                .await
                .unwrap()
                .into_inner();
            assert!(!verdict.safe);
            assert!(
                verdict.reason.contains("stop the solution first"),
                "{}",
                verdict.reason
            );
            assert_eq!(verdict.retry_after_secs, RETRY_HINT_SECS);
            assert_eq!(verdict.reason_code, BUSY_CODE);
            assert_eq!(
                verdict.reason_params.get("missions"),
                Some(&under_way.to_string())
            );
            assert_eq!(
                verdict.reason_params.get("charging"),
                Some(&charging.to_string())
            );
        }
    }

    #[tokio::test]
    async fn an_idle_fleet_may_stop() {
        let (surface, _) = surface(RunState::default());
        let verdict = surface
            .query_safety(query("fleet"))
            .await
            .unwrap()
            .into_inner();
        assert!(verdict.safe);
    }

    #[tokio::test]
    async fn another_package_name_is_refused() {
        let (surface, _) = surface(RunState::default());
        let verdict = surface
            .query_safety(query("order-sim"))
            .await
            .unwrap()
            .into_inner();
        assert!(!verdict.safe);
    }

    #[tokio::test]
    async fn a_stop_request_starts_the_sequence_once_with_its_grace() {
        let (surface, shutdown) = surface(RunState::default());
        let ack = surface
            .request_stop(Request::new(pb::StopRequest {
                request_id: "r".to_owned(),
                package_name: "fleet".to_owned(),
                intent: pb::Intent::Stop as i32,
                grace_secs: 30,
            }))
            .await
            .unwrap()
            .into_inner();
        assert!(ack.accepted);
        assert_eq!(shutdown.requested().await, Some(Duration::from_secs(30)));
        assert!(!shutdown.request(None), "the first ask wins");
    }

    #[tokio::test]
    async fn alive_is_ready_while_awaiting_the_handover_but_not_while_stopping() {
        for (phase, ready) in [
            (BootPhase::AwaitingHandover, true),
            (BootPhase::Serving, true),
            (BootPhase::Stopping, false),
            (BootPhase::StandbyIncompatible, false),
            (BootPhase::StandbyManual, true),
        ] {
            let (surface, _) = surface(RunState {
                phase,
                ..RunState::default()
            });
            let reply = surface
                .alive(Request::new(pb::AliveQuery {
                    request_id: "r".to_owned(),
                }))
                .await
                .unwrap()
                .into_inner();
            assert_eq!(reply.ready, ready, "{phase:?}");
        }
    }

    /// The agent confirms an install through `Alive`: a standby must pass it and
    /// say what it is, and nothing it runs holds a stop.
    #[tokio::test]
    async fn a_standby_is_alive_as_the_standby_and_may_stop() {
        let (surface, _) = surface(RunState {
            phase: BootPhase::Standby,
            ..RunState::default()
        });
        let reply = surface
            .alive(Request::new(pb::AliveQuery {
                request_id: "r".to_owned(),
            }))
            .await
            .unwrap()
            .into_inner();
        assert!(reply.ready);
        assert_eq!(reply.detail, "standby");
        let verdict = surface
            .query_safety(query("fleet"))
            .await
            .unwrap()
            .into_inner();
        assert!(verdict.safe);
    }
}
