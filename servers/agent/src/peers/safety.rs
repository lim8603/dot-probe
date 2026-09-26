//! Safety decision: the part that stands without sockets.
//!
//! The hard part of the lower axis is not the call but *what to do when no answer came*,
//! and that is a judgement, not networking. That is why it lives here.
//!
//! # Fail closed
//!
//! BR-AGT-01 says the agent never proceeds when safety is not met. A managed program that
//! does not answer has not given permission: a dead process and a busy one look like the
//! same silence to the agent, and one of them may be moving a robot right now. So
//! [`PeerVerdict::Unreachable`] folds into [`SafetyDecision::Hold`].
//!
//! Having nobody to ask is not silence. When a manifest sets `peer_port` to 0, the software
//! has declared that it does not implement the lower axis, and a declaration is an answer:
//! the agent proceeds. Without that distinction, every program that does not implement the
//! contract would never be updated.

use std::fmt;

/// What the agent is about to do. *May it stop?* and *may it be gone for four minutes?*
/// are different questions, so they are not asked with the same call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SafetyIntent {
    /// Stop.
    Stop,
    /// Restart: shorter than a stop, and the same version comes back.
    Restart,
    /// Update: the longest, and a different version comes back.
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

/// A refusal as a stable code and the values it names, so a console can word it in the
/// operator's language. Only when the program gave one (ADR-048).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReasonCode {
    /// The code.
    pub code: String,
    /// The values it names.
    pub params: std::collections::BTreeMap<String, String>,
}

/// Result of asking one managed program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeerVerdict {
    /// It answered that the action is fine.
    Clear,
    /// It refused. The operator reads the reason as given.
    Refused {
        /// Reason for refusing, the vendor's sentence.
        reason: String,
        /// Seconds until asking again. 0 = the vendor gave no estimate.
        retry_after_secs: u32,
        /// The reason as a code, when the vendor gave one.
        code: Option<ReasonCode>,
    },
    /// No answer came. Dead and busy are not told apart; the agent does not proceed.
    Unreachable {
        /// What blocked it (transport error, timeout).
        detail: String,
    },
}

/// One program asked and its answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerAnswer {
    /// Which program it is: with several reasons, the operator must see who blocked.
    pub package_name: String,
    /// The answer.
    pub verdict: PeerVerdict,
}

/// Outcome of the decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SafetyDecision {
    /// Proceed.
    Proceed,
    /// Do not proceed.
    Hold {
        /// Reason for the operator. When several programs blocked, all of them are listed.
        reason: String,
        /// Seconds before retrying; with several, the longest. Going by the shortest would only
        /// wake a program that is still busy once more.
        retry_after_secs: u32,
        /// The reason as a code, when exactly one program held and gave one. Several reasons
        /// read as the joined sentence.
        code: Option<ReasonCode>,
    },
}

impl SafetyDecision {
    /// Whether it may proceed.
    #[must_use]
    pub fn is_proceed(&self) -> bool {
        matches!(self, Self::Proceed)
    }
}

/// Folds the answers into one decision.
///
/// With nobody asked, it proceeds: an empty list is an absence, not silence (see the module
/// docs). Any single block holds.
///
/// Refusals come before silences in the reason. Both hold, but *3 orders in flight* is more
/// useful to an operator than *no answer*.
#[must_use]
pub fn decide(answers: &[PeerAnswer]) -> SafetyDecision {
    let mut refusals = Vec::new();
    let mut silences = Vec::new();
    let mut retry_after_secs = 0;
    let mut codes = Vec::new();

    for answer in answers {
        match &answer.verdict {
            PeerVerdict::Clear => {}
            PeerVerdict::Refused {
                reason,
                retry_after_secs: retry,
                code,
            } => {
                codes.push(code.clone());
                let reason = if reason.trim().is_empty() {
                    // The contract requires a reason but cannot enforce it. An empty sentence would
                    // leave the operator nothing to read.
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

    let code = match codes.as_slice() {
        [only] if silences.is_empty() => only.clone(),
        _ => None,
    };
    refusals.extend(silences);
    SafetyDecision::Hold {
        reason: refusals.join("; "),
        retry_after_secs,
        code,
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
                code: None,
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
        // Software that declared it does not implement the lower axis must not be blocked forever.
        assert_eq!(decide(&[]), SafetyDecision::Proceed);
    }

    #[test]
    fn all_clear_proceeds() {
        assert!(decide(&[clear("order-sim"), clear("vendor-wcs")]).is_proceed());
    }

    #[test]
    fn silence_holds() {
        // The most important line in this crate: no answer is not permission.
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
                code: None,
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

    /// One program's coded refusal travels as its code; two refusals read as the sentence.
    #[test]
    fn a_single_coded_refusal_keeps_its_code() {
        let coded = |pkg: &str| PeerAnswer {
            package_name: pkg.to_owned(),
            verdict: PeerVerdict::Refused {
                reason: "2 order(s) still in flight".to_owned(),
                retry_after_secs: 30,
                code: Some(ReasonCode {
                    code: "orders_in_flight".to_owned(),
                    params: [("count".to_owned(), "2".to_owned())].into_iter().collect(),
                }),
            },
        };
        let SafetyDecision::Hold { code, .. } = decide(&[coded("order-sim")]) else {
            unreachable!()
        };
        assert_eq!(code.map(|c| c.code).as_deref(), Some("orders_in_flight"));
        let SafetyDecision::Hold { code, .. } = decide(&[coded("order-sim"), coded("wcs")]) else {
            unreachable!()
        };
        assert_eq!(code, None);
    }
}
