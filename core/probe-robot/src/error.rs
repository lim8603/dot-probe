use thiserror::Error;

use crate::state::{RobotFaultState, RobotModeState, RobotRunState};

/// Errors produced by the robot domain logic.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum RobotError {
    #[error("invalid state transition: {from} → {to}")]
    InvalidTransition {
        from: RobotRunState,
        to: RobotRunState,
    },

    /// 작업을 받을 수 없다 — **세 축을 다 들고 온다.**
    ///
    /// 옛 판은 실행 상태 하나만 실었고(`NotIdle`), 그래서 *"수동이라 못 받는다"* 와
    /// *"바빠서 못 받는다"* 가 화면에서 같은 말이 됐다. 운영자가 할 일이 정반대인데
    /// 사유가 하나였다. 어느 축이 막았는지는 [`Self::dispatch_blocker`] 가 고른다.
    #[error("cannot accept work — blocked by {}", Self::dispatch_blocker(*mode, *fault, *run))]
    NotDispatchable {
        /// 그때의 운영 모드.
        mode: RobotModeState,
        /// 그때의 이상.
        fault: RobotFaultState,
        /// 그때의 실행 상태.
        run: RobotRunState,
    },

    #[error("no waypoints set")]
    NoWaypoints,

    #[error("safety alarm: {0}")]
    SafetyAlarm(crate::types::AlarmGrade),

    #[error("robot error: {0}")]
    Other(String),
}

impl RobotError {
    /// 세 축 중 **무엇이 막았는지** 한 문구로.
    ///
    /// 서열은 Fleet 로스터와 같다 — **모드 > 이상 > 실행**. 사람 손에 있는 로봇이면
    /// 그것이 먼저 알아야 할 사실이고(수동 모드에서는 인체 감지가 꺼질 수 있다),
    /// 그 다음이 이상, 마지막이 *"그냥 바쁘다"* 다. 이 층에 통신 축이 없는 것만
    /// 다르다(런타임이 곧 그 로봇이라 자기와 연락이 끊길 수 없다).
    fn dispatch_blocker(
        mode: RobotModeState,
        fault: RobotFaultState,
        run: RobotRunState,
    ) -> String {
        if !mode.is_automatic() {
            format!("operating mode ({mode})")
        } else if !fault.is_clear() {
            format!("fault ({fault})")
        } else {
            format!("run state ({run})")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_all_variants() {
        let cases: Vec<(RobotError, &str)> = vec![
            (
                RobotError::InvalidTransition {
                    from: RobotRunState::Idle,
                    to: RobotRunState::Avoiding,
                },
                "invalid state transition: Idle → Avoiding",
            ),
            (RobotError::NoWaypoints, "no waypoints set"),
            (RobotError::Other("test".into()), "robot error: test"),
            (
                RobotError::SafetyAlarm(crate::types::AlarmGrade::Emergency),
                "safety alarm: Emergency",
            ),
        ];
        for (err, expected) in cases {
            assert_eq!(err.to_string(), expected);
        }
    }

    /// **거절 사유는 축을 이름으로 말한다.** 옛 판(`NotIdle`)은 실행 상태 하나만 실어서
    /// *"수동이라 못 받는다"* 와 *"바빠서 못 받는다"* 가 같은 문구로 나왔다 — 운영자가
    /// 할 일은 정반대다(열쇠를 돌려라 / 기다려라).
    #[test]
    fn the_refusal_names_the_axis_that_blocked() {
        let cases = [
            (
                RobotModeState::Manual,
                RobotFaultState::None,
                RobotRunState::Idle,
                "cannot accept work — blocked by operating mode (Manual)",
            ),
            (
                RobotModeState::Automatic,
                RobotFaultState::EmergencyStop,
                RobotRunState::Idle,
                "cannot accept work — blocked by fault (EmergencyStop)",
            ),
            (
                RobotModeState::Automatic,
                RobotFaultState::None,
                RobotRunState::Navigating,
                "cannot accept work — blocked by run state (Navigating)",
            ),
        ];
        for (mode, fault, run, expected) in cases {
            let err = RobotError::NotDispatchable { mode, fault, run };
            assert_eq!(err.to_string(), expected);
        }
    }

    /// 여럿이 막고 있으면 **모드 > 이상 > 실행** 순으로 고른다 — 사람 손에 있다는
    /// 사실이 먼저다(그 모드에서는 인체 감지가 꺼질 수 있다).
    #[test]
    fn the_mode_is_named_first_when_several_block() {
        let err = RobotError::NotDispatchable {
            mode: RobotModeState::Maintenance,
            fault: RobotFaultState::Fault,
            run: RobotRunState::Navigating,
        };
        assert_eq!(
            err.to_string(),
            "cannot accept work — blocked by operating mode (Maintenance)"
        );
    }
}
