//! Basic single-occupant [`TrafficPort`] reference implementation.
//!
//! A zone admits at most one robot at a time. For each request, in input order:
//!
//! - the robot already holding the zone → `Grant` (idempotent re-entry);
//! - the zone free (not in `occupancy`, not yet granted this tick) → `Grant`,
//!   and the zone is reserved for the rest of the tick;
//! - the zone held by another robot (or just granted to one) → `Wait`.
//!
//! This is a deterministic pure function of `(occupancy, requests)` — it holds
//! no lock state of its own; the server supplies current occupancy each tick.
//! `Deny` is reserved for policy violations and is not emitted by this basic
//! manager. Reservation systems and priority belong in other strategies.
//! See ADR-015.

use std::collections::HashMap;

use probe_orchestration::{TrafficContext, TrafficDecision, TrafficPort};
use uuid::Uuid;

/// Basic one-robot-per-zone traffic manager. Stateless.
#[derive(Debug, Clone, Copy, Default)]
pub struct BasicTrafficManager;

impl BasicTrafficManager {
    /// Creates a new basic traffic manager.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl TrafficPort for BasicTrafficManager {
    fn evaluate(&mut self, ctx: &TrafficContext) -> Vec<TrafficDecision> {
        // zone -> robot holding it (seeded from cross-tick occupancy, then
        // extended with grants made earlier in this same tick).
        let mut held: HashMap<&str, Uuid> = ctx
            .occupancy
            .iter()
            .map(|o| (o.zone_id.as_str(), o.robot_id))
            .collect();

        ctx.requests
            .iter()
            .map(|req| match held.get(req.zone_id.as_str()) {
                Some(&holder) if holder == req.robot_id => TrafficDecision::Grant {
                    robot_id: req.robot_id,
                    zone_id: req.zone_id.clone(),
                },
                Some(_) => TrafficDecision::Wait {
                    robot_id: req.robot_id,
                    zone_id: req.zone_id.clone(),
                },
                None => {
                    held.insert(req.zone_id.as_str(), req.robot_id);
                    TrafficDecision::Grant {
                        robot_id: req.robot_id,
                        zone_id: req.zone_id.clone(),
                    }
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_orchestration::{ZoneOccupancy, ZoneRequest};

    fn req(robot_id: Uuid, zone: &str) -> ZoneRequest {
        ZoneRequest {
            robot_id,
            zone_id: zone.into(),
        }
    }

    #[test]
    fn grants_free_zone() {
        let robot = Uuid::new_v4();
        let ctx = TrafficContext {
            occupancy: vec![],
            requests: vec![req(robot, "Z1")],
        };
        let decisions = BasicTrafficManager::new().evaluate(&ctx);
        assert_eq!(
            decisions,
            vec![TrafficDecision::Grant {
                robot_id: robot,
                zone_id: "Z1".into()
            }]
        );
    }

    #[test]
    fn waits_for_zone_held_by_another() {
        let holder = Uuid::new_v4();
        let newcomer = Uuid::new_v4();
        let ctx = TrafficContext {
            occupancy: vec![ZoneOccupancy {
                zone_id: "Z1".into(),
                robot_id: holder,
            }],
            requests: vec![req(newcomer, "Z1")],
        };
        let decisions = BasicTrafficManager::new().evaluate(&ctx);
        assert_eq!(
            decisions,
            vec![TrafficDecision::Wait {
                robot_id: newcomer,
                zone_id: "Z1".into()
            }]
        );
    }

    #[test]
    fn holder_re_entry_is_granted() {
        let holder = Uuid::new_v4();
        let ctx = TrafficContext {
            occupancy: vec![ZoneOccupancy {
                zone_id: "Z1".into(),
                robot_id: holder,
            }],
            requests: vec![req(holder, "Z1")],
        };
        let decisions = BasicTrafficManager::new().evaluate(&ctx);
        assert_eq!(
            decisions,
            vec![TrafficDecision::Grant {
                robot_id: holder,
                zone_id: "Z1".into()
            }]
        );
    }

    #[test]
    fn intra_tick_first_requester_wins() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let ctx = TrafficContext {
            occupancy: vec![],
            requests: vec![req(a, "Z1"), req(b, "Z1")],
        };
        let decisions = BasicTrafficManager::new().evaluate(&ctx);
        assert_eq!(
            decisions,
            vec![
                TrafficDecision::Grant {
                    robot_id: a,
                    zone_id: "Z1".into()
                },
                TrafficDecision::Wait {
                    robot_id: b,
                    zone_id: "Z1".into()
                },
            ]
        );
    }

    #[test]
    fn distinct_zones_both_granted() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let ctx = TrafficContext {
            occupancy: vec![],
            requests: vec![req(a, "Z1"), req(b, "Z2")],
        };
        let decisions = BasicTrafficManager::new().evaluate(&ctx);
        assert_eq!(
            decisions,
            vec![
                TrafficDecision::Grant {
                    robot_id: a,
                    zone_id: "Z1".into()
                },
                TrafficDecision::Grant {
                    robot_id: b,
                    zone_id: "Z2".into()
                },
            ]
        );
    }

    #[test]
    fn deterministic_across_runs() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let ctx = TrafficContext {
            occupancy: vec![],
            requests: vec![req(a, "Z1"), req(b, "Z1")],
        };
        let first = BasicTrafficManager::new().evaluate(&ctx);
        let second = BasicTrafficManager::new().evaluate(&ctx);
        assert_eq!(first, second);
    }
}
