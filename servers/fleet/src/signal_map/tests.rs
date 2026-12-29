#![allow(clippy::float_cmp, reason = "values that are exact in binary")]

use super::*;

/// 2026-12-29 00:00 UTC.
const MIDNIGHT: i64 = 1_798_502_400_000;

fn layout(hash: &str) -> Arc<BundleRef> {
    Arc::new(BundleRef {
        kind: "layout".to_owned(),
        map: "floor".to_owned(),
        hash: hash.to_owned(),
    })
}

/// A robot at `(x, 0)` at `wall_ms`, over `medium` with `signal_dbm`.
fn heard(
    robot_id: Uuid,
    wall_ms: i64,
    x: f64,
    medium: SignalMedium,
    signal_dbm: Option<i32>,
) -> SignalNote {
    SignalNote {
        robot_id,
        wall_ms,
        layout: layout("one"),
        at: (x, 0.0),
        medium,
        said: SignalSaid::Heard {
            signal_dbm,
            quality_db: None,
        },
    }
}

fn dropped(robot_id: Uuid, wall_ms: i64, x: f64, medium: SignalMedium, ms: i64) -> SignalNote {
    SignalNote {
        said: SignalSaid::Dropped { ms },
        ..heard(robot_id, wall_ms, x, medium, None)
    }
}

/// Each row gathered: its day, medium, cell along x, samples and drops.
fn rows(gathered: &mut Gathered) -> Vec<(i32, SignalMedium, i32, u32, u32)> {
    let mut rows: Vec<_> = gathered
        .take()
        .into_iter()
        .map(|(key, row)| (key.day, key.medium, key.cell.0, row.samples, row.drops))
        .collect();
    rows.sort_unstable();
    rows
}

#[test]
fn a_place_lies_in_the_cell_that_starts_under_it() {
    for (x, cell) in [
        (0.0, Some(0)),
        (1.999, Some(0)),
        (2.0, Some(1)),
        (-0.001, Some(-1)),
        (-2.0, Some(-1)),
        (f64::NAN, None),
        (f64::INFINITY, None),
        (2e9, None),
    ] {
        let got = cell_of((x, 0.0), 2_000);
        assert_eq!(got, cell.map(|cell| (cell, 0)), "{x}");
    }
}

/// What is taken for one write is not in the next, whatever robots did across the
/// boundary, and a report after midnight counts on its own day.
#[test]
fn each_report_counts_in_one_write_and_on_its_own_day() {
    let robot = Uuid::new_v4();
    let day = day_of(MIDNIGHT);
    let mut gathered = Gathered::new(2_000);
    let says = |at: i64| heard(robot, at, 1.0, SignalMedium::Wifi, Some(-60));
    for second in -3..0 {
        gathered.add(&says(MIDNIGHT + second * 1_000));
    }
    assert_eq!(
        rows(&mut gathered),
        [(day - 1, SignalMedium::Wifi, 0, 3, 0)]
    );
    assert!(gathered.is_empty());
    gathered.add(&says(MIDNIGHT - 1));
    gathered.add(&says(MIDNIGHT));
    gathered.add(&says(MIDNIGHT + 1_000));
    assert_eq!(
        rows(&mut gathered),
        [
            (day - 1, SignalMedium::Wifi, 0, 1, 0),
            (day, SignalMedium::Wifi, 0, 2, 0),
        ]
    );
}

/// Reports sent for a change come many a second: a robot that stays in its cell
/// weighs a sample a second there, and one that drives leaves one in each cell.
#[test]
fn a_robot_gives_a_sample_a_second_and_one_for_each_cell() {
    let robot = Uuid::new_v4();
    let mut gathered = Gathered::new(2_000);
    for tenth in 0..30 {
        gathered.add(&heard(
            robot,
            MIDNIGHT + tenth * 100,
            1.0,
            SignalMedium::Wifi,
            Some(-60),
        ));
    }
    for cell in [1.0, 2.0, 3.0] {
        gathered.add(&heard(
            robot,
            MIDNIGHT + 2_950,
            cell * 2.0,
            SignalMedium::Wifi,
            Some(-60),
        ));
    }
    let samples: Vec<_> = rows(&mut gathered)
        .into_iter()
        .map(|(_, _, cell, samples, _)| (cell, samples))
        .collect();
    assert_eq!(samples, [(0, 4), (1, 1), (2, 1), (3, 1)]);
}

/// A robot that goes from Wi-Fi to cellular and one that says nothing of its link
/// leave rows of their own; a drop counts over what the robot was on.
#[test]
fn media_are_kept_apart() {
    let (roams, mute) = (Uuid::new_v4(), Uuid::new_v4());
    let mut gathered = Gathered::new(2_000);
    gathered.add(&heard(roams, MIDNIGHT, 1.0, SignalMedium::Wifi, Some(-82)));
    gathered.add(&dropped(roams, MIDNIGHT, 1.0, SignalMedium::Wifi, 4_000));
    gathered.add(&heard(
        roams,
        MIDNIGHT + 100,
        1.0,
        SignalMedium::Cellular,
        Some(-95),
    ));
    gathered.add(&heard(mute, MIDNIGHT, 1.0, SignalMedium::Unknown, None));
    let day = day_of(MIDNIGHT);
    let taken = rows(&mut gathered);
    assert_eq!(
        taken,
        [
            (day, SignalMedium::Wifi, 0, 1, 1),
            (day, SignalMedium::Cellular, 0, 1, 0),
            (day, SignalMedium::Unknown, 0, 1, 0),
        ]
    );
}

/// A row that has one goes on being added to when no other fits.
#[test]
fn past_the_limit_no_new_cell_is_taken_and_it_is_counted() {
    let mut gathered = Gathered::new(2_000);
    let limit = i32::try_from(GATHERED_LIMIT).unwrap();
    for cell in 0..=limit {
        let x = f64::from(cell) * 2.0;
        let note = dropped(Uuid::nil(), MIDNIGHT, x, SignalMedium::Wifi, 3_000);
        gathered.add(&note);
    }
    gathered.add(&dropped(
        Uuid::nil(),
        MIDNIGHT,
        0.0,
        SignalMedium::Wifi,
        3_000,
    ));
    assert_eq!(gathered.take_lost(), 1);
    assert_eq!(gathered.take_lost(), 0, "told once");
    let rows = rows(&mut gathered);
    assert_eq!(rows.len(), GATHERED_LIMIT);
    assert_eq!(rows[0].4, 2, "the first cell went on");
}

#[test]
fn a_value_is_read_off_the_steps() {
    let mut steps = [0; SIGNAL_STEPS];
    assert_eq!(value_at(&steps, SIGNAL_FROM_DBM, 0.5), None);
    // 10 in [-70, -65), 10 in [-60, -55).
    steps[14] = 10;
    steps[16] = 10;
    assert_eq!(value_at(&steps, SIGNAL_FROM_DBM, 0.1), Some(-69.0));
    assert_eq!(value_at(&steps, SIGNAL_FROM_DBM, 0.5), Some(-65.0));
    assert_eq!(value_at(&steps, SIGNAL_FROM_DBM, 0.75), Some(-57.5));
    assert_eq!(step_of(-300, SIGNAL_FROM_DBM, SIGNAL_STEPS), 0);
    assert_eq!(step_of(0, SIGNAL_FROM_DBM, SIGNAL_STEPS), SIGNAL_STEPS - 1);
}

/// `samples` in a cell that all said `signal_dbm`, with `drops` that took `drop_ms`.
fn sum(
    medium: SignalMedium,
    cell: (i32, i32),
    (samples, signal_dbm): (u64, Option<i32>),
    (drops, drop_ms): (u64, u64),
) -> CellSum {
    let mut signal = vec![0; SIGNAL_STEPS];
    if let Some(dbm) = signal_dbm {
        signal[step_of(dbm, SIGNAL_FROM_DBM, SIGNAL_STEPS)] = samples;
    }
    CellSum {
        medium,
        cell,
        signal,
        quality: vec![0; QUALITY_STEPS],
        samples,
        drops,
        drop_ms,
        first_ms: MIDNIGHT,
        last_ms: MIDNIGHT,
    }
}

/// A cell is graded by its low tenth against the site's threshold of its medium.
/// One where no signal was said is unknown and not weak, with or without a drop
/// or two; many drops for the time robots were heard there make it dead.
#[test]
fn a_cell_is_graded_by_its_low_tenth_and_its_drops() {
    use SignalGrade::{Bad, Dead, Good, Unknown, Weak};
    use SignalMedium::{Cellular, Unknown as Unsaid, Wifi};
    let notes = LinkNotes::default();
    for (medium, heard, drops, grade) in [
        (Wifi, (100, Some(-75)), (0, 0), Good),
        (Wifi, (100, Some(-76)), (0, 0), Weak),
        (Wifi, (100, Some(-81)), (0, 0), Bad),
        (Wifi, (100, Some(-91)), (0, 0), Dead),
        (Cellular, (100, Some(-91)), (0, 0), Good),
        (Cellular, (100, Some(-112)), (0, 0), Weak),
        (Wifi, (100, None), (0, 0), Unknown),
        (Wifi, (0, None), (2, 60_000), Unknown),
        (Unsaid, (100, Some(-120)), (0, 0), Unknown),
        (Unsaid, (100, None), (3, 12_000), Dead),
        (Wifi, (100, Some(-60)), (3, 12_000), Dead),
        (Wifi, (100, Some(-60)), (2, 12_000), Good),
        (Wifi, (1_000, Some(-60)), (3, 12_000), Good),
    ] {
        let case = format!("{medium:?} {heard:?} {drops:?}");
        let cell = graded(sum(medium, (0, 0), heard, drops), &notes);
        assert_eq!(cell.grade, grade, "{case}");
    }

    let site = LinkNotes {
        weak_wifi_dbm: -60,
        ..notes
    };
    let cell = graded(sum(Wifi, (0, 0), (100, Some(-75)), (0, 0)), &site);
    assert_eq!(cell.grade, Bad, "by the site's threshold");

    // Mostly good, a tenth and more far under: the middle alone would not tell.
    let mut mixed = sum(Wifi, (0, 0), (80, Some(-55)), (0, 0));
    mixed.signal[step_of(-93, SIGNAL_FROM_DBM, SIGNAL_STEPS)] = 20;
    mixed.samples = 100;
    let cell = graded(mixed, &notes);
    assert_eq!(cell.grade, Dead);
    assert!(cell.median_dbm > Some(-60.0));
}

/// Dead cells that touch, by a side or a corner, are one zone; those of another
/// medium and those with a cell between are not.
#[test]
fn dead_cells_that_touch_are_one_zone() {
    let dead = |medium, cell, drops| {
        let cell = sum(medium, cell, (1, Some(-120)), (drops, drops * 5_000));
        let mut cell = graded(cell, &LinkNotes::default());
        cell.grade = SignalGrade::Dead;
        cell
    };
    let wifi = SignalMedium::Wifi;
    let mut cells = vec![
        dead(wifi, (0, 0), 1),
        dead(wifi, (1, 0), 1),
        dead(wifi, (2, 1), 2),
        dead(wifi, (4, 1), 9),
        dead(SignalMedium::Cellular, (3, 1), 1),
    ];
    let mut good = dead(wifi, (3, 1), 0);
    good.grade = SignalGrade::Good;
    cells.push(good);
    let found = zones(&cells);
    let told: Vec<_> = found
        .iter()
        .map(|zone| (zone.medium, zone.cells.as_slice(), zone.drops))
        .collect();
    assert_eq!(
        told,
        [
            (wifi, &[(4, 1)][..], 9),
            (wifi, &[(0, 0), (1, 0), (2, 1)][..], 4),
            (SignalMedium::Cellular, &[(3, 1)][..], 1),
        ]
    );
    let shape = ZoneShape::of(&found[1], 2_000);
    assert_eq!(shape.min, (0.0, 0.0));
    assert_eq!(shape.max, (6.0, 4.0));
    assert_eq!(shape.area_m2, 12.0);
    assert_eq!(shape.center.0, 3.0);
}

/// A zone is new once: not when it was there as the fleet started, not when it
/// grows, and not when it comes back.
#[test]
fn a_zone_is_new_once() {
    let zone = |cells: &[(i32, i32)]| Zone {
        medium: SignalMedium::Wifi,
        cells: cells.to_vec(),
        drops: 3,
        drop_ms: 9_000,
        low_dbm: None,
    };
    let mut seen = SeenZones::default();
    assert!(!seen.knows(&layout("one")));
    seen.start(layout("one"), &[zone(&[(0, 0)])]);
    assert!(seen.knows(&layout("one")));
    let far = zone(&[(9, 9)]);
    assert_eq!(seen.note(&[zone(&[(0, 0), (1, 0)]), far.clone()]), [far]);
    assert_eq!(seen.note(&[zone(&[(1, 0), (2, 0)])]), []);
    assert_eq!(seen.note(&[]), []);
    assert_eq!(seen.note(&[zone(&[(9, 9)])]), []);
    seen.start(layout("two"), &[]);
    assert!(!seen.knows(&layout("one")));
    assert_eq!(seen.note(&[zone(&[(0, 0)])]).len(), 1);
}

/// The gap of a robot that was off, and one of a fleet with no layout, mark no spot.
#[test]
fn a_drop_marks_where_the_robot_was_last_heard() {
    let drop = LinkDrop {
        robot_id: Uuid::nil(),
        started_wall_ms: MIDNIGHT,
        duration: std::time::Duration::from_millis(4_200),
        from: (3.0, 4.0),
        to: (9.0, 4.0),
        link_before: None,
        layout: Some(layout("one")),
        rebooted: false,
    };
    let note = SignalNote::of_drop(&drop).expect("a spot");
    assert_eq!((note.at, note.wall_ms), ((3.0, 4.0), MIDNIGHT));
    assert_eq!(note.said, SignalSaid::Dropped { ms: 4_200 });
    assert_eq!(note.medium, SignalMedium::Unknown);
    let off = LinkDrop {
        rebooted: true,
        ..drop.clone()
    };
    assert_eq!(SignalNote::of_drop(&off), None);
    let nowhere = LinkDrop {
        layout: None,
        ..drop
    };
    assert_eq!(SignalNote::of_drop(&nowhere), None);
}
