//! A person at the robot: they turn its key out of automatic, may drive it
//! somewhere, and turn the key back.
//!
//! The standard gives such a robot two modes that answer the opposite about its
//! order (section 6.6.6). In 'INTERVENED' it keeps the order and goes on with it
//! once back in automatic; where it cannot, it goes over to 'MANUAL' by itself. In
//! 'MANUAL' it has cleared the order.

use probe_math::normalize_angle;

use super::{FACING_RAD, NOT_AVAILABLE, ON_NODE_M, Robot, set, status};
use crate::message::{ActionStatus, OperatingMode};
use crate::path;
use crate::roster::Place;

/// How fast a person drives the robot, m/s.
const WALKING_MPS: f64 = 1.0;

impl Robot {
    /// Whether the robot drives and acts by its order.
    #[must_use]
    pub fn runs_orders(&self) -> bool {
        self.mode.runs_orders() && self.leaving_for.is_none()
    }

    /// Whether the robot takes orders.
    pub(super) fn takes_orders(&self) -> bool {
        self.mode.takes_orders() && self.leaving_for.is_none()
    }

    pub(super) fn stands(&self) -> bool {
        self.v <= 0.0 && self.omega.abs() <= 0.0
    }

    /// Has a person take the robot over by turning its key to `mode`.
    pub fn take_over(&mut self, mode: OperatingMode) {
        self.key_to = None;
        if self.leaving_for.is_none() {
            self.turn_key(mode);
        } else if self.leaving_for != Some(mode) {
            self.key_to = Some(mode);
        }
    }

    /// Has the person who took the robot over drive it straight to `to` once it stands, in
    /// place of where they were driving it. Nothing with the robot on its own.
    pub fn drive_to(&mut self, to: Place) {
        if !self.runs_orders() {
            self.let_go();
            self.wanted_at = Some(to);
        }
    }

    /// Has people put a payload on the robot, which its state says from now on. Nothing on one
    /// that carries one already.
    pub fn put_on_load(&mut self) {
        if self.loads.is_empty() {
            self.loads.push(crate::message::Load {
                load_id: None,
                load_type: None,
                load_position: crate::catalogue::LOAD_POSITION.to_owned(),
            });
        }
    }

    /// Whether the person still drives the robot, or is about to.
    #[must_use]
    pub const fn is_being_driven(&self) -> bool {
        self.wanted_at.is_some() || self.hand_to.is_some()
    }

    /// Has the person turn the key back to the mode the robot started in, wherever they
    /// have it by now. An order the robot is clearing is cleared all the same, and the mode
    /// that clears it is reported first.
    pub fn give_back(&mut self) {
        self.let_go();
        self.take_over(self.config.operating_mode);
    }

    /// Ends the person's drive where the robot is.
    fn let_go(&mut self) {
        self.wanted_at = None;
        if self.hand_to.take().is_some() {
            self.v = 0.0;
            self.omega = 0.0;
        }
    }

    /// Goes on with what a person does at the robot, and has the one of the roster do what
    /// it is time for.
    pub(super) fn work_person(&mut self, dt: f64) {
        self.person_s += dt;
        if self.leaving_for.is_some() || self.hand_to.is_some() {
            return;
        }
        if let Some(mode) = self.key_to.take() {
            self.turn_key(mode);
            return;
        }
        if !self.runs_orders()
            && self.stands()
            && let Some(to) = self.wanted_at.take()
        {
            self.hand_to = Some(to);
            return;
        }
        let Some(person) = &self.config.person else {
            return;
        };
        let due = |after: f64| self.person_s + 1e-9 >= after;
        if self.runs_orders() {
            if due(person.takes_over_after_s) {
                let mode = person.mode;
                let turn = self.taken_over % person.drives_to.len().max(1);
                let to = person.drives_to.get(turn).copied();
                self.taken_over += 1;
                self.person_s = 0.0;
                self.take_over(mode);
                self.wanted_at = to;
            }
        } else if self.stands() && due(person.gives_back_after_s) {
            self.person_s = 0.0;
            self.give_back();
        }
    }

    /// Has the robot go over to `mode`. A mode that clears the order is reported
    /// only once the order is cleared; see section 6.6.7 of the standard.
    fn turn_key(&mut self, mode: OperatingMode) {
        if mode.takes_orders() {
            self.mode = mode;
            self.clear_error(NOT_AVAILABLE);
            if mode.runs_orders() {
                self.take_way_up_again();
            }
            return;
        }
        self.leaving_for = Some(mode);
        self.cleared |= !self.idle();
        // An action that cannot be canceled runs to its end first. One that is held
        // up is not executed any more.
        for state in &mut self.action_states {
            if matches!(
                state.action_status,
                ActionStatus::Waiting | ActionStatus::Paused
            ) {
                state.action_status = ActionStatus::Failed;
            }
        }
        self.drop_ended_jobs();
    }

    /// Clears the order for the mode the robot is on its way to, once nothing of the
    /// order runs any more and the robot has come to a stand. One a person drives by
    /// hand does not wait for that.
    pub(super) fn settle_mode(&mut self) {
        let Some(mode) = self.leaving_for else {
            return;
        };
        if !self.jobs.is_empty() || !(self.stands() || self.hand_to.is_some()) {
            return;
        }
        self.nodes.clear();
        self.edges.clear();
        self.plans.clear();
        for id in std::mem::take(&mut self.canceling) {
            set(&mut self.instant_action_states, &id, ActionStatus::Finished);
        }
        self.leaving_for = None;
        self.mode = mode;
    }

    /// Lets the person drive the robot on for `dt` s: straight to where they want it,
    /// then to the heading they want.
    pub(super) fn drive_by_hand(&mut self, to: Place, dt: f64) {
        let speed = self.config.maximum_angular_speed;
        let (dx, dy) = (to.x - self.x, to.y - self.y);
        let left = dx.hypot(dy);
        let heading = if left > 1e-9 {
            dy.atan2(dx)
        } else {
            to.theta.unwrap_or(self.theta)
        };
        let off = normalize_angle(heading - self.theta);
        self.omega = 0.0;
        self.charging = false;
        self.driven_by_hand = true;
        if off.abs() > FACING_RAD {
            self.v = 0.0;
            self.turn(off, speed, dt);
            return;
        }
        if left <= 1e-9 {
            self.v = 0.0;
            self.hand_to = None;
            return;
        }
        self.v = WALKING_MPS.min(self.config.maximum_speed);
        let step = (self.v * dt).min(left);
        self.theta = heading;
        self.x += dx / left * step;
        self.y += dy / left * step;
        self.since_last_node += step;
        self.charge = (self.charge - step * self.config.drain_per_metre).max(0.0);
        self.judge_way();
    }

    /// How far the robot is from where it reached its last node, m.
    fn off_last_node(&self) -> f64 {
        (self.x - self.reached_at[0]).hypot(self.y - self.reached_at[1])
    }

    /// Judges, as a person drives the robot, what that leaves of its order and its
    /// last node.
    fn judge_way(&mut self) {
        if self.off_last_node() > self.config.rejoins_within_m && self.idle() {
            // An update would start at a node the robot is no longer on.
            self.cleared = true;
        }
        if self.mode == OperatingMode::Intervened {
            if self.leaving_for.is_none() && !self.can_go_on() {
                self.turn_key(OperatingMode::Manual);
            }
        } else if self.off_last_node() > ON_NODE_M {
            self.last_node_id.clear();
        }
    }

    /// Whether the robot could go on with its order from where it stands. A node the
    /// person drives it past counts as traversed where nothing was to be done there.
    fn can_go_on(&mut self) -> bool {
        if self.idle() {
            return true;
        }
        // What is left of a node's actions is done on that node.
        if !self.jobs.is_empty() {
            return self.off_last_node() <= ON_NODE_M;
        }
        let here = [self.x, self.y];
        loop {
            let (Some(plan), Some(node)) = (self.plans.front(), self.nodes.front()) else {
                return self.off_last_node() <= self.config.rejoins_within_m;
            };
            let (past, off) = if let Some(at) = path::nearest(here, &plan.legs) {
                (at.is_end, at.off)
            } else {
                let there = node.node_position.as_ref().map_or(here, |p| [p.x, p.y]);
                (true, (there[0] - here[0]).hypot(there[1] - here[1]))
            };
            let nothing_to_do = node
                .actions
                .iter()
                .all(|a| status(&self.action_states, &a.action_id).is_none_or(ActionStatus::ended));
            let near = off <= self.config.rejoins_within_m;
            if !(near && past && nothing_to_do && self.plans.len() > 1) {
                return near;
            }
            self.traverse();
            self.since_last_node = off;
        }
    }

    /// Plans the rest of the edge the robot was driven along by hand from where it
    /// stands now.
    fn take_way_up_again(&mut self) {
        if !std::mem::take(&mut self.driven_by_hand) {
            return;
        }
        let here = [self.x, self.y];
        if let (Some(plan), Some(node)) = (self.plans.front_mut(), self.nodes.front()) {
            let end = node.node_position.as_ref().map_or(here, |p| [p.x, p.y]);
            let legs = plan.legs.make_contiguous();
            plan.legs = path::taken_up(here, legs, end, ON_NODE_M).into();
            plan.s = 0.0;
        }
    }
}
