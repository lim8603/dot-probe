use probe_world::{
    DEFAULT_NODE_ARRIVAL_RADIUS_M, LAYOUT_FORMAT, LAYOUT_FRAME, LayoutLink, LayoutNode, LinkDrive,
    OrientationType,
};

use super::*;

fn node(id: &str, x: f64, y: f64) -> LayoutNode {
    LayoutNode {
        id: id.into(),
        x,
        y,
        theta: 0.0,
        z: None,
        constraints: Vec::new(),
        service_point: false,
        enabled: true,
        arrival_radius: None,
    }
}

fn link(from: &str, to: &str, drive: Option<LinkDrive>) -> LayoutLink {
    LayoutLink {
        trajectory: None,
        id: format!("{from}-{to}"),
        from: from.into(),
        to: to.into(),
        speed_limit: None,
        cost: None,
        drive,
        enabled: true,
    }
}

fn bundle(map: &str, nodes: Vec<LayoutNode>, links: Vec<LayoutLink>) -> LayoutBundle {
    LayoutBundle {
        format: LAYOUT_FORMAT.into(),
        map: map.into(),
        frame: LAYOUT_FRAME.into(),
        nodes,
        links,
        node_arrival_radius: DEFAULT_NODE_ARRIVAL_RADIUS_M,
    }
}

/// A layout on `map` whose node `B` stands at `bx`; its bytes and identity.
fn layout(map: &str, bx: f64) -> (BundleRef, Vec<u8>) {
    let bundle = bundle(
        map,
        vec![node("A", 0.0, 0.0), node("B", bx, 0.0)],
        vec![link("A", "B", None)],
    );
    (bundle.identity(), bundle.to_bytes())
}

/// A store with `bundle` switched on, and its identity.
fn switched_on(bundle: &LayoutBundle) -> (LayoutStore, BundleRef) {
    let id = bundle.identity();
    let mut store = LayoutStore::new();
    store.notice(Some(id.clone()), None);
    store.receive(&id, &bundle.to_bytes()).unwrap();
    store.settle(false);
    (store, id)
}

/// A waypoint at `(x, y)` reached within the layout's own radius.
fn reached(x: f64, y: f64) -> Waypoint {
    Waypoint::new(x, y).with_arrival(DEFAULT_NODE_ARRIVAL_RADIUS_M)
}

fn ids(nodes: &[&str]) -> Vec<String> {
    nodes.iter().map(|n| (*n).to_owned()).collect()
}

#[test]
fn the_current_layout_is_switched_on_once_received_and_no_task_is_held() {
    let (current, bytes) = layout("f1", 2.0);
    let mut store = LayoutStore::new();

    assert_eq!(
        store.notice(Some(current.clone()), None),
        std::slice::from_ref(&current)
    );
    assert!(!store.settle(false), "nothing received yet");
    store.receive(&current, &bytes).unwrap();
    assert_eq!(
        store.notice(Some(current.clone()), None),
        [],
        "nothing to fetch"
    );
    assert!(store.settle(false));
    assert_eq!(store.active(), Some(&current));
    assert!(!store.settle(false), "already on");
}

#[test]
fn a_new_current_waits_while_the_robot_holds_a_task() {
    let (old, old_bytes) = layout("f1", 2.0);
    let (new, new_bytes) = layout("f1", 3.0);
    let mut store = LayoutStore::new();
    store.notice(Some(old.clone()), None);
    store.receive(&old, &old_bytes).unwrap();
    store.settle(false);

    store.notice(Some(new.clone()), None);
    store.receive(&new, &new_bytes).unwrap();
    assert!(!store.settle(true), "a held task keeps the old layout on");
    assert_eq!(store.active(), Some(&old));
    assert_eq!(
        store.path(Some(&old), &ids(&["A", "B"])),
        Ok(vec![
            reached(0.0, 0.0),
            reached(2.0, 0.0).with_leg(Leg {
                attitude: Attitude::Tangent { offset: 0.0 },
                ..Leg::FREE
            }),
        ]),
        "the held task still reads the old coordinates"
    );
    assert!(store.received().any(|r| *r == new), "reported as received");

    assert!(store.settle(false));
    assert_eq!(store.active(), Some(&new));
}

#[test]
fn a_next_layout_is_received_but_not_switched_on() {
    let (current, current_bytes) = layout("f1", 2.0);
    let (next, next_bytes) = layout("f1", 3.0);
    let mut store = LayoutStore::new();

    let fetch = store.notice(Some(current.clone()), Some(next.clone()));
    assert_eq!(fetch, [current.clone(), next.clone()], "current first");
    store.receive(&current, &current_bytes).unwrap();
    store.receive(&next, &next_bytes).unwrap();
    store.settle(false);

    assert_eq!(store.active(), Some(&current));
    assert_eq!(store.received().count(), 2);
}

#[test]
fn bytes_that_do_not_match_the_notice_are_not_kept() {
    let (current, bytes) = layout("f1", 2.0);
    let mut store = LayoutStore::new();
    store.notice(Some(current.clone()), None);

    let mut torn = bytes.clone();
    torn.truncate(bytes.len() / 2);
    assert!(matches!(
        store.receive(&current, &torn),
        Err(ReceiveError::HashMismatch { .. })
    ));
    let other_map = BundleRef {
        map: "f2".into(),
        ..current.clone()
    };
    assert!(matches!(
        store.receive(&other_map, &bytes),
        Err(ReceiveError::MapMismatch { .. })
    ));
    let not_layout = BundleRef {
        kind: "job_sheets".into(),
        ..current.clone()
    };
    assert!(matches!(
        store.receive(&not_layout, &bytes),
        Err(ReceiveError::NotLayout(_))
    ));
    assert_eq!(store.received().count(), 0);
}

#[test]
fn a_path_is_read_only_on_the_layout_it_was_planned_on() {
    let (current, bytes) = layout("f1", 2.0);
    let (other, _) = layout("f1", 9.0);
    let mut store = LayoutStore::new();

    assert_eq!(
        store.path(Some(&current), &ids(&["A"])),
        Err(PathRefusal::LayoutMismatch),
        "no layout on yet: it does not set off"
    );
    store.notice(Some(current.clone()), None);
    store.receive(&current, &bytes).unwrap();
    store.settle(false);

    assert_eq!(
        store.path(Some(&other), &ids(&["A"])),
        Err(PathRefusal::LayoutMismatch)
    );
    assert_eq!(
        store.path(Some(&current), &ids(&["A", "Z"])),
        Err(PathRefusal::UnknownNode("Z".into()))
    );
    assert_eq!(store.path(None, &ids(&["A"])), Err(PathRefusal::NoLayout));
    assert_eq!(store.path(None, &[]), Ok(Vec::new()), "work in place");
}

#[test]
fn layouts_no_longer_named_are_let_go_but_the_one_on_is_kept() {
    let (a, a_bytes) = layout("f1", 2.0);
    let (b, b_bytes) = layout("f1", 3.0);
    let (c, _) = layout("f1", 4.0);
    let mut store = LayoutStore::new();
    store.notice(Some(a.clone()), Some(b.clone()));
    store.receive(&a, &a_bytes).unwrap();
    store.receive(&b, &b_bytes).unwrap();
    store.settle(false);

    // The fleet drops `b` and names `c`: `a` stays on, `b` goes.
    assert_eq!(store.notice(Some(a.clone()), Some(c.clone())), [c]);
    let held: Vec<_> = store.received().cloned().collect();
    assert_eq!(held, [a]);
}

#[test]
fn the_layout_ready_is_the_current_kept_off_by_a_task_else_the_next() {
    let (old, old_bytes) = layout("f1", 2.0);
    let (new, new_bytes) = layout("f1", 3.0);
    let (ahead, ahead_bytes) = layout("f1", 4.0);
    let mut store = LayoutStore::new();
    store.notice(Some(old.clone()), None);
    store.receive(&old, &old_bytes).unwrap();
    store.settle(false);
    assert_eq!(store.ready(), None, "the one received is on");

    store.notice(Some(new.clone()), Some(ahead.clone()));
    store.receive(&ahead, &ahead_bytes).unwrap();
    assert_eq!(store.ready(), Some(&ahead), "the current is not in yet");
    store.receive(&new, &new_bytes).unwrap();
    store.settle(true);
    assert_eq!(store.ready(), Some(&new), "kept off by the task");
    store.settle(false);
    assert_eq!(store.ready(), Some(&ahead));
}

/// A dock drawn as ADR-094 has it: an entry node `E`, a contact node `C` that may
/// not be turned on, a backward precise entry link and a forward precise way out.
fn dock() -> LayoutBundle {
    let mut contact = node("C", 1.0, 0.0);
    contact.constraints = vec![
        node_constraint::DOCK.to_owned(),
        node_constraint::NO_ROTATION.to_owned(),
    ];
    let drive = |orientation: f64| {
        Some(LinkDrive {
            orientation,
            orientation_type: OrientationType::Tangential,
            rotation_allowed: true,
            precise: true,
        })
    };
    bundle(
        "f1",
        vec![node("E", 0.0, 0.0), contact],
        vec![
            link("E", "C", drive(std::f64::consts::PI)),
            link("C", "E", drive(0.0)),
        ],
    )
}

#[test]
fn a_link_s_drive_becomes_the_leg_into_its_end() {
    let (store, id) = switched_on(&dock());
    let path = store.path(Some(&id), &ids(&["E", "C"])).unwrap();
    assert_eq!(
        path[0].leg,
        Leg::FREE,
        "reached from where the robot stands"
    );
    assert_eq!(
        path[1].leg,
        Leg {
            attitude: Attitude::Tangent {
                offset: std::f64::consts::PI
            },
            turn_at_start: true,
            precise: true,
            speed_limit: None,
        }
    );
}

#[test]
fn a_node_that_may_not_be_turned_on_forbids_the_turn_whatever_the_link_allows() {
    let (store, id) = switched_on(&dock());
    let path = store.path(Some(&id), &ids(&["C", "E"])).unwrap();
    assert_eq!(
        path[1].leg,
        Leg {
            attitude: Attitude::Tangent { offset: 0.0 },
            turn_at_start: false,
            precise: true,
            speed_limit: None,
        }
    );
}

/// A link's speed limit is its leg's, whatever else the leg holds; a limit that is
/// not a positive speed limits nothing.
#[test]
fn a_link_s_speed_limit_is_its_leg_s() {
    let limited = |limit: Option<f64>, drive: Option<LinkDrive>| {
        let mut ab = link("A", "B", drive);
        ab.speed_limit = limit;
        let layout = bundle(
            "f1",
            vec![node("A", 0.0, 0.0), node("B", 1.0, 0.0)],
            vec![ab],
        );
        let (store, id) = switched_on(&layout);
        store.path(Some(&id), &ids(&["A", "B"])).unwrap()[1].leg
    };
    assert_eq!(
        limited(Some(0.3), None),
        Leg {
            attitude: Attitude::Tangent { offset: 0.0 },
            turn_at_start: true,
            precise: false,
            speed_limit: Some(0.3),
        }
    );
    let precise = limited(
        Some(0.2),
        Some(LinkDrive {
            orientation: 0.0,
            orientation_type: OrientationType::Tangential,
            rotation_allowed: false,
            precise: true,
        }),
    );
    assert!(precise.precise);
    assert_eq!(precise.speed_limit, Some(0.2));
    for nothing in [
        None,
        Some(0.0),
        Some(-1.0),
        Some(f64::NAN),
        Some(f64::INFINITY),
    ] {
        assert_eq!(limited(nothing, None).speed_limit, None, "{nothing:?}");
    }
}

/// A link drawn as a curve gives its leg the curve, prepared for following; a
/// straight link gives none, and a curve that is not a valid one refuses the path.
#[test]
fn a_link_drawn_as_a_curve_gives_its_leg_the_curve() {
    let arc = probe_math::nurbs::Nurbs::arc([1.0, 0.0], 0.0, [3.0, 2.0]).unwrap();
    let mut bc = link("B", "C", None);
    bc.trajectory = Some(arc.clone());
    let layout = bundle(
        "f1",
        vec![
            node("A", 0.0, 0.0),
            node("B", 1.0, 0.0),
            node("C", 3.0, 2.0),
        ],
        vec![link("A", "B", None), bc.clone()],
    );
    let (store, id) = switched_on(&layout);
    let path = store.path(Some(&id), &ids(&["A", "B", "C"])).unwrap();
    assert!(path[1].curve.is_none(), "a straight link");
    let curve = path[2].curve.as_ref().expect("the curve");
    assert_eq!(curve.nurbs(), &arc);
    assert!((curve.length() - std::f64::consts::PI).abs() < 1e-3);

    bc.trajectory = Some(probe_math::nurbs::Nurbs { degree: 7, ..arc });
    let broken = bundle(
        "f1",
        vec![
            node("A", 0.0, 0.0),
            node("B", 1.0, 0.0),
            node("C", 3.0, 2.0),
        ],
        vec![link("A", "B", None), bc],
    );
    let (store, id) = switched_on(&broken);
    assert!(matches!(
        store.path(Some(&id), &ids(&["A", "B", "C"])),
        Err(PathRefusal::BadCurve(from, to)) if from == "B" && to == "C"
    ));
}

/// A link without a drive is followed forward along its line, not steered at
/// its end node, and turned onto at its start only where the start node allows
/// a turn. See ADR-107.
#[test]
fn a_link_without_a_drive_is_followed_forward_turning_only_where_its_start_allows() {
    let mut start = node("A", 0.0, 0.0);
    let plain = bundle(
        "f1",
        vec![start.clone(), node("B", 1.0, 0.0)],
        vec![link("A", "B", None)],
    );
    let (store, id) = switched_on(&plain);
    assert_eq!(
        store.path(Some(&id), &ids(&["A", "B"])).unwrap()[1].leg,
        Leg {
            attitude: Attitude::Tangent { offset: 0.0 },
            turn_at_start: true,
            precise: false,
            speed_limit: None,
        }
    );

    start.constraints = vec![node_constraint::NO_ROTATION.to_owned()];
    let held = bundle(
        "f1",
        vec![start, node("B", 1.0, 0.0)],
        vec![link("A", "B", None)],
    );
    let (store, id) = switched_on(&held);
    assert_eq!(
        store.path(Some(&id), &ids(&["A", "B"])).unwrap()[1].leg,
        Leg {
            attitude: Attitude::Tangent { offset: 0.0 },
            turn_at_start: false,
            precise: false,
            speed_limit: None,
        }
    );
}

#[test]
fn a_global_orientation_holds_one_heading_along_the_link() {
    let drive = LinkDrive {
        orientation: 1.0,
        orientation_type: OrientationType::Global,
        rotation_allowed: false,
        precise: false,
    };
    let layout = bundle(
        "f1",
        vec![node("A", 0.0, 0.0), node("B", 1.0, 1.0)],
        vec![link("A", "B", Some(drive))],
    );
    let (store, id) = switched_on(&layout);
    assert_eq!(
        store.path(Some(&id), &ids(&["A", "B"])).unwrap()[1].leg,
        Leg {
            attitude: Attitude::Fixed { heading: 1.0 },
            turn_at_start: false,
            precise: false,
            speed_limit: None,
        }
    );
}

#[test]
fn a_node_is_reached_within_its_own_radius_else_the_layout_s() {
    let mut near = node("B", 1.0, 0.0);
    near.arrival_radius = Some(0.05);
    let mut layout = bundle(
        "f1",
        vec![node("A", 0.0, 0.0), near],
        vec![link("A", "B", None)],
    );
    layout.node_arrival_radius = 0.3;
    let (store, id) = switched_on(&layout);
    let path = store.path(Some(&id), &ids(&["A", "B"])).unwrap();
    assert_eq!(path[0].arrival_m, Some(0.3));
    assert_eq!(path[1].arrival_m, Some(0.05));
}

#[test]
fn a_step_no_link_joins_is_refused_rather_than_driven_freely() {
    let layout = bundle(
        "f1",
        vec![node("A", 0.0, 0.0), node("B", 1.0, 0.0)],
        vec![link("B", "A", None)],
    );
    let (store, id) = switched_on(&layout);
    assert_eq!(
        store.path(Some(&id), &ids(&["A", "B"])),
        Err(PathRefusal::UnknownLink("A".into(), "B".into())),
        "a link runs one way"
    );
    assert!(store.path(Some(&id), &ids(&["B", "A"])).is_ok());
}

#[test]
fn a_link_switched_on_is_driven_before_one_switched_off_between_the_same_nodes() {
    let mut off = link("A", "B", None);
    off.enabled = false;
    let on = link(
        "A",
        "B",
        Some(LinkDrive {
            precise: true,
            ..LinkDrive::default()
        }),
    );
    let layout = bundle(
        "f1",
        vec![node("A", 0.0, 0.0), node("B", 1.0, 0.0)],
        vec![off, on],
    );
    let (store, id) = switched_on(&layout);
    assert!(
        store.path(Some(&id), &ids(&["A", "B"])).unwrap()[1]
            .leg
            .precise
    );
}

#[test]
fn a_contact_node_marked_a_dock_gives_its_way_in_and_out() {
    let (store, id) = switched_on(&dock());
    let found = store.dock(Some(&id), "C").unwrap().unwrap();
    assert_eq!(found.entry, (0.0, 0.0));
    assert_eq!((found.into.x, found.out.x), (1.0, 0.0));
    assert_eq!(
        found.into.leg.attitude,
        Attitude::Tangent {
            offset: std::f64::consts::PI
        }
    );
    assert!(
        !found.out.leg.turn_at_start,
        "the contact node may not be turned on"
    );
    assert_eq!(
        store.dock(Some(&id), "E"),
        Ok(None),
        "a node not marked a dock"
    );
}

#[test]
fn a_dock_with_no_way_out_or_more_than_one_way_in_is_refused() {
    use probe_fleet_interface::equipment::dock_refusal::NO_DOCK_LINKS;

    let mut no_way_out = dock();
    no_way_out.links.retain(|l| l.from != "C");
    let (store, id) = switched_on(&no_way_out);
    assert_eq!(store.dock(Some(&id), "C"), Err(NO_DOCK_LINKS));

    let mut way_out_off = dock();
    for l in &mut way_out_off.links {
        l.enabled &= l.from != "C";
    }
    let (store, id) = switched_on(&way_out_off);
    assert_eq!(store.dock(Some(&id), "C"), Err(NO_DOCK_LINKS));

    let mut two_ways_in = dock();
    two_ways_in.nodes.push(node("F", 0.0, 1.0));
    two_ways_in.links.push(link("F", "C", None));
    let (store, id) = switched_on(&two_ways_in);
    assert_eq!(store.dock(Some(&id), "C"), Err(NO_DOCK_LINKS));
}
