//! When the robots fetch a reserved world's layout, and whether the swap waits
//! for them.
//!
//! A reserved world whose layout differs from the current one is fetched by a
//! few robots at a time, idle ones first: on a wireless link many robots
//! fetching at once delay control messages. The swap waits until every
//! connected robot holds the new layout, or until the limit has passed: one
//! robot that cannot fetch does not hold the whole fleet's swap. A robot that
//! does not match then stays out of new work by its readiness until it does.
//! See ADR-087 D4.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use probe_fleet_interface::LayoutRef;
use probe_world::BundleRef;
use uuid::Uuid;

/// How many robots fetch a reserved layout at once.
pub const LAYOUT_FETCHES_AT_ONCE: usize = 4;

/// How long a swap waits for the robots to hold a reserved layout, and how long
/// a robot may go without the layout it is told before it is shown.
pub const LAYOUT_TAKE_LIMIT: Duration = Duration::from_mins(1);

/// A connected robot's layouts as it reports them. Robots that report no layout
/// slots are left out: they drive without the check (ADR-087 D7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RobotLayouts {
    pub robot: Uuid,
    /// Holds no task, so a fetch takes nothing from its work.
    pub idle: bool,
    /// The layout switched on.
    pub active: Option<LayoutRef>,
    /// The layout received and verified, not switched on yet.
    pub ready: Option<LayoutRef>,
}

impl RobotLayouts {
    /// Whether the robot holds `layout`, switched on or ready.
    #[must_use]
    pub fn holds(&self, layout: &BundleRef) -> bool {
        [&self.active, &self.ready]
            .into_iter()
            .flatten()
            .any(|held| held.map == layout.map && held.hash == layout.hash)
    }
}

/// What [`LayoutRollout::plan`] decides for one tick.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RolloutPlan {
    /// Robots told to fetch the reserved layout.
    pub fetching: BTreeSet<Uuid>,
    /// Whether a reserved world may go in as far as the robots' layouts go.
    pub swap_ready: bool,
    /// Rises whenever what any robot is told changes, so a robot takes a later
    /// notice over an earlier one.
    pub generation: u64,
}

/// The rollout of the reserved layout to the robots.
#[derive(Debug, Default)]
pub struct LayoutRollout {
    /// The layout reserved, and since when.
    reserved: Option<(BundleRef, Instant)>,
    current: Option<BundleRef>,
    fetching: BTreeSet<Uuid>,
    generation: u64,
}

impl LayoutRollout {
    /// Decides which robots fetch `reserved` and whether the swap may come.
    ///
    /// A reserved layout equal to the current one needs no fetch, nor does a
    /// robot that holds it already. Robots told stay told until the reservation
    /// changes; one that drops off frees its place.
    pub fn plan(
        &mut self,
        current: Option<&BundleRef>,
        reserved: Option<&BundleRef>,
        robots: &[RobotLayouts],
        at_once: usize,
        limit: Duration,
        now: Instant,
    ) -> RolloutPlan {
        let reserved = reserved.filter(|r| current != Some(*r));
        if self.reserved.as_ref().map(|(r, _)| r) != reserved {
            self.reserved = reserved.map(|r| (r.clone(), now));
            self.fetching.clear();
            self.generation += 1;
        }
        if self.current.as_ref() != current {
            self.current = current.cloned();
            self.generation += 1;
        }
        let Some((layout, since)) = &self.reserved else {
            return RolloutPlan {
                fetching: BTreeSet::new(),
                swap_ready: true,
                generation: self.generation,
            };
        };
        let connected: BTreeSet<Uuid> = robots.iter().map(|r| r.robot).collect();
        self.fetching.retain(|robot| connected.contains(robot));
        let lacking: Vec<&RobotLayouts> = robots.iter().filter(|r| !r.holds(layout)).collect();
        let fetching_now = lacking
            .iter()
            .filter(|r| self.fetching.contains(&r.robot))
            .count();
        let mut waiting: Vec<&&RobotLayouts> = lacking
            .iter()
            .filter(|r| !self.fetching.contains(&r.robot))
            .collect();
        waiting.sort_by_key(|r| (!r.idle, r.robot));
        for robot in waiting
            .into_iter()
            .take(at_once.saturating_sub(fetching_now))
        {
            self.fetching.insert(robot.robot);
            self.generation += 1;
        }
        RolloutPlan {
            fetching: self.fetching.clone(),
            swap_ready: lacking.is_empty() || now.saturating_duration_since(*since) >= limit,
            generation: self.generation,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(hash: &str) -> BundleRef {
        BundleRef {
            kind: "layout".to_owned(),
            map: "m1".to_owned(),
            hash: hash.to_owned(),
        }
    }

    fn held(hash: &str) -> LayoutRef {
        LayoutRef {
            map: "m1".to_owned(),
            hash: hash.to_owned(),
        }
    }

    fn robot(n: u128, idle: bool, active: &str, ready: Option<&str>) -> RobotLayouts {
        RobotLayouts {
            robot: Uuid::from_u128(n),
            idle,
            active: Some(held(active)),
            ready: ready.map(held),
        }
    }

    const LIMIT: Duration = Duration::from_mins(1);

    /// Idle robots fetch first, a few at a time; a robot that holds the layout
    /// frees its place for the next, and the swap comes once all hold it.
    #[test]
    fn robots_fetch_a_few_at_a_time_idle_first_and_the_swap_waits_for_all() {
        let (old, new) = (layout("old"), layout("new"));
        let t0 = Instant::now();
        let mut rollout = LayoutRollout::default();
        let mut robots = vec![
            robot(1, false, "old", None),
            robot(2, true, "old", None),
            robot(3, true, "old", None),
        ];
        let plan = rollout.plan(Some(&old), Some(&new), &robots, 2, LIMIT, t0);
        assert_eq!(
            plan.fetching,
            BTreeSet::from([Uuid::from_u128(2), Uuid::from_u128(3)]),
            "the idle two"
        );
        assert!(!plan.swap_ready);

        robots[1].ready = Some(held("new"));
        let next = rollout.plan(Some(&old), Some(&new), &robots, 2, LIMIT, t0);
        assert!(
            next.fetching.contains(&Uuid::from_u128(1)),
            "its place freed"
        );
        assert!(next.generation > plan.generation, "told anew");
        assert!(!next.swap_ready);

        robots[0].ready = Some(held("new"));
        robots[2].active = Some(held("new"));
        assert!(
            rollout
                .plan(Some(&old), Some(&new), &robots, 2, LIMIT, t0)
                .swap_ready
        );
    }

    /// A robot that cannot fetch holds the swap back only until the limit.
    #[test]
    fn past_the_limit_the_swap_goes_on_without_a_robot_that_did_not_fetch() {
        let (old, new) = (layout("old"), layout("new"));
        let t0 = Instant::now();
        let mut rollout = LayoutRollout::default();
        let robots = [robot(1, true, "old", None)];
        assert!(
            !rollout
                .plan(Some(&old), Some(&new), &robots, 4, LIMIT, t0)
                .swap_ready
        );
        assert!(
            rollout
                .plan(Some(&old), Some(&new), &robots, 4, LIMIT, t0 + LIMIT)
                .swap_ready
        );
    }

    /// Nothing reserved, or a reserved world with the same layout, fetches
    /// nothing and holds no swap back; nor does a fleet with no robot that
    /// reports its layouts.
    #[test]
    fn a_layout_unchanged_or_no_robot_to_tell_holds_nothing_back() {
        let old = layout("old");
        let t0 = Instant::now();
        let mut rollout = LayoutRollout::default();
        let robots = [robot(1, true, "old", None)];
        for reserved in [None, Some(&old)] {
            let plan = rollout.plan(Some(&old), reserved, &robots, 4, LIMIT, t0);
            assert!(plan.fetching.is_empty());
            assert!(plan.swap_ready);
        }
        assert!(
            rollout
                .plan(Some(&old), Some(&layout("new")), &[], 4, LIMIT, t0)
                .swap_ready
        );
    }

    /// A robot that drops off frees its place, and a new reservation starts the
    /// count and the wait again.
    #[test]
    fn a_robot_gone_frees_its_place_and_a_new_reservation_starts_again() {
        let (old, new, newer) = (layout("old"), layout("new"), layout("newer"));
        let t0 = Instant::now();
        let mut rollout = LayoutRollout::default();
        let robots = [robot(1, true, "old", None), robot(2, true, "old", None)];
        let plan = rollout.plan(Some(&old), Some(&new), &robots, 1, LIMIT, t0);
        assert_eq!(plan.fetching, BTreeSet::from([Uuid::from_u128(1)]));
        let plan = rollout.plan(Some(&old), Some(&new), &robots[1..], 1, LIMIT, t0);
        assert_eq!(plan.fetching, BTreeSet::from([Uuid::from_u128(2)]));

        let later = t0 + LIMIT;
        let plan = rollout.plan(Some(&old), Some(&newer), &robots, 1, LIMIT, later);
        assert_eq!(plan.fetching, BTreeSet::from([Uuid::from_u128(1)]));
        assert!(!plan.swap_ready, "the wait starts again");
    }
}
