//! Whole handshakes run by the robot's executor through a virtual PIO module against
//! the world's ports, on the standard protocols as the Solution seeds them.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use probe_device::{
    Connectable, DeviceDriver, PioAddress, PioCapability, PioLink, PioPeer, PioPort,
};
use probe_handshake::{
    Cause, Direction, DoorCause, Event, Executor, Failure, Inputs, Payload, Phase, Plan, Progress,
    Report, Scenario, TransferCommand,
};
use probe_world::protocol::{PinnedProtocol, ProtocolBody};

use super::{
    BUSY_HOLD_MS, ChargerLink, EquipmentWorld, HOLDER_SILENT_MS, PortSpec, WorldError, WorldPio,
};
use crate::{PioResponder, VirtualPio};

const CYCLE_MS: u64 = 20;
/// Longer than any standard protocol's run, retries and all.
const GIVE_UP_MS: u64 = 600_000;

/// Transfer, load and bidirectional, as seeded.
fn seeded_bodies() -> [ProtocolBody; 3] {
    const SEED: &str = probe_world::seeded::SOLUTION_MIGRATIONS;
    [
        "Probe standard transfer IR",
        "Probe standard load IR",
        "Probe standard bidirectional IR",
    ]
    .map(|name| probe_world::protocol::seeded_body(SEED, name).unwrap())
}

fn protocol(body: ProtocolBody, medium: &str) -> PinnedProtocol {
    PinnedProtocol::new("p-1".into(), 2, medium.into(), false, body)
}

fn radio(id: &str, body: ProtocolBody, address: &str, material: bool) -> PortSpec {
    PortSpec {
        id: id.into(),
        protocol: protocol(body, "RF"),
        comm_id: Some(address.into()),
        material,
    }
}

fn infrared(id: &str, body: ProtocolBody, material: bool) -> PortSpec {
    PortSpec {
        id: id.into(),
        protocol: protocol(body, "IR"),
        comm_id: None,
        material,
    }
}

fn rf(address: &str) -> PioPeer {
    PioPeer::rf(PioAddress::new(address.as_bytes()).unwrap()).unwrap()
}

/// The robot's plan for `spec`, moving the payload `direction`.
fn plan(spec: &PortSpec, direction: Direction) -> Plan {
    Plan::from_protocol(&spec.protocol, spec.comm_id.as_deref(), Some(direction), 0).unwrap()
}

/// A world with `ports` on a clock the test moves, in ms.
fn clocked(ports: impl IntoIterator<Item = PortSpec>) -> (Arc<EquipmentWorld>, Arc<AtomicU64>) {
    let now = Arc::new(AtomicU64::new(0));
    let clock = Arc::clone(&now);
    let world = EquipmentWorld::with_clock(ports, move || clock.load(Ordering::Relaxed)).unwrap();
    (Arc::new(world), now)
}

fn module(robot: WorldPio) -> VirtualPio<WorldPio> {
    let mut pio = VirtualPio::new("pio", PioCapability::IR | PioCapability::RF, 2, robot);
    pio.connect(Duration::ZERO).unwrap();
    pio
}

/// Runs `plan` to its end with the robot's module `pio`, from where the world's
/// `clock` stands and moving it on: the module writes and reads once a cycle, a
/// drive takes two cycles, and the transfer device moves the payload between the
/// robot (`loaded`) and the port (`material`) in four. Returns how it ended.
fn run(
    pio: &mut VirtualPio<WorldPio>,
    loaded: &mut bool,
    material: &AtomicBool,
    plan: Plan,
    clock: &AtomicU64,
) -> Result<(), Failure> {
    let start = clock.load(Ordering::Relaxed);
    let mut executor = Executor::new(plan, start).unwrap();
    let mut events = Vec::new();
    let (mut drive, mut transfer): (Option<Report>, Option<Report>) = (None, None);
    // (order id, cycles left)
    let mut driving: Option<(u32, u32)> = None;
    let mut moving: Option<(u32, u32)> = None;
    let mut now = start;
    while now < start + GIVE_UP_MS {
        clock.store(now, Ordering::Relaxed);
        pio.write().unwrap();
        pio.read().unwrap();
        let inputs = Inputs {
            now_ms: now,
            pio: pio.latest_sample(),
            pio_current: true,
            pio_read: now / CYCLE_MS,
            own_load: Some(*loaded),
            drive,
            transfer,
            device_at_goal: true,
            docked: true,
            full_stop: false,
            mode: probe_handshake::Mode::Automatic,
            charge_contactor: None,
        };
        let out = executor.step(&inputs, &mut events);
        if let Some(result) = events.iter().find_map(|e| match e {
            Event::Finished(result) => Some(*result),
            _ => None,
        }) {
            return result;
        }
        pio.select_peer(out.peer).unwrap();
        pio.set_outputs(out.lines);
        if let Some(order) = out.drive
            && drive.is_none_or(|r| r.id != order.id)
        {
            driving = Some((order.id, 2));
            drive = Some(Report {
                id: order.id,
                progress: Progress::Running,
            });
        }
        if let Some(order) = out.transfer
            && transfer.is_none_or(|r| r.id != order.id)
        {
            let run = order.kind == TransferCommand::Run;
            moving = run.then_some((order.id, 4));
            transfer = Some(Report {
                id: order.id,
                progress: if run {
                    Progress::Running
                } else {
                    Progress::Done
                },
            });
        }
        if let Some((id, left)) = driving {
            driving = left.checked_sub(1).map(|left| (id, left));
            if left == 0 {
                drive = Some(Report {
                    id,
                    progress: Progress::Done,
                });
            }
        }
        if let Some((id, left)) = moving {
            if left == 2 {
                *loaded = !*loaded;
                material.store(!material.load(Ordering::Acquire), Ordering::Release);
            }
            moving = left.checked_sub(1).map(|left| (id, left));
            if left == 0 {
                transfer = Some(Report {
                    id,
                    progress: Progress::Done,
                });
            }
        }
        now += CYCLE_MS;
    }
    panic!("the handshake did not end in {GIVE_UP_MS} ms");
}

#[test]
fn a_robot_takes_the_payload_a_radio_port_holds() {
    let [transfer, _, _] = seeded_bodies();
    let spec = radio("A1", transfer, "STK02A", true);
    let (world, clock) = clocked([spec.clone()]);
    let material = world.material("A1").unwrap();
    let mut loaded = false;

    let result = run(
        &mut module(world.robot()),
        &mut loaded,
        &material,
        plan(&spec, Direction::Receive),
        &clock,
    );

    assert_eq!(result, Ok(()));
    assert!(loaded);
    assert!(!material.load(Ordering::Acquire));
}

#[test]
fn a_payload_one_robot_leaves_at_a_port_is_there_for_the_next() {
    let [_, _, both] = seeded_bodies();
    let spec = radio("B1", both, "STK02B", false);
    let (world, clock) = clocked([spec.clone()]);
    let material = world.material("B1").unwrap();
    let (mut first, mut second) = (module(world.robot()), module(world.robot()));
    let (mut first_loaded, mut second_loaded) = (true, false);

    let dropped = run(
        &mut first,
        &mut first_loaded,
        &material,
        plan(&spec, Direction::Deliver),
        &clock,
    );
    let picked = run(
        &mut second,
        &mut second_loaded,
        &material,
        plan(&spec, Direction::Receive),
        &clock,
    );

    assert_eq!((dropped, picked), (Ok(()), Ok(())));
    assert!(!first_loaded);
    assert!(second_loaded);
    assert!(!material.load(Ordering::Acquire));
}

#[test]
fn an_infrared_port_answers_only_the_robot_facing_it() {
    let [transfer, _, _] = seeded_bodies();
    let spec = infrared("C1", transfer.clone(), true);
    let (world, clock) = clocked([spec.clone(), infrared("C2", transfer, true)]);
    let mut robot = world.robot();
    let facing = robot.facing();

    assert!(!robot.respond(&PioPeer::ir(), 0).reachable, "faces nothing");
    assert!(facing.face(Some("C1")));
    assert!(robot.respond(&PioPeer::ir(), 0).reachable);
    assert!(!facing.face(Some("nowhere")));
    assert!(!robot.respond(&PioPeer::ir(), 0).reachable);

    assert!(facing.face(Some("C1")));
    let material = world.material("C1").unwrap();
    let mut loaded = false;
    let result = run(
        &mut module(robot),
        &mut loaded,
        &material,
        plan(&spec, Direction::Receive),
        &clock,
    );
    assert_eq!(result, Ok(()));
    assert!(loaded);
    assert!(
        world.material("C2").unwrap().load(Ordering::Acquire),
        "the port not faced keeps its payload"
    );
}

#[test]
fn a_radio_peer_reaches_the_port_on_its_address_only() {
    let [transfer, _, _] = seeded_bodies();
    let world =
        Arc::new(EquipmentWorld::new([radio("A1", transfer.clone(), "STK02A", true)]).unwrap());
    let mut robot = world.robot();
    assert!(robot.respond(&rf("STK02A"), 0).reachable);
    assert!(!robot.respond(&rf("STK99Z"), 0).reachable);
    assert!(robot.facing().face(Some("A1")));
    assert!(
        !robot.respond(&PioPeer::ir(), 0).reachable,
        "a radio port is not an infrared peer, even faced"
    );
}

#[test]
fn a_port_talks_to_one_robot_at_a_time_and_lets_a_silent_holder_go() {
    let [transfer, _, _] = seeded_bodies();
    let (world, now) = clocked([radio("A1", transfer, "STK02A", true)]);
    let (mut holder, mut other) = (world.robot(), world.robot());
    let peer = rf("STK02A");

    assert!(
        holder.respond(&peer, 0b10).reachable,
        "raising its lines holds the port"
    );
    now.store(HOLDER_SILENT_MS - 1, Ordering::Relaxed);
    assert!(!other.respond(&peer, 0).reachable, "not silent long enough");
    now.store(HOLDER_SILENT_MS, Ordering::Relaxed);
    assert!(
        other.respond(&peer, 0).reachable,
        "the silent holder is let go"
    );

    assert!(other.respond(&peer, 0b10).reachable);
    assert!(
        !holder.respond(&peer, 0b10).reachable,
        "now held by the other"
    );
    assert!(
        other.respond(&peer, 0).reachable,
        "dropping its lines lets go"
    );
    assert!(holder.respond(&peer, 0b10).reachable);
}

#[test]
fn others_reading_a_port_do_not_age_a_holder_that_keeps_talking() {
    let [transfer, _, _] = seeded_bodies();
    let (world, now) = clocked([radio("A1", transfer, "STK02A", true)]);
    let mut holder = world.robot();
    let peer = rf("STK02A");
    assert!(holder.respond(&peer, 0b10).reachable);

    let mut others: Vec<_> = (0..1_000).map(|_| world.robot()).collect();
    for other in &mut others {
        assert!(!other.respond(&peer, 0b10).reachable);
    }
    assert!(
        holder.respond(&peer, 0b10).reachable,
        "a thousand reads by others within one cycle let no one in"
    );

    now.store(HOLDER_SILENT_MS - 1, Ordering::Relaxed);
    assert!(holder.respond(&peer, 0b10).reachable);
    now.store(2 * HOLDER_SILENT_MS - 2, Ordering::Relaxed);
    assert!(
        !others[0].respond(&peer, 0b10).reachable,
        "silence counts from the holder's last read"
    );
}

/// A module whose radio link to `peer` is up and whose lines are raised.
fn connected(world: &Arc<EquipmentWorld>, peer: PioPeer) -> VirtualPio<WorldPio> {
    let mut pio = module(world.robot());
    pio.select_peer(Some(peer)).unwrap();
    pio.set_outputs(0b10);
    for _ in 0..4 {
        pio.write().unwrap();
        pio.read().unwrap();
    }
    assert_eq!(pio.latest_sample().unwrap().link, PioLink::Connected);
    pio
}

#[test]
fn a_port_busy_for_a_moment_is_no_link_drop() {
    let [transfer, _, _] = seeded_bodies();
    let (world, now) = clocked([radio("A1", transfer, "STK02A", true)]);
    let mut pio = connected(&world, rf("STK02A"));
    let heard = pio.latest_sample().unwrap();

    let guard = world.ports[0].state.lock().unwrap();
    now.store(BUSY_HOLD_MS - 1, Ordering::Relaxed);
    pio.read().unwrap();
    assert_eq!(
        pio.latest_sample().unwrap(),
        heard,
        "contention repeats the port's last answer"
    );
    drop(guard);

    pio.read().unwrap();
    assert_eq!(pio.latest_sample().unwrap().link, PioLink::Connected);
}

#[test]
fn a_port_busy_past_the_hold_is_out_of_reach() {
    let [transfer, _, _] = seeded_bodies();
    let (world, now) = clocked([radio("A1", transfer, "STK02A", true)]);
    let mut pio = connected(&world, rf("STK02A"));

    let _guard = world.ports[0].state.lock().unwrap();
    now.store(BUSY_HOLD_MS, Ordering::Relaxed);
    pio.read().unwrap();
    assert_eq!(pio.latest_sample().unwrap().link, PioLink::Connecting);
}

#[test]
fn a_busy_port_never_answers_with_another_ports_last_answer() {
    let [transfer, _, _] = seeded_bodies();
    let (world, _) = clocked([
        radio("A1", transfer.clone(), "STK02A", true),
        radio("B1", transfer, "STK02B", true),
    ]);
    let mut robot = world.robot();
    assert!(robot.respond(&rf("STK02A"), 0).reachable);

    let _guard = world.ports[1].state.lock().unwrap();
    assert!(!robot.respond(&rf("STK02B"), 0).reachable);
}

#[test]
fn a_port_set_to_raise_its_error_fails_the_handshake_with_the_payload_still_on_it() {
    let [transfer, _, _] = seeded_bodies();
    let spec = radio("A1", transfer, "STK02A", true);
    let (world, clock) = clocked([spec.clone()]);
    assert!(world.set_scenario("A1", Scenario::ErrorAt(4)));
    assert!(!world.set_scenario("nowhere", Scenario::Silent));
    let material = world.material("A1").unwrap();
    let mut loaded = false;

    let result = run(
        &mut module(world.robot()),
        &mut loaded,
        &material,
        plan(&spec, Direction::Receive),
        &clock,
    );

    let failure = result.unwrap_err();
    assert_eq!(
        (failure.phase, failure.cause, failure.payload),
        (Phase::Before, Cause::Interlock, Payload::Equipment)
    );
    assert!(material.load(Ordering::Acquire));
    assert!(!loaded);
}

/// A port given a response time shows each change of its equipment's lines that
/// long after deciding on it, by the world's clock; a port given none answers at
/// once.
#[test]
fn a_port_given_a_response_time_answers_a_robot_that_long_after_deciding() {
    let [transfer, _, _] = seeded_bodies();
    let spec = radio("A1", transfer, "STK02A", true);
    let (late, now) = clocked([spec.clone()]);
    let (prompt, _) = clocked([spec.clone()]);
    assert!(late.set_response_ms("A1", 200));
    assert!(!late.set_response_ms("nowhere", 200));
    assert!(prompt.set_response_ms("A1", 0));
    let (mut slow, mut fast) = (late.robot(), prompt.robot());
    let peer = rf("STK02A");
    let asked =
        plan(&spec, Direction::Receive).to_lines(plan(&spec, Direction::Receive).steps[1].outputs);

    let standing = fast.respond(&peer, 0).inputs;
    assert_eq!(slow.respond(&peer, 0).inputs, standing);
    let decided = fast.respond(&peer, asked).inputs;
    assert_ne!(decided, standing, "the step changes the port's lines");
    for (at, shows) in [(20, standing), (200, standing), (220, decided)] {
        now.store(at, Ordering::Relaxed);
        let answer = slow.respond(&peer, asked);
        assert!(answer.reachable);
        assert_eq!(answer.inputs, shows, "at {at} ms");
    }
}

#[test]
fn a_world_refuses_a_repeated_port_or_a_shared_radio_address() {
    let [transfer, load, _] = seeded_bodies();
    assert_eq!(
        EquipmentWorld::new([
            radio("A1", transfer.clone(), "STK02A", true),
            radio("A1", load.clone(), "STK02B", false),
        ])
        .unwrap_err(),
        WorldError::DuplicatePort("A1".into())
    );
    assert_eq!(
        EquipmentWorld::new([
            radio("A1", transfer.clone(), "STK02A", true),
            radio("A2", load, "STK02A", false),
        ])
        .unwrap_err(),
        WorldError::SharedAddress("A1".into(), "A2".into())
    );
    assert!(
        EquipmentWorld::new([
            infrared("C1", transfer.clone(), true),
            infrared("C2", transfer, true)
        ])
        .is_ok(),
        "infrared ports carry no address to share"
    );
}

/// The standard charger as the Solution seeds it.
fn charger_body() -> ProtocolBody {
    const SEED: &str = probe_world::seeded::SOLUTION_MIGRATIONS;
    probe_world::protocol::seeded_body(SEED, "Probe standard charger").unwrap()
}

/// Runs a charge to its end with the robot's module `pio` at the charger `link`
/// tells of: the charge contactor follows the robot's request a cycle later, a
/// drive takes two cycles, and the battery fills once the charger has delivered
/// power for a second. Returns how it ended.
fn charge(
    pio: &mut VirtualPio<WorldPio>,
    plan: Plan,
    link: &ChargerLink,
    clock: &AtomicU64,
) -> Result<(), Failure> {
    let mut executor = Executor::new(plan, 0).unwrap();
    let mut events = Vec::new();
    let (mut drive, mut closed): (Option<Report>, bool) = (None, false);
    let mut powered_ms = 0;
    let mut now = 0;
    while now < GIVE_UP_MS {
        clock.store(now, Ordering::Relaxed);
        pio.write().unwrap();
        pio.read().unwrap();
        let inputs = Inputs {
            now_ms: now,
            pio: pio.latest_sample(),
            pio_current: true,
            pio_read: now / CYCLE_MS,
            own_load: Some(false),
            drive,
            transfer: None,
            device_at_goal: true,
            docked: true,
            full_stop: false,
            mode: probe_handshake::Mode::Automatic,
            charge_contactor: Some(closed),
        };
        let out = executor.step(&inputs, &mut events);
        if let Some(result) = events.iter().find_map(|e| match e {
            Event::Finished(result) => Some(*result),
            _ => None,
        }) {
            return result;
        }
        pio.select_peer(out.peer).unwrap();
        pio.set_outputs(out.lines);
        closed = out.charge;
        drive = out.drive.map(|order| Report {
            id: order.id,
            progress: if drive.is_some_and(|r| r.id == order.id) {
                Progress::Done
            } else {
                Progress::Running
            },
        });
        if link.output.load(Ordering::Acquire) && closed {
            powered_ms += CYCLE_MS;
            if powered_ms >= 1_000 {
                link.done.store(true, Ordering::Release);
            }
        }
        now += CYCLE_MS;
    }
    panic!("the charge did not end in {GIVE_UP_MS} ms");
}

#[test]
fn a_robot_charges_at_a_charger_port_and_the_charger_says_when_it_delivers_power() {
    let spec = radio("charger-1", charger_body(), "CHG01A", false);
    let (world, clock) = clocked([spec.clone()]);
    let link = world.charger("charger-1").unwrap();
    assert!(world.charger("nowhere").is_none());
    let plan = Plan::from_protocol(&spec.protocol, spec.comm_id.as_deref(), None, 0).unwrap();
    let mut pio = module(world.robot());
    assert_eq!(charge(&mut pio, plan, &link, &clock), Ok(()));
    assert!(link.done.load(Ordering::Acquire));
    assert!(!link.output.load(Ordering::Acquire));
}

#[test]
fn a_transfer_port_is_no_charger() {
    let [transfer, _, _] = seeded_bodies();
    let (world, _) = clocked([radio("stk-1", transfer, "STK01A", true)]);
    assert!(world.charger("stk-1").is_none());
}

#[test]
fn a_rack_that_trades_no_signals_never_answers_and_still_holds_its_payload() {
    const SEED: &str = probe_world::seeded::SOLUTION_MIGRATIONS;
    let body =
        probe_world::protocol::seeded_body(SEED, "Probe standard signal-less transfer").unwrap();
    let [transfer, _, _] = seeded_bodies();
    let spec = PortSpec {
        id: "R1".into(),
        protocol: protocol(body, "NONE"),
        comm_id: None,
        material: true,
    };
    let (world, clock) = clocked([spec.clone(), radio("A1", transfer, "STK02A", true)]);
    let mut robot = world.robot();
    assert!(robot.facing().face(Some("R1")));
    for outputs in [0, 0b10] {
        assert!(
            !robot.respond(&PioPeer::ir(), outputs).reachable,
            "a rack is no infrared peer, even faced"
        );
    }
    assert!(
        robot.respond(&rf("STK02A"), 0).reachable,
        "the radio port still is"
    );

    let material = world.material("R1").unwrap();
    let mut loaded = false;
    let result = run(
        &mut module(robot),
        &mut loaded,
        &material,
        plan(&spec, Direction::Receive),
        &clock,
    );
    assert_eq!(result, Ok(()));
    assert!(loaded, "the robot's own transfer moved the payload");
    assert!(!material.load(Ordering::Acquire));
}

/// The standard door, as the Solution seeds it.
fn door_body() -> ProtocolBody {
    probe_world::seeded::standard_body("Probe standard door RF")
}

#[test]
fn a_door_lets_one_robot_through_at_a_time_and_moves_its_leaf_by_the_world_clock() {
    const VALID: u8 = 1 << 0;
    const OPEN_REQ: u8 = 1 << 1;
    const READY: u8 = 1 << 0;
    const OPENED: u8 = 1 << 1;
    const CLOSED: u8 = 1 << 2;
    let (world, now) = clocked([radio("door-1", door_body(), "DOOR01", false)]);
    assert!(world.set_response_ms("door-1", 0));
    let (mut first, mut second) = (world.robot(), world.robot());
    let peer = rf("DOOR01");

    assert_eq!(first.respond(&peer, VALID).inputs, READY | CLOSED);
    assert!(
        !second.respond(&peer, VALID).reachable,
        "the door talks to the robot that raised its lines first"
    );
    assert_eq!(world.door_is_open("door-1"), Some(false));

    assert_eq!(first.respond(&peer, VALID | OPEN_REQ).inputs, READY);
    now.store(probe_handshake::sim::DOOR_OPEN_MS, Ordering::Relaxed);
    assert_eq!(
        first.respond(&peer, VALID | OPEN_REQ).inputs,
        READY | OPENED
    );
    assert_eq!(world.door_is_open("door-1"), Some(true));

    assert!(
        first.respond(&peer, 0).reachable,
        "dropping its lines lets go"
    );
    assert!(second.respond(&peer, VALID).reachable);
}

#[test]
fn a_door_misbehaves_as_the_simulation_says_and_stops_when_told() {
    const VALID: u8 = 1 << 0;
    const OPEN_REQ: u8 = 1 << 1;
    let (world, now) = clocked([radio("door-1", door_body(), "DOOR01", false)]);
    let mut robot = world.robot();
    let peer = rf("DOOR01");

    assert!(world.set_door_cause("door-1", Some(DoorCause::StuckClosed)));
    robot.respond(&peer, VALID | OPEN_REQ);
    now.store(60_000, Ordering::Relaxed);
    robot.respond(&peer, VALID | OPEN_REQ);
    assert_eq!(world.door_is_open("door-1"), Some(false), "it never opens");

    assert!(world.set_door_cause("door-1", None));
    assert!(world.set_door_timing("door-1", 200, 200));
    robot.respond(&peer, VALID | OPEN_REQ);
    now.store(60_200, Ordering::Relaxed);
    robot.respond(&peer, VALID | OPEN_REQ);
    assert_eq!(world.door_is_open("door-1"), Some(true));

    assert!(world.set_door_cause("door-1", Some(DoorCause::Silent)));
    assert!(!robot.respond(&peer, VALID).reachable);

    assert!(!world.set_door_cause("door-2", None), "no such port");
    assert_eq!(world.door_is_open("door-2"), None);
}

#[test]
fn a_door_acts_on_a_request_only_once_it_has_stood_the_response_time() {
    const VALID: u8 = 1 << 0;
    const OPEN_REQ: u8 = 1 << 1;
    const READY: u8 = 1 << 0;
    const CLOSED: u8 = 1 << 2;
    let late = probe_handshake::sim::RESPONSE_MS;
    let (world, now) = clocked([radio("door-1", door_body(), "DOOR01", false)]);
    let mut robot = world.robot();
    let peer = rf("DOOR01");
    let at = |ms: u64, lines: u8, robot: &mut WorldPio| {
        now.store(ms, Ordering::Relaxed);
        robot.respond(&peer, lines).inputs
    };

    assert_eq!(at(0, VALID, &mut robot), CLOSED, "not taken in yet");
    assert_eq!(at(late, VALID, &mut robot), READY | CLOSED);

    at(late + CYCLE_MS, VALID | OPEN_REQ, &mut robot);
    at(late + 2 * CYCLE_MS, VALID, &mut robot);
    let after = late + 2 * CYCLE_MS + probe_handshake::sim::DOOR_OPEN_MS;
    at(after, VALID, &mut robot);
    assert_eq!(
        world.door_is_open("door-1"),
        Some(false),
        "a request one cycle long never reaches the door"
    );

    at(after, VALID | OPEN_REQ, &mut robot);
    at(after + late, VALID | OPEN_REQ, &mut robot);
    at(
        after + late + probe_handshake::sim::DOOR_OPEN_MS,
        VALID | OPEN_REQ,
        &mut robot,
    );
    assert_eq!(
        world.door_is_open("door-1"),
        Some(true),
        "one that stands does"
    );
}

#[test]
fn a_door_whose_protocol_does_not_show_where_it_stands_is_refused() {
    let mut body = door_body();
    for signal in &mut body.signals.equipment_to_robot {
        signal.role = None;
    }
    assert_eq!(
        EquipmentWorld::new([radio("door-1", body, "DOOR01", false)]).unwrap_err(),
        WorldError::UnreadableDoor("door-1".into())
    );
}
