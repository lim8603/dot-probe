//! The self check a state frame carries. See ADR-090.

use probe_fleet_interface::self_check::{
    CheckItem, CheckOccasion, CheckStep, CheckStepState, SelfCheck,
};

use crate::pb;

#[must_use]
pub fn self_check_to_pb(check: &SelfCheck) -> pb::SelfCheck {
    pb::SelfCheck {
        occasion: occasion_to_pb(check.occasion).into(),
        finished: check.finished,
        steps: check.steps.iter().map(step_to_pb).collect(),
    }
}

/// A value this build does not know reads as `Unknown`, so a newer robot's
/// steps still show, unnamed, rather than vanish.
#[must_use]
pub fn self_check_from_pb(msg: &pb::SelfCheck) -> SelfCheck {
    SelfCheck {
        occasion: match pb::CheckOccasion::try_from(msg.occasion) {
            Ok(pb::CheckOccasion::Boot) => CheckOccasion::Boot,
            Ok(pb::CheckOccasion::AfterCharge) => CheckOccasion::AfterCharge,
            Ok(pb::CheckOccasion::Unspecified) | Err(_) => CheckOccasion::Unknown,
        },
        finished: msg.finished,
        steps: msg.steps.iter().map(step_from_pb).collect(),
    }
}

fn occasion_to_pb(occasion: CheckOccasion) -> pb::CheckOccasion {
    match occasion {
        CheckOccasion::Boot => pb::CheckOccasion::Boot,
        CheckOccasion::AfterCharge => pb::CheckOccasion::AfterCharge,
        _ => pb::CheckOccasion::Unspecified,
    }
}

fn step_to_pb(step: &CheckStep) -> pb::CheckStep {
    pb::CheckStep {
        item: item_to_pb(step.item).into(),
        state: state_to_pb(step.state).into(),
        code: step.code.clone().unwrap_or_default(),
        waiting_for: step.waiting_for.clone(),
        elapsed_ms: step.elapsed_ms,
        limit_ms: step.limit_ms,
    }
}

fn step_from_pb(msg: &pb::CheckStep) -> CheckStep {
    CheckStep {
        item: item_from_pb(msg.item),
        state: state_from_pb(msg.state),
        code: (!msg.code.is_empty()).then(|| msg.code.clone()),
        waiting_for: msg.waiting_for.clone(),
        elapsed_ms: msg.elapsed_ms,
        limit_ms: msg.limit_ms,
    }
}

fn item_to_pb(item: CheckItem) -> pb::CheckItem {
    match item {
        CheckItem::DevicesAnswer => pb::CheckItem::DevicesAnswer,
        CheckItem::SafetySelfTest => pb::CheckItem::SafetySelfTest,
        CheckItem::MainContactorOpen => pb::CheckItem::MainContactorOpen,
        CheckItem::BrakeHold => pb::CheckItem::BrakeHold,
        CheckItem::BrakeReleaseTest => pb::CheckItem::BrakeReleaseTest,
        CheckItem::FirstPose => pb::CheckItem::FirstPose,
        CheckItem::ChargeContactorOpen => pb::CheckItem::ChargeContactorOpen,
        CheckItem::SteerDirection => pb::CheckItem::SteerDirection,
        _ => pb::CheckItem::Unspecified,
    }
}

fn item_from_pb(item: i32) -> CheckItem {
    match pb::CheckItem::try_from(item) {
        Ok(pb::CheckItem::DevicesAnswer) => CheckItem::DevicesAnswer,
        Ok(pb::CheckItem::SafetySelfTest) => CheckItem::SafetySelfTest,
        Ok(pb::CheckItem::MainContactorOpen) => CheckItem::MainContactorOpen,
        Ok(pb::CheckItem::BrakeHold) => CheckItem::BrakeHold,
        Ok(pb::CheckItem::BrakeReleaseTest) => CheckItem::BrakeReleaseTest,
        Ok(pb::CheckItem::FirstPose) => CheckItem::FirstPose,
        Ok(pb::CheckItem::ChargeContactorOpen) => CheckItem::ChargeContactorOpen,
        Ok(pb::CheckItem::SteerDirection) => CheckItem::SteerDirection,
        Ok(pb::CheckItem::Unspecified) | Err(_) => CheckItem::Unknown,
    }
}

fn state_to_pb(state: CheckStepState) -> pb::CheckStepState {
    match state {
        CheckStepState::Waiting => pb::CheckStepState::Waiting,
        CheckStepState::Running => pb::CheckStepState::Running,
        CheckStepState::Passed => pb::CheckStepState::Passed,
        CheckStepState::Unconfirmed => pb::CheckStepState::Unconfirmed,
        CheckStepState::Failed => pb::CheckStepState::Failed,
        _ => pb::CheckStepState::Unspecified,
    }
}

fn state_from_pb(state: i32) -> CheckStepState {
    match pb::CheckStepState::try_from(state) {
        Ok(pb::CheckStepState::Waiting) => CheckStepState::Waiting,
        Ok(pb::CheckStepState::Running) => CheckStepState::Running,
        Ok(pb::CheckStepState::Passed) => CheckStepState::Passed,
        Ok(pb::CheckStepState::Unconfirmed) => CheckStepState::Unconfirmed,
        Ok(pb::CheckStepState::Failed) => CheckStepState::Failed,
        Ok(pb::CheckStepState::Unspecified) | Err(_) => CheckStepState::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use prost::Message as _;

    use super::*;

    fn step(item: CheckItem, state: CheckStepState) -> CheckStep {
        CheckStep {
            item,
            state,
            code: None,
            waiting_for: Vec::new(),
            elapsed_ms: None,
            limit_ms: None,
        }
    }

    /// Every item and state this build names crosses the wire and back, with
    /// the code, the devices waited for and the running step's lengths.
    #[test]
    fn a_check_crosses_the_wire_unchanged() {
        let items = [
            CheckItem::DevicesAnswer,
            CheckItem::SafetySelfTest,
            CheckItem::MainContactorOpen,
            CheckItem::BrakeHold,
            CheckItem::BrakeReleaseTest,
            CheckItem::FirstPose,
            CheckItem::ChargeContactorOpen,
            CheckItem::SteerDirection,
        ];
        let states = [
            CheckStepState::Waiting,
            CheckStepState::Running,
            CheckStepState::Passed,
            CheckStepState::Unconfirmed,
            CheckStepState::Failed,
        ];
        let mut steps: Vec<CheckStep> = items
            .iter()
            .zip(states.iter().cycle())
            .map(|(i, s)| step(*i, *s))
            .collect();
        steps[0].waiting_for = vec!["scanner-front".into(), "bms".into()];
        steps[0].elapsed_ms = Some(4_000);
        steps[0].limit_ms = Some(10_000);
        steps[4].code = Some("BRAKE_REENGAGE_UNCONFIRMED".into());
        for occasion in [CheckOccasion::Boot, CheckOccasion::AfterCharge] {
            let check = SelfCheck {
                occasion,
                finished: true,
                steps: steps.clone(),
            };
            let wire = self_check_to_pb(&check).encode_to_vec();
            let back = self_check_from_pb(&pb::SelfCheck::decode(wire.as_slice()).unwrap());
            assert_eq!(back, check);
        }
    }

    /// Values from a newer robot read as unknown, and an empty code as none.
    #[test]
    fn values_this_build_does_not_know_read_as_unknown() {
        let msg = pb::SelfCheck {
            occasion: 99,
            finished: false,
            steps: vec![pb::CheckStep {
                item: 99,
                state: 99,
                ..Default::default()
            }],
        };
        let check = self_check_from_pb(&msg);
        assert_eq!(check.occasion, CheckOccasion::Unknown);
        assert_eq!(
            check.steps,
            vec![step(CheckItem::Unknown, CheckStepState::Unknown)]
        );
    }
}
