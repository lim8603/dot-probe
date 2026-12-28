//! How long a robot stopped by its software protective field has got no farther.
//!
//! A robot that stops before an obstacle and goes on once it is gone does as it should,
//! however often it does. A person has to look when it gets nowhere: so the time runs from
//! where it was first blocked until it is [`GOT_ON_M`] away, not for as long as one breach
//! lasts, and a robot that stops and starts on the spot is told of as one that stands. A
//! robot that has stood by for long since, its field clear, is blocked no more: what comes
//! its way next is another block. See ADR-079.

/// How long a robot is blocked before its alarm rises, where its fleet sets nothing.
pub const DEFAULT_BLOCKED_DANGER_MS: u32 = 180_000;

/// How far from where it was first blocked the robot has got on, m. Far enough that one
/// creeping up to an obstacle in short moves does not start its time anew at each.
const GOT_ON_M: f64 = 0.5;

/// The time a robot has been blocked, carried from tick to tick.
#[derive(Debug, Clone, Copy)]
pub struct Blocked {
    /// Where it was first blocked, until it got on from there.
    since: Option<Since>,
    danger_ms: u32,
}

#[derive(Debug, Clone, Copy)]
struct Since {
    x: f64,
    y: f64,
    blocked_ms: u64,
    /// How long it has stood by with its field clear, not trying to get on.
    rested_ms: u64,
}

impl Blocked {
    /// A robot not blocked, whose alarm rises after `danger_ms`.
    #[must_use]
    pub const fn new(danger_ms: u32) -> Self {
        Self {
            since: None,
            danger_ms,
        }
    }

    /// Sets how long the robot is blocked before its alarm rises; the time counted so
    /// far stands.
    pub fn set_danger_ms(&mut self, ms: u32) {
        self.danger_ms = ms;
    }

    /// Advances by a tick of `delta_ms` of a robot at `at`, its field `breached` or not.
    /// The tick counts while the robot `tries` to get on; one held for another reason
    /// keeps the time it has, until it has rested with its field clear for as long as a
    /// block takes to rise. No less: a robot whose task is cancelled asks its scanner for
    /// a set that may draw no field, so for a while a clear one tells of nothing, and one
    /// sent on task after task from the spot would never rise. Returns whether it is
    /// blocked for longer than the time set.
    pub fn step(&mut self, breached: bool, tries: bool, at: (f64, f64), delta_ms: u64) -> bool {
        let (x, y) = at;
        self.since = self
            .since
            .filter(|since| (x - since.x).hypot(y - since.y) <= GOT_ON_M);
        if breached && self.since.is_none() {
            self.since = Some(Since {
                x,
                y,
                blocked_ms: 0,
                rested_ms: 0,
            });
        }
        let Some(since) = &mut self.since else {
            return false;
        };
        if tries {
            since.blocked_ms = since.blocked_ms.saturating_add(delta_ms);
        }
        if breached || tries {
            since.rested_ms = 0;
        } else {
            since.rested_ms = since.rested_ms.saturating_add(delta_ms);
            if since.rested_ms >= u64::from(self.danger_ms) {
                self.since = None;
                return false;
            }
        }
        breached && since.blocked_ms > u64::from(self.danger_ms)
    }

    /// The robot got where it was going: it is blocked no more, near as that may be.
    pub fn arrived(&mut self) {
        self.since = None;
    }
}
