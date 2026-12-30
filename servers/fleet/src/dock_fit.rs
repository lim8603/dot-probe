//! Whether a robot model can work a port through its dock: the same judgement the
//! robot makes when it takes the work, made before the fleet gives it. See ADR-094.

use std::f64::consts::PI;

use probe_fleet_interface::{AnnouncedDrive, Kinematics};
use probe_world::{LinkDrive, OrientationType, RouteGraph, RouteNode, node_constraint};

use crate::fleet_core::NODE_AT_SLACK_M;

/// The capability a task into the dock at `contact` asks for, and a robot that
/// can drive that dock is given for the allocation. Never declared by a robot.
#[must_use]
pub fn capability(contact: &str) -> String {
    format!("dock:{contact}")
}

/// A dock as the layout draws it: the entry node outside, the contact node
/// inside, how near a robot must come to either to have reached it (m), and the
/// rules of the link in and of the link back out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dock {
    pub entry: (f64, f64),
    pub contact: (f64, f64),
    pub entry_radius: f64,
    pub contact_radius: f64,
    pub into: Option<LinkDrive>,
    pub back: Option<LinkDrive>,
}

impl Dock {
    /// The dock around `contact` in `graph`: a node marked dock with one link in
    /// and a link back out to the same entry node, among the links switched on,
    /// as the robot and the promotion gate read it. `None` for any other node,
    /// which the robot works without a dock or refuses on its own.
    #[must_use]
    pub fn of(graph: &RouteGraph, contact: &str) -> Option<Self> {
        let node = graph.get_node(contact)?;
        if !node.constraints.iter().any(|c| c == node_constraint::DOCK) {
            return None;
        }
        let mut ins = graph
            .links()
            .iter()
            .filter(|l| l.enabled && l.to == contact);
        let into = ins.next()?;
        if ins.next().is_some() {
            return None;
        }
        let back = graph
            .links()
            .iter()
            .find(|l| l.enabled && l.from == contact && l.to == into.from)?;
        let entry = graph.get_node(&into.from)?;
        let radius = |node: &RouteNode| {
            let own = node.arrival_radius;
            own.unwrap_or_else(|| graph.node_arrival_radius())
        };
        Some(Self {
            entry: (entry.position.x, entry.position.y),
            contact: (node.position.x, node.position.y),
            entry_radius: radius(entry),
            contact_radius: radius(node),
            into: into.drive,
            back: back.drive,
        })
    }

    /// Whether a robot at `at` facing `theta`, which drives as `drive` says, stands in the
    /// dock without standing docked: past the entry node's arrival radius, and off the contact
    /// node or turned there. The robot refuses work at the dock from there until it has driven
    /// back out, and judges it by the same rule, so no slack is given.
    ///
    /// The robot asks this only at a dock. Asked of one anywhere, it holds as far beside the
    /// line between the two nodes, and past the contact node, as a robot counts as at either.
    #[must_use]
    pub fn holds_undocked(&self, drive: &AnnouncedDrive, at: (f64, f64), theta: f64) -> bool {
        if self.within(at).is_none() {
            return false;
        }
        let depart = f64::from(drive.depart_mrad) / 1000.0;
        let turned = arrival_heading(drive, self)
            .is_some_and(|heading| wrapped(theta - heading).abs() > depart);
        let off = (at.0 - self.contact.0).hypot(at.1 - self.contact.1);
        off > self.contact_radius || turned
    }

    /// Whether a robot that stands so begins no pick or drop at the dock whose handshake it runs
    /// itself. Docked, it comes out before it goes in for that, and only from the line of the way
    /// out: with its body beside that line, or past the contact node, it refuses the work as it
    /// does undocked ([`Self::holds_undocked`]). A charge begins where it stands docked.
    #[must_use]
    pub fn keeps_from_transfer(&self, drive: &AnnouncedDrive, at: (f64, f64), theta: f64) -> bool {
        let off_the_way_out =
            |(past, aside): (f64, f64)| past > ON_WAY_OUT_M || aside > ON_WAY_OUT_M;
        self.holds_undocked(drive, at, theta) || self.within(at).is_some_and(off_the_way_out)
    }

    /// Where `at` lies in the dock, m: how far past the contact node, less than nothing short of
    /// it, and how far to either side of the line between the two nodes. `None` outside the dock
    /// ([`Self::holds_undocked`]).
    fn within(&self, at: (f64, f64)) -> Option<(f64, f64)> {
        let (dx, dy) = (self.contact.0 - self.entry.0, self.contact.1 - self.entry.1);
        let length = dx.hypot(dy);
        if length <= 0.0 {
            return None;
        }
        let (ox, oy) = (at.0 - self.entry.0, at.1 - self.entry.1);
        let ahead = (ox * dx + oy * dy) / length;
        let aside = (ox * dy - oy * dx).abs() / length;
        // Drawn to reach the contact node, the entry node's radius counts only short of it.
        let out = self
            .entry_radius
            .min((length - self.contact_radius).max(0.0));
        let about = self.entry_radius.max(self.contact_radius) + NODE_AT_SLACK_M;
        let is_in = ahead > out && ahead <= length + about && aside <= about;
        is_in.then_some((ahead - length, aside))
    }
}

/// How far off the way out of a dock a docked robot may stand, to either side or past the
/// contact node, and still come out along it by itself, m: the position a precise drive is held
/// to. The robot judges with the same bound, and the two judgements must agree.
const ON_WAY_OUT_M: f64 = 0.05;

/// How close a tangent rule must face along its link or straight back, and how
/// closely a fixed-heading dock link must run along that heading, for a robot
/// that is not mecanum (rad). The robot judges a dock with the same bound, and
/// the two judgements must agree.
const OFFSET_EPS: f64 = 1e-3;

/// Whether a robot that drives as `drive` says can work a port through `dock`,
/// judged as the robot judges the dock when it takes the work: it can
/// [drive](can_drive) the dock, and one of its transfer faces points into the
/// dock within `depart` at the heading it arrives with.
#[must_use]
pub fn can_work(drive: &AnnouncedDrive, dock: &Dock) -> bool {
    can_work_through(drive, dock, &[])
}

/// [`can_work`] with a payload that passes through one of `faces` alone, each an angle from the
/// heading, mrad; through any transfer face of the robot where there are none.
#[must_use]
pub fn can_work_through(drive: &AnnouncedDrive, dock: &Dock, faces: &[i32]) -> bool {
    let Some(heading) = arrival_heading(drive, dock) else {
        return false;
    };
    let inward = inward(dock);
    let depart = f64::from(drive.depart_mrad) / 1000.0;
    let front = [0];
    let sides = if !faces.is_empty() {
        faces
    } else if drive.transfer_sides_mrad.is_empty() {
        &front[..]
    } else {
        &drive.transfer_sides_mrad[..]
    };
    sides
        .iter()
        .any(|side| wrapped(heading + f64::from(*side) / 1000.0 - inward).abs() <= depart)
}

/// Whether a robot that drives as `drive` says can drive into `dock` and back
/// out, without asking which of its faces points in. A charger is judged so:
/// where a model carries its charge contacts is the robot's own business, and
/// the fleet only sends it to charge.
#[must_use]
pub fn can_drive(drive: &AnnouncedDrive, dock: &Dock) -> bool {
    arrival_heading(drive, dock).is_some()
}

/// The heading a robot that drives as `drive` says arrives at the contact node
/// of `dock` with, or `None` when it cannot drive the dock. Both links are
/// driven by their rules, and a link with none forward along it. The robot does
/// not turn inside, so it leaves with the heading it came in with, within
/// `depart`.
fn arrival_heading(drive: &AnnouncedDrive, dock: &Dock) -> Option<f64> {
    let inward = inward(dock);
    let depart = f64::from(drive.depart_mrad) / 1000.0;
    let mecanum = drive.kinematics == Kinematics::Mecanum;
    let heading = leg_heading(mecanum, inward, dock.into)?;
    let leaving = leg_heading(mecanum, inward + PI, dock.back)?;
    (wrapped(leaving - heading).abs() <= depart).then_some(heading)
}

/// The direction from the entry node into the dock (rad).
fn inward(dock: &Dock) -> f64 {
    (dock.contact.1 - dock.entry.1).atan2(dock.contact.0 - dock.entry.0)
}

/// The heading a robot keeps on a link travelled at `travel`, or `None` when it
/// cannot drive the link's rule.
///
/// A robot that is not mecanum travels only along its heading: a tangent rule
/// must face along the link or straight back, and a fixed heading must lie
/// along the link's axis as closely. Its departure tolerance is not enough for a
/// fixed heading: the robot closes on the line by steering across it inside the
/// dock, and whether it settles before the end rests on its gains and speed.
/// The robot also takes a fixed heading further off the axis when the link is
/// so short that it still stops within its stop tolerance; that tolerance is
/// not announced, so such a link is refused here, the stricter side.
fn leg_heading(mecanum: bool, travel: f64, rule: Option<LinkDrive>) -> Option<f64> {
    let rule = rule.unwrap_or_default();
    match rule.orientation_type {
        OrientationType::Tangential => {
            let offset = wrapped(rule.orientation);
            (mecanum || offset.abs() <= OFFSET_EPS || PI - offset.abs() <= OFFSET_EPS)
                .then_some(travel + offset)
        }
        OrientationType::Global => (mecanum
            || wrapped(rule.orientation - travel).sin().abs() <= OFFSET_EPS.sin())
        .then_some(rule.orientation),
    }
}

/// `angle` brought into (-π, π].
fn wrapped(angle: f64) -> f64 {
    angle.sin().atan2(angle.cos())
}

#[cfg(test)]
mod tests {
    use std::f64::consts::FRAC_PI_2;

    use super::*;

    fn drive(kinematics: Kinematics, sides: &[i32]) -> AnnouncedDrive {
        AnnouncedDrive {
            follows_curves: false,
            joins_links: false,
            stops_on_links: false,
            takes_speed_caps: true,
            kinematics,
            transfer_sides_mrad: sides.to_vec(),
            depart_mrad: 87,
        }
    }

    /// A dock entered westward, from (14, 30) to (12.5, 30), its link back out
    /// keeping the heading the link in sets.
    fn dock(into: Option<LinkDrive>) -> Dock {
        let back = match into {
            Some(rule) if rule.orientation_type == OrientationType::Global => rule,
            rule => tangential(rule.map_or(0.0, |r| r.orientation) - PI),
        };
        Dock {
            entry: (14.0, 30.0),
            contact: (12.5, 30.0),
            entry_radius: 0.2,
            contact_radius: 0.2,
            into,
            back: Some(back),
        }
    }

    fn tangential(orientation: f64) -> LinkDrive {
        LinkDrive {
            orientation,
            precise: true,
            ..LinkDrive::default()
        }
    }

    /// Read as the robot reads itself: in the dock from the entry node's radius on, and docked
    /// within the contact node's, headed as it arrives. A robot elsewhere is in no dock, though
    /// it may be farther along the way into it.
    #[test]
    fn a_robot_is_in_the_dock_from_the_entry_nodes_radius_on() {
        let front = drive(Kinematics::Differential, &[]);
        let rear = drive(Kinematics::Differential, &[3142]);
        let backwards = dock(Some(tangential(PI)));
        for (x, y, theta, held) in [
            (14.0, 30.0, PI, false),
            (14.3, 30.0, PI, false),
            (14.0, 30.22, PI, false),
            (13.81, 30.0, PI, false),
            (13.79, 30.0, PI, true),
            (13.79, 30.0, 0.0, true),
            (13.2, 30.1, PI, true),
            (13.2, 30.6, PI, false),
            (12.71, 30.0, PI, true),
            (12.69, 30.0, PI, false),
            (12.5, 30.22, PI, true),
            (12.5, 30.0, PI - 0.08, false),
            (12.5, 30.0, PI - 0.1, true),
            (12.35, 30.0, PI, false),
            (5.0, 30.0, PI, false),
        ] {
            let at = (x, y);
            assert_eq!(dock(None).holds_undocked(&front, at, theta), held, "{at:?}");
            // Driven into backwards it is the other heading that is docked.
            let turned = theta - PI;
            assert_eq!(backwards.holds_undocked(&rear, at, turned), held, "{at:?}");
        }
        let wide = Dock {
            contact_radius: 1.45,
            ..dock(None)
        };
        assert!(!wide.holds_undocked(&front, (13.9, 30.0), PI), "docked");
        assert!(wide.holds_undocked(&front, (13.94, 30.05), 0.0), "turned");
    }

    /// Held against the robot itself, which refuses a pick, a drop or a charge it cannot begin
    /// where it stands, all over the dock and just around it.
    #[test]
    fn what_a_robot_in_the_dock_may_begin_is_what_it_says_itself() {
        use probe_fleet_interface::TransferDirection::{Deliver, Receive};
        use probe_fleet_interface::equipment::EquipmentStep;
        use probe_robot::types::{Attitude, Leg, Pose, Waypoint};
        use probe_robot_server::layout_store;
        use probe_robot_server::port_work::{DockingModel, IN_THE_DOCK, PortWork};
        use probe_world::protocol::PinnedProtocol;

        let model = DockingModel::default();
        let drive = model.announced().expect("a drive");
        let own = Dock {
            entry: (0.0, 0.0),
            contact: (1.5, 0.0),
            entry_radius: 0.2,
            contact_radius: 0.2,
            into: Some(tangential(0.0)),
            back: Some(tangential(PI)),
        };
        let leg = |x: f64, offset: f64| Waypoint {
            arrival_m: Some(0.2),
            ..Waypoint::new(x, 0.0).with_leg(Leg {
                attitude: Attitude::Tangent { offset },
                turn_at_start: offset == 0.0,
                precise: true,
                speed_limit: None,
            })
        };
        let its = layout_store::Dock {
            entry: (0.0, 0.0),
            into: leg(1.5, 0.0),
            out: leg(0.0, PI),
        };
        let works = [
            ("Probe standard transfer IR", Some(Receive)),
            ("Probe standard transfer IR", Some(Deliver)),
            ("Probe standard charger", None),
        ];
        let bound = probe_robot::path_follower::NODE_PRECISE_M;
        assert!((ON_WAY_OUT_M - bound).abs() < f64::EPSILON);
        let mut judged = [0, 0];
        for (name, direction) in works {
            let body = probe_world::seeded::standard_body(name);
            let protocol = PinnedProtocol::new("p-1".into(), 1, "IR".into(), false, body);
            let step = EquipmentStep {
                equipment_id: "EQ-1".into(),
                port: "P-1".into(),
                contact_node: "D".into(),
                level: None,
                contact_offset: None,
                dock_tolerance: None,
                direction,
                protocol: Some(protocol),
                comm_id: None,
                retries: 0,
                slot: None,
                midway: false,
                already_docked: false,
            };
            for (n, m) in (0..67).flat_map(|n| (0..14).map(move |m| (n, m))) {
                let at = (
                    f64::from(n).mul_add(0.03, -0.311),
                    f64::from(m).mul_add(0.03, -0.193),
                );
                for theta in [0.0, 0.08, -0.08, 0.2, PI] {
                    let stands = Pose {
                        x: at.0,
                        y: at.1,
                        theta,
                    };
                    let refused = match PortWork::start(&step, stands, &its, &model, 0) {
                        Ok(work) => {
                            assert!(work.is_some(), "{name}");
                            false
                        }
                        Err(why) => {
                            assert_eq!(why, IN_THE_DOCK, "{name}");
                            true
                        }
                    };
                    let held = if direction.is_some() {
                        own.keeps_from_transfer(&drive, at, theta)
                    } else {
                        own.holds_undocked(&drive, at, theta)
                    };
                    assert_eq!(held, refused, "{name} {direction:?} at {at:?} {theta}");
                    judged[usize::from(refused)] += 1;
                }
            }
        }
        assert!(judged.iter().all(|n| *n > 1_000), "{judged:?}");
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

    /// A robot that is not mecanum closes on a fixed-heading link's line by
    /// steering across it inside the dock, so it takes a fixed heading only as
    /// closely along the link as a tangent rule, as the robot's own judgement does;
    /// within its departure tolerance is not close enough.
    #[test]
    fn a_fixed_heading_off_the_axis_is_driven_only_by_a_mecanum_robot() {
        let global = |orientation: f64| {
            dock(Some(LinkDrive {
                orientation,
                orientation_type: OrientationType::Global,
                ..LinkDrive::default()
            }))
        };
        let front = drive(Kinematics::Differential, &[]);
        assert!(can_work(&front, &global(PI + 0.0005)));
        assert!(!can_work(&front, &global(PI + 2.4_f64.to_radians())));
        assert!(!can_drive(&front, &global(PI + 2.4_f64.to_radians())));
        assert!(can_work(
            &drive(Kinematics::Mecanum, &[]),
            &global(PI + 2.4_f64.to_radians())
        ));
    }

    /// A robot that is not mecanum travels only along its heading, so it takes a
    /// tangent rule only facing along the link or straight back, as the robot's
    /// own follower does; a mecanum robot takes any.
    #[test]
    fn a_tangent_rule_off_the_axis_is_driven_only_by_a_mecanum_robot() {
        let front = drive(Kinematics::Differential, &[]);
        assert!(can_work(&front, &dock(Some(tangential(0.0005)))));
        assert!(!can_work(&front, &dock(Some(tangential(0.05)))));
        assert!(can_work(
            &drive(Kinematics::Mecanum, &[]),
            &dock(Some(tangential(0.05)))
        ));
        let rear = drive(Kinematics::Differential, &[3142]);
        assert!(!can_work(&rear, &dock(Some(tangential(PI - 0.05)))));

        // The link back out is judged too: 0.005 rad off backing straight out
        // keeps the promotion gate's heading match, not the robot's rule.
        let skewed_back = Dock {
            back: Some(tangential(PI - 0.005)),
            ..dock(Some(tangential(0.0)))
        };
        assert!(!can_work(&front, &skewed_back));
    }

    /// A dock reads only the links switched on, as the robot and the promotion
    /// gate read it: a spare link into the contact node left off does not hide
    /// the dock.
    #[test]
    fn a_link_switched_off_is_no_part_of_the_dock() {
        use probe_world::{Pose, RouteLink, RouteNode};
        let node = |id: &str, x: f64, y: f64, constraints: &[&str]| RouteNode {
            enabled: true,
            id: id.to_owned(),
            label: None,
            position: Pose::new(x, y, 0.0),
            constraints: constraints.iter().map(|c| (*c).to_owned()).collect(),
            service_point: false,
            wait_models: Vec::new(),
            arrival_radius: None,
        };
        let link = |id: &str, from: &str, to: &str, rule: Option<LinkDrive>| RouteLink {
            trajectory: None,
            enabled: true,
            id: id.to_owned(),
            from: from.to_owned(),
            to: to.to_owned(),
            speed_limit: None,
            cost: None,
            drive: rule,
        };
        let nodes = vec![
            node("E", 0.0, 0.0, &[]),
            node(
                "C",
                1.5,
                0.0,
                &[node_constraint::DOCK, node_constraint::NO_ROTATION],
            ),
            node("F", 1.5, 2.0, &[]),
        ];
        let spare = link("FC", "F", "C", None);
        let mut links = vec![
            link("EC", "E", "C", Some(tangential(0.0))),
            link("CE", "C", "E", Some(tangential(PI))),
            spare.clone(),
        ];
        let graph = RouteGraph::from_nodes_and_links(nodes.clone(), &links);
        assert!(
            Dock::of(&graph, "C").is_none(),
            "a second way in is no dock"
        );

        links[2] = RouteLink {
            enabled: false,
            ..spare
        };
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let dock = Dock::of(&graph, "C").expect("the dock the links switched on draw");
        assert_eq!(dock.entry, (0.0, 0.0));
    }

    #[test]
    fn a_face_off_the_way_in_by_more_than_depart_is_refused() {
        let skew = drive(Kinematics::Differential, &[200]);
        assert!(!can_work(&skew, &dock(None)));
        let near = drive(Kinematics::Differential, &[80]);
        assert!(can_work(&near, &dock(None)));
    }
}
