//! A booted fleet asks Solution for its handover, and notes its
//! service on its run record so the next boot knows whom to ask for.

use std::time::Duration;

use probe_proto::fleetsignal::fleet_signal_service_client::FleetSignalServiceClient;
use probe_proto::fleetsignal::{HandoverAnswer, RequestHandoverRequest};
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

use crate::ledger::{Intake, ServiceNote};
use crate::runtime::{HandoverWaitReason, RunState};
use crate::serve::ServerCommand;

const RETRY_MIN: Duration = Duration::from_secs(1);
const RETRY_MAX: Duration = Duration::from_secs(30);
/// Solution sends `InitFleet`, world pack included, before it answers.
const ANSWER_TIMEOUT: Duration = Duration::from_mins(2);
/// How often a service note that could not be written is tried again.
const NOTE_RETRY: Duration = Duration::from_secs(5);

/// The fleet that asks: Solution hands over only a solution that chose the
/// fleet install on `host` (or its pair). See ADR-082.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Asker {
    /// This fleet's host, as its install is known to Solution.
    pub host: String,
    /// `FLEET_PAIR_ID`, for a fleet of a pair.
    pub pair_id: Option<Uuid>,
    /// `PROBE_SW_INSTANCE_ID`: this fleet's install on Solution's ledger, which the host
    /// agent passes once Solution has sent it. Solution finds the install by it first.
    pub sw_instance_id: Option<Uuid>,
}

/// Ask Solution at `addr` for the handover until it answers, 1 s doubling to
/// 30 s between tries. `last_solution` is the solution the previous run served.
/// A `HANDOVER_SENT` answer means `InitFleet` is already in; `HANDOVER_NONE`
/// stands the fleet released. Each time the reason it is still asking changes,
/// the runtime hears it, so an alarm past the deadline can say why.
pub fn spawn_request(
    addr: String,
    epoch: Uuid,
    last_solution: Option<String>,
    asker: Asker,
    commands: mpsc::Sender<ServerCommand>,
) {
    tokio::spawn(async move {
        let mut delay = RETRY_MIN;
        let mut failing = false;
        let mut told: Option<Option<HandoverWaitReason>> = None;
        loop {
            let answer = ask(&addr, epoch, last_solution.as_deref(), &asker).await;
            let reason = match &answer {
                Err(e) => reason_of(e.as_ref(), &asker),
                _ => None,
            };
            match answer {
                Ok((HandoverAnswer::HandoverSent, solution)) => {
                    tracing::info!(%solution, "Solution handed the solution over");
                    return;
                }
                Ok((HandoverAnswer::HandoverNone, _)) => {
                    let _ = commands.send(ServerCommand::NoHandover).await;
                    return;
                }
                Ok((HandoverAnswer::Unspecified, _)) => {
                    if !failing {
                        tracing::warn!("Solution answered the handover request with no answer");
                    }
                    failing = true;
                }
                Err(e) => {
                    if !failing {
                        tracing::warn!(
                            error = %e,
                            "no handover from Solution at {addr} yet: asking again, 1 s doubling to 30 s"
                        );
                    }
                    failing = true;
                }
            }
            if told.as_ref() != Some(&reason) {
                let _ = commands
                    .send(ServerCommand::HandoverWaiting(reason.clone()))
                    .await;
                told = Some(reason);
            }
            tokio::time::sleep(delay).await;
            delay = (delay * 2).min(RETRY_MAX);
        }
    });
}

/// Why Solution's refusal `error` leaves the fleet waiting: a gRPC status names
/// the install or host Solution could not place; an error with none means
/// Solution was not reached or did not answer in time. `None` for a refusal
/// that says nothing this fleet can act on.
fn reason_of(
    error: &(dyn std::error::Error + Send + Sync + 'static),
    asker: &Asker,
) -> Option<HandoverWaitReason> {
    let Some(status) = error.downcast_ref::<tonic::Status>() else {
        return Some(HandoverWaitReason::Unreachable);
    };
    match status.code() {
        tonic::Code::NotFound => asker.sw_instance_id.map(HandoverWaitReason::UnknownInstall),
        tonic::Code::FailedPrecondition => Some(HandoverWaitReason::Ambiguous {
            host: asker.host.clone(),
        }),
        tonic::Code::Unavailable | tonic::Code::DeadlineExceeded => {
            Some(HandoverWaitReason::Unreachable)
        }
        tonic::Code::Aborted => Some(HandoverWaitReason::HandoverFailed {
            detail: status.message().to_owned(),
        }),
        _ => None,
    }
}

async fn ask(
    addr: &str,
    epoch: Uuid,
    last_solution: Option<&str>,
    asker: &Asker,
) -> Result<(HandoverAnswer, String), Box<dyn std::error::Error + Send + Sync>> {
    // The whole call is bounded: the channel's timeout ends at the response
    // headers, and a Solution that stalls after them would hold the ask.
    let call = async {
        let channel =
            probe_tls::grpc::connect(&probe_tls::grpc::endpoint_for(addr)?.timeout(ANSWER_TIMEOUT))
                .await?;
        let answer = FleetSignalServiceClient::new(channel)
            .request_handover(RequestHandoverRequest {
                envelope: None,
                fleet_epoch: epoch.to_string(),
                last_solution_id: last_solution.unwrap_or_default().to_owned(),
                host: asker.host.clone(),
                pair_id: asker.pair_id.map(|p| p.to_string()).unwrap_or_default(),
                sw_instance_id: asker
                    .sw_instance_id
                    .map(|i| i.to_string())
                    .unwrap_or_default(),
            })
            .await?
            .into_inner();
        Ok::<_, Box<dyn std::error::Error + Send + Sync>>((answer.answer(), answer.solution_id))
    };
    tokio::time::timeout(ANSWER_TIMEOUT, call)
        .await
        .map_err(|_| format!("Solution did not answer within {ANSWER_TIMEOUT:?}"))?
}

/// Note run `epoch`'s service on its record whenever it changes. A note the
/// ledger did not take (not reached yet, or the record is written late) is
/// tried again every few seconds.
pub fn spawn_service_record(mut status: watch::Receiver<RunState>, intake: Intake, epoch: Uuid) {
    if matches!(intake, Intake::Volatile | Intake::Unavailable) {
        return;
    }
    tokio::spawn(async move {
        let mut noted: Option<ServiceNote> = None;
        let mut retry = tokio::time::interval(NOTE_RETRY);
        loop {
            tokio::select! {
                changed = status.changed() => {
                    if changed.is_err() {
                        return;
                    }
                }
                _ = retry.tick() => {}
            }
            let note = note_of(&status.borrow_and_update());
            if noted.as_ref() == Some(&note) {
                continue;
            }
            let Intake::Ledger(ledger) = intake.current() else {
                continue;
            };
            match ledger.note_service(epoch, &note).await {
                Ok(true) => noted = Some(note),
                Ok(false) => {}
                Err(e) => tracing::warn!("run record: the service was not noted: {e}"),
            }
        }
    });
}

fn note_of(state: &RunState) -> ServiceNote {
    ServiceNote {
        serving_solution: state.serving_solution.clone(),
        stop_state: state.stop_state.map(str::to_owned),
        world_hash: state.world_hash.clone(),
        applied_policy: state.applied_policy.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Solution's refusals name what a person must fix: an install it does not
    /// have, a host it cannot tell apart, or no answer at all.
    #[test]
    fn a_refusal_names_why_the_fleet_still_waits() {
        let install = Uuid::new_v4();
        let asker = Asker {
            host: "fleet-host".to_owned(),
            pair_id: None,
            sw_instance_id: Some(install),
        };
        let of = |status: tonic::Status, asker: &Asker| {
            let error: Box<dyn std::error::Error + Send + Sync> = Box::new(status);
            reason_of(error.as_ref(), asker)
        };
        assert_eq!(
            of(tonic::Status::not_found("no such install"), &asker),
            Some(HandoverWaitReason::UnknownInstall(install))
        );
        assert_eq!(
            of(tonic::Status::failed_precondition("two installs"), &asker),
            Some(HandoverWaitReason::Ambiguous {
                host: "fleet-host".to_owned()
            })
        );
        assert_eq!(
            of(tonic::Status::unavailable("down"), &asker),
            Some(HandoverWaitReason::Unreachable)
        );
        assert_eq!(
            of(tonic::Status::aborted("init refused"), &asker),
            Some(HandoverWaitReason::HandoverFailed {
                detail: "init refused".to_owned()
            }),
            "Solution answered: its way to the fleet failed"
        );
        let timeout: Box<dyn std::error::Error + Send + Sync> = "no answer in time".into();
        assert_eq!(
            reason_of(timeout.as_ref(), &asker),
            Some(HandoverWaitReason::Unreachable),
            "not reached at all"
        );
        assert_eq!(of(tonic::Status::internal("database"), &asker), None);
        let nameless = Asker {
            sw_instance_id: None,
            ..asker
        };
        assert_eq!(
            of(tonic::Status::not_found("no such install"), &nameless),
            None,
            "an install the fleet never named is not one Solution lacks"
        );
    }
}
