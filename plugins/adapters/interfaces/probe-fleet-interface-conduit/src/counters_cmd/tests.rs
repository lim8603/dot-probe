use std::time::Duration;

use probe_fleet_interface::{Capabilities, FleetInterfacePort};

use super::*;
use crate::test_broker;
use crate::{ConduitAdapter, ConduitRobotServer, MqttConduitAdapter, MqttConduitRobot};

fn row(seq: u64) -> pb::CounterChainRow {
    pb::CounterChainRow {
        seq,
        kind: pb::CounterRowKind::Report.into(),
        body: format!("body {seq}").into_bytes(),
        hash: vec![u8::try_from(seq).unwrap(); 32],
    }
}

fn chain(n: u64) -> Vec<pb::CounterChainRow> {
    (1..=n).map(row).collect()
}

fn seqs(answer: &CountersAnswer) -> (Vec<u64>, bool) {
    match answer {
        CountersAnswer::Done { rows, more } => (rows.iter().map(|r| r.seq).collect(), *more),
        other => panic!("expected the rows, got {other:?}"),
    }
}

fn target() -> CountersTarget {
    CountersTarget {
        chain_id: "7d1c0e2a-5b4f-4c3d-9e8f-1a2b3c4d5e6f".to_owned(),
        host_id: "4c4c4544-0042-3510-8051-b4c04f4e3332".to_owned(),
    }
}

#[test]
fn a_command_survives_the_wire() {
    let commands = [
        CountersCommand::ChainAfter { seq: 41, limit: 7 },
        CountersCommand::ReplacePart {
            request_id: "r-1".to_owned(),
            target: target(),
            name: "brake".to_owned(),
            serial: Some("B2".to_owned()),
        },
        CountersCommand::ReplacePart {
            request_id: "r-1".to_owned(),
            target: CountersTarget {
                host_id: String::new(),
                ..target()
            },
            name: "brake".to_owned(),
            serial: None,
        },
        CountersCommand::Restore {
            request_id: "r-1".to_owned(),
            target: target(),
            // The robot a restore is read for: the command names none.
            head: RobotCounters {
                robot_id: Uuid::nil(),
                seq: 40,
                kind: CounterRowKind::Report,
                body: b"body 40".to_vec(),
                hash: vec![4; 32],
            },
            first_hash: Some(vec![1; 32]),
            copy_chain_id: "0b5e6f7a-1c2d-4e3f-8a9b-0c1d2e3f4a5b".to_owned(),
            continue_chain_id: "2f3e4d5c-6b7a-4988-a7b6-c5d4e3f2a1b0".to_owned(),
        },
        CountersCommand::SetBaseline {
            request_id: "r-1".to_owned(),
            target: target(),
        },
    ];
    for command in commands {
        let msg = counters_command_to_pb("r-1", &command);
        let wire = pb::CountersCommand::decode(msg.encode_to_vec().as_slice()).unwrap();
        assert_eq!(wire.request_id, "r-1");
        assert_eq!(counters_command_from_pb(&wire), Some(command));
    }
}

/// The robots before restores named their target, as their build decoded a
/// counters command: the restore they carried out under tag 5 and no target.
#[derive(Clone, PartialEq, prost::Message)]
struct UntargetedCountersCommand {
    #[prost(string, tag = "1")]
    request_id: String,
    #[prost(oneof = "UntargetedCommand", tags = "2, 3, 4, 5")]
    command: Option<UntargetedCommand>,
}

#[derive(Clone, PartialEq, prost::Oneof)]
enum UntargetedCommand {
    #[prost(message, tag = "2")]
    ChainAfter(pb::ChainAfter),
    #[prost(message, tag = "3")]
    ReplacePart(pb::ReplacePart),
    #[prost(message, tag = "4")]
    SetBaseline(pb::SetBaseline),
    #[prost(bytes, tag = "5")]
    Restore(Vec<u8>),
}

/// A robot built before restores named their target finds no command it knows in
/// a restore that names one, and answers it as unsupported: it cannot add the copy
/// without checking whose store it is.
#[test]
fn a_robot_that_knows_no_target_finds_no_command_in_a_targeted_restore() {
    let restore = counters_command_to_pb(
        "r-1",
        &CountersCommand::Restore {
            request_id: "r-1".to_owned(),
            target: target(),
            head: RobotCounters {
                robot_id: Uuid::nil(),
                seq: 40,
                kind: CounterRowKind::Report,
                body: b"body 40".to_vec(),
                hash: vec![4; 32],
            },
            first_hash: Some(vec![1; 32]),
            copy_chain_id: String::new(),
            continue_chain_id: "2f3e4d5c-6b7a-4988-a7b6-c5d4e3f2a1b0".to_owned(),
        },
    );
    let old = UntargetedCountersCommand::decode(restore.encode_to_vec().as_slice()).unwrap();
    assert_eq!(old.request_id, "r-1");
    assert_eq!(
        old.command, None,
        "the targeted restore is no command it knows"
    );

    // What that build answers to a command it finds none in.
    let as_old_build_reads = pb::CountersCommand {
        request_id: old.request_id,
        ..Default::default()
    };
    let reply = answer_from_rows(&as_old_build_reads, Some(&chain(3)));
    assert_eq!(reply.outcome(), pb::CountersOutcome::Unsupported);
}

/// A refusal for another controller reads with the refusing controller's chain and
/// hardware value, and an older reader takes the outcome it does not know as a
/// failure.
#[test]
fn a_wrong_controller_reply_names_the_refusing_controller() {
    let robot = Uuid::new_v4();
    let reply = wrong_controller_reply(
        "r".to_owned(),
        "for another controller",
        "c-own".to_owned(),
        "h-own".to_owned(),
    );
    let wire = pb::CountersReply::decode(reply.encode_to_vec().as_slice()).unwrap();
    assert_eq!(
        counters_answer_from_pb(robot, &wire),
        CountersAnswer::WrongController {
            reason: "for another controller".to_owned(),
            chain_id: "c-own".to_owned(),
            host_id: "h-own".to_owned(),
        }
    );
    let unknown = pb::CountersReply {
        outcome: 99,
        ..wire
    };
    assert!(matches!(
        counters_answer_from_pb(robot, &unknown),
        CountersAnswer::Failed(_)
    ));
}

/// A stand-in robot keeps its chain in memory and writes no rows to it, so it
/// answers a command that writes as unsupported.
#[test]
fn a_stand_in_robot_does_not_carry_commands_that_write() {
    let baseline = counters_command_to_pb(
        "r-3",
        &CountersCommand::SetBaseline {
            request_id: "r-3".to_owned(),
            target: target(),
        },
    );
    let reply = answer_from_rows(&baseline, Some(&chain(3)));
    assert_eq!(reply.outcome(), pb::CountersOutcome::Unsupported);
}

/// A command this build does not know reads as none, which the robot answers as
/// unsupported rather than guessing.
#[test]
fn a_command_this_build_does_not_know_reads_as_none() {
    let unknown = pb::CountersCommand {
        request_id: "r-2".to_owned(),
        ..Default::default()
    };
    assert_eq!(counters_command_from_pb(&unknown), None);
    let reply = answer_from_rows(&unknown, Some(&chain(3)));
    assert_eq!(reply.outcome(), pb::CountersOutcome::Unsupported);
    assert_eq!(reply.request_id, "r-2");
}

#[test]
fn a_reply_reads_by_its_outcome() {
    let robot = Uuid::new_v4();
    let done = chain_reply("r".to_owned(), chain(2), 0);
    match counters_answer_from_pb(robot, &done) {
        CountersAnswer::Done { rows, more } => {
            assert!(!more);
            assert!(
                rows.iter().all(|r| r.robot_id == robot),
                "the channel's robot"
            );
            assert_eq!(rows[1].body, b"body 2");
            assert_eq!(rows[1].kind, CounterRowKind::Report);
        }
        other => panic!("expected the rows, got {other:?}"),
    }
    assert_eq!(
        counters_answer_from_pb(robot, &unsupported_reply("r".to_owned(), "no")),
        CountersAnswer::Unsupported("no".to_owned())
    );
    assert_eq!(
        counters_answer_from_pb(robot, &failed_reply("r".to_owned(), "disk")),
        CountersAnswer::Failed("disk".to_owned())
    );
    assert_eq!(
        counters_answer_from_pb(robot, &refused_reply("r".to_owned(), "wheel")),
        CountersAnswer::Refused("wheel".to_owned())
    );
    // A reply that says nothing, or what this build cannot read, did nothing.
    for outcome in [0, 99] {
        let silent = pb::CountersReply {
            outcome,
            ..Default::default()
        };
        assert!(
            matches!(
                counters_answer_from_pb(robot, &silent),
                CountersAnswer::Failed(_)
            ),
            "outcome {outcome}"
        );
    }
}

#[test]
fn a_chain_reply_holds_back_past_its_limit() {
    let reply = chain_reply("r".to_owned(), chain(4), 3);
    assert_eq!(
        reply.rows.iter().map(|r| r.seq).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert!(reply.more);

    let reply = chain_reply("r".to_owned(), chain(3), 3);
    assert_eq!(reply.rows.len(), 3);
    assert!(!reply.more, "nothing past the last row was read");

    let many = u64::try_from(CHAIN_ROWS_PER_REPLY).unwrap() + 1;
    let reply = chain_reply("r".to_owned(), chain(many), 0);
    assert_eq!(
        reply.rows.len(),
        CHAIN_ROWS_PER_REPLY,
        "no limit = the robot's own"
    );
    assert!(reply.more);
    assert_eq!(chain_fetch_limit(0), CHAIN_ROWS_PER_REPLY + 1);
    assert_eq!(chain_fetch_limit(u32::MAX), CHAIN_ROWS_PER_REPLY + 1);
    assert_eq!(chain_fetch_limit(2), 3);
}

/// Heavy rows stop the reply before the broker would refuse it.
#[test]
fn a_chain_reply_holds_back_past_its_size() {
    let heavy = |seq| pb::CounterChainRow {
        body: vec![0; CHAIN_REPLY_BYTES / 2],
        ..row(seq)
    };
    let reply = chain_reply("r".to_owned(), (1..=3).map(heavy).collect(), 0);
    assert_eq!(reply.rows.iter().map(|r| r.seq).collect::<Vec<_>>(), [1]);
    assert!(reply.more);
}

/// Asks `adapter`'s robot, which holds a chain of five rows, for gaps in it.
fn exercise(adapter: &mut dyn FleetInterfacePort) {
    let all = adapter
        .send_counters(&CountersCommand::ChainAfter { seq: 2, limit: 0 })
        .wait()
        .unwrap();
    assert_eq!(seqs(&all), (vec![3, 4, 5], false));
    let first = adapter
        .send_counters(&CountersCommand::ChainAfter { seq: 0, limit: 2 })
        .wait()
        .unwrap();
    assert_eq!(seqs(&first), (vec![1, 2], true));
    let past = adapter
        .send_counters(&CountersCommand::ChainAfter { seq: 5, limit: 0 })
        .wait()
        .unwrap();
    assert_eq!(seqs(&past), (vec![], false));
}

/// Asks `adapter`'s robot, which keeps no counters, and hears so.
fn exercise_unsupported(adapter: &mut dyn FleetInterfacePort) {
    let answer = adapter
        .send_counters(&CountersCommand::ChainAfter { seq: 0, limit: 0 })
        .wait()
        .unwrap();
    assert!(
        matches!(answer, CountersAnswer::Unsupported(_)),
        "{answer:?}"
    );
}

fn grpc_adapter(
    robot: ConduitRobotServer,
    robot_id: Uuid,
) -> (tokio::runtime::Runtime, ConduitAdapter) {
    let boot = tokio::runtime::Runtime::new().unwrap();
    let addr = boot.block_on(async { robot.serve("127.0.0.1:0".parse().unwrap()).await.unwrap() });
    let adapter =
        ConduitAdapter::connect(format!("http://{addr}"), robot_id, Capabilities::new()).unwrap();
    (boot, adapter)
}

fn mqtt_robot(robot: MqttConduitRobot, port: u16) -> tokio::runtime::Runtime {
    let boot = tokio::runtime::Runtime::new().unwrap();
    boot.block_on(robot.serve("127.0.0.1".to_owned(), port))
        .unwrap();
    boot
}

#[test]
fn chain_requests_round_trip_over_grpc() {
    let robot_id = Uuid::new_v4();
    let (_boot, mut adapter) = grpc_adapter(
        ConduitRobotServer::new(robot_id).with_counters_chain(chain(5)),
        robot_id,
    );
    exercise(&mut adapter);
    let (_boot, mut adapter) = grpc_adapter(ConduitRobotServer::new(robot_id), robot_id);
    exercise_unsupported(&mut adapter);
}

#[test]
fn chain_requests_round_trip_over_mqtt() {
    let port = test_broker::start(None).0;
    let robot_id = Uuid::new_v4();
    let _boot = mqtt_robot(
        MqttConduitRobot::new(robot_id).with_counters_chain(chain(5)),
        port,
    );
    let mut adapter =
        MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, robot_id, Capabilities::new())
            .unwrap();
    exercise(&mut adapter);

    let other = Uuid::new_v4();
    let _boot = mqtt_robot(MqttConduitRobot::new(other), port);
    let mut adapter =
        MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, other, Capabilities::new())
            .unwrap();
    exercise_unsupported(&mut adapter);
}

#[test]
fn chain_requests_round_trip_through_the_hub() {
    let (port, hub) = test_broker::start(None);
    let robot_id = Uuid::new_v4();
    let _boot = mqtt_robot(
        MqttConduitRobot::new(robot_id).with_counters_chain(chain(5)),
        port,
    );
    let mut adapter = hub.adapter(robot_id, Capabilities::new()).unwrap();
    exercise(&mut adapter);

    let other = Uuid::new_v4();
    let _boot = mqtt_robot(MqttConduitRobot::new(other), port);
    let mut adapter = hub.adapter(other, Capabilities::new()).unwrap();
    exercise_unsupported(&mut adapter);
}

/// A command no robot answers reads as the robot not connected, within the reply
/// bound, and the caller was not held while it waited.
#[test]
fn a_command_nobody_answers_is_not_connected() {
    let (_port, hub) = test_broker::start(None);
    let mut adapter = hub.adapter(Uuid::new_v4(), Capabilities::new()).unwrap();
    let started = Instant::now();
    let mut receipt = adapter.send_counters(&CountersCommand::ChainAfter { seq: 0, limit: 0 });
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "sent without waiting"
    );
    assert!(receipt.try_take().is_none(), "no answer yet");
    assert!(matches!(receipt.wait(), Err(AdapterError::NotConnected(_))));
    assert!(started.elapsed() < COUNTERS_REPLY_TIMEOUT + Duration::from_secs(2));
}

/// A row of about `kib` KiB, as a robot with many parts would store it.
fn heavy_row(seq: u64, kib: usize) -> pb::CounterChainRow {
    pb::CounterChainRow {
        body: vec![7; kib * 1024],
        ..row(seq)
    }
}

/// Messages past rumqttc's own 10 KiB default cross the link both ways, a reply
/// of heavy rows from the robot and a large dispatch from the fleet, and the link
/// stays up for what follows: the clients take what the broker takes.
#[test]
fn messages_past_ten_kib_cross_the_mqtt_link_both_ways() {
    let port = test_broker::start(None).0;
    let robot_id = Uuid::new_v4();
    let _boot = mqtt_robot(
        MqttConduitRobot::new(robot_id)
            .with_counters_chain((1..=5).map(|n| heavy_row(n, 4)).collect()),
        port,
    );
    let mut adapter =
        MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, robot_id, Capabilities::new())
            .unwrap();
    let rows = adapter
        .send_counters(&CountersCommand::ChainAfter { seq: 0, limit: 0 })
        .wait()
        .unwrap();
    assert_eq!(
        seqs(&rows),
        (vec![1, 2, 3, 4, 5], false),
        "about 20 KiB in one reply"
    );

    let mut task = probe_fleet_interface::TaskSpec::new(Uuid::new_v4(), "navigate");
    task.mission_source = Some(serde_json::Value::String("m".repeat(20 * 1024)));
    assert_eq!(
        adapter.dispatch(&task).unwrap(),
        probe_fleet_interface::AdapterAck::Accepted,
        "about 20 KiB to the robot"
    );
    assert_eq!(
        adapter
            .interrupt(&probe_fleet_interface::Interrupt::Pause)
            .unwrap(),
        probe_fleet_interface::AdapterAck::Accepted,
        "the link is still up"
    );
}

/// Rows past what one message may carry are held back for the next request, and
/// a first row that alone is past it fails plainly rather than going out to be
/// refused on the wire.
#[test]
fn a_chain_reply_stays_within_one_message() {
    let reply = chain_reply(
        "r".to_owned(),
        (1..=5).map(|n| heavy_row(n, 300)).collect(),
        0,
    );
    assert_eq!(reply.outcome(), pb::CountersOutcome::Done);
    assert_eq!(
        reply.rows.iter().map(|r| r.seq).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert!(reply.more);
    assert!(
        reply.encoded_len() <= crate::MAX_PACKET_BYTES - 1024,
        "{}",
        reply.encoded_len()
    );

    let huge = heavy_row(1, crate::MAX_PACKET_BYTES / 1024);
    let reply = chain_reply("r".to_owned(), vec![huge, row(2)], 0);
    assert_eq!(reply.outcome(), pb::CountersOutcome::Failed);
    assert!(reply.rows.is_empty());
    assert!(reply.reason.contains("row 1"), "{}", reply.reason);
}
