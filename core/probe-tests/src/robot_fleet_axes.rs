//! 로봇 층 ↔ Fleet 축 **번역이 한 곳에 서 있다** (TASK-168 §7-1).
//!
//! # 왜 열거가 둘인가
//!
//! 낱말은 같다 — 양쪽 다 ISO 3691-4 · IEC 60204-1 에서 왔다. 그런데 **열거는 각자
//! 든다**: `probe-robot` 이 `probe-fleet-interface` 를 당기면 로봇 도메인이 관제 포트에
//! 매여 층 방향이 뒤집힌다 (Master #151).
//!
//! 대신 값이 갈리는 것은 막아야 한다. 갈리면 조용히 일어나고, 드러나는 자리는 **실제
//! 로봇이 잘못 보고될 때**다. 그래서 번역을 **여기 한 곳**에 두고 전수 테스트로 지킨다 —
//! 두 크레이트가 다 보이는 유일한 자리이기 때문이다.
//!
//! ⚠ **오늘 이 번역을 부르는 생산 코드는 없다.** 로봇 층은 아직 Fleet 에 직접 보고하지
//! 않고, 그 자리는 첫 실어댑터가 만든다(이월 B2). 이 모듈이 지금 하는 일은 **두 어휘가
//! 이을 수 있는 상태로 남아 있는지**를 매 빌드 확인하는 것이다.

// RATIONALE(`match_same_arms`): 아래 세 함수의 `_ =>` 는 **앞으로 붙을 값**을 위한
// 가드다(양쪽 축이 다 `#[non_exhaustive]`). 그 몸통이 기존 팔과 같아 보이는 것은
// 우연이 아니라 **안전한 쪽이 하나뿐**이기 때문이고, 합치면 *"모르는 값"* 과
// *"아는 값"* 이 한 줄이 되어 나중에 값이 붙었을 때 어디를 고쳐야 하는지가 사라진다.
#![allow(clippy::match_same_arms)]

use probe_fleet_interface::state as fleet;
use probe_robot as robot;

/// 실행 축 — 로봇 → Fleet.
///
/// ⚠ **`Avoiding` 이 접힌다.** Fleet 축에는 그 값이 없다 — 관제에게 회피 중인 로봇은
/// 그냥 주행 중이고, VDA5050 도 `driving` 하나로 말한다 (#148 §4-D). 접는 것은 정보
/// 손실이지만 **관제가 그것으로 내리는 결정이 없다**: 「진행하지 못하고 있다」는 사실이
/// 필요해지면 그것은 등급이 있는 조건이라 알람 축이 든다(이월 B20).
#[must_use]
pub fn run_state_to_fleet(run: robot::RobotRunState) -> fleet::RobotRunState {
    match run {
        robot::RobotRunState::Initializing => fleet::RobotRunState::Initializing,
        robot::RobotRunState::Idle => fleet::RobotRunState::Idle,
        // 회피는 주행의 한 국면이다.
        robot::RobotRunState::Navigating | robot::RobotRunState::Avoiding => {
            fleet::RobotRunState::Navigating
        }
        robot::RobotRunState::Working => fleet::RobotRunState::Working,
        // `#[non_exhaustive]` — 새 값이 붙으면 여기서 잡는다.
        _ => fleet::RobotRunState::Idle,
    }
}

/// 모드 축 — 로봇 → Fleet. **값이 1:1 이다.**
#[must_use]
pub fn mode_to_fleet(mode: robot::RobotModeState) -> fleet::RobotModeState {
    match mode {
        robot::RobotModeState::Automatic => fleet::RobotModeState::Automatic,
        robot::RobotModeState::SemiAutomatic => fleet::RobotModeState::SemiAutomatic,
        robot::RobotModeState::Manual => fleet::RobotModeState::Manual,
        robot::RobotModeState::Maintenance => fleet::RobotModeState::Maintenance,
        robot::RobotModeState::Unknown => fleet::RobotModeState::Unknown,
        _ => fleet::RobotModeState::Unknown,
    }
}

/// 이상 축 — 로봇 → Fleet. **값이 1:1 이다.**
#[must_use]
pub fn fault_to_fleet(fault: robot::RobotFaultState) -> fleet::RobotFaultState {
    match fault {
        robot::RobotFaultState::None => fleet::RobotFaultState::None,
        robot::RobotFaultState::Fault => fleet::RobotFaultState::Fault,
        robot::RobotFaultState::EmergencyStop => fleet::RobotFaultState::EmergencyStop,
        _ => fleet::RobotFaultState::Fault,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 로봇 층의 **모든** 실행 값이 Fleet 값으로 간다.
    #[test]
    fn every_run_value_translates() {
        let cases = [
            (
                robot::RobotRunState::Initializing,
                fleet::RobotRunState::Initializing,
            ),
            (robot::RobotRunState::Idle, fleet::RobotRunState::Idle),
            (
                robot::RobotRunState::Navigating,
                fleet::RobotRunState::Navigating,
            ),
            (
                robot::RobotRunState::Avoiding,
                fleet::RobotRunState::Navigating,
            ),
            (robot::RobotRunState::Working, fleet::RobotRunState::Working),
        ];
        for (from, want) in cases {
            assert_eq!(run_state_to_fleet(from), want, "{from} → {want:?}");
        }
    }

    /// 모드는 **한 값도 접히지 않는다.** 접히면 판정이 갈린다 — 예를 들어
    /// `SemiAutomatic` 을 `Automatic` 으로 접으면 사람의 확인을 끼고 도는 로봇이
    /// 관제에서 완전 자동으로 읽히고, 그것이 #148 이 고친 바로 그 부류의 결함이다.
    #[test]
    fn no_mode_is_folded_into_another() {
        let all = [
            robot::RobotModeState::Automatic,
            robot::RobotModeState::SemiAutomatic,
            robot::RobotModeState::Manual,
            robot::RobotModeState::Maintenance,
            robot::RobotModeState::Unknown,
        ];
        let translated: Vec<_> = all.iter().map(|m| mode_to_fleet(*m)).collect();
        for (i, a) in translated.iter().enumerate() {
            for b in translated.iter().skip(i + 1) {
                assert_ne!(a, b, "두 모드가 같은 값으로 접혔다: {a:?}");
            }
        }
    }

    /// **작업 할당 판정이 양쪽에서 같은 답을 낸다.** 이것이 두 어휘를 유지하는 값을
    /// 치르는 이유이고, 갈리면 로봇은 거절하는데 관제는 준다(또는 반대).
    #[test]
    fn the_work_assignment_verdict_survives_translation() {
        let modes = [
            robot::RobotModeState::Automatic,
            robot::RobotModeState::SemiAutomatic,
            robot::RobotModeState::Manual,
            robot::RobotModeState::Maintenance,
            robot::RobotModeState::Unknown,
        ];
        for m in modes {
            assert_eq!(
                m.is_automatic(),
                mode_to_fleet(m).is_automatic(),
                "{m} 의 자동 판정이 번역에서 갈렸다"
            );
        }

        let faults = [
            robot::RobotFaultState::None,
            robot::RobotFaultState::Fault,
            robot::RobotFaultState::EmergencyStop,
        ];
        for f in faults {
            assert_eq!(
                f.is_clear(),
                fault_to_fleet(f).is_clear(),
                "{f} 의 이상 판정이 번역에서 갈렸다"
            );
        }
    }

    /// 로봇이 수동으로 서면 **번역된 뒤에도** 일을 받을 수 없다 — 이 Task 가 고친
    /// 결함이 층을 건너가서도 유지되는지.
    #[test]
    fn a_manual_robot_stays_unassignable_after_translation() {
        use probe_fleet_interface::types::{Capabilities, capability};
        use probe_robot::{RobotRuntime, RobotRuntimeConfig};

        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION);
        let mut rt = RobotRuntime::new(RobotRuntimeConfig::new(uuid::Uuid::new_v4(), caps));
        rt.initialize().unwrap();
        rt.set_teleop_engaged(true);

        assert!(!rt.can_dispatch());
        assert!(!mode_to_fleet(rt.mode()).is_automatic());
    }
}
