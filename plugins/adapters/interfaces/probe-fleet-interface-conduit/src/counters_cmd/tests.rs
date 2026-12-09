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

#[test]
fn a_command_survives_the_wire() {
    let command = CountersCommand::ChainAfter { seq: 41, limit: 7 };
    let msg = counters_command_to_pb("r-1", &command);
    let wire = pb::CountersCommand::decode(msg.encode_to_vec().as_slice()).unwrap();
    assert_eq!(wire.request_id, "r-1");
    assert_eq!(counters_command_from_pb(&wire), Some(command));
}

/// A command this build does not know reads as none, which the robot answers as
/// unsupported rather than guessing.
#[test]
fn a_command_this_build_does_not_know_reads_as_none() {
    let unknown = pb::CountersCommand {
        request_id: "r-2".to_owned(),
        command: None,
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

/// Heavy rows stop the reply before the broker would refuse it, but never before
/// its first row, so asking again always moves on.
#[test]
fn a_chain_reply_holds_back_past_its_size() {
    let heavy = |seq| pb::CounterChainRow {
        body: vec![0; CHAIN_REPLY_BYTES / 2],
        ..row(seq)
    };
    let reply = chain_reply("r".to_owned(), (1..=3).map(heavy).collect(), 0);
    assert_eq!(reply.rows.iter().map(|r| r.seq).collect::<Vec<_>>(), [1]);
    assert!(reply.more);

    let huge = pb::CounterChainRow {
        body: vec![0; CHAIN_REPLY_BYTES * 2],
        ..row(1)
    };
    let reply = chain_reply("r".to_owned(), vec![huge, row(2)], 0);
    assert_eq!(reply.rows.len(), 1, "the first row goes however heavy");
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
