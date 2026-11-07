use super::{Change, LATE_SECONDS, QUIET, RtLate, WINDOW};

/// Feeds `judge` readings of two threads, the first running late by `late[i]` more
/// ticks in reading `i`, and returns what each reading changed.
fn feed(judge: &mut RtLate, totals: &mut [u64; 2], late: &[u64]) -> Vec<Option<Change>> {
    late.iter()
        .map(|&n| {
            totals[0] += n;
            judge.read(totals)
        })
        .collect()
}

/// One stall of the host, every thread late at once and then on time again, is
/// logged and raises nothing.
#[test]
fn one_stall_on_its_own_raises_nothing() {
    let mut totals = [0, 0];
    let mut judge = RtLate::new(&totals);
    totals[1] += 3;
    let changes = feed(&mut judge, &mut totals, &[2]);
    assert_eq!(changes, vec![Some(Change::Stalled)]);
    let quiet = feed(&mut judge, &mut totals, &[0; 40]);
    assert!(quiet.iter().all(Option::is_none), "{quiet:?}");
    assert!(!judge.late());
}

/// Late again within the window, the threads keep running late: the alarm stands
/// until they have kept their periods for the quiet stretch, and clears then.
#[test]
fn running_late_twice_in_the_window_raises_until_a_quiet_stretch() {
    let mut totals = [0, 0];
    let mut judge = RtLate::new(&totals);
    let mut late = vec![0; WINDOW];
    late[0] = 1;
    late[WINDOW - 1] = 1;
    let changes = feed(&mut judge, &mut totals, &late);
    assert_eq!(changes[0], Some(Change::Stalled));
    assert_eq!(changes[WINDOW - 1], Some(Change::Raised));
    assert!(judge.late());
    assert_eq!(judge.in_window(), vec![2, 0]);

    let quiet = feed(&mut judge, &mut totals, &vec![0; QUIET]);
    assert!(quiet[..QUIET - 1].iter().all(Option::is_none), "{quiet:?}");
    assert_eq!(quiet[QUIET - 1], Some(Change::Cleared));
    assert!(!judge.late());
}

/// Two stalls farther apart than the window are two one-offs, not a robot that keeps
/// running late.
#[test]
fn stalls_farther_apart_than_the_window_raise_nothing() {
    assert_eq!(LATE_SECONDS, 2, "the case is drawn for two");
    let mut totals = [0, 0];
    let mut judge = RtLate::new(&totals);
    let mut late = vec![0; WINDOW + 1];
    late[0] = 5;
    late[WINDOW] = 5;
    let changes = feed(&mut judge, &mut totals, &late);
    assert!(!changes.contains(&Some(Change::Raised)), "{changes:?}");
    assert!(!judge.late());
}

/// A reading late while the alarm stands keeps it standing, and starts the quiet
/// stretch over.
#[test]
fn running_late_again_while_raised_starts_the_quiet_stretch_over() {
    let mut totals = [0, 0];
    let mut judge = RtLate::new(&totals);
    feed(&mut judge, &mut totals, &[1, 1]);
    assert!(judge.late());
    let mut late = vec![0; QUIET];
    late[QUIET - 2] = 1;
    let changes = feed(&mut judge, &mut totals, &late);
    assert!(changes.iter().all(Option::is_none), "{changes:?}");
    assert!(judge.late());
}

/// What ran late before the judge started is not held against the threads, and a
/// count that goes down with its stats reset reads as no lateness.
#[test]
fn counts_before_the_start_and_a_reset_raise_nothing() {
    let mut judge = RtLate::new(&[40, 7]);
    assert_eq!(judge.read(&[40, 7]), None);
    assert_eq!(judge.read(&[0, 0]), None);
    assert_eq!(judge.read(&[0, 0]), None);
    assert!(!judge.late());
}
