use probe_world::{LAYOUT_FORMAT, LAYOUT_FRAME, LayoutNode};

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

/// A layout on `map` whose node `B` stands at `bx`; its bytes and identity.
fn layout(map: &str, bx: f64) -> (BundleRef, Vec<u8>) {
    let bundle = LayoutBundle {
        format: LAYOUT_FORMAT.into(),
        map: map.into(),
        frame: LAYOUT_FRAME.into(),
        nodes: vec![node("A", 0.0, 0.0), node("B", bx, 0.0)],
        links: Vec::new(),
        node_arrival_radius: probe_world::DEFAULT_NODE_ARRIVAL_RADIUS_M,
    };
    (bundle.identity(), bundle.to_bytes())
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
        Ok(vec![Waypoint::new(0.0, 0.0), Waypoint::new(2.0, 0.0)]),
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
