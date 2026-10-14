//! Whether a robot model can work a port through its dock: the same judgement the
//! robot makes when it takes the work, made before the fleet gives it. See ADR-094.

use probe_fleet_interface::{AnnouncedDrive, Kinematics};
use probe_world::{LinkDrive, OrientationType, RouteGraph, node_constraint};

/// The capability a task into the dock at `contact` asks for, and a robot that
/// can drive that dock is given for the allocation. Never declared by a robot.
#[must_use]
pub fn capability(contact: &str) -> String {
    format!("dock:{contact}")
}

/// A dock as the layout draws it: the entry node outside, the contact node
/// inside, and the rules of the link in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dock {
    pub entry: (f64, f64),
    pub contact: (f64, f64),
    pub into: Option<LinkDrive>,
}

impl Dock {
    /// The dock around `contact` in `graph`: a node marked dock with one link in
    /// and one link back out to the same entry node. `None` for any other node,
    /// which the robot works without a dock or refuses on its own.
    #[must_use]
    pub fn of(graph: &RouteGraph, contact: &str) -> Option<Self> {
        let node = graph.get_node(contact)?;
        if !node.constraints.iter().any(|c| c == node_constraint::DOCK) {
            return None;
        }
        let mut ins = graph.links().iter().filter(|l| l.to == contact);
        let mut outs = graph.links().iter().filter(|l| l.from == contact);
        let (into, back) = (ins.next()?, outs.next()?);
        if ins.next().is_some() || outs.next().is_some() || into.from != back.to {
            return None;
        }
        let entry = graph.get_node(&into.from)?;
        Some(Self {
            entry: (entry.position.x, entry.position.y),
            contact: (node.position.x, node.position.y),
            into: into.drive,
        })
    }
}

/// Whether a robot that drives as `drive` says can work a port through `dock`.
///
/// Its heading in the dock is the one the link in sets (forward along it when
/// the link sets none), and it keeps that heading out, since it does not turn
/// inside; the promotion gate holds the link back out to the same heading. A
/// mecanum robot travels any way it faces; any other travels along its heading,
/// forward or backward, within `depart` of the link's axis. One of its transfer
/// faces must then point into the dock within `depart`.
#[must_use]
pub fn can_work(drive: &AnnouncedDrive, dock: &Dock) -> bool {
    let (dx, dy) = (dock.contact.0 - dock.entry.0, dock.contact.1 - dock.entry.1);
    let inward = dy.atan2(dx);
    let heading = dock
        .into
        .map_or(inward, |rule| match rule.orientation_type {
            OrientationType::Tangential => inward + rule.orientation,
            OrientationType::Global => rule.orientation,
        });
    let depart = f64::from(drive.depart_mrad) / 1000.0;
    let along = drive.kinematics == Kinematics::Mecanum
        || wrapped(heading - inward).sin().abs() <= depart.sin();
    let front = [0];
    let sides = if drive.transfer_sides_mrad.is_empty() {
        &front[..]
    } else {
        &drive.transfer_sides_mrad[..]
    };
    along
        && sides
            .iter()
            .any(|side| wrapped(heading + f64::from(*side) / 1000.0 - inward).abs() <= depart)
}

/// `angle` brought into (-π, π].
fn wrapped(angle: f64) -> f64 {
    angle.sin().atan2(angle.cos())
}

#[cfg(test)]
mod tests {
    use std::f64::consts::{FRAC_PI_2, PI};

    use super::*;

    fn drive(kinematics: Kinematics, sides: &[i32]) -> AnnouncedDrive {
        AnnouncedDrive {
            kinematics,
            transfer_sides_mrad: sides.to_vec(),
            depart_mrad: 87,
        }
    }

    /// A dock entered westward, from (14, 30) to (12.5, 30).
    fn dock(into: Option<LinkDrive>) -> Dock {
        Dock {
            entry: (14.0, 30.0),
            contact: (12.5, 30.0),
            into,
        }
    }

    fn tangential(orientation: f64) -> LinkDrive {
        LinkDrive {
            orientation,
            precise: true,
            ..LinkDrive::default()
        }
    }

    #[test]
    fn a_front_face_works_a_dock_driven_into_forwards() {
        assert!(can_work(&drive(Kinematics::Differential, &[]), &dock(None)));
        assert!(can_work(
            &drive(Kinematics::Differential, &[]),
            &dock(Some(tangential(0.0)))
        ));
    }

    #[test]
    fn a_rear_face_needs_the_dock_driven_into_backwards() {
        let rear = drive(Kinematics::Differential, &[3142]);
        assert!(!can_work(&rear, &dock(Some(tangential(0.0)))));
        assert!(can_work(&rear, &dock(Some(tangential(PI)))));
    }

    #[test]
    fn only_a_mecanum_robot_drives_in_sideways() {
        let side_in = dock(Some(tangential(FRAC_PI_2)));
        let left = [-1571];
        assert!(!can_work(&drive(Kinematics::Differential, &left), &side_in));
        assert!(!can_work(&drive(Kinematics::DoubleSteer, &left), &side_in));
        assert!(can_work(&drive(Kinematics::Mecanum, &left), &side_in));
    }

    #[test]
    fn a_global_heading_is_read_against_the_way_in() {
        let facing_west = dock(Some(LinkDrive {
            orientation: PI,
            orientation_type: OrientationType::Global,
            ..LinkDrive::default()
        }));
        assert!(can_work(
            &drive(Kinematics::Differential, &[]),
            &facing_west
        ));
        let facing_east = dock(Some(LinkDrive {
            orientation: 0.0,
            orientation_type: OrientationType::Global,
            ..LinkDrive::default()
        }));
        assert!(!can_work(
            &drive(Kinematics::Differential, &[]),
            &facing_east
        ));
        assert!(can_work(
            &drive(Kinematics::Differential, &[3142]),
            &facing_east
        ));
    }

    #[test]
    fn a_face_off_the_way_in_by_more_than_depart_is_refused() {
        let skew = drive(Kinematics::Differential, &[200]);
        assert!(!can_work(&skew, &dock(None)));
        let near = drive(Kinematics::Differential, &[80]);
        assert!(can_work(&near, &dock(None)));
    }
}
