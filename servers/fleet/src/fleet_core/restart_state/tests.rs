use super::{OwnMoves, RouteSent};
use probe_fleet_interface::LayoutRef;
use uuid::Uuid;

/// What the route of a fleet's own move was sent with is kept in its row, and
/// a row written before that reads back as a route that names no layout and
/// starts at its first node: the name computed for it may then not be the
/// robot's, and the robot is asked.
#[test]
fn what_an_own_moves_route_was_sent_with_is_kept_and_an_older_row_reads_back_plain() {
    let task = Uuid::new_v4();
    let nodes: Vec<String> = vec!["A".into(), "B".into()];
    let older = serde_json::json!({ "route": [task, nodes] });
    let read: OwnMoves = serde_json::from_value(older).unwrap();
    assert_eq!(read.route, Some((task, nodes.clone())));
    assert!(read.route_sent.is_plain());

    let plain = serde_json::to_value(&read).unwrap();
    assert!(
        plain.get("route_sent").is_none(),
        "nothing written while plain"
    );

    let sent = RouteSent {
        layout: Some(LayoutRef {
            map: "plant".into(),
            hash: "ab12".into(),
        }),
        starts_on_link: true,
        rejoin: false,
    };
    let kept = OwnMoves {
        route: Some((task, nodes)),
        route_sent: sent.clone(),
        ..OwnMoves::default()
    };
    let stored = serde_json::to_value(&kept).unwrap();
    let read: OwnMoves = serde_json::from_value(stored).unwrap();
    assert_eq!(read.route_sent, sent);
}
