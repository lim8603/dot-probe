//! Rings in the fleet's wait graph: robots that each wait, through the others,
//! for every other, so none moves until one of them is moved. See ADR-103.

use std::collections::{BTreeMap, HashMap, HashSet};

use uuid::Uuid;

/// The rings among `waits`, each waiting robot with the robots holding it:
/// every set of two or more robots in which each waits, through the others,
/// for every other (a strongly connected component of the wait graph). A
/// robot that waits for none, as an idle one, is in no ring. Each ring's
/// robots come in id order, and the rings in the order of their first robot.
pub(super) fn rings(waits: &BTreeMap<Uuid, Vec<Uuid>>) -> Vec<Vec<Uuid>> {
    let mut search = Search {
        waits,
        index: HashMap::new(),
        low: HashMap::new(),
        stack: Vec::new(),
        on_stack: HashSet::new(),
        next: 0,
        rings: Vec::new(),
    };
    for robot in waits.keys() {
        if !search.index.contains_key(robot) {
            search.visit(*robot);
        }
    }
    let mut rings = search.rings;
    for ring in &mut rings {
        ring.sort_unstable();
    }
    rings.sort_unstable();
    rings
}

/// Tarjan's search: each robot's visit order, the lowest visit order it
/// reaches back to, and the robots visited and not yet put in a component.
struct Search<'a> {
    waits: &'a BTreeMap<Uuid, Vec<Uuid>>,
    index: HashMap<Uuid, usize>,
    low: HashMap<Uuid, usize>,
    stack: Vec<Uuid>,
    on_stack: HashSet<Uuid>,
    next: usize,
    rings: Vec<Vec<Uuid>>,
}

impl Search<'_> {
    fn visit(&mut self, robot: Uuid) {
        self.index.insert(robot, self.next);
        self.low.insert(robot, self.next);
        self.next += 1;
        self.stack.push(robot);
        self.on_stack.insert(robot);
        let waits = self.waits;
        for holder in waits.get(&robot).into_iter().flatten() {
            let reached = if !self.index.contains_key(holder) {
                self.visit(*holder);
                self.low[holder]
            } else if self.on_stack.contains(holder) {
                self.index[holder]
            } else {
                continue;
            };
            let low = self.low[&robot].min(reached);
            self.low.insert(robot, low);
        }
        if self.low[&robot] != self.index[&robot] {
            return;
        }
        let mut ring = Vec::new();
        while let Some(member) = self.stack.pop() {
            self.on_stack.remove(&member);
            ring.push(member);
            if member == robot {
                break;
            }
        }
        if ring.len() > 1 {
            self.rings.push(ring);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn robots(n: usize) -> Vec<Uuid> {
        let mut ids: Vec<Uuid> = (0..n).map(|_| Uuid::new_v4()).collect();
        ids.sort_unstable();
        ids
    }

    fn graph(edges: Vec<(Uuid, Vec<Uuid>)>) -> BTreeMap<Uuid, Vec<Uuid>> {
        edges.into_iter().collect()
    }

    #[test]
    fn two_robots_waiting_for_each_other_are_a_ring() {
        let r = robots(2);
        let rings = rings(&graph(vec![(r[0], vec![r[1]]), (r[1], vec![r[0]])]));
        assert_eq!(rings, [vec![r[0], r[1]]]);
    }

    /// Each of three waits for the next: no two wait for each other, and all
    /// three are one ring.
    #[test]
    fn three_robots_round_a_ring_are_one_ring() {
        let r = robots(3);
        let rings = rings(&graph(vec![
            (r[0], vec![r[1]]),
            (r[1], vec![r[2]]),
            (r[2], vec![r[0]]),
        ]));
        assert_eq!(rings, [vec![r[0], r[1], r[2]]]);
    }

    /// A robot behind a ring waits on it but is not in it, nor is the idle
    /// robot a row of waits ends at.
    #[test]
    fn robots_waiting_on_a_ring_or_a_row_are_no_ring() {
        let r = robots(5);
        let rings = rings(&graph(vec![
            (r[0], vec![r[1]]),
            (r[1], vec![r[0]]),
            (r[2], vec![r[0]]),
            (r[3], vec![r[4]]),
        ]));
        assert_eq!(rings, [vec![r[0], r[1]]]);
    }

    /// Two rings joined by one robot waiting on both are still two rings, and
    /// a robot waiting on two of a ring's robots is in it once.
    #[test]
    fn rings_apart_stay_apart() {
        let r = robots(5);
        let rings = rings(&graph(vec![
            (r[0], vec![r[1]]),
            (r[1], vec![r[0]]),
            (r[2], vec![r[0], r[3]]),
            (r[3], vec![r[4]]),
            (r[4], vec![r[3], r[3]]),
        ]));
        assert_eq!(rings, [vec![r[0], r[1]], vec![r[3], r[4]]]);
    }
}
