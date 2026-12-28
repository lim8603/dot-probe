//! Doors on the way: the spans a door closes, the alarm for a door left open, and
//! detours round a door that will not open.

use super::{
    Alarm, AlarmGrade, BTreeMap, BTreeSet, DOOR_LEFT_OPEN_CODE, DOORS_LEFT_SEEN_CAP,
    DoorNotLeftOpen, DoorPass, DoorSide, DoorSpan, FleetCore, HashMap, HashSet, KeepOut, Port,
    ProtocolExecutor, RobotInput, RobotTaskEvent, RouteGraph, RouteNode, TaskState, Uuid,
    WorldContext, WorldDesign, Zone, ZoneTaxonomy, alarm_params, capability,
};
/// How far a door's traffic zone reaches past its two sides' nodes and to
/// either side of the way between them, at least (m). A robot stops short of a
/// node by up to its arrival radius, so the zone reaches past each node by
/// twice the larger of the two radii where that is more: a robot standing at a
/// side, short of it or not, holds the door.
const DOOR_ZONE_MARGIN_M: f64 = 0.5;

impl FleetCore {
    /// The [`DOOR_LEFT_OPEN_CODE`] against `door`, which `robot` left open
    /// driving `task` at handshake `stage`.
    pub(super) fn door_left_open_alarm(
        door: &str,
        robot: Uuid,
        task: Uuid,
        stage: &str,
        now: u64,
    ) -> Alarm {
        Alarm::new(
            DOOR_LEFT_OPEN_CODE,
            AlarmGrade::Warning,
            "a robot drove through the door and could not get it closed: the door stays open until a robot gets it closed",
            door,
            now,
        )
        .with_params(alarm_params([
            ("robot", robot.to_string()),
            ("task", task.to_string()),
            ("stage", stage.to_owned()),
        ]))
    }

    /// Raise [`DOOR_LEFT_OPEN_CODE`] against each door a robot reports it left
    /// open, once per report, and clear it once a task that drove through the
    /// door ends done without such a report: that robot got it closed. A task
    /// that fails says nothing of the door. See ADR-102.
    pub(super) fn watch_doors(&mut self, inputs: &[RobotInput]) {
        let now = self.clock.sim_time_ms();
        for input in inputs {
            for report in &input.doors_left_open {
                let key = (report.task_id, report.equipment_id.clone());
                if self.doors_left_seen.contains(&key) {
                    continue;
                }
                if self.doors_left_seen.len() == DOORS_LEFT_SEEN_CAP {
                    self.doors_left_seen.pop_front();
                }
                self.doors_left_seen.push_back(key);
                tracing::warn!(robot = %input.robot_id, door = %report.equipment_id, stage = report.stage, "a robot drove through a door and could not get it closed");
                let alarm = Self::door_left_open_alarm(
                    &report.equipment_id,
                    input.robot_id,
                    report.task_id,
                    &report.stage.to_string(),
                    now,
                );
                self.stand_alarm(DOOR_LEFT_OPEN_CODE, &report.equipment_id, Some(alarm));
            }
        }
        for input in inputs {
            let done = input.reported_completed.iter().copied().chain(
                input.task_events.iter().filter_map(|event| match event {
                    RobotTaskEvent::TaskCompleted { task_id, .. } => Some(*task_id),
                    _ => None,
                }),
            );
            for task in done.collect::<Vec<_>>() {
                self.door_detours.remove(&task);
                self.reroutes.remove(&task);
                self.forget_cancels(task);
                for door in self.task_doors.remove(&task).unwrap_or_default() {
                    if !self.doors_left_seen.contains(&(task, door.clone())) {
                        self.stand_alarm(DOOR_LEFT_OPEN_CODE, &door, None);
                    }
                }
            }
            for event in &input.task_events {
                if let RobotTaskEvent::TaskFailed { task_id, .. } = event {
                    self.task_doors.remove(task_id);
                }
            }
        }
    }

    /// A person saw `door` closed on site: the [`DOOR_LEFT_OPEN_CODE`] against
    /// it clears, as if a robot had got it closed. A record of a fact, not a
    /// setting: the next robot that leaves it open raises the alarm again. See
    /// ADR-102.
    ///
    /// # Errors
    ///
    /// [`DoorNotLeftOpen`] when no such alarm stands against `door`.
    pub fn confirm_door_closed(&mut self, door: &str) -> Result<(), DoorNotLeftOpen> {
        let standing = self
            .alarms
            .active_alarms()
            .any(|a| a.code.as_str() == DOOR_LEFT_OPEN_CODE && a.source == door);
        if !standing {
            return Err(DoorNotLeftOpen);
        }
        self.stand_alarm(DOOR_LEFT_OPEN_CODE, door, None);
        Ok(())
    }

    /// Sends the task `event` fails out again round the door its robot could not
    /// open, when the robot can still reach where the task goes without it, and
    /// says whether it did. The robot failed in front of the door and has not
    /// entered it, so nothing of the task's work is done; the door's fault is
    /// the robot's alarm. A failure in or past a door, a cancel, and one with no
    /// way round end the task as any failure does. See ADR-102.
    pub(super) fn detour_door(&mut self, input: &RobotInput, event: &RobotTaskEvent) -> bool {
        let RobotTaskEvent::TaskFailed {
            task_id,
            error,
            door: Some(door),
            ..
        } = event
        else {
            return false;
        };
        if door.place != probe_fleet_interface::DoorPlace::Before
            || error == probe_fleet_interface::CANCELLED
        {
            return false;
        }
        let Some(target) = self
            .find_task(*task_id)
            .filter(|t| t.state().can_transition_to(TaskState::Failed))
            .and_then(|t| t.target().map(str::to_owned))
        else {
            return false;
        };
        let mut avoid = self.door_detours.get(task_id).cloned().unwrap_or_default();
        avoid.insert(door.equipment_id.clone());
        let way_round = self.world.as_ref().is_some_and(|world| {
            let off = self.reroutes.get(task_id).cloned().unwrap_or_default();
            world.reaches_round(input, &target, &avoid, &off)
        });
        if !way_round {
            return false;
        }
        tracing::warn!(robot = %input.robot_id, task = %task_id, door = %door.equipment_id, stage = door.stage, "the robot could not open a door in front of it: its task goes out again round the door");
        self.forget_cancels(*task_id);
        self.door_detours.insert(*task_id, avoid);
        let why = alarm_params([
            ("variant", "door".to_owned()),
            ("door", door.equipment_id.clone()),
        ]);
        self.note_route_changed(input.robot_id, why);
        self.goes_again(input.robot_id, *task_id);
        self.end_route(input.robot_id, *task_id);
        true
    }
}

impl WorldContext {
    /// The doors `route` drives through, in route order, each as the robot runs
    /// it: entered from the side whose node comes first, with that side's
    /// protocol, stage timeouts and radio address. See ADR-102.
    #[must_use]
    pub fn door_passes(&self, route: &[String]) -> Vec<DoorPass> {
        route
            .windows(2)
            .filter_map(|pair| {
                self.doors.iter().find_map(|door| {
                    let from = door.sides.iter().position(|s| s.node == pair[0])?;
                    if door.sides[1 - from].node != pair[1] {
                        return None;
                    }
                    let port = self
                        .design
                        .ports
                        .iter()
                        .find(|p| p.id == door.sides[from].port)?;
                    let step = self.step_at(port, None).ok()??;
                    Some(DoorPass {
                        equipment_id: door.equipment_id.clone(),
                        port: step.port,
                        before: pair[0].clone(),
                        after: pair[1].clone(),
                        protocol: step.protocol?,
                        comm_id: step.comm_id,
                        retries: step.retries,
                    })
                })
            })
            .collect()
    }

    /// The longest one run at door `equipment_id` may take before a stage times
    /// out, as many times as its port lets it start over (ms). `None` for a
    /// door this world does not have or whose protocol it carries no body for.
    pub(super) fn door_run_ms(&self, equipment_id: &str) -> Option<u64> {
        let door = self.doors.iter().find(|d| d.equipment_id == equipment_id)?;
        let port = self
            .design
            .ports
            .iter()
            .find(|p| p.id == door.sides[0].port)?;
        let step = self.step_at(port, None).ok()??;
        let passes = u64::from(step.retries) + 1;
        Some(step.protocol?.body.longest_pass_s() * passes * 1000)
    }

    /// The links through the doors `doors` names by placement id, either way.
    pub(super) fn door_links(&self, doors: &BTreeSet<String>) -> Vec<String> {
        self.doors
            .iter()
            .filter(|door| doors.contains(&door.equipment_id))
            .flat_map(|door| door.links.iter().map(|(link, _)| link.clone()))
            .collect()
    }
}

/// The route indices of each door pass's two nodes, the node in front and the
/// node past the door: each pass, in route order, is the first place past the
/// pass before it where `route` runs straight from its node in front to its
/// node past (see [`WorldContext::door_passes`]). A door node met elsewhere on
/// the route is no pass: a route may come back over it first, as one that
/// starts on the link beside it does. See ADR-102.
pub(super) fn door_spans(route: &[String], doors: &[DoorPass]) -> Vec<(usize, usize)> {
    let mut from = 0;
    doors
        .iter()
        .filter_map(|door| {
            let before = from
                + route
                    .get(from..)?
                    .windows(2)
                    .position(|pair| pair[0] == door.before && pair[1] == door.after)?;
            from = before + 1;
            Some((before, before + 1))
        })
        .collect()
}

/// `end` pulled back to the node in front of a door when it falls between that
/// node and the node past the door: a robot stood inside a door pass would hold
/// the door open with no way through.
pub(super) fn keep_out_of_doors(end: usize, doors: &[(usize, usize)]) -> usize {
    doors
        .iter()
        .find(|(before, after)| end > *before && end < *after)
        .map_or(end, |(before, _)| *before)
}

impl DoorSpan {
    /// The door's traffic zone: the rectangle along the way from one side's
    /// node to the other's, widened by the margin all round. `None` where a
    /// side's node is not in `graph` or the two stand on one point.
    pub(super) fn zone(&self, graph: &RouteGraph) -> Option<Zone> {
        let [a, b] = [&self.sides[0].node, &self.sides[1].node].map(|id| graph.get_node(id));
        let (a, b) = (a?, b?);
        let radius = |n: &RouteNode| {
            n.arrival_radius
                .unwrap_or_else(|| graph.node_arrival_radius())
        };
        let margin = DOOR_ZONE_MARGIN_M.max(2.0 * radius(a).max(radius(b)));
        let (dx, dy) = (b.position.x - a.position.x, b.position.y - a.position.y);
        let length = dx.hypot(dy);
        if length <= f64::EPSILON {
            return None;
        }
        let (ux, uy) = (dx / length * margin, dy / length * margin);
        let (nx, ny) = (-uy, ux);
        let (ax, ay) = (a.position.x - ux, a.position.y - uy);
        let (bx, by) = (b.position.x + ux, b.position.y + uy);
        Some(Zone {
            enabled: true,
            id: format!("door:{}", self.equipment_id),
            label: None,
            polygon: probe_world::Polygon::new(vec![
                [ax + nx, ay + ny],
                [bx + nx, by + ny],
                [bx - nx, by - ny],
                [ax - nx, ay - ny],
            ]),
            tags: Vec::new(),
            rules_ref: None,
            work_instruction_ref: None,
            wait_models: Vec::new(),
        })
    }
}

impl DoorSpan {
    /// The doors of `design`: placements with exactly two ports on different
    /// nodes that run a door's protocol, joined by a link. A door drawn any
    /// other way is left out here and refused by the promotion gate.
    pub(super) fn of(design: &WorldDesign, usable_ports: &HashSet<&str>) -> Vec<Self> {
        let mut by_equipment: BTreeMap<&str, Vec<&Port>> = BTreeMap::new();
        for port in &design.ports {
            let Some(equipment) = port.equip_id.as_deref() else {
                continue;
            };
            let passes = port
                .direct_comm
                .as_ref()
                .filter(|dc| dc.executor == ProtocolExecutor::Robot)
                .and_then(|dc| design.protocols.get(&dc.protocol_id))
                .is_some_and(|p| p.body.passes_door());
            if passes {
                by_equipment.entry(equipment).or_default().push(port);
            }
        }
        by_equipment
            .into_iter()
            .filter_map(|(equipment_id, ports)| {
                let [a, b] = ports.as_slice() else {
                    return None;
                };
                if a.node_id == b.node_id {
                    return None;
                }
                let side = |port: &Port| DoorSide {
                    port: port.id.clone(),
                    node: port.node_id.clone(),
                    pio: port
                        .direct_comm
                        .as_ref()
                        .and_then(|dc| design.protocols.get(&dc.protocol_id))
                        .and_then(|p| capability::pio_for_medium(&p.medium)),
                };
                let sides = [side(a), side(b)];
                let mut links: Vec<(String, usize)> = design
                    .graph
                    .links()
                    .iter()
                    .filter_map(|l| {
                        let from = sides.iter().position(|s| s.node == l.from)?;
                        (sides[1 - from].node == l.to).then(|| (l.id.clone(), from))
                    })
                    .collect();
                if links.is_empty() {
                    return None;
                }
                links.sort();
                links.dedup();
                Some(Self {
                    equipment_id: equipment_id.to_owned(),
                    usable: sides.iter().all(|s| usable_ports.contains(s.port.as_str())),
                    sides,
                    links,
                })
            })
            .collect()
    }
}

impl KeepOut {
    /// The indices in `zones` of those a link lies in, by the node the link starts
    /// from.
    pub(super) fn by_start(zones: &[Self]) -> HashMap<String, Vec<usize>> {
        let mut by_start: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, zone) in zones.iter().enumerate() {
            for from in zone.ways.keys() {
                by_start.entry(from.clone()).or_default().push(i);
            }
        }
        by_start
    }

    /// The zones of `zones` routes keep out of, as they cover `graph`.
    pub(super) fn of(graph: &RouteGraph, zones: &[Zone]) -> Vec<Self> {
        zones
            .iter()
            .filter_map(|zone| {
                let safety = zone.tags.contains(&ZoneTaxonomy::Safety);
                if !safety && !zone.tags.contains(&ZoneTaxonomy::Restricted) {
                    return None;
                }
                let nodes: HashSet<String> = graph
                    .nodes()
                    .filter(|n| zone.polygon.contains_point(n.position.x, n.position.y))
                    .map(|n| n.id.clone())
                    .collect();
                let mut links = Vec::new();
                let mut entering = Vec::new();
                let mut ways: HashMap<String, HashMap<String, bool>> = HashMap::new();
                for l in graph.links() {
                    // Along the link's shape: a curve bows off its chord (ADR-096 D6).
                    let Some(shape) = graph.shape(&l.from, &l.to) else {
                        continue;
                    };
                    if zone.polygon.entry_along_path(&shape.points).is_some() {
                        links.push(l.id.clone());
                        let enters = !nodes.contains(&l.from);
                        if enters {
                            entering.push(l.id.clone());
                        }
                        ways.entry(l.from.clone())
                            .or_default()
                            .insert(l.to.clone(), enters);
                    }
                }
                Some(Self {
                    safety,
                    area: zone.polygon.clone(),
                    nodes,
                    links,
                    entering,
                    ways,
                    zone: zone.id.clone(),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
