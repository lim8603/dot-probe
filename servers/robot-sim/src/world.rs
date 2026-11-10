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
}

/// What one robot's field-set diagnostics remember between cycles. They only log:
/// nothing here changes what a scanner sees.
#[derive(Debug, Clone, Copy, Default)]
struct FieldWatch {
    /// The set the scanner reported active to the robot as of the last cycle.
    reported: Option<u8>,
    /// Since when (ms since the Unix epoch) the world has judged in a set other than
    /// the one the scanner reports, with the two; `None` while they agree.
    apart: Option<(u64, Option<u8>, Option<u8>)>,
    /// The set the scanner had written as of the last cycle.
    written: Option<u8>,
    /// A set written and not yet reported back, with when the world first saw it
    /// written (ms since the Unix epoch, up to one world cycle late).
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
        }
    }

    /// Judges every `period` until the process ends.
    pub async fn run(mut self, period: Duration) {
        let mut tick = tokio::time::interval(period);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tick.tick().await;
            self.judge(now_ms());
        }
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
        self.watch_fields(&sets, &seen, now_ms);
        self.record(&touching, &poses, now_ms);
    }

    /// Logs, for each robot, a change of the set its scanner reports active, with
    /// its speed and the nearest warning field breached, and each spell the world
    /// judged in a set other than the reported one once it ends. Diagnostics alone,
    /// off the robots' real-time threads.
    fn watch_fields(&mut self, sets: &[Option<u8>], seen: &[Seen], now_ms: u64) {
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
                tracing::info!(
                    robot = %robot.id,
                    set = ?set,
                    ms = now_ms.saturating_sub(since),
                    "field set: the scanner reported the set written"
                );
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
                tracing::info!(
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
                    tracing::info!(
                        robot = %robot.id,
                        judged = ?was_judged,
                        reported = ?was_reported,
                        ms = now_ms.saturating_sub(since),
                        "field set: the world judged in another set than the scanner reported"
                    );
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
fn sightings(
    bodies: &[Option<OrientedRect>],
    outlines: &[Option<SetOutline>],
) -> (Vec<Seen>, Vec<(usize, usize)>) {
    let mut seen = vec![Seen::default(); bodies.len()];
    let mut touching = Vec::new();
    let placed: Vec<(usize, &OrientedRect)> = bodies
        .iter()
        .enumerate()
        .filter_map(|(i, body)| Some((i, body.as_ref()?)))
        .collect();
    for (n, &(a, body_a)) in placed.iter().enumerate() {
        for &(b, body_b) in &placed[n + 1..] {
            if body_a.overlaps(body_b) {
                touching.push((a, b));
                seen[a].contact = true;
                seen[b].contact = true;
            }
        }
    }
    for (i, outline) in outlines.iter().enumerate() {
        let Some(outline) = outline else { continue };
        let in_field = |field: &[FieldPiece]| {
            placed
                .iter()
                .any(|&(j, body)| j != i && field.iter().any(|r| r.overlaps(body)))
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
}
