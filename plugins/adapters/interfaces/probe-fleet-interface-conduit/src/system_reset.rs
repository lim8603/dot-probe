//! The system resets a state frame carries. See ADR-090.

use probe_fleet_interface::{SystemResetRefusal, SystemResetRefusalReason};

use crate::pb;

/// The wire form of `refusals`; an unknown reason goes out unspecified.
#[must_use]
pub fn system_reset_refusals_to_pb(refusals: &[SystemResetRefusal]) -> Vec<pb::SystemResetRefusal> {
    refusals
        .iter()
        .map(|refusal| pb::SystemResetRefusal {
            seq: refusal.seq,
            reason: match refusal.reason {
                SystemResetRefusalReason::Moving => pb::SystemResetRefusalReason::Moving,
                SystemResetRefusalReason::AutomaticWithNothingToRecover => {
                    pb::SystemResetRefusalReason::AutomaticWithNothingToRecover
                }
                SystemResetRefusalReason::NoAgent => pb::SystemResetRefusalReason::NoAgent,
                SystemResetRefusalReason::Unknown => pb::SystemResetRefusalReason::Unspecified,
            }
            .into(),
        })
        .collect()
}

/// A reason this side does not know, or none, reads as
/// [`SystemResetRefusalReason::Unknown`]: the robot still refused.
pub(crate) fn system_reset_refusals_from_pb(
    refusals: &[pb::SystemResetRefusal],
) -> Vec<SystemResetRefusal> {
    refusals
        .iter()
        .map(|refusal| SystemResetRefusal {
            seq: refusal.seq,
            reason: match pb::SystemResetRefusalReason::try_from(refusal.reason) {
                Ok(pb::SystemResetRefusalReason::Moving) => SystemResetRefusalReason::Moving,
                Ok(pb::SystemResetRefusalReason::AutomaticWithNothingToRecover) => {
                    SystemResetRefusalReason::AutomaticWithNothingToRecover
                }
                Ok(pb::SystemResetRefusalReason::NoAgent) => SystemResetRefusalReason::NoAgent,
                Ok(pb::SystemResetRefusalReason::Unspecified) | Err(_) => {
                    SystemResetRefusalReason::Unknown
                }
            },
        })
        .collect()
}
