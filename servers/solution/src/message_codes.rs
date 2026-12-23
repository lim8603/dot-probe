//! The codes of the messages this server words for a person. A message travels as a
//! code, named values, and an English sentence for whoever does not know the code;
//! the console words it in the operator's language under `server.<code>` of its
//! `solution` locale. See ADR-076.
//!
//! A value never holds words to translate: where a sentence differs by more than a
//! name or a number, it is another code.

use utoipa::openapi::schema::{ObjectBuilder, Type};
use utoipa::openapi::{RefOr, Schema};

use crate::entities::gate_catalog::detail_codes;

/// A live solution has no assembled world pack to run.
pub const LIVE_NEEDS_WORLD_PACK: &str = "live_needs_world_pack";
/// A rollback has no recorded pack to bring back.
pub const ROLLBACK_PACK_MISSING: &str = "rollback_pack_missing";
/// The recorded pack does not read, or does not match its hash.
pub const ROLLBACK_PACK_MISMATCH: &str = "rollback_pack_mismatch";
/// The solution changed while the promotion was judged.
pub const CHANGED_WHILE_PROMOTING: &str = "changed_while_promoting";
/// A solution out of draft keeps its simulation scenarios as they are. Params:
/// `solution`.
pub const SIMULATION_NOT_DRAFT: &str = "simulation_not_draft";
/// A simulation start with neither simulator chosen.
pub const SIMULATORS_MISSING: &str = "solution.simulators_missing";
/// A simulation start with no order simulator chosen.
pub const ORDER_SIMULATOR_MISSING: &str = "solution.order_simulator_missing";
/// A simulation start with no robot simulator chosen.
pub const ROBOT_SIMULATOR_MISSING: &str = "solution.robot_simulator_missing";

/// Every code above: the ones an error answers with.
pub const ERRORS: &[&str] = &[
    LIVE_NEEDS_WORLD_PACK,
    ROLLBACK_PACK_MISSING,
    ROLLBACK_PACK_MISMATCH,
    CHANGED_WHILE_PROMOTING,
    SIMULATION_NOT_DRAFT,
    SIMULATORS_MISSING,
    ORDER_SIMULATOR_MISSING,
    ROBOT_SIMULATOR_MISSING,
];

/// Every code worded under `server.<code>`, exported as a schema. A code outside it
/// comes from the managed software a request was passed to, or is worded only by the
/// view that asks for it.
pub struct MessageCode;

impl utoipa::PartialSchema for MessageCode {
    fn schema() -> RefOr<Schema> {
        ObjectBuilder::new()
            .schema_type(Type::String)
            .description(Some(
                "The code of a message worded in the operator's language. See ADR-076.",
            ))
            .enum_values(Some(ERRORS.iter().chain(detail_codes::ALL).copied()))
            .into()
    }
}

impl utoipa::ToSchema for MessageCode {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_error_code_is_worded_in_every_language() {
        for (lang, locale) in [
            (
                "ko",
                include_str!("../../../client/src/locales/ko/solution.json"),
            ),
            (
                "en",
                include_str!("../../../client/src/locales/en/solution.json"),
            ),
            (
                "zh",
                include_str!("../../../client/src/locales/zh/solution.json"),
            ),
        ] {
            let locale: serde_json::Value = serde_json::from_str(locale).expect("locale json");
            for code in ERRORS {
                let worded = code
                    .split('.')
                    .try_fold(&locale["server"], |node, part| node.get(part))
                    .and_then(serde_json::Value::as_str);
                assert!(worded.is_some(), "{lang}: server.{code}");
            }
        }
    }
}
