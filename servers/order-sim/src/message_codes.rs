//! The codes of the refusals this server words for a person. An error travels as
//! a code and an English sentence for whoever does not know the code; the console
//! words it in the operator's language under `server.<code>` of its `simulation`
//! locale. A refusal only a developer can read carries no code. See ADR-076.

/// The access token is missing, expired, or not one for this server.
pub const TOKEN_REFUSED: &str = "order_sim.token_refused";
/// The caller's role may not read or drive the simulator.
pub const ROLE_REQUIRED: &str = "order_sim.role_required";
/// No solution has started this simulator, so there is no run to resume.
pub const NOT_STARTED: &str = "order_sim.not_started";
/// The fleet did not take the withdrawal of an order.
pub const WITHDRAWAL_NOT_TAKEN: &str = "order_sim.withdrawal_not_taken";
/// The fleet answered that it cannot withdraw the order. Params: `reason`, its own words.
pub const WITHDRAWAL_REFUSED: &str = "order_sim.withdrawal_refused";
/// The fleet could not be reached to withdraw an order.
pub const FLEET_UNREACHABLE: &str = "order_sim.fleet_unreachable";

/// Every code above.
pub const ALL: &[&str] = &[
    TOKEN_REFUSED,
    ROLE_REQUIRED,
    NOT_STARTED,
    WITHDRAWAL_NOT_TAKEN,
    WITHDRAWAL_REFUSED,
    FLEET_UNREACHABLE,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_error_code_is_worded_in_every_language() {
        for (lang, locale) in [
            (
                "ko",
                include_str!("../../../client/src/locales/ko/simulation.json"),
            ),
            (
                "en",
                include_str!("../../../client/src/locales/en/simulation.json"),
            ),
            (
                "zh",
                include_str!("../../../client/src/locales/zh/simulation.json"),
            ),
        ] {
            let locale: serde_json::Value = serde_json::from_str(locale).expect("locale json");
            for code in ALL {
                let worded = code
                    .split('.')
                    .try_fold(&locale["server"], |node, part| node.get(part))
                    .and_then(serde_json::Value::as_str);
                assert!(worded.is_some(), "{lang}: server.{code}");
            }
        }
    }
}
