//! A robot that carries payloads in several slots: each transfer is of the slot it names, and
//! judged by what the robot knows of that one.

use super::*;
use crate::deck::NamedSlot;
use crate::fleet_link::{FirstPose, ModelInForce};
use probe_fleet_interface::RobotSettings;
use probe_fleet_interface::equipment::dock_refusal::TRANSFER_SIDE_AWAY;
use probe_fleet_interface::robot_settings::{DeckSlot, RobotSettingsReport};
use probe_fleet_interface_conduit::{settings_report_from_pb, settings_to_pb};
use probe_runtime::config::ModelConfig;
use probe_runtime::model_settings::Fitted;

/// A robot of the slots `slots`, by their names and whether each senses its load, ready for
/// work on layout `on`.
fn of_slots(slots: &[(&str, bool)], on: &(BundleNotice, Vec<u8>)) -> Link {
    let one = link();
    let named = slots.iter().map(|(name, senses_load)| NamedSlot {
        name: (*name).to_owned(),
        senses_load: *senses_load,
    });
    let link = Link::new(
        Identity {
            slots: named.collect(),
            senses_load: slots.iter().all(|(_, senses_load)| *senses_load),
            ..one.identity
        },
        boot(),
        AlarmTable::catalog(),
    );
    made_ready(link, on)
}

/// A pick or drop by `direction` of the slot `slot`, over signals or not.
fn transfer(
    direction: TransferDirection,
    slot: &str,
    signals: bool,
    on: &(BundleNotice, Vec<u8>),
) -> pb::DispatchRequest {
    let name = if signals {
        "Probe standard bidirectional IR"
    } else {
        "Probe standard signal-less transfer"
    };
    let medium = if signals { "RF" } else { "NONE" };
    let body = probe_world::protocol::seeded_body(SEED, name).unwrap();
    let protocol = PinnedProtocol::new("b-1".into(), 2, medium.into(), false, body);
    let mut request = port_task(&task(1), direction, Some(protocol), &on.0);
    request.equipment.as_mut().expect("a step").slot = slot.into();
    request
}

fn refused(link: &mut Link, request: &pb::DispatchRequest) -> Option<String> {
    match link.offer(request) {
        Dispatch::Refuse(reason) => Some(reason),
        _ => None,
    }
}

const PICK: TransferDirection = TransferDirection::Receive;
const DROP: TransferDirection = TransferDirection::Deliver;

/// It takes no transfer that does not say which of its slots it is for, or that names one it
/// does not have: whichever it moved, the fleet would not know. A charge is for none.
#[test]
fn a_transfer_names_a_slot_the_robot_has() {
    let on = docked("f1");
    let mut link = of_slots(&[("left", true), ("right", true)], &on);
    for slot in ["", "middle"] {
        let why = refused(&mut link, &transfer(PICK, slot, true, &on));
        let why = why.expect("refused");
        assert!(why.starts_with("equipment.slot"), "{why}");
        assert!(why.contains("left, right") && why.contains(slot), "{why}");
    }
    let mut charge = charge(&task(1), &on.0);
    charge.equipment.as_mut().expect("a step").slot = "left".into();
    let why = refused(&mut link, &charge).expect("refused");
    assert!(why.contains("moves no payload"), "{why}");
    assert_eq!(
        refused(&mut link, &transfer(PICK, "right", true, &on)),
        None
    );
}

/// A pick is refused for a payload in its own slot, a drop for none there, whatever the
/// robot's other slots hold.
#[test]
fn a_transfer_is_judged_by_its_own_slot() {
    let on = docked("f1");
    for (direction, slot, taken) in [
        (PICK, "left", false),
        (PICK, "right", true),
        (DROP, "left", true),
        (DROP, "right", false),
    ] {
        let mut link = of_slots(&[("left", true), ("right", true)], &on);
        link.sense_load(Some("left"), Some(true));
        link.sense_load(Some("right"), Some(false));
        let why = refused(&mut link, &transfer(direction, slot, true, &on));
        assert_eq!(why.is_none(), taken, "{direction:?} {slot}: {why:?}");
    }
}

/// A transfer over signals ends on the sensor of its slot: one without is not worked so, and
/// keeps no other from it.
#[test]
fn a_transfer_over_signals_needs_the_sensor_of_its_slot() {
    let on = docked("f1");
    for (slot, signals, taken) in [
        ("left", true, true),
        ("right", true, false),
        ("right", false, true),
    ] {
        let mut link = of_slots(&[("left", true), ("right", false)], &on);
        let why = refused(&mut link, &transfer(PICK, slot, signals, &on));
        assert_eq!(why.is_none(), taken, "{slot} {signals}: {why:?}");
        assert!(why.is_none_or(|why| why.contains("load sensor")));
    }
    let link = of_slots(&[("left", true), ("right", false)], &on);
    assert!(link.docking_of(Some("left")).senses_load);
    assert!(!link.docking_of(Some("right")).senses_load);
    assert!(!link.docking_of(None).senses_load, "not all of them do");
}

/// A transfer leaves in doubt what its own slot holds and nothing else, and the robot carries
/// a payload as long as any of its slots does or may.
#[test]
fn a_transfer_puts_only_its_own_slot_in_doubt() {
    let on = docked("f1");
    let mut link = of_slots(&[("left", true), ("right", true)], &on);
    for slot in ["left", "right"] {
        link.sense_load(Some(slot), Some(false));
    }
    assert!(!link.carries());
    link.transfer_begins(Some("left"));
    assert!(link.carries(), "it may be aboard");
    // Known still to be empty.
    let why = refused(&mut link, &transfer(DROP, "right", true, &on));
    assert!(why.is_some_and(|why| why.contains("carries no payload")));

    link.transferred(Some("left"), PICK);
    link.transferred(Some("right"), PICK);
    link.transferred(Some("left"), DROP);
    assert!(link.carries(), "the right one is aboard still");
    link.sense_load(Some("right"), Some(false));
    assert!(!link.carries());
}

/// The fleet's word with a task is of each slot: one it does not know of may hold a payload,
/// and one it names nothing in is empty.
#[test]
fn the_fleet_s_word_is_of_each_slot() {
    let on = docked("f1");
    for (unknown, sensed_empty, carries) in [
        (vec!["right"], "left", true),
        (vec!["right"], "right", false),
        (vec!["left", "right"], "right", true),
    ] {
        let mut link = of_slots(&[("left", true), ("right", true)], &on);
        let request = pb::DispatchRequest {
            load: Some(pb::LoadAboard {
                state: pb::LoadState::Unknown.into(),
                unknown_slots: unknown.iter().map(|&slot| slot.to_owned()).collect(),
                ..pb::LoadAboard::default()
            }),
            ..navigate(&task(1), MISSION, &["B"], &on.0)
        };
        take(&mut link, &request);
        link.sense_load(Some(sensed_empty), Some(false));
        assert_eq!(link.carries(), carries, "{unknown:?} {sensed_empty}");
    }
}

/// What was read of a payload names the slot it was taken into.
#[test]
fn a_reading_names_the_slot_of_the_payload() {
    let on = docked("f1");
    let mut link = of_slots(&[("left", true), ("right", true)], &on);
    let run = take(&mut link, &transfer(PICK, "right", true, &on));
    assert!(link.scanned(run, Some("right".into()), PayloadRead::default()));
    let said = state(&link).last_scan.expect("a reading");
    assert_eq!(said.slot, "right");
}

/// A model of the slots `front` and `side`, whose devices work through its front and its left
/// side.
const TWO_FACES: &str = r#"
[robot]
name = "two-faces"

[self_test]
brake = "none"
brake_release_test = false
main_contactor = "none"
localization_motion = "none"

[[transfer_sides]]
angle_rad = 0.0

[[transfer_sides]]
angle_rad = 1.5707963

[[deck]]
slot = "front"
id = "conveyor-front"
type = "virtual_conveyor"

[[deck]]
slot = "side"
id = "conveyor-side"
type = "virtual_conveyor"
"#;

/// A robot of the slots `front` and `side` that runs by [`TWO_FACES`], ready on `on`.
fn of_two_faces(on: &(BundleNotice, Vec<u8>)) -> Link {
    let start = std::time::Duration::from_mins(3);
    let first_pose = FirstPose {
        now: start,
        algorithm: start,
    };
    let fitted = Fitted { charge_aux: true };
    let file = ModelConfig::from_toml_str(TWO_FACES).unwrap();
    let mut link = of_slots(&[("front", true), ("side", true)], on);
    link.identity.docking.sides = file.transfer_sides().unwrap();
    link.with_model(ModelInForce::new(file, fitted, first_pose))
}

/// Settings that have the payload of each slot of `faces` pass through the faces beside it.
fn deck(faces: &[(&str, i32)]) -> RobotSettings {
    let slots = faces.iter().map(|(slot, mrad)| DeckSlot {
        slot: (*slot).to_owned(),
        transfer_mrad: vec![*mrad],
    });
    RobotSettings {
        deck: slots.collect(),
        ..RobotSettings::default()
    }
}

/// Hands `settings` over as the fleet's update of `generation`.
fn set(link: &mut Link, settings: &RobotSettings, generation: u64) {
    link.take_sync(&pb::SyncRobot {
        hash: settings.hash(),
        scope: Some(pb::sync_robot::Scope::RobotSettings(settings_to_pb(
            settings,
        ))),
        ..sync("e1", generation)
    })
    .expect("applied");
}

/// The faces a transfer of each of the two slots turns to the equipment, mrad.
fn turned(link: &Link) -> [Vec<i32>; 2] {
    ["front", "side"].map(|slot| {
        let docking = link.docking_of(Some(slot)).announced();
        docking.expect("its drive").transfer_sides_mrad
    })
}

fn report(link: &Link) -> RobotSettingsReport {
    settings_report_from_pb(&link.settings_report()).expect("a report the fleet reads")
}

fn waiting(link: &Link) -> Vec<String> {
    report(link).waiting.into_iter().map(|w| w.path).collect()
}

/// A slot whose faces are set is turned to the equipment by those alone: a dock driven into
/// forward is one for the slot in front and none for the one at the side.
#[test]
fn a_transfer_turns_the_faces_of_its_slot_to_the_equipment() {
    let on = docked("f1");
    let mut link = of_two_faces(&on);
    assert_eq!(turned(&link), [vec![0, 1_571], vec![0, 1_571]]);
    set(&mut link, &deck(&[("front", 0), ("side", 1_571)]), 1);
    assert_eq!(turned(&link), [vec![0], vec![1_571]]);
    let why = refused(&mut link, &transfer(PICK, "side", true, &on));
    assert_eq!(why.as_deref(), Some(TRANSFER_SIDE_AWAY));
    assert_eq!(
        refused(&mut link, &transfer(PICK, "front", true, &on)),
        None
    );
}

/// The faces set anew wait, as how the robot docks does, until it carries nothing: a payload
/// goes out the way it came in, over a restart too.
#[test]
fn the_faces_of_a_slot_wait_for_the_payload_it_took_in() {
    let on = docked("f1");
    let mut link = of_two_faces(&on);
    set(&mut link, &deck(&[("front", 0), ("side", 1_571)]), 1);
    link.transferred(Some("side"), PICK);
    set(&mut link, &deck(&[("front", 0), ("side", 0)]), 2);
    assert_eq!(turned(&link), [vec![0], vec![1_571]]);
    assert_eq!(waiting(&link), ["deck"]);

    let mut again = of_two_faces(&on);
    again.restore_settings(&link.kept_settings().expect("kept"));
    assert_eq!(turned(&again), turned(&link));
    assert_eq!(waiting(&again), ["deck"]);
    for link in [&mut link, &mut again] {
        link.sense_load(Some("side"), Some(false));
        link.sense_load(Some("front"), Some(false));
        assert_eq!(turned(link), [vec![0], vec![0]]);
        assert_eq!(waiting(link), Vec::<String>::new());
    }
}

/// A slot set to a face none of the robot's devices works through is said to be refused, and
/// takes no transfer: the faces of the model would let it work by one that is not its own. So
/// is one the deck leaves out while it names a slot the robot does not have. The others work
/// by the faces set for them.
#[test]
fn a_slot_whose_faces_are_refused_takes_no_transfer() {
    let on = docked("f1");
    for wrong in [("side", 3_141), ("Side", 1_571)] {
        let mut link = of_two_faces(&on);
        set(&mut link, &deck(&[("front", 0), wrong]), 1);
        let said = report(&link).refused;
        let said: Vec<&str> = said.iter().map(|why| why.path.as_str()).collect();
        assert_eq!(said, ["deck"], "{wrong:?}");
        assert_eq!(turned(&link)[0], [0], "{wrong:?}");
        for direction in [PICK, DROP] {
            let why = refused(&mut link, &transfer(direction, "side", true, &on));
            let why = why.expect("refused");
            assert!(why.contains("faces") && why.contains("side"), "{why}");
        }
        assert_eq!(
            refused(&mut link, &transfer(PICK, "front", true, &on)),
            None,
            "{wrong:?}"
        );

        let mut link = of_two_faces(&on);
        set(&mut link, &deck(&[("front", 0), wrong]), 1);
        set(&mut link, &deck(&[("front", 1_571), ("side", 0)]), 2);
        assert_eq!(report(&link).refused, []);
        assert_eq!(refused(&mut link, &transfer(PICK, "side", true, &on)), None);
    }
}

/// A deck the robot cannot read is refused whole, and says of no slot which faces its payload
/// passes through: none of them takes a transfer until one it can read arrives, over a restart
/// too.
#[test]
fn a_deck_refused_whole_leaves_every_slot_without_work() {
    let on = docked("f1");
    for wrong in [
        deck(&[("front", 0), ("side", 4_000)]),
        deck(&[("front", 0), ("front", 1_571)]),
        deck(&[("front", 0), ("", 1_571)]),
    ] {
        let mut link = of_two_faces(&on);
        set(&mut link, &wrong, 1);
        let mut again = of_two_faces(&on);
        again.restore_settings(&link.kept_settings().expect("kept"));
        for link in [&mut link, &mut again] {
            let said = report(link).refused;
            let said: Vec<&str> = said.iter().map(|why| why.path.as_str()).collect();
            assert_eq!(said, ["deck"], "{wrong:?}");
            for (direction, slot) in [(PICK, "front"), (DROP, "front"), (PICK, "side")] {
                let why = refused(link, &transfer(direction, slot, true, &on));
                assert!(
                    why.as_ref()
                        .is_some_and(|why| why.contains("faces") && why.contains(slot)),
                    "{direction:?} {slot} by {wrong:?}: {why:?}"
                );
            }
        }
        set(&mut link, &deck(&[("front", 1_571), ("side", 0)]), 2);
        assert_eq!(report(&link).refused, []);
        assert_eq!(refused(&mut link, &transfer(PICK, "side", true, &on)), None);
    }
}

/// A robot that knows its one slot by no name has nothing set for it by a deck, and works on
/// whatever a refused one says; so does a robot of several no fleet has set anything on.
#[test]
fn a_refused_deck_is_nothing_to_a_robot_without_named_slots() {
    let on = docked("f1");
    let one = TWO_FACES.split("[[deck]]").next().unwrap().to_owned()
        + "[attachment]\nid = \"conveyor\"\ntype = \"virtual_conveyor\"\n";
    let start = std::time::Duration::from_mins(3);
    let first_pose = FirstPose {
        now: start,
        algorithm: start,
    };
    let fitted = Fitted { charge_aux: true };
    let file = ModelConfig::from_toml_str(&one).unwrap();
    let mut link = made_ready(link(), &on).with_model(ModelInForce::new(file, fitted, first_pose));
    set(&mut link, &deck(&[("front", 4_000)]), 1);
    assert_eq!(report(&link).refused.len(), 1);
    assert_eq!(refused(&mut link, &transfer(PICK, "", true, &on)), None);

    let mut unset = of_two_faces(&on);
    assert_eq!(
        refused(&mut unset, &transfer(PICK, "front", true, &on)),
        None
    );
}

/// Where the sensor of its slot cannot tell, or it has none, a transfer is judged by the
/// fleet's word of that slot: a pick into one it says is laden would push two together. What
/// neither knows is taken, as ever.
#[test]
fn a_transfer_is_judged_by_the_fleets_word_where_no_sensor_tells() {
    let on = docked("f1");
    let word = |state: pb::LoadState, laden: Option<&str>, unknown: &[&str]| pb::LoadAboard {
        state: state.into(),
        payloads: laden
            .map(|slot| pb::AboardPayload {
                payload: "tote".into(),
                slot: slot.into(),
            })
            .into_iter()
            .collect(),
        unknown_slots: unknown.iter().map(|&slot| slot.to_owned()).collect(),
    };
    let (laden, empty) = (pb::LoadState::Laden, pb::LoadState::Empty);
    for (direction, load, taken) in [
        (PICK, word(laden, Some("right"), &[]), false),
        (PICK, word(laden, Some("left"), &[]), true),
        (PICK, word(empty, None, &[]), true),
        (DROP, word(laden, Some("right"), &[]), true),
        (DROP, word(laden, Some("left"), &[]), false),
        (DROP, word(empty, None, &[]), false),
        (PICK, word(pb::LoadState::Unknown, None, &["right"]), true),
        (DROP, word(pb::LoadState::Unknown, None, &["right"]), true),
    ] {
        for senses_load in [false, true] {
            let mut link = of_slots(&[("left", true), ("right", senses_load)], &on);
            let request = pb::DispatchRequest {
                load: Some(load.clone()),
                ..transfer(direction, "right", false, &on)
            };
            let why = refused(&mut link, &request);
            assert_eq!(why.is_none(), taken, "{direction:?} {load:?}: {why:?}");
        }
    }
}

/// A robot of several slots names them as it announces itself, and one of a single slot
/// none.
#[test]
fn the_announcement_names_the_slots() {
    let on = docked("f1");
    let robot = of_slots(&[("left", true), ("right", false)], &on);
    assert_eq!(robot.announcement(WALL_MS).slots, ["left", "right"]);
    assert!(robot.names_slots());
    assert!(link().announcement(WALL_MS).slots.is_empty());
    assert!(!link().names_slots());
}
