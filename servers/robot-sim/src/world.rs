//! The simulated world's view of the robots' bodies: what lies in each robot's
//! safety fields, and which bodies touch.
//!
//! Each cycle the world reads every robot's true pose, draws the fields of the set
//! its scanner reports active round its body, and tells each scanner whether
//! another body lies in its protective field, in which of its warning fields, and
//! whether one touches its own. It never moves or stops a robot: the robot's own
//! safety reacts to what its scanner reports, and two bodies that overlap anyway
//! are recorded as a collision. See ADR-101.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use probe_device_safety_scanner_virtual::ScannerWorld;
use probe_math::OrientedRect;
use probe_robot::{Body, FieldPiece, FieldSetConfig, SetOutline, set_outline};
use probe_runtime::control_thread::MotionSample;
use serde::Serialize;
use tokio::sync::watch;

/// One robot as the world sees it.
pub struct WorldRobot {
    pub id: uuid::Uuid,
    pub body: Body,
    /// How far its fields reach past its body's sides, m.
    pub side_margin_m: f64,
    /// Its model's field sets; `None` where it has none.
    pub fields: Option<FieldSetConfig>,
    /// Its scanner's view of the world; `None` where it has no virtual scanner.
    pub scanner: Option<ScannerWorld>,
    pub motion: watch::Receiver<MotionSample>,
}

/// Two bodies that overlapped.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Collision {
    pub robots: [uuid::Uuid; 2],
    /// When they first touched, ms since the Unix epoch.
    pub began_ms: u64,
    /// When they came apart; `None` while they still touch.
    pub ended_ms: Option<u64>,
    /// Where each stood as they first touched: x, y (m) and heading (rad).
    pub poses: [[f64; 3]; 2],
}

/// The collisions of a run, oldest first, shared with the entrance.
pub type Collisions = Arc<Mutex<Vec<Collision>>>;

/// What one robot's scanner sees in a cycle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Seen {
    protective: bool,
    /// Bit `i` = warning field `i + 1`, the nearest first.
    warnings: u16,
    contact: bool,
}

/// The world's cycle over `robots`, recording into `collisions`.
pub struct World {
    robots: Vec<WorldRobot>,
    /// Whether each robot has reported a pose yet: before its first, it is nowhere.
    placed: Vec<bool>,
    collisions: Collisions,
    /// The pairs touching as of the last cycle, by index into `robots`, with
    /// their collision's index in `collisions`.
    touching: HashMap<(usize, usize), usize>,
    /// Per robot, what its field-set diagnostics saw last.
    watches: Vec<FieldWatch>,
    /// How long each set written since the last minute's log took to be reported, ms.
    reported_after: Vec<u64>,
    /// When the world was made. The field-set diagnostics time their spells from
    /// it and not by the wall clock, which a time service may step while a spell
    /// runs: every spell under way then reads as long as the step.
    began: std::time::Instant,
}

/// How long (ms) the world judging in a set other than the one the scanner reports
/// is worth a line of its own: ten times the 100 ms nearly every change is
/// confirmed within.
const LONG_APART_MS: u64 = 1_000;

/// What one robot's field-set diagnostics remember between cycles. They only log:
/// nothing here changes what a scanner sees.
#[derive(Debug, Clone, Copy, Default)]
struct FieldWatch {
    /// The set the scanner reported active to the robot as of the last cycle.
    reported: Option<u8>,
    /// Since when (ms since the world was made) the world has judged in a set other
    /// than the one the scanner reports, with the two; `None` while they agree.
    apart: Option<(u64, Option<u8>, Option<u8>)>,
    /// The set the scanner had written as of the last cycle.
    written: Option<u8>,
    /// A set written and not yet reported back, with when the world first saw it
    /// written (ms since the world was made, up to one world cycle late).
    unreported: Option<(Option<u8>, u64)>,
}

impl World {
    #[must_use]
    pub fn new(robots: Vec<WorldRobot>, collisions: Collisions) -> Self {
        let placed = vec![false; robots.len()];
        let watches = vec![FieldWatch::default(); robots.len()];
        Self {
            robots,
            placed,
            collisions,
            touching: HashMap::new(),
            watches,
            reported_after: Vec::new(),
            began: std::time::Instant::now(),
        }
    }

    /// Judges every `period` until the process ends, and logs once a minute how long its
    /// cycles took, a cycle longer than `period` delaying every scanner's next report, and
    /// how long the sets written that minute took to be reported.
    pub async fn run(mut self, period: Duration) {
        let mut tick = tokio::time::interval(period);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut minute = std::time::Instant::now();
        let (mut cycles, mut longest, mut over) = (0_u32, Duration::ZERO, 0_u32);
        loop {
            tick.tick().await;
            let started = std::time::Instant::now();
            self.judge(now_ms());
            let took = started.elapsed();
            cycles += 1;
            longest = longest.max(took);
            over += u32::from(took > period);
            if minute.elapsed() >= Duration::from_mins(1) {
                tracing::info!(
                    cycles,
                    longest_ms = longest.as_secs_f64() * 1000.0,
                    over_period = over,
                    "world: cycles judged in the last minute"
                );
                self.log_reported_after();
                minute = std::time::Instant::now();
                (cycles, longest, over) = (0, Duration::ZERO, 0);
            }
        }
    }

    /// Logs how long the sets written since the last call took to be reported, from the
    /// world first seeing a set written (up to one cycle late) to its scanner reporting
    /// it, and starts the next count.
    fn log_reported_after(&mut self) {
        let times = &mut self.reported_after;
        times.sort_unstable();
        let at = |q: usize| times.get((times.len() * q / 100).min(times.len().saturating_sub(1)));
        tracing::info!(
            sets = times.len(),
            p50_ms = at(50),
            p99_ms = at(99),
            max_ms = times.last(),
            over_100_ms = times.iter().filter(|&&ms| ms > 100).count(),
            over_200_ms = times.iter().filter(|&&ms| ms > 200).count(),
            "field set: sets written and reported in the last minute"
        );
        times.clear();
    }

    /// One cycle at `now_ms`: what each scanner sees, and the collisions begun and
    /// ended since the last.
    pub fn judge(&mut self, now_ms: u64) {
        let poses: Vec<_> = self
            .robots
            .iter_mut()
            .zip(&mut self.placed)
            .map(|(robot, placed)| {
                if robot.motion.has_changed().unwrap_or(false) {
                    *placed = true;
                }
                (*placed).then(|| robot.motion.borrow_and_update().pose)
            })
            .collect();
        let bodies: Vec<Option<OrientedRect>> = self
            .robots
            .iter()
            .zip(&poses)
            .map(|(robot, pose)| pose.map(|pose| robot.body.at(&pose)))
            .collect();
        // Read once, so the fields are drawn and reported in the same set even if the
        // scanner switches in the meantime.
        let sets: Vec<Option<u8>> = self
            .robots
            .iter()
            .map(|robot| robot.scanner.as_ref().and_then(ScannerWorld::active_set))
            .collect();
        let outlines: Vec<Option<SetOutline>> = self
            .robots
            .iter()
            .zip(&poses)
            .zip(&sets)
            .map(|((robot, pose), set)| {
                let (fields, pose) = (robot.fields.as_ref()?, (*pose)?);
                set_outline(fields, (*set)?, robot.body, robot.side_margin_m, &pose)
            })
            .collect();
        let (seen, touching) = sightings(&bodies, &outlines);
        for ((robot, seen), set) in self.robots.iter().zip(&seen).zip(&sets) {
            if let Some(scanner) = &robot.scanner {
                scanner.see(*set, seen.protective, seen.warnings, seen.contact);
            }
        }
        self.watch_fields(&sets, &seen, self.began.elapsed());
        self.record(&touching, &poses, now_ms);
    }

    /// Logs, for each robot, a change of the set its scanner reports active, with
    /// its speed and the nearest warning field breached, and each spell the world
    /// judged in a set other than the reported one once it ends. Diagnostics alone,
    /// off the robots' real-time threads.
    ///
    /// Both are debug lines: every robot changes set as it changes speed, and
    /// each change is a spell of a cycle or two until the scanner confirms it,
    /// which the minute's summary counts. A spell of [`LONG_APART_MS`] or more
    /// is no such wait and is logged at info.
    fn watch_fields(&mut self, sets: &[Option<u8>], seen: &[Seen], since_began: Duration) {
        let now_ms = u64::try_from(since_began.as_millis()).unwrap_or(u64::MAX);
        for (((robot, watch), judged), seen) in self
            .robots
            .iter()
            .zip(&mut self.watches)
            .zip(sets)
            .zip(seen)
        {
            let Some(scanner) = &robot.scanner else {
                continue;
            };
            let reported = scanner.reported_set();
            // The world reads the written set each cycle and judges in it.
            if *judged != watch.written {
                watch.written = *judged;
                watch.unreported = Some((*judged, now_ms));
            }
            if let Some((set, since)) = watch.unreported
                && set == reported
            {
                self.reported_after.push(now_ms.saturating_sub(since));
                watch.unreported = None;
            }
            if reported != watch.reported {
                let speed = robot.motion.borrow().speed;
                // The nearest field breached in the set judged now, and where it ends.
                let nearest = (seen.warnings != 0)
                    .then(|| seen.warnings.trailing_zeros() as usize)
                    .and_then(|field| {
                        let bound = robot
                            .fields
                            .as_ref()?
                            .plan((*judged)?)?
                            .bounds_m
                            .get(field)
                            .copied();
                        Some((field + 1, bound))
                    });
                tracing::debug!(
                    robot = %robot.id,
                    from = ?watch.reported,
                    to = ?reported,
                    speed_mps = speed,
                    judged = ?judged,
                    nearest_warning = ?nearest,
                    protective = seen.protective,
                    "field set: the scanner reports another set active"
                );
                watch.reported = reported;
            }
            match watch.apart {
                None if *judged != reported => watch.apart = Some((now_ms, *judged, reported)),
                Some((since, was_judged, was_reported)) if *judged == reported => {
                    let ms = now_ms.saturating_sub(since);
                    if ms >= LONG_APART_MS {
                        tracing::info!(
                            robot = %robot.id,
                            judged = ?was_judged,
                            reported = ?was_reported,
                            ms,
                            "field set: the world judged in another set than the scanner reported"
                        );
                    } else {
                        tracing::debug!(
                            robot = %robot.id,
                            judged = ?was_judged,
                            reported = ?was_reported,
                            ms,
                            "field set: the world judged in another set than the scanner reported"
                        );
                    }
                    watch.apart = None;
                }
                _ => {}
            }
        }
    }

    fn record(
        &mut self,
        touching: &[(usize, usize)],
        poses: &[Option<probe_robot::types::Pose>],
        now_ms: u64,
    ) {
        let mut log = self
            .collisions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut still = HashMap::with_capacity(touching.len());
        for &(a, b) in touching {
            let index = self.touching.remove(&(a, b)).unwrap_or_else(|| {
                let at = |i: usize| poses[i].map_or([0.0; 3], |p| [p.x, p.y, p.theta]);
                log.push(Collision {
                    robots: [self.robots[a].id, self.robots[b].id],
                    began_ms: now_ms,
                    ended_ms: None,
                    poses: [at(a), at(b)],
                });
                tracing::warn!(
                    "collision: robots {} and {} overlap",
                    self.robots[a].id,
                    self.robots[b].id
                );
                log.len() - 1
            });
            still.insert((a, b), index);
        }
        for (_, ended) in self.touching.drain() {
            log[ended].ended_ms = Some(now_ms);
        }
        self.touching = still;
    }
}

/// What each robot's scanner sees, and the pairs of bodies that touch, by index.
/// A robot with no pose has no body and sees nothing; one with no outline sees
/// nothing in its fields but still feels a body touching.
///
/// Only shapes whose boxes meet are checked in full: with hundreds of robots, checking
/// every field against every body takes longer than the world's cycle, and the scanners
/// then confirm their sets late. A box holds its shape, so the answer is the same.
fn sightings(
    bodies: &[Option<OrientedRect>],
    outlines: &[Option<SetOutline>],
) -> (Vec<Seen>, Vec<(usize, usize)>) {
    let mut seen = vec![Seen::default(); bodies.len()];
    let mut touching = Vec::new();
    let placed: Vec<(usize, &OrientedRect, Bounds)> = bodies
        .iter()
        .enumerate()
        .filter_map(|(i, body)| body.as_ref().map(|body| (i, body, Bounds::of_rect(body))))
        .collect();
    for (n, &(a, body_a, box_a)) in placed.iter().enumerate() {
        for &(b, body_b, box_b) in &placed[n + 1..] {
            if box_a.meets(&box_b) && body_a.overlaps(body_b) {
                touching.push((a, b));
                seen[a].contact = true;
                seen[b].contact = true;
            }
        }
    }
    let mut near = Vec::new();
    for (i, outline) in outlines.iter().enumerate() {
        let Some(outline) = outline else { continue };
        let Some(reach) = outline
            .protective
            .iter()
            .chain(outline.warnings.iter().flatten())
            .map(Bounds::of_piece)
            .reduce(Bounds::union)
        else {
            continue;
        };
        near.clear();
        near.extend(
            placed
                .iter()
                .filter(|&&(j, _, bounds)| j != i && reach.meets(&bounds))
                .map(|&(_, body, _)| body),
        );
        let in_field = |field: &[FieldPiece]| {
            near.iter()
                .any(|&body| field.iter().any(|r| r.overlaps(body)))
        };
        seen[i].protective = in_field(&outline.protective);
        for (k, warning) in outline.warnings.iter().enumerate().take(16) {
            if in_field(warning) {
                seen[i].warnings |= 1 << k;
            }
        }
    }
    (seen, touching)
}

/// An axis-aligned box round a shape, m, widened by [`Bounds::SLACK`] so that rounding
/// never leaves a point of the shape outside it.
#[derive(Debug, Clone, Copy)]
struct Bounds {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}

impl Bounds {
    const SLACK: f64 = 1e-6;

    fn of_rect(rect: &OrientedRect) -> Self {
        let corners = rect.corners();
        let (mut min_x, mut min_y) = (f64::INFINITY, f64::INFINITY);
        let (mut max_x, mut max_y) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        for (x, y) in corners {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        Self {
            min_x: min_x - Self::SLACK,
            min_y: min_y - Self::SLACK,
            max_x: max_x + Self::SLACK,
            max_y: max_y + Self::SLACK,
        }
    }

    fn of_piece(piece: &FieldPiece) -> Self {
        match *piece {
            FieldPiece::Rect(rect) => Self::of_rect(&rect),
            FieldPiece::Disc { x, y, r } => {
                let r = r + Self::SLACK;
                Self {
                    min_x: x - r,
                    min_y: y - r,
                    max_x: x + r,
                    max_y: y + r,
                }
            }
        }
    }

    fn union(self, other: Self) -> Self {
        Self {
            min_x: self.min_x.min(other.min_x),
            min_y: self.min_y.min(other.min_y),
            max_x: self.max_x.max(other.max_x),
            max_y: self.max_y.max(other.max_y),
        }
    }

    /// Whether the two share a point, edges that only touch included.
    fn meets(&self, other: &Self) -> bool {
        self.min_x <= other.max_x
            && other.min_x <= self.max_x
            && self.min_y <= other.max_y
            && other.min_y <= self.max_y
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body_at(x: f64) -> OrientedRect {
        OrientedRect {
            cx: x,
            cy: 0.0,
            heading: 0.0,
            half_length: 1.0,
            half_width: 0.5,
        }
    }

    /// A field ahead of a body at the origin, from 1.0 to 2.0 m, with one warning
    /// field on to 3.0 m.
    fn ahead() -> SetOutline {
        let rect = |x1: f64| {
            FieldPiece::Rect(OrientedRect {
                cx: 0.5 * (1.0 + x1),
                cy: 0.0,
                heading: 0.0,
                half_length: 0.5 * (x1 - 1.0),
                half_width: 0.8,
            })
        };
        SetOutline {
            protective: vec![rect(2.0)],
            warnings: vec![vec![rect(3.0)]],
        }
    }

    #[test]
    fn a_body_in_a_field_is_seen_by_that_robot_only() {
        let outlines = [Some(ahead()), None];
        let (seen, touching) = sightings(&[Some(body_at(0.0)), Some(body_at(3.5))], &outlines);
        assert!(touching.is_empty());
        let warned = Seen {
            protective: false,
            warnings: 0b1,
            contact: false,
        };
        assert_eq!(seen[0], warned);
        assert_eq!(seen[1], Seen::default(), "the other has no field drawn");
        let (seen, _) = sightings(&[Some(body_at(0.0)), Some(body_at(2.5))], &outlines);
        assert!(seen[0].protective);
    }

    #[test]
    fn touching_bodies_are_a_contact_for_both_and_unplaced_ones_are_nowhere() {
        let bodies = [Some(body_at(0.0)), Some(body_at(1.9)), None];
        let (seen, touching) = sightings(&bodies, &[None, None, None]);
        assert_eq!(touching, vec![(0, 1)]);
        assert!(seen[0].contact && seen[1].contact);
        assert_eq!(seen[2], Seen::default());
        let unplaced = [Some(body_at(0.0)), None];
        assert_eq!(
            sightings(&unplaced, &[Some(ahead()), None]).0[0],
            Seen::default()
        );
    }

    fn at(x: f64) -> MotionSample {
        MotionSample {
            pose: probe_robot::types::Pose {
                x,
                y: 0.0,
                theta: 0.0,
            },
            ..MotionSample::REST
        }
    }

    /// A collision is recorded once, from the cycle the bodies first touch to the
    /// one they are apart; a robot that has reported no pose is nowhere, not at the
    /// origin where it would touch another.
    #[test]
    fn a_collision_is_recorded_from_touch_until_apart() {
        let body = Body {
            length_m: 2.0,
            width_m: 1.0,
        };
        let mut senders = Vec::new();
        let robots = (0..3)
            .map(|_| {
                let (tx, motion) = watch::channel(MotionSample::REST);
                senders.push(tx);
                WorldRobot {
                    id: uuid::Uuid::new_v4(),
                    body,
                    side_margin_m: 0.3,
                    fields: None,
                    scanner: None,
                    motion,
                }
            })
            .collect();
        let collisions = Collisions::default();
        let mut world = World::new(robots, collisions.clone());
        senders[0].send(at(0.0)).unwrap();
        senders[1].send(at(3.0)).unwrap();
        world.judge(1);
        assert!(
            collisions.lock().unwrap().is_empty(),
            "apart, and the third nowhere"
        );
        senders[1].send(at(1.9)).unwrap();
        world.judge(2);
        world.judge(3);
        senders[1].send(at(2.5)).unwrap();
        world.judge(4);
        let log = collisions.lock().unwrap().clone();
        assert_eq!(log.len(), 1);
        assert_eq!((log[0].began_ms, log[0].ended_ms), (2, Some(4)));
        assert!(
            (log[0].poses[1][0] - 1.9).abs() < 1e-9,
            "where it stood as they touched"
        );
    }

    /// Every pair checked in full, with no box to pass first.
    fn every_pair(
        bodies: &[Option<OrientedRect>],
        outlines: &[Option<SetOutline>],
    ) -> (Vec<Seen>, Vec<(usize, usize)>) {
        let mut seen = vec![Seen::default(); bodies.len()];
        let mut touching = Vec::new();
        for a in 0..bodies.len() {
            for b in a + 1..bodies.len() {
                if let (Some(x), Some(y)) = (&bodies[a], &bodies[b])
                    && x.overlaps(y)
                {
                    touching.push((a, b));
                    seen[a].contact = true;
                    seen[b].contact = true;
                }
            }
        }
        for (i, outline) in outlines.iter().enumerate() {
            let Some(outline) = outline else { continue };
            let in_field = |field: &[FieldPiece]| {
                bodies.iter().enumerate().any(|(j, body)| {
                    j != i && body.is_some_and(|body| field.iter().any(|r| r.overlaps(&body)))
                })
            };
            seen[i].protective = in_field(&outline.protective);
            for (k, warning) in outline.warnings.iter().enumerate().take(16) {
                if in_field(warning) {
                    seen[i].warnings |= 1 << k;
                }
            }
        }
        (seen, touching)
    }

    /// Robots crowded at random poses, each in a set of a seed model, some unplaced
    /// and some without an outline: what each sees and which touch is what a check of
    /// every pair finds.
    #[test]
    fn a_crowd_sees_what_a_check_of_every_pair_sees() {
        let model = probe_runtime::config::ModelConfig::from_toml_str(include_str!(
            "../../../deploy/robot-sim/seed-conveyor-top.toml"
        ))
        .unwrap();
        let fields = model.field_sets().unwrap().unwrap();
        let sets: Vec<u8> = [
            probe_robot::Situation::Standing,
            probe_robot::Situation::Forward,
            probe_robot::Situation::ForwardFast,
            probe_robot::Situation::CurveLeft,
            probe_robot::Situation::Rotate,
        ]
        .into_iter()
        .filter_map(|s| fields.set_for(s).map(|set| set.id))
        .collect();
        let body = Body {
            length_m: 1.2,
            width_m: 0.8,
        };
        let mut state: u64 = 0x2545_F491_4F6C_DD1D;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            #[allow(clippy::cast_precision_loss)]
            let unit = (state >> 11) as f64 / (1u64 << 53) as f64;
            unit
        };
        let mut seen_any = (0, 0, 0);
        for _ in 0..40 {
            let mut bodies = Vec::new();
            let mut outlines = Vec::new();
            for i in 0..60 {
                let pose = probe_robot::types::Pose {
                    x: next() * 20.0,
                    y: next() * 12.0,
                    theta: next() * std::f64::consts::TAU,
                };
                let placed = i % 13 != 0;
                bodies.push(placed.then(|| body.at(&pose)));
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    clippy::cast_precision_loss
                )]
                let set = sets[(next() * sets.len() as f64) as usize % sets.len()];
                outlines.push(
                    (placed && i % 7 != 0)
                        .then(|| set_outline(&fields, set, body, 0.3, &pose))
                        .flatten(),
                );
            }
            let found = sightings(&bodies, &outlines);
            assert_eq!(found, every_pair(&bodies, &outlines));
            seen_any.0 += found.1.len();
            seen_any.1 += found.0.iter().filter(|s| s.protective).count();
            seen_any.2 += found.0.iter().filter(|s| s.warnings != 0).count();
        }
        assert!(
            seen_any.0 > 0 && seen_any.1 > 0 && seen_any.2 > 0,
            "the scenes touch, breach protective and warning fields: {seen_any:?}"
        );
    }
}
