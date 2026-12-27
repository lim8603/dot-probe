use probe_world::nurbs::{ControlPoint as WorldPoint, Nurbs};
use probe_world::{LAYOUT_FORMAT, LayoutNode, LinkDrive};

use super::*;
use crate::messages::Factsheet;

fn facts(reads: &[&str]) -> Facts {
    let reads: Vec<_> = reads
        .iter()
        .map(|p| serde_json::json!({"parameter": p, "support": "SUPPORTED"}))
        .collect();
    let sheet: Factsheet = serde_json::from_value(serde_json::json!({
        "headerId": 1, "timestamp": "2026-12-24T12:00:00.000Z", "version": "3.0.1",
        "manufacturer": "Maker", "serialNumber": "VR-001",
        "typeSpecification": {"seriesName": "Mover", "mobileRobotKinematics": "DIFFERENTIAL",
                              "maximumLoadMass": 100.0},
        "physicalParameters": {"maximumSpeed": 1.5, "maximumAcceleration": 0.5,
                               "maximumDeceleration": 0.5, "width": 0.6, "length": 0.9},
        "protocolFeatures": {"optionalParameters": reads, "mobileRobotActions": []},
    }))
    .unwrap();
    Facts::of(&sheet)
}

/// A at the origin, B 10 m along x, and the one link between them as `change` has it.
fn layout(change: impl FnOnce(&mut LayoutLink)) -> Layout {
    let node = |id: &str, x: f64| LayoutNode {
        id: id.into(),
        x,
        y: 0.0,
        theta: 0.0,
        z: None,
        constraints: Vec::new(),
        service_point: false,
        arrival_radius: None,
        enabled: true,
    };
    let mut link = LayoutLink {
        id: "AB".into(),
        from: "A".into(),
        to: "B".into(),
        speed_limit: None,
        cost: None,
        drive: None,
        trajectory: None,
        enabled: true,
    };
    change(&mut link);
    let bundle = LayoutBundle {
        format: LAYOUT_FORMAT.into(),
        map: "floor-1".into(),
        frame: "cad".into(),
        node_arrival_radius: 0.2,
        nodes: vec![node("A", 0.0), node("B", 10.0)],
        links: vec![link],
    };
    let reference = LayoutRef {
        map: "floor-1".into(),
        hash: "h".into(),
    };
    Layout::read(reference, &bundle.to_bytes()).unwrap()
}

fn ids() -> [String; 2] {
    ["A".to_owned(), "B".to_owned()]
}

const ALL: [&str; 3] = [
    "order.edges.maximumSpeed",
    "order.edges.orientation",
    "order.edges.trajectory",
];

/// What a link asks for and the robot reads no field for is never left out quietly:
/// the robot would drive the link another way.
#[test]
fn a_link_the_robot_reads_no_field_for_is_refused() {
    type Change = fn(&mut LayoutLink);
    let slow: Change = |link| link.speed_limit = Some(0.5);
    let backward: Change = |link| {
        link.drive = Some(LinkDrive {
            orientation: std::f64::consts::PI,
            ..LinkDrive::default()
        });
    };
    let curved: Change = |link| link.trajectory = Some(Nurbs::line([0.0, 0.0], [10.0, 0.0]));
    for change in [slow, backward, curved] {
        let layout = layout(change);
        let refused = layout.route(&ids(), None, &facts(&[])).unwrap_err();
        assert!(refused.contains("`AB`"), "{refused}");
        layout.route(&ids(), None, &facts(&ALL)).unwrap();
    }
    let gone = layout(|link| link.enabled = false);
    assert!(gone.route(&ids(), None, &facts(&ALL)).is_err());
}

/// A heading to the map needs a field of its own; one to the path is what the
/// standard reads without it.
#[test]
fn a_heading_to_the_map_goes_only_to_a_robot_that_reads_its_type() {
    let to_map = layout(|link| {
        link.drive = Some(LinkDrive {
            orientation_type: OrientationType::Global,
            ..LinkDrive::default()
        });
    });
    assert!(to_map.route(&ids(), None, &facts(&ALL)).is_err());
    let with_type = [&ALL[..], &["order.edges.orientationType"]].concat();
    to_map.route(&ids(), None, &facts(&with_type)).unwrap();
}

/// A limit the robot never reaches is no reason to refuse it the link.
#[test]
fn a_limit_above_the_robots_speed_asks_nothing_of_it() {
    let layout = layout(|link| link.speed_limit = Some(2.0));
    let route = layout.route(&ids(), None, &facts(&[])).unwrap();
    assert_eq!(route.links[0].max_speed, None);
}

/// The curve the robot is sent is the one the fleet keeps clear for it: the same
/// points, though the standard has its knots over 0 to 1.
#[test]
fn a_curve_keeps_its_shape() {
    let kept = Nurbs {
        degree: 2,
        knot_vector: vec![0.0, 0.0, 0.0, 3.0, 8.0, 8.0, 8.0],
        control_points: vec![
            WorldPoint::new(0.0, 0.0),
            WorldPoint {
                x: 4.0,
                y: 5.0,
                weight: 0.6,
            },
            WorldPoint::new(7.0, -3.0),
            WorldPoint::new(10.0, 0.0),
        ],
    };
    let layout = layout(|link| link.trajectory = Some(kept.clone()));
    let route = layout.route(&ids(), None, &facts(&ALL)).unwrap();
    let sent = route.links[0].curve.clone().unwrap();
    assert_eq!(sent.knot_vector.first(), Some(&0.0));
    assert_eq!(sent.knot_vector.last(), Some(&1.0));
    let sent = Nurbs {
        degree: sent.degree as usize,
        knot_vector: sent.knot_vector,
        control_points: sent
            .control_points
            .iter()
            .map(|p| WorldPoint {
                x: p.x,
                y: p.y,
                weight: p.weight,
            })
            .collect(),
    };
    for i in 0..=40 {
        let u = f64::from(i) / 40.0;
        let (a, b) = (kept.point(8.0 * u), sent.point(u));
        assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9, "{u}: {a:?} {b:?}");
    }
}

/// A robot that sets off partway along a link is still on it: the way to the link's end is
/// driven no faster than the link is, and refused where the robot reads no limit. Off every
/// link that leads there, there is none to keep.
#[test]
fn the_way_from_partway_along_a_link_keeps_the_links_limit() {
    let slow = layout(|link| link.speed_limit = Some(0.5));
    let ahead = &ids()[1..];
    let limit = |at: (f64, f64)| {
        let route = slow.route(ahead, Some(at), &facts(&ALL)).unwrap();
        assert!(route.lead_in);
        route.links[0].max_speed
    };
    assert_eq!(limit((4.0, 0.0)), Some(0.5));
    assert_eq!(
        limit((4.0, -0.15)),
        Some(0.5),
        "within what counts as on it"
    );
    assert_eq!(limit((4.0, 5.0)), None);
    assert_eq!(limit((12.0, 0.0)), None);
    let refused = slow.route(ahead, Some((4.0, 0.0)), &facts(&[]));
    assert!(refused.unwrap_err().contains("`AB`"));
    slow.route(ahead, Some((4.0, 5.0)), &facts(&[])).unwrap();
}
