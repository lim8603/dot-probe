//! 로봇 층의 상태 축 — **셋이고, 서로 독립이다** (TASK-168).
//!
//! # 왜 갈랐나
//!
//! `RobotInternalState` 8값은 한 이름으로 **세 축**을 들고 있었다. 그 사실을 옛 전이표가
//! 스스로 적어 두고 있었는데, `can_transition_to` 앞에 「어디서든 갈 수 있다」 예외가
//! 셋 서 있었기 때문이다 — 그리고 그 셋이 정확히 **이상 둘 + 모드 하나**였다.
//! 전이도에 「모든 상태에서 떨어지는 화살표」가 필요하면 그것은 전이가 아니라 **다른
//! 축**이다 (#148 `*` 테스트).
//!
//! 갈랐더니 8값 중 **넷은 아무도 만들지 않고 있었다**는 것도 함께 드러났다
//! (`Working`·`Avoiding`·`ManualControl`·`Fault` — `state.rs` 자기 테스트 전용).
//! 그중 `ManualControl` 은 미완이 아니라 **결함**이었다: 수동 조작 경로는 이미 도는데
//! (`probe-runtime::teleop`, ADR-018) 그 경로가 이 상태를 안 건드려서, **사람이
//! 조이스틱으로 로봇을 모는 동안에도 로봇은 자기가 한가하다고 답했다.**
//!
//! # 어휘는 규격에서, 열거는 우리 것으로
//!
//! 낱말은 `ports/probe-fleet-interface` 와 같다(ISO 3691-4 · IEC 60204-1 §9.2.3.5 —
//! 조사 전문 `docs/safety/machine_safety_requirements.md`). 그런데 **열거는 각자 든다** —
//! 로봇 도메인이 관제 포트에 의존하면 층 방향이 뒤집힌다 (Master #151). 두 층을 잇는
//! 번역은 **한 곳**(`probe-tests::robot_fleet_axes`)에만 서고, 그 자리를 전수 테스트가 지킨다.
//!
//! # 이 층은 수신자가 아니라 **원천**이다
//!
//! Fleet 의 [`RobotModeState`] 는 `Unknown` 이 기본값이다 — 그쪽은 로봇이 말해 주기를
//! 기다리는 **수신자**라, 침묵이 「자동」으로 읽히면 안 된다. 여기는 반대다. 이 런타임이
//! 곧 그 로봇이고, **아무도 열쇠를 안 돌렸다는 것은 기계가 자기 프로그램을 돌고 있다는
//! 뜻**이다. 그래서 기본값이 [`RobotModeState::Automatic`] 이고, 그 차이는 위치의
//! 차이이지 규율의 예외가 아니다.

use serde::{Deserialize, Serialize};

use crate::error::RobotError;

// ── RobotRunState ───────────────────────────────────────────────────

/// 로봇이 **지금 하고 있는 것**.
///
/// **전부 진행형이다** — 그것이 이 축의 소속 판정이다 (#148 시제 테스트). 과거분사로
/// 읽히는 것(`Paused`·`Stopped`)은 *"하고 있는 일"* 이 아니라 *"놓여 있는 조건"* 이라
/// 여기 들지 않는다.
///
/// ⚠ **`Avoiding` 은 Fleet 축에 없고 여기에는 있다.** 관제에게 회피 중인 로봇은 그냥
/// 주행 중이지만(VDA5050 도 `driving` 하나로 말한다), 로봇 자신에게는 다른 일이다 —
/// 국소 장애물 회피가 사는 층이 여기이기 때문이다 (#148 §4-D 가 Fleet 에서 뺀 근거가
/// 이 층에서는 그대로 「남긴다」는 뜻이 된다).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub enum RobotRunState {
    /// 기동 중. 아직 일을 받을 수 없다.
    #[default]
    Initializing,
    /// 쉬고 있다 — 일을 받을 수 있는 **유일한** 실행 상태.
    Idle,
    /// 경로를 따라 주행 중.
    Navigating,
    /// 장애물을 피해 도는 중. 주행의 한 국면이지만 **로봇이 스스로 든 것**이라 따로 선다.
    Avoiding,
    /// 작업 스텝 수행 중 (집기·놓기 등).
    ///
    /// ⚠ **아직 생산자가 없다** — `TaskSpec` 이 waypoint 만 들기 때문이다. 「곧 온다」가
    /// 맞아서 남겼다(ADR-021 이 `StepKind` 를 이미 고정했다 · Master #151). 안 올 값이면
    /// 계약에 두지 않는다는 규율과 어긋나지 않는다.
    Working,
}

impl RobotRunState {
    /// 지금 일을 수행 중인가.
    #[must_use]
    pub const fn is_active(self) -> bool {
        matches!(self, Self::Navigating | Self::Working | Self::Avoiding)
    }

    /// 실행 축이 일을 받을 수 있는 자리에 있는가.
    ///
    /// ⚠ **이것만으로 작업을 받지 못한다** — 판정은 [`RobotRuntime::can_dispatch`] 한
    /// 줄이고 거기에 모드와 이상이 함께 든다.
    ///
    /// [`RobotRuntime::can_dispatch`]: crate::runtime::RobotRuntime::can_dispatch
    #[must_use]
    pub const fn is_idle(self) -> bool {
        matches!(self, Self::Idle)
    }

    /// 전이를 시도한다.
    ///
    /// # Errors
    ///
    /// 허용되지 않은 전이면 [`RobotError::InvalidTransition`].
    pub fn transition_to(self, target: Self) -> Result<Self, RobotError> {
        if self.can_transition_to(target) {
            Ok(target)
        } else {
            Err(RobotError::InvalidTransition {
                from: self,
                to: target,
            })
        }
    }

    /// 이 전이가 유효한가.
    ///
    /// **예외가 없다.** 옛 판에는 앞에 세 줄이 있었고(어디서든 비상정지 · 어디서든 고장 ·
    /// 활성이면 수동) 그 셋이 이 축의 것이 아니었다. 이제 표 하나가 전부다.
    #[must_use]
    pub const fn can_transition_to(self, target: Self) -> bool {
        matches!(
            (self, target),
            (Self::Initializing | Self::Working, Self::Idle)
                | (Self::Idle, Self::Navigating | Self::Working)
                | (Self::Navigating, Self::Avoiding | Self::Idle)
                | (Self::Avoiding, Self::Navigating | Self::Idle)
        )
    }
}

impl std::fmt::Display for RobotRunState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::Initializing => "Initializing",
            Self::Idle => "Idle",
            Self::Navigating => "Navigating",
            Self::Avoiding => "Avoiding",
            Self::Working => "Working",
        };
        f.write_str(s)
    }
}

// ── RobotModeState ──────────────────────────────────────────────────

/// 운영 모드 — **사람이 정하고 소프트웨어는 읽는다**.
///
/// ISO 3691-4 가 `automatic` / `manual` / `maintenance` 를 정의하고, IEC 60204-1
/// §9.2.3.5 가 모드 선택기를 **각 위치에서 잠글 수 있을 것**과 **위치당 정확히 하나의
/// 모드**를 요구한다. 그래서 이 축은 배타적이고, *"자동으로 되돌리기"* 같은 기능은
/// 만들 수 있는 것이 아니다.
///
/// **전이가 아니라 입력이다.** 옛 판은 `can_transition_to(ManualControl)` 이 `false` 를
/// 낼 수 있었는데, 그것은 *"사람이 돌린 열쇠를 소프트웨어가 거부한다"* 는 뜻이라 틀렸다.
/// 별도 칸이 되면 **거절할 문법 자체가 없다** — 위험은 경고가 아니라 구조로 막는다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub enum RobotModeState {
    /// 자동. 작업 할당을 여는 **유일한** 값이다.
    ///
    /// 이 층에서 이것이 기본값인 이유는 모듈 문서 §「이 층은 수신자가 아니라 원천이다」
    /// 에 있다 — Fleet 의 같은 이름 열거와 **기본값이 반대**이고, 그 차이는 의도한 것이다.
    #[default]
    Automatic,
    /// 반자동 — 스스로 움직이되 사람의 확인을 낀다.
    SemiAutomatic,
    /// 수동 — *"모든 조작이 운전자의 제어 아래"* (ISO 3691-4). 이 모드에서는 인체 감지가
    /// 무효화될 수 있어 **보호장치 없이 사람이 옆에 있을 수 있다.**
    Manual,
    /// 정비 — *"정비 목적의 수동 조작"* (ISO 3691-4). **고장이 아니다**; 고장으로 보고하면
    /// 이미 정비 중인 기계에 사람을 또 보낸다.
    Maintenance,
    /// 아직 모른다. 이 층에서는 **열쇠 판독기가 붙었는데 아직 안 읽힌** 경우에만 선다.
    Unknown,
}

impl RobotModeState {
    /// 자동 제어 아래인가.
    ///
    /// **거부 목록이 아니라 허용 한 줄이다** — `#[non_exhaustive]` 에 값이 붙어도
    /// 아무도 필터를 고치는 것을 잊지 않고 안전한 쪽에 선다.
    #[must_use]
    pub const fn is_automatic(self) -> bool {
        matches!(self, Self::Automatic)
    }
}

impl std::fmt::Display for RobotModeState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::Automatic => "Automatic",
            Self::SemiAutomatic => "SemiAutomatic",
            Self::Manual => "Manual",
            Self::Maintenance => "Maintenance",
            Self::Unknown => "Unknown",
        };
        f.write_str(s)
    }
}

// ── RobotFaultState ─────────────────────────────────────────────────

/// 로봇이 보고하는 이상.
///
/// [`RobotModeState`] 와 갈린 이유는 **정비 열쇠가 고장이 아니고 비상정지가 모드가
/// 아니기** 때문이다.
///
/// **집합이 아니라 한 값이다.** 로봇은 이상을 여럿 동시에 들 수 있지만(VDA5050 이
/// `errors[]` 로 나르는 이유가 그것이다) 이 축이 답하는 질문은 *"이 로봇을 써도 되나"*
/// 하나이고 그 답은 한 비트다. *"무엇이 잘못됐나"* 는 알람 축(`AlarmGrade`)이 든다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub enum RobotFaultState {
    /// 이상 없음.
    #[default]
    None,
    /// 고장.
    Fault,
    /// 비상정지. **고장을 이긴다** — 둘 다면 사람이 먼저 알아야 할 것은 이쪽이다.
    EmergencyStop,
}

impl RobotFaultState {
    /// 이상이 없는가.
    #[must_use]
    pub const fn is_clear(self) -> bool {
        matches!(self, Self::None)
    }
}

impl std::fmt::Display for RobotFaultState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::None => "None",
            Self::Fault => "Fault",
            Self::EmergencyStop => "EmergencyStop",
        };
        f.write_str(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── 실행 축 ─────────────────────────────────────────────────────

    #[test]
    fn init_to_idle() {
        assert_eq!(
            RobotRunState::Initializing
                .transition_to(RobotRunState::Idle)
                .unwrap(),
            RobotRunState::Idle
        );
    }

    #[test]
    fn idle_opens_navigating_and_working() {
        let s = RobotRunState::Idle;
        assert!(s.is_idle());
        assert_eq!(
            s.transition_to(RobotRunState::Navigating).unwrap(),
            RobotRunState::Navigating
        );
        assert_eq!(
            s.transition_to(RobotRunState::Working).unwrap(),
            RobotRunState::Working
        );
    }

    #[test]
    fn navigating_and_avoiding_swap_both_ways() {
        assert_eq!(
            RobotRunState::Navigating
                .transition_to(RobotRunState::Avoiding)
                .unwrap(),
            RobotRunState::Avoiding
        );
        assert_eq!(
            RobotRunState::Avoiding
                .transition_to(RobotRunState::Navigating)
                .unwrap(),
            RobotRunState::Navigating
        );
    }

    #[test]
    fn every_active_state_returns_to_idle() {
        for s in [
            RobotRunState::Navigating,
            RobotRunState::Working,
            RobotRunState::Avoiding,
        ] {
            assert!(s.is_active(), "{s} should be active");
            assert_eq!(
                s.transition_to(RobotRunState::Idle).unwrap(),
                RobotRunState::Idle,
                "{s} → Idle"
            );
        }
    }

    #[test]
    fn invalid_transitions_are_rejected() {
        // 주행 중에 바로 작업으로 건너뛰지 않는다.
        assert!(
            RobotRunState::Navigating
                .transition_to(RobotRunState::Working)
                .is_err()
        );
        // 쉬는 중에 회피할 것이 없다 — 회피는 주행의 국면이다.
        assert!(
            RobotRunState::Idle
                .transition_to(RobotRunState::Avoiding)
                .is_err()
        );
    }

    /// ⚠ **이 축에는 「어디서든」이 없다.** 옛 판의 예외 세 줄이 다른 축의 것이었다는
    /// 것을 이 테스트가 붙잡는다 — 누가 되살리면 여기서 걸린다.
    #[test]
    fn no_state_is_reachable_from_everywhere() {
        let all = [
            RobotRunState::Initializing,
            RobotRunState::Idle,
            RobotRunState::Navigating,
            RobotRunState::Avoiding,
            RobotRunState::Working,
        ];
        for target in all {
            let from_all = all.iter().all(|s| s.can_transition_to(target));
            assert!(
                !from_all,
                "{target} is reachable from every state — that makes it a different axis, not a transition"
            );
        }
    }

    // ── 모드 축 ─────────────────────────────────────────────────────

    /// **소프트웨어가 열쇠를 거부할 문법이 없다.** 옛 판에서
    /// `can_transition_to(ManualControl)` 이 false 를 낼 수 있었던 것이 결함이었고,
    /// 이제 모드는 전이가 아니라 칸이라 그 문장 자체가 안 써진다.
    #[test]
    fn only_automatic_opens_work_assignment() {
        assert!(RobotModeState::Automatic.is_automatic());
        for m in [
            RobotModeState::SemiAutomatic,
            RobotModeState::Manual,
            RobotModeState::Maintenance,
            RobotModeState::Unknown,
        ] {
            assert!(!m.is_automatic(), "{m} must not open work assignment");
        }
    }

    /// 이 층은 **원천**이라 기본값이 Fleet 과 반대다 (모듈 문서 참조).
    #[test]
    fn this_layer_defaults_to_automatic_because_it_is_the_source() {
        assert_eq!(RobotModeState::default(), RobotModeState::Automatic);
    }

    // ── 이상 축 ─────────────────────────────────────────────────────

    #[test]
    fn only_none_is_clear() {
        assert!(RobotFaultState::None.is_clear());
        assert!(!RobotFaultState::Fault.is_clear());
        assert!(!RobotFaultState::EmergencyStop.is_clear());
        assert_eq!(RobotFaultState::default(), RobotFaultState::None);
    }

    #[test]
    fn display() {
        assert_eq!(RobotRunState::Navigating.to_string(), "Navigating");
        assert_eq!(RobotModeState::Manual.to_string(), "Manual");
        assert_eq!(RobotFaultState::EmergencyStop.to_string(), "EmergencyStop");
    }
}
