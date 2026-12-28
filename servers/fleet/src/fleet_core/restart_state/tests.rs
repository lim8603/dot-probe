use super::{LastPlace, OwnMoves, RouteSent};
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

/// A row from before a robot's word was kept beside its place reads back as it did, and a
/// place alone is written as it was. A fleet from before that reads the new rows: where only
/// the robot's word is known, that is the place it keeps from the others.
#[test]
fn a_last_place_reads_back_across_the_word_kept_beside_it() {
    #[derive(Debug, PartialEq, serde::Deserialize)]
    struct Before {
        x: f64,
        y: f64,
        #[serde(default)]
        unsure: bool,
    }
    let said = Some((10.0, 5.0));
    for (row, x, y, unsure, said) in [
        (
            serde_json::json!({"x": 1.0, "y": 2.0}),
            1.0,
            2.0,
            false,
            None,
        ),
        (
            serde_json::json!({"x": 1.0, "y": 2.0, "unsure": true}),
            1.0,
            2.0,
            true,
            None,
        ),
        (
            serde_json::json!({"x": 1.0, "y": 2.0, "said": [10.0, 5.0]}),
            1.0,
            2.0,
            false,
            said,
        ),
        (
            serde_json::json!({"x": 10.0, "y": 5.0, "unsure": true, "said": [10.0, 5.0]}),
            10.0,
            5.0,
            true,
            said,
        ),
    ] {
        let read: LastPlace = serde_json::from_value(row.clone()).unwrap();
        let map = None;
        assert_eq!(
            read,
            LastPlace {
                x,
                y,
                unsure,
                said,
                map
            }
        );
        assert_eq!(serde_json::to_value(&read).unwrap(), row);
        let before: Before = serde_json::from_value(row).unwrap();
        assert_eq!(before, Before { x, y, unsure });
    }
}
