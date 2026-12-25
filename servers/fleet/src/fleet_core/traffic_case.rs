//! Which traffic case a wait is the shape of, and where the robot waits, for
//! the stall alarm and the note of a route changed on the way. Counted by
//! place, they show where a layout needs changing, and by case, where a
//! traffic rule does.

use super::{BTreeMap, BTreeSet, FleetCore, Uuid, WaitKind};

impl FleetCore {
    /// The case (`TC-NN`) `robot`'s wait is the shape of, where what the fleet
    /// holds now decides one; `None` where two cases look alike, or none fits.
    pub(super) fn traffic_case(&self, robot: Uuid) -> Option<&'static str> {
        if let Some(ring) = self.traffic_rings.get(&robot) {
            return self.ring_case(ring);
        }
        if self.held_by_unmovable(robot) {
            // An idle robot in the way with nowhere to be moved to.
            return Some("TC-10");
        }
        // Stopped on its field, with nowhere to move the idle robot in it.
        let waits = self.node_waits.contains_key(&robot) || self.traffic_waits.contains_key(&robot);
        (!waits && self.field_held_unmovable.contains_key(&robot)).then_some("TC-30")
    }

    /// [`Self::traffic_case`] for the robots of one ring of waits.
    fn ring_case(&self, ring: &[Uuid]) -> Option<&'static str> {
        // One the drive shadow stopped on a link for a robot that stands off
        // it and waits for a node the stopped one holds.
        let beside_a_link = ring.iter().any(|stopped| {
            self.shadow_paused
                .get(stopped)
                .into_iter()
                .flatten()
                .any(|near| {
                    ring.contains(near)
                        && !self.shadow_paused.contains_key(near)
                        && self.node_waits.get(near).is_some_and(|wait| {
                            wait.kind == WaitKind::Node && wait.holders.contains(stopped)
                        })
                })
        });
        if beside_a_link {
            return Some("TC-33");
        }
        if self.closed_by_a_field(ring) {
            return None;
        }
        let (mut on_zones, mut on_nodes, mut all_on_the_node) = (false, false, true);
        for robot in ring {
            match (self.node_waits.get(robot), self.traffic_waits.get(robot)) {
                (Some(wait), None) if !matches!(wait.kind, WaitKind::Shadow(_)) => {
                    on_nodes = true;
                    all_on_the_node &= wait.kind == WaitKind::Node;
                }
                // A zone only granted to another, not yet entered, is the shape
                // of more than one case.
                (None, Some(waits)) if waits.iter().all(|w| !w.standing.is_empty()) => {
                    on_zones = true;
                }
                _ => return None,
            }
        }
        match (on_zones, on_nodes) {
            (true, true) => Some("TC-31"),
            (false, true) => {
                if ring.len() == 2 && ring.iter().all(|r| self.no_way_round.contains(r)) {
                    Some("TC-12")
                } else if ring.iter().all(|r| self.wait_moves.contains_key(r)) {
                    Some("TC-25")
                } else {
                    (ring.len() > 2 && all_on_the_node).then_some("TC-14")
                }
            }
            _ => None,
        }
    }

    /// Whether a robot stopped on its protective field closes `ring` (see
    /// [`Self::find_wait_rings`]).
    fn closed_by_a_field(&self, ring: &[Uuid]) -> bool {
        ring.iter()
            .any(|robot| self.field_waits.contains_key(robot))
    }

    /// Adds to `params` what `robot`'s stall alarm says of its wait: where,
    /// for the whole ring of one in a ring, and the case.
    pub(super) fn with_stall_values(
        &self,
        robot: Uuid,
        mut params: BTreeMap<String, String>,
    ) -> BTreeMap<String, String> {
        match self.traffic_rings.get(&robot) {
            Some(ring) => self.add_ring_place(ring, &mut params),
            None => self.add_wait_place(robot, &mut params),
        }
        self.add_case(robot, &mut params);
        params
    }

    /// Adds where `robot` itself waits and the case to `params`.
    pub(super) fn add_wait_values(&self, robot: Uuid, params: &mut BTreeMap<String, String>) {
        self.add_wait_place(robot, params);
        self.add_case(robot, params);
    }

    /// Adds where `robot` waits to `params`: `nodes`, `link` or `zones`; for
    /// one stopped on its field, the link it drives.
    fn add_wait_place(&self, robot: Uuid, params: &mut BTreeMap<String, String>) {
        self.add_places(&[robot], params);
        if let Some(Some((from, to))) = self.field_held_unmovable.get(&robot)
            && !params.contains_key("nodes")
            && !params.contains_key("zones")
        {
            params.insert("link".to_owned(), format!("{from} → {to}"));
        }
    }

    /// Adds where the robots of `ring` wait to `params`, and `protective_stop`
    /// for a ring a robot stopped on its field closes.
    pub(super) fn add_ring_place(&self, ring: &[Uuid], params: &mut BTreeMap<String, String>) {
        self.add_places(ring, params);
        if self.closed_by_a_field(ring) {
            params.insert("protective_stop".to_owned(), "true".to_owned());
        }
    }

    /// The nodes, links and zones `robots` wait for, each list in order and
    /// without repeats, under the names the stall alarm words them by.
    fn add_places(&self, robots: &[Uuid], params: &mut BTreeMap<String, String>) {
        let (mut nodes, mut links, mut zones) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
        for robot in robots {
            if let Some(wait) = self.node_waits.get(robot) {
                nodes.insert(wait.node.clone());
                if let WaitKind::Shadow((from, to)) = &wait.kind {
                    links.insert(format!("{from} → {to}"));
                }
            }
            for wait in self.traffic_waits.get(robot).into_iter().flatten() {
                zones.insert(wait.zone.clone());
            }
        }
        for (name, places) in [("nodes", nodes), ("link", links), ("zones", zones)] {
            if !places.is_empty() {
                let places: Vec<String> = places.into_iter().collect();
                params.insert(name.to_owned(), places.join(", "));
            }
        }
    }

    /// Adds `case` to `params` where [`Self::traffic_case`] decides one.
    pub(super) fn add_case(&self, robot: Uuid, params: &mut BTreeMap<String, String>) {
        if let Some(case) = self.traffic_case(robot) {
            params.insert("case".to_owned(), case.to_owned());
        }
    }
}
