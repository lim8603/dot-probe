//! Lower-axis calls: the `ManagedSoftwareService` client.
//!
//! # The timeout is part of the contract
//!
//! To the agent, a managed program that does not answer and one that answers slowly must be
//! the same. Without a bound an install would hang forever at *querying safety*, a state
//! worse than a refusal because the operator has no reason to read. So every call has a
//! bound, and exceeding it folds into [`PeerVerdict::Unreachable`], which holds.

use std::time::Duration;

use probe_proto::managedsw as pb;
use probe_proto::managedsw::managed_software_service_client::ManagedSoftwareServiceClient;
use tonic::transport::{Channel, Endpoint};

use crate::peers::safety::{PeerVerdict, ReasonCode, SafetyIntent};

/// Bound on one lower-axis call. Generous, since the peer runs on the same host by default:
/// taking longer than this means blocked, not slow.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(5);

/// Bound on establishing the connection. Short, since the peer is local by default.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);

/// Handle attached to one managed program.
///
/// The channel opens lazily: the agent must come up even when the managed program is not
/// running yet (starting it is the agent's job), and the channel reconnects by itself to a
/// peer that died and came back.
#[derive(Clone)]
pub struct PeerClient {
    package_name: String,
    endpoint: String,
    channel: Channel,
}

impl PeerClient {
    /// Builds a handle from an address without connecting yet.
    ///
    /// # Errors
    ///
    /// When the address cannot be used as a gRPC endpoint.
    pub fn connect_lazy(
        package_name: &str,
        endpoint: &str,
    ) -> Result<Self, tonic::transport::Error> {
        let channel = probe_tls::grpc::connect_lazy(
            &Endpoint::from_shared(endpoint.to_owned())?
                .connect_timeout(CONNECT_TIMEOUT)
                .timeout(CALL_TIMEOUT),
        );
        Ok(Self {
            package_name: package_name.to_owned(),
            endpoint: endpoint.to_owned(),
            channel,
        })
    }

    /// Which package this handle belongs to.
    #[must_use]
    pub fn package_name(&self) -> &str {
        &self.package_name
    }

    /// Where it connects.
    #[must_use]
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    fn client(&self) -> ManagedSoftwareServiceClient<Channel> {
        // Cloning a tonic channel clones the handle, not the connection.
        ManagedSoftwareServiceClient::new(self.channel.clone())
    }

    /// *May it stop now?*
    ///
    /// Returns no error: a transport failure is one kind of answer
    /// ([`PeerVerdict::Unreachable`]), and callers must weigh it like a refusal. Returning a
    /// `Result` would let a single `?` leak a proceed.
    pub async fn query_safety(
        &self,
        intent: SafetyIntent,
        expected_downtime_secs: u32,
    ) -> PeerVerdict {
        let request = pb::SafetyQuery {
            request_id: new_request_id(),
            package_name: self.package_name.clone(),
            intent: intent_to_proto(intent) as i32,
            expected_downtime_secs,
        };

        match bounded(self.client().query_safety(request)).await {
            Ok(response) => {
                let verdict = response.into_inner();
                if verdict.safe {
                    PeerVerdict::Clear
                } else {
                    PeerVerdict::Refused {
                        code: (!verdict.reason_code.is_empty()).then(|| ReasonCode {
                            code: verdict.reason_code,
                            params: verdict.reason_params.into_iter().collect(),
                        }),
                        reason: verdict.reason,
                        retry_after_secs: verdict.retry_after_secs,
                    }
                }
            }
            Err(status) => PeerVerdict::Unreachable {
                detail: describe(&status),
            },
        }
    }

    /// Pushes host metrics. They are for the managed program's self-protection, so a failure
    /// leaves the agent nothing to do; the next tick sends again.
    ///
    /// Returns the interval the peer prefers, in seconds. 0 = the agent decides.
    pub async fn push_host_health(&self, health: pb::HostHealth) -> Option<u32> {
        match bounded(self.client().push_host_health(health)).await {
            Ok(response) => {
                let ack = response.into_inner();
                ack.accepted.then_some(ack.preferred_interval_secs)
            }
            Err(_) => None,
        }
    }

    /// *Stop cleanly and exit.* True when the peer accepted and will exit on its own; any
    /// other answer (refusal, `UNIMPLEMENTED`, no answer) is false, and the caller kills.
    pub async fn request_stop(&self, intent: SafetyIntent, grace_secs: u32) -> bool {
        let request = pb::StopRequest {
            request_id: new_request_id(),
            package_name: self.package_name.clone(),
            intent: intent_to_proto(intent) as i32,
            grace_secs,
        };
        match bounded(self.client().request_stop(request)).await {
            Ok(response) => response.into_inner().accepted,
            Err(status) => {
                tracing::debug!(
                    package = %self.package_name,
                    detail = %describe(&status),
                    "agent: no graceful stop from the managed software"
                );
                false
            }
        }
    }

    /// *Is it up?* Answering at all proves the process exists, but what this call actually
    /// asks is whether it can serve.
    ///
    /// `None` = no answer. Even with `Some(reply)`, `ready == false` means not yet.
    pub async fn alive(&self) -> Option<pb::AliveReply> {
        let request = pb::AliveQuery {
            request_id: new_request_id(),
        };
        bounded(self.client().alive(request))
            .await
            .ok()
            .map(tonic::Response::into_inner)
    }
}

/// One call whole within [`CONNECT_TIMEOUT`] + [`CALL_TIMEOUT`]. The channel's
/// timeout ends at the response headers, and a peer that stalls on the message or
/// the trailers after them would hold the caller for good. Past the bound the call
/// ends as `DEADLINE_EXCEEDED`, which every caller reads as no answer.
async fn bounded<T>(
    call: impl std::future::Future<Output = Result<T, tonic::Status>>,
) -> Result<T, tonic::Status> {
    match tokio::time::timeout(CONNECT_TIMEOUT + CALL_TIMEOUT, call).await {
        Ok(answer) => answer,
        Err(_) => Err(tonic::Status::deadline_exceeded(
            "the peer did not answer in time",
        )),
    }
}

/// Opaque correlation id the peer may log.
fn new_request_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn intent_to_proto(intent: SafetyIntent) -> pb::Intent {
    match intent {
        SafetyIntent::Stop => pb::Intent::Stop,
        SafetyIntent::Restart => pb::Intent::Restart,
        SafetyIntent::Update => pb::Intent::Update,
    }
}

/// Transport failure as one line for the operator. `Display` on `Status` drags the
/// `metadata` along and buries the reason.
fn describe(status: &tonic::Status) -> String {
    let message = status.message().trim();
    if message.is_empty() {
        status.code().to_string()
    } else {
        format!("{}: {message}", status.code())
    }
}
