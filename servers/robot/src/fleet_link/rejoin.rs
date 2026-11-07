//! The leg a rejoin drives: from where the robot stands off the network onto the
//! precise position of the one node its route names, without turning on the spot.
//!
//! The robot judges a rejoin again from where it stands as it takes it, by the
//! same reach and off-axis limit the fleet chose it by: the fleet chose from a
//! report a moment old. Within the limit, an arc tangent to the robot's heading,
//! forward or backward, reaches the node with a radius no shorter than the way
//! there; the robot ends it on the node turned by twice the angle the node lay
//! off its axis, and any turn on the node is the next work's. Off the node a turn
//! on the spot would sweep where the node spacing keeps nobody clear, so beyond
//! the limit the robot refuses and a person brings it back. See ADR-107.
//!
//! A mecanum robot needs no turn whichever way the node lies: it slides onto it
//! on a straight leg keeping the heading it stands at, so the limit is not its
//! own and the fleet sends it a rejoin at any bearing.
//!
//! The arc is driven at the model's precise approach speed with the safety fields
//! of the way it travels: it crosses up to a metre the network does not draw, and
//! the robot's own scanner is the last line of defence there.

use probe_fleet_interface::handover::{
    REJOIN_MAX_OFF_AXIS_RAD, REJOIN_NEEDS_TURN, REJOIN_OUT_OF_REACH, REJOIN_REACH_M,
};
use probe_math::nurbs::Nurbs;
use probe_robot::curve::LegCurve;
use probe_robot::kinematics::delta_theta;
use probe_robot::types::{Attitude, KinematicsModel, Leg, Pose, Waypoint};

use crate::port_work::DockingModel;

/// How close to the node a robot stands on it already, m, the precise position:
/// a rejoin there is done without moving. A rejoin's leg ends its path, so the
/// robot comes to within its model's node stop of the centre
/// ([`probe_robot::LegTuning::node_stop_m`]); its arrival distance is this so the
/// leg is one onto the precise position whatever the model's node stop.
pub(super) const ON_NODE_M: f64 = probe_robot::path_follower::NODE_PRECISE_M;

/// What a rejoin takes the robot through.
#[derive(Debug)]
pub(super) enum Rejoin {
    /// The robot stands on the node already: the rejoin is done without moving.
    Here,
    /// The one leg onto the node.
    Drive(Waypoint),
}

/// The rejoin from `pose` onto the node at `node` for a robot of `model`, or the
/// reason it refuses one.
///
/// A model that drives no curve reaches only a node nearly in line, on a straight
/// leg: its follower would refuse an arc once the robot had taken the work, so the
/// robot refuses the rejoin instead, before anything moves.
pub(super) fn rejoin(pose: Pose, node: (f64, f64), model: &DockingModel) -> Result<Rejoin, String> {
    let (dx, dy) = (node.0 - pose.x, node.1 - pose.y);
    let distance = dx.hypot(dy);
    if distance <= ON_NODE_M {
        return Ok(Rejoin::Here);
    }
    if distance > REJOIN_REACH_M {
        return Err(REJOIN_OUT_OF_REACH.to_owned());
    }
    let onto = |attitude| {
        let leg = Leg {
            attitude,
            turn_at_start: false,
            precise: false,
            speed_limit: Some(model.tuning.creep_mps),
        };
        Waypoint::new(node.0, node.1)
            .with_leg(leg)
            .with_arrival(ON_NODE_M)
    };
    if model.kinematics == KinematicsModel::Mecanum {
        return Ok(Rejoin::Drive(onto(Attitude::Fixed {
            heading: pose.theta,
        })));
    }
    let ahead = delta_theta(pose.theta, dy.atan2(dx));
    // The way the robot travels, and how far the node lies off it.
    let (offset, lean) = if ahead.abs() <= REJOIN_MAX_OFF_AXIS_RAD {
        (0.0, ahead)
    } else if std::f64::consts::PI - ahead.abs() <= REJOIN_MAX_OFF_AXIS_RAD {
        (
            std::f64::consts::PI,
            delta_theta(pose.theta + std::f64::consts::PI, dy.atan2(dx)),
        )
    } else {
        return Err(REJOIN_NEEDS_TURN.to_owned());
    };
    let waypoint = onto(Attitude::Tangent { offset });
    if model.tuning.curve_lateral_accel.is_none() {
        // Inside the departure tolerance the follower starts a straight leg without
        // a turn and steers onto its line; beyond it the leg needs one.
        return if lean.abs() <= model.tuning.depart_rad {
            Ok(Rejoin::Drive(waypoint))
        } else {
            Err(REJOIN_NEEDS_TURN.to_owned())
        };
    }
    let arc = Nurbs::arc([pose.x, pose.y], pose.theta + offset, [node.0, node.1])
        .ok_or_else(|| REJOIN_NEEDS_TURN.to_owned())?;
    let curve = LegCurve::new(arc).map_err(|e| format!("rejoin: the arc onto the node: {e}"))?;
    Ok(Rejoin::Drive(waypoint.with_curve(curve)))
}

#[cfg(test)]
mod tests;
