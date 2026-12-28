//! What the witness records about a pair's databases reaches the active fleet with its
//! renewals and becomes an alarm, once each: a notice is marked raised only after the
//! fleet loop raised it, and only a raised notice is acknowledged to the witness. A loop
//! that ended first leaves the notice unacknowledged, for the witness to send to the next
//! holder. See ADR-081 D9 and ADR-083.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::time::Duration;

use probe_fleet_server::replication::{self, BOTH_DRIVE_CODE, DB_REJOINED_CODE};
use probe_fleet_server::serve::ServerCommand;
use probe_fleet_server::witness::NoticeDesk;
use probe_proto::fleetsignal as pb;
use tokio::sync::mpsc;

fn notice(id: i64, how: &str) -> pb::PairNotice {
    pb::PairNotice {
        id,
        code: DB_REJOINED_CODE.to_owned(),
        params: [("host", "host-a"), ("how", how), ("bytes", "256")]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect(),
        message: format!("rejoined ({how})"),
    }
}

async fn next_alarm(
    rx: &mut mpsc::Receiver<ServerCommand>,
) -> (
    std::collections::BTreeMap<String, String>,
    tokio::sync::oneshot::Sender<()>,
) {
    loop {
        let command = tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .expect("an alarm")
            .expect("the task runs");
        if let ServerCommand::FleetEvent {
            event: (code, _, params),
            noted,
        } = command
        {
            assert_eq!(code, DB_REJOINED_CODE);
            return (params, noted.expect("a notice asks to hear it was noted"));
        }
    }
}

#[tokio::test]
async fn each_notice_raises_one_alarm_and_is_acknowledged_once_raised() {
    let desk: &'static NoticeDesk = Box::leak(Box::default());
    let (tx, mut rx) = mpsc::channel(8);
    replication::spawn_notice_alarms(desk, tx);

    // The witness sends the same notices with every renewal until acknowledged.
    desk.hand_on(vec![notice(1, "rewind"), notice(2, "failed")]);
    desk.hand_on(vec![notice(1, "rewind"), notice(2, "failed")]);

    let (first, ack) = next_alarm(&mut rx).await;
    assert_eq!(first["how"], "rewind");
    assert_eq!(first["bytes"], "256");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(
        desk.to_acknowledge().is_empty(),
        "handed over, not raised yet"
    );
    ack.send(()).unwrap();
    let (second, ack) = next_alarm(&mut rx).await;
    assert_eq!(second["how"], "failed");
    ack.send(()).unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(desk.to_acknowledge(), [1, 2]);
    assert!(
        tokio::time::timeout(Duration::from_millis(300), rx.recv())
            .await
            .is_err(),
        "sent twice, raised once"
    );

    // A renewal the witness answered acknowledges them; nothing is left to acknowledge.
    desk.acknowledged(&[1, 2]);
    assert!(desk.to_acknowledge().is_empty());
}

#[tokio::test]
async fn a_notice_the_loop_did_not_raise_is_not_acknowledged() {
    let desk: &'static NoticeDesk = Box::leak(Box::default());
    let (tx, mut rx) = mpsc::channel(8);
    replication::spawn_notice_alarms(desk, tx);
    desk.hand_on(vec![notice(7, "rewind")]);
    let (_, ack) = next_alarm(&mut rx).await;
    // The loop ended before raising it.
    drop(ack);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(
        desk.to_acknowledge().is_empty(),
        "left for the witness to send to the next holder"
    );
}

/// The other fleet drives beside this one: that stands as an alarm of its own until the witness
/// says that it is over, and each of the two notices is acknowledged.
#[tokio::test]
async fn a_fleet_that_drives_beside_this_one_stands_as_an_alarm_until_it_is_over() {
    let desk: &'static NoticeDesk = Box::leak(Box::default());
    let (tx, mut rx) = mpsc::channel(8);
    replication::spawn_notice_alarms(desk, tx);
    let told = |id, state: &str| pb::PairNotice {
        id,
        code: BOTH_DRIVE_CODE.to_owned(),
        params: [
            ("host", "host-b"),
            ("other_host", "host-a"),
            ("state", state),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect(),
        message: "both drive".to_owned(),
    };
    for (id, state) in [(1, "active"), (2, "over")] {
        desk.hand_on(vec![told(id, state)]);
        let command = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await;
        let Ok(Some(ServerCommand::FleetDanger { code, text })) = command else {
            panic!("no standing alarm for {state}");
        };
        assert_eq!(code, BOTH_DRIVE_CODE);
        if state == "over" {
            assert!(text.is_none());
        } else {
            let (message, params) = text.expect("raised");
            assert_eq!(message, "both drive");
            assert_eq!(params["host"], "host-b");
            assert_eq!(params["other_host"], "host-a");
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(desk.to_acknowledge(), [id]);
        desk.acknowledged(&[id]);
    }
}

#[test]
fn a_notice_of_an_unknown_kind_raises_nothing() {
    let unknown = pb::PairNotice {
        code: "something_new".to_owned(),
        ..notice(3, "rewind")
    };
    assert!(replication::notice_alarm(&unknown).is_none());
    let (code, message, params) = replication::notice_alarm(&notice(3, "rewind")).unwrap();
    assert_eq!(code, DB_REJOINED_CODE);
    assert_eq!(message, "rejoined (rewind)");
    assert_eq!(params["host"], "host-a");
}
