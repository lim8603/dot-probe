//! `TrafficPort` — zone entry arbitration (grant / deny / wait).

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A robot's request to enter a zone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneRequest {
    /// The requesting robot.
    pub robot_id: Uuid,
    /// The zone the robot wants to enter.
    pub zone_id: String,
}

/// Inputs to a traffic decision (one tick).
///
/// Seam-first: only the pending requests are modelled. Zone occupancy,
/// reservations, and priority are introduced by the reference traffic manager
/// (`TASK-048`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrafficContext {
    /// Zone-entry requests to arbitrate this tick.
    pub requests: Vec<ZoneRequest>,
}

/// The arbiter's verdict for one zone request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrafficDecision {
    /// Entry permitted (→ `ZoneEntryGranted`).
    Grant {
        /// The robot granted entry.
        robot_id: Uuid,
        /// The zone entered.
        zone_id: String,
    },
    /// Entry refused (→ `ZoneEntryDenied`).
    Deny {
        /// The robot refused entry.
        robot_id: Uuid,
        /// The zone refused.
        zone_id: String,
        /// Why entry was refused.
        reason: String,
    },
    /// Entry deferred — retry on a later tick.
    Wait {
        /// The robot asked to wait.
        robot_id: Uuid,
        /// The contended zone.
        zone_id: String,
    },
}

/// Strategy that arbitrates zone entry to avoid collisions and deadlock.
///
/// Runs synchronously inside the Fleet tick (ADR-015 §6 — safety-relevant) and
/// must be deterministic (BR-004).
pub trait TrafficPort {
    /// Decide each pending [`ZoneRequest`] in `ctx`.
    fn evaluate(&mut self, ctx: &TrafficContext) -> Vec<TrafficDecision>;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal in-test strategy proves the trait is object-safe and
    /// implementable; the real traffic manager is `TASK-048`.
    #[test]
    fn port_is_object_safe_and_implementable() {
        /// Grants the first request for each zone, makes the rest wait.
        struct OneAtATime;
        impl TrafficPort for OneAtATime {
            fn evaluate(&mut self, ctx: &TrafficContext) -> Vec<TrafficDecision> {
                let mut granted_zones: Vec<String> = Vec::new();
                ctx.requests
                    .iter()
                    .map(|req| {
                        if granted_zones.contains(&req.zone_id) {
                            TrafficDecision::Wait {
                                robot_id: req.robot_id,
                                zone_id: req.zone_id.clone(),
                            }
                        } else {
                            granted_zones.push(req.zone_id.clone());
                            TrafficDecision::Grant {
                                robot_id: req.robot_id,
                                zone_id: req.zone_id.clone(),
                            }
                        }
                    })
                    .collect()
            }
        }

        let ctx = TrafficContext {
            requests: vec![
                ZoneRequest {
                    robot_id: Uuid::new_v4(),
                    zone_id: "Z1".into(),
                },
                ZoneRequest {
                    robot_id: Uuid::new_v4(),
                    zone_id: "Z1".into(),
                },
            ],
        };
        let mut traffic: Box<dyn TrafficPort> = Box::new(OneAtATime);
        let decisions = traffic.evaluate(&ctx);
        assert!(matches!(decisions[0], TrafficDecision::Grant { .. }));
        assert!(matches!(decisions[1], TrafficDecision::Wait { .. }));
    }
}
