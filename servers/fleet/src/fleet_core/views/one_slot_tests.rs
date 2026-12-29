//! What the fleet writes and sends for a robot of one slot, letter by letter: neither may
//! change with what it does for robots whose slots have names.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::super::tests::{core_with_world, fake_wall, set_wall};
use super::super::tests::{loader, pinned_steps_order, run_dispatches, with_serial};
use super::super::{DispatchIntent, FleetCore, Uuid};

/// `text` with each id in it replaced by its number among those seen so far.
fn numbered(text: &str, seen: &mut Vec<Uuid>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let id = rest.get(..36).and_then(|word| word.parse::<Uuid>().ok());
        if let Some(id) = id {
            let place = seen.iter().position(|of| *of == id).unwrap_or_else(|| {
                seen.push(id);
                seen.len() - 1
            });
            write!(out, "#{place}").expect("a string");
            rest = &rest[36..];
        } else {
            out.push(first);
            rest = &rest[first.len_utf8()..];
        }
    }
    out
}

/// All `core` hands over after `sent` went out: the dispatches, the row of the last order,
/// the changes to the robots' payload memory and what it decided about the robots.
fn told(core: &mut FleetCore, sent: &[DispatchIntent], seen: &mut Vec<Uuid>) -> String {
    let mut out = String::new();
    for intent in sent {
        let mut spec = intent.spec.clone();
        // They have no order of their own.
        let parameters: BTreeMap<_, _> = std::mem::take(&mut spec.parameters).into_iter().collect();
        let sent = serde_json::to_string(&(spec, parameters)).expect("a spec");
        writeln!(out, "sent {}", numbered(&sent, seen)).expect("a string");
    }
    if let Some(row) = core.order_ledger_rows(&[]).last() {
        let missions = numbered(&row.missions.to_string(), seen);
        let bindings = numbered(&row.bindings.to_string(), seen);
        writeln!(out, "row {} {missions} {bindings}", row.external_id).expect("a string");
    }
    for mark in core.take_payload_marks() {
        let robot = numbered(&mark.robot.to_string(), seen);
        writeln!(out, "payload {robot} {}", mark.aboard).expect("a string");
    }
    for row in core.fleet_state_rows() {
        let body = numbered(&row.body.to_string(), seen);
        writeln!(out, "state {} {body}", row.kind).expect("a string");
    }
    out
}

/// A pick alone, a drive with the payload, its drop, and an order of both after a person
/// has said that the robot is empty.
#[test]
fn a_robot_of_one_slot_is_written_and_sent_as_ever() {
    use probe_host_interface::HostStepKind::{Drop, Move, Pick};
    let mut core = core_with_world();
    core.set_wall_clock(fake_wall);
    set_wall(1_700_000_000_000);
    let robot = Uuid::new_v4();
    let mut seen = vec![robot];
    let mut out = String::new();
    for (name, x, steps) in [
        ("PICK", 0.0, vec![(Pick, "M")]),
        ("MOVE", 10.0, vec![(Move, "A")]),
        ("DROP", 0.0, vec![(Drop, "B")]),
        ("BOTH", 20.0, vec![(Pick, "M"), (Drop, "B")]),
    ] {
        if name == "BOTH" {
            core.settle_payload(robot, false)
                .expect("no work of its own");
        }
        pinned_steps_order(&mut core, name, "R-1", steps);
        let sent = run_dispatches(&mut core, &[with_serial(loader(robot, x), "R-1")]);
        writeln!(out, "== {name}").expect("a string");
        out += &told(&mut core, &sent, &mut seen);
    }
    let pinned = include_str!("one_slot/as_ever.txt").replace("\r\n", "\n");
    assert_eq!(out, pinned, "{out}");
}
