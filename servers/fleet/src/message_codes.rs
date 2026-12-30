//! The codes of the refusals this server words for a person. An error travels as
//! a code and an English sentence for whoever does not know the code; the console
//! words it in the operator's language under `server.<code>` of its `fleet`
//! locale. A refusal only a developer can read carries no code. See ADR-076.

use utoipa::openapi::schema::{ObjectBuilder, Type};
use utoipa::openapi::{RefOr, Schema};

/// The access token is missing, expired, or not one for the fleet.
pub const TOKEN_REFUSED: &str = "fleet.token_refused";
/// The act takes Administrator.
pub const ADMINISTRATOR_REQUIRED: &str = "fleet.administrator_required";
/// The act takes Manager.
pub const MANAGER_REQUIRED: &str = "fleet.manager_required";
/// The fleet loop takes no command or gave no answer.
pub const NOT_ANSWERING: &str = "fleet.not_answering";
/// An order reached the standby of a redundant pair.
pub const STANDBY: &str = "fleet.standby";
/// An order arrived before the handover.
pub const STARTING: &str = "fleet.starting";
/// An order arrived during the shutdown sequence.
pub const STOPPING: &str = "fleet.stopping";
/// No emergency stop is latched, so there is none to release.
pub const NO_ESTOP_LATCHED: &str = "fleet.no_estop_latched";
/// An emergency stop of the whole fleet is in force, or a robot's own with no other released.
pub const ESTOP_NOT_RELEASED: &str = "fleet.estop_not_released";
/// No released emergency stop waits, so there is nothing to resume from.
pub const NO_ESTOP_RELEASED: &str = "fleet.no_estop_released";
/// The stored emergency stops are not read yet, so whether one is in force is not known.
pub const ESTOP_UNREAD: &str = "fleet.estop_unread";
/// The mission is not held, or not any more.
pub const MISSION_NOT_HELD: &str = "fleet.mission_not_held";
/// No unfinished mission of an order has that id.
pub const UNKNOWN_MISSION: &str = "fleet.unknown_mission";
/// The mission is held already.
pub const MISSION_ALREADY_HELD: &str = "fleet.mission_already_held";
/// The mission is being cancelled, and waits for its robot.
pub const MISSION_BEING_CANCELLED: &str = "fleet.mission_being_cancelled";
/// No payload of the mission is aboard a robot: its order is withdrawn, not held.
pub const MISSION_WITHOUT_PAYLOAD: &str = "fleet.mission_without_payload";
/// The robot is at the mission, or may be: it is not held.
pub const MISSION_UNDER_WAY: &str = "fleet.mission_under_way";
/// The held order is not wanted any more: it is settled, not resumed.
pub const MISSION_NOT_RESUMABLE: &str = "fleet.mission_not_resumable";
/// The payload aboard is not the one the order names: it is sent elsewhere or settled.
pub const PAYLOAD_MISMATCHED: &str = "fleet.payload_mismatched";
/// The identifier of the payload aboard has not been read.
pub const PAYLOAD_ID_UNREAD: &str = "fleet.payload_id_unread";
/// The mission awaits no payload identifier.
pub const NO_PAYLOAD_ID_AWAITED: &str = "fleet.no_payload_id_awaited";
/// The held work carries on a payload a person found off the robot.
pub const PAYLOAD_NOT_ABOARD: &str = "fleet.payload_not_aboard";
/// The payload a person found put down is read aboard the robot.
pub const PAYLOAD_READ_ABOARD: &str = "fleet.payload_read_aboard";
/// The robot, or the protocol of the port, does not finish a transfer from midway.
pub const TRANSFER_NOT_MIDWAY: &str = "fleet.transfer_not_midway";
/// More than one drive is left, so there is no single leg to send elsewhere.
pub const MISSION_NOT_REDIRECTABLE: &str = "fleet.mission_not_redirectable";
/// The place is not one to stand on in the running world.
pub const UNKNOWN_PLACE: &str = "fleet.unknown_place";
/// The payload of the held work is not known to be aboard, or is being put down.
pub const PAYLOAD_NOT_CONFIRMED_ABOARD: &str = "fleet.payload_not_confirmed_aboard";
/// The robot cannot put the payload down at the place, or has no way there.
pub const CANNOT_PUT_DOWN_THERE: &str = "fleet.cannot_put_down_there";
/// This fleet holds no robot with that id.
pub const UNKNOWN_ROBOT: &str = "fleet.unknown_robot";
/// Other held work of the robot keeps it where it is: that is seen to first.
pub const ROBOT_STANDS_FOR_ANOTHER: &str = "fleet.robot_stands_for_another";
/// The robot has no payload slot of that name, or works by none.
pub const UNKNOWN_SLOT: &str = "fleet.unknown_slot";
/// The robot's work is held: the hold is settled on the hold.
pub const HELD: &str = "held";
/// The robot has work under way, which says where its payload is.
pub const UNDER_WAY: &str = "under_way";
/// Nothing holds the robot that a person releases: no tripped circuit breaker, no
/// place in doubt until a person has seen to it, no stop for moving with no order.
pub const BREAKER_NOT_TRIPPED: &str = "fleet.breaker_not_tripped";
/// The robot's session did not take a person's release, and nothing changed.
pub const RELEASE_NOT_TAKEN: &str = "fleet.release_not_taken";
/// No left-open alarm stands against the door.
pub const DOOR_NOT_LEFT_OPEN: &str = "fleet.door_not_left_open";
/// No world swap is reserved, so there is none to withdraw.
pub const NO_WORLD_SWAP_RESERVED: &str = "fleet.no_world_swap_reserved";
/// The order is not an unfinished one this fleet cannot read.
pub const ORDER_NOT_UNREADABLE: &str = "fleet.order_not_unreadable";
/// This fleet holds no order with that id.
pub const UNKNOWN_ORDER: &str = "fleet.unknown_order";
/// The order is accepted and still on its way into the fleet.
pub const ORDER_NOT_TAKEN_IN: &str = "fleet.order_not_taken_in";
/// The order has ended.
pub const ORDER_ENDED: &str = "fleet.order_ended";
/// A robot has the order, so its priority no longer changes.
pub const ORDER_ASSIGNED: &str = "fleet.order_assigned";
/// The order ledger is off or not reached.
pub const LEDGER_NOT_REACHED: &str = "fleet.ledger_not_reached";
/// The fleet database is not reached, so a setting could not be kept.
pub const DATABASE_NOT_REACHED: &str = "fleet.database_not_reached";
/// A setting could not be saved; nothing changed.
pub const SETTING_NOT_SAVED: &str = "fleet.setting_not_saved";
/// The link-drop gap would be longer than the offline threshold beside it.
pub const LINK_DROP_GAP_OVER_OFFLINE: &str = "fleet.link_drop_gap_over_offline";
/// Retention applies for this run but could not be saved.
pub const RETENTION_NOT_SAVED: &str = "fleet.retention_not_saved";
/// Retention applies on this host but not on the other of the pair.
pub const RETENTION_NOT_SAVED_FOR_PAIR: &str = "fleet.retention_not_saved_for_pair";
/// Recording is not configured: no rewind and no retention settings.
pub const RECORDING_OFF: &str = "fleet.recording_off";
/// The operations history is not configured.
pub const HISTORY_OFF: &str = "fleet.history_off";

/// Every code above.
pub const ALL: &[&str] = &[
    TOKEN_REFUSED,
    ADMINISTRATOR_REQUIRED,
    MANAGER_REQUIRED,
    NOT_ANSWERING,
    STANDBY,
    STARTING,
    STOPPING,
    NO_ESTOP_LATCHED,
    ESTOP_NOT_RELEASED,
    NO_ESTOP_RELEASED,
    ESTOP_UNREAD,
    MISSION_NOT_HELD,
    UNKNOWN_MISSION,
    MISSION_ALREADY_HELD,
    MISSION_BEING_CANCELLED,
    MISSION_WITHOUT_PAYLOAD,
    MISSION_UNDER_WAY,
    MISSION_NOT_RESUMABLE,
    PAYLOAD_MISMATCHED,
    PAYLOAD_ID_UNREAD,
    NO_PAYLOAD_ID_AWAITED,
    PAYLOAD_NOT_ABOARD,
    PAYLOAD_READ_ABOARD,
    TRANSFER_NOT_MIDWAY,
    MISSION_NOT_REDIRECTABLE,
    UNKNOWN_PLACE,
    PAYLOAD_NOT_CONFIRMED_ABOARD,
    CANNOT_PUT_DOWN_THERE,
    UNKNOWN_ROBOT,
    ROBOT_STANDS_FOR_ANOTHER,
    UNKNOWN_SLOT,
    HELD,
    UNDER_WAY,
    BREAKER_NOT_TRIPPED,
    RELEASE_NOT_TAKEN,
    DOOR_NOT_LEFT_OPEN,
    NO_WORLD_SWAP_RESERVED,
    ORDER_NOT_UNREADABLE,
    UNKNOWN_ORDER,
    ORDER_NOT_TAKEN_IN,
    ORDER_ENDED,
    ORDER_ASSIGNED,
    LEDGER_NOT_REACHED,
    DATABASE_NOT_REACHED,
    SETTING_NOT_SAVED,
    LINK_DROP_GAP_OVER_OFFLINE,
    RETENTION_NOT_SAVED,
    RETENTION_NOT_SAVED_FOR_PAIR,
    RECORDING_OFF,
    HISTORY_OFF,
];

/// Every code worded under `server.<code>`, exported as a schema.
pub struct MessageCode;

impl utoipa::PartialSchema for MessageCode {
    fn schema() -> RefOr<Schema> {
        ObjectBuilder::new()
            .schema_type(Type::String)
            .description(Some(
                "The code of a message worded in the operator's language. See ADR-076.",
            ))
            .enum_values(Some(ALL.iter().copied()))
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
                include_str!("../../../client/src/locales/ko/fleet.json"),
            ),
            (
                "en",
                include_str!("../../../client/src/locales/en/fleet.json"),
            ),
            (
                "zh",
                include_str!("../../../client/src/locales/zh/fleet.json"),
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
