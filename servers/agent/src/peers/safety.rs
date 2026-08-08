//! 안전 판정 — **소켓 없이 서는 부분** (TASK-064 슬라이스 ②-a).
//!
//! 아래 축의 어려운 부분은 호출이 아니라 **답을 못 받았을 때 무엇을 할 것인가**
//! 이고, 그것은 네트워크가 아니라 판단이다. 그래서 여기 있다.
//!
//! # 닫히는 쪽으로 실패한다
//!
//! BR-AGT-01 은 *"안전 미충족 시 절대 진행하지 않는다"* 고 적는다. 관리 대상이
//! **응답하지 않는 것은 허가가 아니다** — 죽은 프로세스와 바쁜 프로세스는
//! agent 에게 같은 침묵으로 보이고, 둘 중 하나는 지금 로봇을 움직이고 있다.
//! 그래서 [`PeerVerdict::Unreachable`] 은 [`SafetyDecision::Hold`] 로 접힌다.
//!
//! **물어볼 상대가 없는 것은 침묵이 아니다.** 매니페스트가 `peer_port` 를 0 으로
//! 두면 그 소프트웨어는 아래 축을 구현하지 않겠다고 **선언한** 것이고, 선언은
//! 답이다 — 그때는 진행한다. 구별이 사라지면 계약을 구현하지 않은 모든 SW 가
//! 영원히 업데이트되지 않는다.

use std::fmt;

/// agent 가 무엇을 하려는지. *"멈춰도 되나"* 와 *"4분간 없어도 되나"* 는 다른
/// 질문이라 같은 호출로 묻지 않는다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SafetyIntent {
    /// 정지.
    Stop,
    /// 재시작 — 정지보다 짧고, 끝나면 같은 버전이 돌아온다.
    Restart,
    /// 업데이트 — 가장 길고, 끝나면 다른 버전이 돌아온다.
    Update,
}

impl fmt::Display for SafetyIntent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Stop => "stop",
            Self::Restart => "restart",
            Self::Update => "update",
        })
    }
}

/// 관리 대상 하나에게 물은 결과.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeerVerdict {
    /// 해도 된다고 답했다.
    Clear,
    /// **거부했다.** 사유는 운영자가 그대로 읽는다.
    Refused {
        /// 거부 사유 — 벤더가 준 문장.
        reason: String,
        /// 다시 물을 때까지의 초. 0 = 벤더가 추정을 주지 않았다.
        retry_after_secs: u32,
    },
    /// **답이 없었다** — 죽었는지 바쁜지 구별하지 않는다. 진행하지 않는다.
    Unreachable {
        /// 무엇이 막았는지(전송 오류·타임아웃).
        detail: String,
    },
}

/// 물어본 상대 하나와 그 답.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerAnswer {
    /// 어느 소프트웨어인지 — 사유 문장이 여럿일 때 누가 막았는지 말해야 한다.
    pub package_name: String,
    /// 그 답.
    pub verdict: PeerVerdict,
}

/// 판정 결과.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SafetyDecision {
    /// 진행한다.
    Proceed,
    /// 진행하지 않는다.
    Hold {
        /// 운영자가 읽을 사유. 막은 상대가 여럿이면 전부 든다.
        reason: String,
        /// 다시 시도할 때까지의 초 — 여럿이면 **가장 긴 것**. 짧은 쪽에 맞추면
        /// 아직 바쁜 상대를 한 번 더 깨우기만 한다.
        retry_after_secs: u32,
    },
}

impl SafetyDecision {
    /// 진행해도 되는가.
    #[must_use]
    pub fn is_proceed(&self) -> bool {
        matches!(self, Self::Proceed)
    }
}

/// 답들을 하나의 판정으로 접는다.
///
/// 아무에게도 안 물었으면 진행한다 — **비어 있음은 침묵이 아니라 부재다**
/// (모듈 문서 참조). 하나라도 막으면 막힌다.
///
/// 순서 — 거부가 먼저 오고 침묵이 뒤에 온다. 둘 다 진행을 막지만 운영자에게는
/// *"3건 작업 중"* 이 *"응답 없음"* 보다 먼저 쓸모 있다.
#[must_use]
pub fn decide(answers: &[PeerAnswer]) -> SafetyDecision {
    let mut refusals = Vec::new();
    let mut silences = Vec::new();
    let mut retry_after_secs = 0;

    for answer in answers {
        match &answer.verdict {
            PeerVerdict::Clear => {}
            PeerVerdict::Refused {
                reason,
                retry_after_secs: retry,
            } => {
                let reason = if reason.trim().is_empty() {
                    // 계약은 사유를 요구하지만 강제할 수는 없다. 빈 문장을 그대로
                    // 올리면 운영자는 화면에서 아무것도 못 읽는다.
                    "refused without a reason".to_owned()
                } else {
                    reason.trim().to_owned()
                };
                refusals.push(format!("{}: {reason}", answer.package_name));
                retry_after_secs = retry_after_secs.max(*retry);
            }
            PeerVerdict::Unreachable { detail } => {
                silences.push(format!("{}: no answer ({detail})", answer.package_name));
            }
        }
    }

    if refusals.is_empty() && silences.is_empty() {
        return SafetyDecision::Proceed;
    }

    refusals.extend(silences);
    SafetyDecision::Hold {
        reason: refusals.join("; "),
        retry_after_secs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(pkg: &str, reason: &str, retry: u32) -> PeerAnswer {
        PeerAnswer {
            package_name: pkg.to_owned(),
            verdict: PeerVerdict::Refused {
                reason: reason.to_owned(),
                retry_after_secs: retry,
            },
        }
    }

    fn clear(pkg: &str) -> PeerAnswer {
        PeerAnswer {
            package_name: pkg.to_owned(),
            verdict: PeerVerdict::Clear,
        }
    }

    fn silent(pkg: &str) -> PeerAnswer {
        PeerAnswer {
            package_name: pkg.to_owned(),
            verdict: PeerVerdict::Unreachable {
                detail: "connection refused".to_owned(),
            },
        }
    }

    #[test]
    fn nobody_to_ask_proceeds() {
        // 아래 축을 구현하지 않겠다고 선언한 SW 를 영원히 막아서는 안 된다.
        assert_eq!(decide(&[]), SafetyDecision::Proceed);
    }

    #[test]
    fn all_clear_proceeds() {
        assert!(decide(&[clear("order-sim"), clear("vendor-wcs")]).is_proceed());
    }

    #[test]
    fn silence_holds() {
        // 이 크레이트에서 가장 중요한 한 줄. 응답 없음은 허가가 아니다.
        let decision = decide(&[silent("vendor-wcs")]);
        assert!(!decision.is_proceed());
        let SafetyDecision::Hold { reason, .. } = decision else {
            unreachable!()
        };
        assert!(reason.contains("no answer"), "{reason}");
    }

    #[test]
    fn one_refusal_holds_even_among_clears() {
        let decision = decide(&[
            clear("order-sim"),
            refused("vendor-wcs", "3 orders in flight", 30),
        ]);
        assert_eq!(
            decision,
            SafetyDecision::Hold {
                reason: "vendor-wcs: 3 orders in flight".to_owned(),
                retry_after_secs: 30,
            }
        );
    }

    #[test]
    fn retry_takes_the_longest_hint() {
        let SafetyDecision::Hold {
            retry_after_secs, ..
        } = decide(&[refused("a", "busy", 10), refused("b", "busy", 90)])
        else {
            unreachable!()
        };
        assert_eq!(retry_after_secs, 90);
    }

    #[test]
    fn refusals_are_reported_before_silence() {
        let SafetyDecision::Hold { reason, .. } =
            decide(&[silent("quiet"), refused("loud", "3 orders in flight", 5)])
        else {
            unreachable!()
        };
        assert!(
            reason.starts_with("loud: 3 orders in flight"),
            "the actionable half must come first: {reason}"
        );
    }

    #[test]
    fn empty_reason_still_says_something() {
        let SafetyDecision::Hold { reason, .. } = decide(&[refused("terse", "   ", 0)]) else {
            unreachable!()
        };
        assert_eq!(reason, "terse: refused without a reason");
    }
}
