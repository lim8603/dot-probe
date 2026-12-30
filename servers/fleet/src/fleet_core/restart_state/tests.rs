use super::super::{BTreeMap, BTreeSet};
use super::{CancelMarks, LastPlace, OwnMoves, RouteSent};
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

/// A row from before links were kept off reads back as it did. A fleet from before that reads
/// the new rows for the nodes alone: a task kept off links only is one sent round still, so its
/// robot's answer is not read as its work failing.
#[test]
fn a_cancel_reads_back_across_the_links_kept_off() {
    #[derive(Debug, PartialEq, serde::Deserialize)]
    struct GivesWay {
        node: String,
        off: BTreeSet<String>,
    }
    #[derive(Debug, PartialEq, serde::Deserialize)]
    struct Before {
        #[serde(default)]
        reroute: BTreeMap<Uuid, BTreeSet<String>>,
        #[serde(default)]
        give_way: BTreeMap<Uuid, GivesWay>,
    }
    let (nodes, links, aside) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let none = Vec::<String>::new();
    let older = serde_json::json!({
        "reroute": { nodes.to_string(): ["X"] },
        "give_way": { aside.to_string(): { "node": "D", "off": ["E"] } },
    });
    let newer = serde_json::json!({
        "reroute": { nodes.to_string(): ["X"], links.to_string(): none },
        "reroute_links": { links.to_string(): [["P", "X"]] },
        "give_way": { aside.to_string(): {
            "node": "D", "off": ["E"], "off_links": [["E", "D"]],
        } },
    });
    let link = |from: &str, to: &str| BTreeSet::from([(from.to_owned(), to.to_owned())]);
    for (row, kept_off, off_links) in [
        (older, BTreeMap::new(), BTreeSet::new()),
        (
            newer,
            BTreeMap::from([(links, link("P", "X"))]),
            link("E", "D"),
        ),
    ] {
        let read: CancelMarks = serde_json::from_value(row.clone()).unwrap();
        assert_eq!(read.reroute[&nodes], BTreeSet::from(["X".to_owned()]));
        assert_eq!(read.reroute_links, kept_off);
        assert_eq!(read.give_way[&aside].off_links, off_links);
        assert_eq!(serde_json::to_value(&read).unwrap(), row, "written as read");
        let before: Before = serde_json::from_value(row).unwrap();
        assert!(before.reroute.keys().eq(read.reroute.keys()));
        assert_eq!(before.give_way[&aside].node, "D");
        assert_eq!(
            before.give_way[&aside].off,
            BTreeSet::from(["E".to_owned()])
        );
    }
}
