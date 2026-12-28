//! The robot's self check as the state frame reports it.
//!
//! The loops keep the check in fixed-size values that name devices by their place
//! among those watched and alarms by their code. The fleet reads names: the devices'
//! as the robot's model names them, and the alarms' as the fleet knows them.

use probe_fleet_interface::self_check as wire;
use probe_robot::self_check::{CheckItem, CheckOccasion, CheckStep, SelfCheck, StepState};

/// `check` as the state frame carries it, with each device a step waits for named by
/// `device_name`. A place with no name is left out: it names no device watched.
pub fn reported<'a>(
    check: &SelfCheck,
    device_name: impl Fn(usize) -> Option<&'a str>,
) -> wire::SelfCheck {
    wire::SelfCheck {
        occasion: match check.occasion {
            CheckOccasion::Boot => wire::CheckOccasion::Boot,
            CheckOccasion::AfterCharge => wire::CheckOccasion::AfterCharge,
        },
        finished: check.finished,
        steps: check
            .steps()
            .iter()
            .map(|step| reported_step(step, &device_name))
            .collect(),
    }
}

fn reported_step<'a>(
    step: &CheckStep,
    device_name: &impl Fn(usize) -> Option<&'a str>,
) -> wire::CheckStep {
    wire::CheckStep {
        item: match step.item {
            CheckItem::DevicesAnswer => wire::CheckItem::DevicesAnswer,
            CheckItem::SafetySelfTest => wire::CheckItem::SafetySelfTest,
            CheckItem::MainContactorOpen => wire::CheckItem::MainContactorOpen,
            CheckItem::BrakeHold => wire::CheckItem::BrakeHold,
            CheckItem::BrakeReleaseTest => wire::CheckItem::BrakeReleaseTest,
            CheckItem::FirstPose => wire::CheckItem::FirstPose,
            CheckItem::ChargeContactorOpen => wire::CheckItem::ChargeContactorOpen,
            CheckItem::SteerDirection => wire::CheckItem::SteerDirection,
        },
        state: match step.state {
            StepState::Waiting => wire::CheckStepState::Waiting,
            StepState::Running => wire::CheckStepState::Running,
            StepState::Passed => wire::CheckStepState::Passed,
            StepState::Unconfirmed => wire::CheckStepState::Unconfirmed,
            StepState::Failed => wire::CheckStepState::Failed,
        },
        code: step.code.map(|code| code.name().to_owned()),
        waiting_for: step
            .waiting_for
            .places()
            .filter_map(|place| device_name(place).map(str::to_owned))
            .collect(),
        elapsed_ms: step.elapsed_ms,
        limit_ms: step.limit_ms,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_robot::alarm::codes;
    use probe_robot::self_check::DeviceSet;

    #[test]
    fn devices_and_alarms_are_reported_by_name() {
        let mut check = SelfCheck::new(CheckOccasion::Boot);
        check.push(
            CheckStep::new(CheckItem::DevicesAnswer, StepState::Failed)
                .raised(codes::DEVICE_NO_ANSWER_AT_BOOT)
                .waiting_for(DeviceSet::NONE.with(0).with(2).with(5)),
        );
        check.push(CheckStep::new(CheckItem::FirstPose, StepState::Running).timed(31_000, 30_000));
        check.finished = true;
        let names = ["scanner-front", "bms", "brake"];
        let said = reported(&check, |place| names.get(place).copied());

        assert_eq!(said.occasion, wire::CheckOccasion::Boot);
        assert!(said.finished);
        let devices = &said.steps[0];
        assert_eq!(devices.item, wire::CheckItem::DevicesAnswer);
        assert_eq!(devices.state, wire::CheckStepState::Failed);
        assert_eq!(devices.code.as_deref(), Some("DEVICE_NO_ANSWER_AT_BOOT"));
        assert_eq!(
            devices.waiting_for,
            ["scanner-front", "brake"],
            "a place nothing is watched at names nothing"
        );
        let pose = &said.steps[1];
        assert_eq!(pose.item, wire::CheckItem::FirstPose);
        assert_eq!(
            (pose.elapsed_ms, pose.limit_ms),
            (Some(31_000), Some(30_000))
        );
        assert_eq!(pose.code, None);
    }

    #[test]
    fn every_item_and_state_has_its_wire_name() {
        let items = [
            (CheckItem::DevicesAnswer, wire::CheckItem::DevicesAnswer),
            (CheckItem::SafetySelfTest, wire::CheckItem::SafetySelfTest),
            (
                CheckItem::MainContactorOpen,
                wire::CheckItem::MainContactorOpen,
            ),
            (CheckItem::BrakeHold, wire::CheckItem::BrakeHold),
            (
                CheckItem::BrakeReleaseTest,
                wire::CheckItem::BrakeReleaseTest,
            ),
            (CheckItem::FirstPose, wire::CheckItem::FirstPose),
            (
                CheckItem::ChargeContactorOpen,
                wire::CheckItem::ChargeContactorOpen,
            ),
        ];
        let states = [
            (StepState::Waiting, wire::CheckStepState::Waiting),
            (StepState::Running, wire::CheckStepState::Running),
            (StepState::Passed, wire::CheckStepState::Passed),
            (StepState::Unconfirmed, wire::CheckStepState::Unconfirmed),
            (StepState::Failed, wire::CheckStepState::Failed),
        ];
        for ((item, wire_item), (state, wire_state)) in
            items.into_iter().zip(states.into_iter().cycle())
        {
            let mut check = SelfCheck::new(CheckOccasion::AfterCharge);
            check.push(CheckStep::new(item, state));
            let said = reported(&check, |_| None);
            assert_eq!(said.occasion, wire::CheckOccasion::AfterCharge);
            assert_eq!(
                (said.steps[0].item, said.steps[0].state),
                (wire_item, wire_state)
            );
        }
    }
}
