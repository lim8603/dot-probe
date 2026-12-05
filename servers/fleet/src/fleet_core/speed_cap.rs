//! The fleet's flow cap: a robot held short of another's way is slowed so it
//! comes to the end of what it was let drive about when the other has cleared
//! the way, rather than drive there at full speed, stand, and set off again.
//! Following, crossing at a node, entering a lane and passing too close on
//! another link are one rule; only what the holder clears differs.
//!
//! A cap only ever slows a robot: the robot drives by the least of it and its
//! own limits, and its release still ends where it stands. A cap that is wrong
//! or lost leaves the robot no faster than it drives with none. See ADR-103.

use probe_fleet_interface::{SPEED_CAP_CONTRACT, SpeedCapHeld};

use super::congestion::STANDING_MPS;
use super::{
    FleetCore, HOLD_RESEND_EVERY_MS, HashMap, Interrupt, InterruptIntent, NodeWait,
    RELEASE_LATENCY_MS, RobotInput, UNLIMITED_LINK_SPEED_MPS, Uuid, WaitKind, WorldContext,
    drives_by_release,
};
use crate::drive_shadow::standing_on;
use crate::site_policy::SpeedCapMode;

/// The least cap the fleet sends, m/s: a robot that would have to go slower to
/// reach the end of its release as the way clears creeps there at this and
/// stands, waiting as it does with no cap, so its stall alarm still comes.
const CAP_FLOOR_MPS: f64 = 0.2;

/// The share of a robot's top speed at or above which it is not capped:
/// slowed that little, it would stand at the end of its release no later.
const NO_CAP_SHARE: f64 = 0.9;

/// How long (sim ms) a robot must need no cap before its cap is lifted. One
/// following another is held short again as soon as its release grows: lifted
/// at once, it would be capped and lifted tick after tick.
pub(super) const CAP_LIFT_AFTER_MS: u64 = 2_000;

/// How often (sim ms) a robot's cap may go up, at most. A lower cap goes out at
/// once: it is what keeps the robot from standing.
const CAP_RAISE_EVERY_MS: u64 = 1_000;

/// The least change to a cap worth sending, mm/s, or a tenth of the cap held
/// where that is more.
const CAP_STEP_MMPS: u32 = 100;

/// Whether `input`'s robot takes a speed cap: it drives by releases and speaks
/// [`SPEED_CAP_CONTRACT`]. Any other robot is sent none: an older one refuses
/// the kind, and one that has not announced itself is taken not to.
pub(super) fn takes_speed_cap(input: &RobotInput) -> bool {
    drives_by_release(input)
        && input
            .handover
            .announce
            .as_ref()
            .is_some_and(|announce| announce.contract_version >= SPEED_CAP_CONTRACT)
}

/// The cap the fleet holds a robot to for one try of its task, numbered apart
/// from the task's releases.
#[derive(Debug, Clone)]
pub(super) struct FlowCap {
    task: Uuid,
    attempt: u32,
    /// The number of the latest cap, 0 before the first.
    revision: u32,
    /// What the latest cap says, mm/s; `None` = no cap.
    speed_mmps: Option<u32>,
    /// When (sim ms) the latest cap went out; `None` for one taken up off what
    /// the robot says it holds.
    sent_ms: Option<u64>,
    /// Since when (sim ms) the robot has needed no cap while it holds one.
    unneeded_since: Option<u64>,
    /// Since when (sim ms) the robot has said it holds an older cap than the
    /// latest.
    behind_since: Option<u64>,
}

impl FlowCap {
    const fn new(task: Uuid, attempt: u32) -> Self {
        Self {
            task,
            attempt,
            revision: 0,
            speed_mmps: None,
            sent_ms: None,
            unneeded_since: None,
            behind_since: None,
        }
    }

    /// Takes up a cap the robot says it holds with a number past the latest,
    /// as after a fleet restart: numbering goes on from it, and the fleet holds
    /// the robot to what it holds until it sends another.
    fn take_up(&mut self, held: Option<SpeedCapHeld>) {
        if let Some(held) = held.filter(|held| held.revision > self.revision) {
            self.revision = held.revision;
            self.speed_mmps = held.speed_mmps;
            self.sent_ms = None;
        }
    }

    /// The cap to send at `now` for a robot that needs `wanted` (mm/s, `None`
    /// = no cap), if one is to go: as [`FlowCap::speed_mmps`] holds it, so
    /// `Some(None)` lifts the cap. A lower cap goes at once, a higher one no
    /// sooner than [`CAP_RAISE_EVERY_MS`] after the last, none for a change
    /// under [`CAP_STEP_MMPS`], and a lift only once the robot has needed no
    /// cap for [`CAP_LIFT_AFTER_MS`].
    #[allow(
        clippy::option_option,
        reason = "a cap to send, which is itself a speed or none"
    )]
    fn decide(&mut self, wanted: Option<u32>, now: u64) -> Option<Option<u32>> {
        match (wanted, self.speed_mmps) {
            (Some(want), None) => {
                self.unneeded_since = None;
                Some(Some(want))
            }
            (Some(want), Some(held)) => {
                self.unneeded_since = None;
                let raise_due = self
                    .sent_ms
                    .is_none_or(|sent| now.saturating_sub(sent) >= CAP_RAISE_EVERY_MS);
                let worth = want.abs_diff(held) >= CAP_STEP_MMPS.max(held / 10);
                (worth && (want < held || raise_due)).then_some(Some(want))
            }
            (None, None) => {
                self.unneeded_since = None;
                None
            }
            (None, Some(_)) => {
                let since = *self.unneeded_since.get_or_insert(now);
                (now.saturating_sub(since) >= CAP_LIFT_AFTER_MS).then_some(None)
            }
        }
    }

    /// Makes `speed_mmps` the latest cap, sent at `now`, under the next number.
    fn send(&mut self, speed_mmps: Option<u32>, now: u64) {
        self.revision += 1;
        self.speed_mmps = speed_mmps;
        self.sent_ms = Some(now);
        self.unneeded_since = None;
        self.behind_since = None;
    }

    /// Whether a robot on the task that says it holds `held` holds less than
    /// the latest: an older cap, or none while the latest caps it.
    fn behind(&self, held: Option<SpeedCapHeld>) -> bool {
        self.revision > 0
            && held.map_or(self.speed_mmps.is_some(), |held| {
                held.revision < self.revision
            })
    }

    /// Whether the latest cap holds the robot to a speed.
    #[cfg(test)]
    pub(super) const fn holds_a_cap(&self) -> bool {
        self.speed_mmps.is_some()
    }

    /// The latest cap, for `robot`.
    const fn intent(&self, robot: Uuid) -> InterruptIntent {
        InterruptIntent {
            robot_id: robot,
            interrupt: Interrupt::SpeedCap {
                task_id: self.task,
                attempt: self.attempt,
                revision: self.revision,
                speed_cap_mmps: self.speed_mmps,
            },
        }
    }
}

/// `mps` as whole mm/s.
fn mmps(mps: f64) -> u32 {
    // A cap is a positive speed of a few m/s at most.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let whole = (mps.max(0.0) * 1_000.0).round() as u32;
    whole
}

impl FleetCore {
    /// Works out the cap each robot that takes one is held to this tick, and
    /// sends what changed: one held short of another's way (this tick's
    /// [`Self::node_waits`]) is slowed so it reaches the end of its release as
    /// the robots holding it clear the way, and the cap of one that no longer
    /// needs it is lifted. A robot is not capped while a holder is silent,
    /// stands or does not drive through what it holds, while it waits for a
    /// zone, while the drive shadow holds it paused (two robots facing each
    /// other stand so, as before), or where the cap would hardly slow it.
    ///
    /// A cap rides MQTT and the fleet does not wait for an answer: a robot on
    /// the task that says it holds an older cap than the latest for
    /// [`HOLD_RESEND_EVERY_MS`] is sent the latest again, at that pace. A
    /// silent robot is sent nothing. With the site's speed cap off, no robot
    /// is capped, and a cap a robot still holds, as from before a restart, is
    /// lifted. See ADR-103.
    pub(super) fn cap_speeds(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        let releases = &self.releases;
        self.speed_caps.retain(|robot, cap| {
            releases
                .get(robot)
                .is_some_and(|release| release.task == cap.task && release.attempt == cap.attempt)
        });
        let on = self.site.speed_cap == SpeedCapMode::On;
        let now = self.clock.sim_time_ms();
        let judged = on && !self.node_waits.is_empty();
        let heard: HashMap<Uuid, &RobotInput> = if judged {
            inputs.iter().map(|input| (input.robot_id, input)).collect()
        } else {
            HashMap::new()
        };
        // How far a body of no known outline reaches behind its centre: as far
        // as the longest that is known.
        let unknown_back = if judged {
            inputs
                .iter()
                .filter_map(|input| input.footprint.map(|f| 0.5 * f.length_m))
                .fold(0.0, f64::max)
        } else {
            0.0
        };
        let mut out = Vec::new();
        for input in inputs {
            let robot = input.robot_id;
            if input.silent || !takes_speed_cap(input) {
                continue;
            }
            let Some((task, attempt)) = self
                .releases
                .get(&robot)
                .map(|release| (release.task, release.attempt))
            else {
                continue;
            };
            let on_task = input.reported_executing == Some(task);
            let held = input.speed_cap.filter(|_| on_task);
            if !on && held.is_none() && !self.speed_caps.contains_key(&robot) {
                continue;
            }
            let wanted = if on {
                self.wanted_cap(input, &heard, unknown_back)
            } else {
                None
            };
            let cap = self
                .speed_caps
                .entry(robot)
                .or_insert_with(|| FlowCap::new(task, attempt));
            cap.take_up(held);
            if let Some(speed) = cap.decide(wanted, now) {
                cap.send(speed, now);
                tracing::debug!(%robot, revision = cap.revision, speed_mmps = ?speed, "speed cap sent");
                out.push(cap.intent(robot));
                continue;
            }
            if !on_task || !cap.behind(held) {
                cap.behind_since = None;
                continue;
            }
            match cap.behind_since {
                None => cap.behind_since = Some(now),
                Some(since) if now.saturating_sub(since) >= HOLD_RESEND_EVERY_MS => {
                    cap.behind_since = Some(now);
                    tracing::warn!(%robot, revision = cap.revision, "a robot holds an older speed cap than sent: sent again");
                    out.push(cap.intent(robot));
                }
                Some(_) => {}
            }
        }
        out
    }

    /// The cap `input`'s robot needs this tick, mm/s, or `None` for none: the
    /// speed that brings it to the end of its release, along what it was let
    /// drive and has not, as the last of the robots holding it has cleared the
    /// way and a release has had time to reach it; no lower than
    /// [`CAP_FLOOR_MPS`]. `heard` holds this tick's robots by id.
    fn wanted_cap(
        &self,
        input: &RobotInput,
        heard: &HashMap<Uuid, &RobotInput>,
        unknown_back: f64,
    ) -> Option<u32> {
        let robot = input.robot_id;
        if self.shadow_paused.contains_key(&robot) || self.traffic_waits.contains_key(&robot) {
            return None;
        }
        let wait = self.node_waits.get(&robot)?;
        let world = self.world.as_ref()?;
        let mine = self.robot_places.get(&robot)?;
        if wait.holders.is_empty() {
            return None;
        }
        let mut cleared_s: f64 = 0.0;
        for holder in &wait.holders {
            let holder = heard.get(holder)?;
            cleared_s =
                cleared_s.max(self.clears_in(world, wait, mine.outline, holder, unknown_back)?);
        }
        #[allow(
            clippy::cast_precision_loss,
            reason = "a latency of a few hundred ms is exact in f64"
        )]
        let late_s = RELEASE_LATENCY_MS as f64 / 1_000.0;
        let base: f64 = mine
            .let_on
            .iter()
            .map(|place| place.to_m - place.from_m)
            .sum();
        let need = base / (cleared_s + late_s);
        let top = top_now(world, input, mine);
        if need >= NO_CAP_SHARE * top {
            return None;
        }
        let cap = need.max(CAP_FLOOR_MPS);
        (cap < top).then(|| mmps(cap))
    }

    /// How long (s) `holder` takes to clear what holds the robot waiting by
    /// `wait` (of outline `mine`), at the speed it drives now. A node or a
    /// lane end it holds as the node it drives on from, or on its way to, so
    /// it lets it go as it reaches the route node past it. A stretch of its way
    /// that comes too close to the link waited for it clears once its body is
    /// past the stretch's far end. `None` where it may not clear it: silent,
    /// standing, or not driving through it.
    fn clears_in(
        &self,
        world: &WorldContext,
        wait: &NodeWait,
        mine: Option<usize>,
        holder: &RobotInput,
        unknown_back: f64,
    ) -> Option<f64> {
        let speed = holder.drive.speed;
        if holder.silent || speed < STANDING_MPS {
            return None;
        }
        let way = match &wait.kind {
            WaitKind::Node | WaitKind::Lane => self.way_to_let_go(world, holder, &wait.node)?,
            WaitKind::Shadow(link) => {
                let back = holder.footprint.map_or(unknown_back, |f| 0.5 * f.length_m);
                self.way_past_stretch(world, link, mine, holder.robot_id)? + back
            }
        };
        Some(way.max(0.0) / speed)
    }

    /// How far (m) `holder`'s centre is, along its route, from the route node
    /// past `node`: where it reaches that node, it no longer holds `node`. A
    /// robot holds the route node it drives on from until it reaches the next.
    /// `None` where `node` is not among those it drives from up to the end of
    /// what it was let drive, so it is not known to let it go, or the fleet
    /// cannot tell where on its route the robot is.
    fn way_to_let_go(&self, world: &WorldContext, holder: &RobotInput, node: &str) -> Option<f64> {
        let route = self.routes.get(&holder.robot_id)?;
        let head = self.route_heads.get(&holder.robot_id)?;
        let next = holder
            .route_next
            .filter(|_| holder.reported_executing == Some(head.task))?;
        let (from, to) = (route.get(next.checked_sub(1)?)?, route.get(next)?);
        let (x, y) = holder.position;
        let at = standing_on(&world.graph, &(from.clone(), to.clone()), x, y)?.from_m;
        let last = self
            .releases
            .get(&holder.robot_id)
            .map_or(route.len() - 1, |release| release.until.max(next))
            .min(route.len() - 1);
        let mut way = world.graph.shape(from, to)?.length - at;
        for k in next - 1..last {
            if route[k] == node {
                return Some(way);
            }
            if k + 1 < last {
                way += world.graph.shape(&route[k + 1], &route[k + 2])?.length;
            }
        }
        None
    }

    /// How far (m) `holder`'s centre is from the far end of the farthest
    /// stretch of its way, where it stands and on what it was let drive, along
    /// which a robot of outline `mine` on `link` would pass too close to it.
    /// `None` where none of its way comes so close.
    fn way_past_stretch(
        &self,
        world: &WorldContext,
        link: &crate::drive_shadow::LinkKey,
        mine: Option<usize>,
        holder: Uuid,
    ) -> Option<f64> {
        let spans = world.shadow.spans();
        let partners = spans.get(link)?;
        let theirs = self.robot_places.get(&holder)?;
        let overlap = |a: (f64, f64), from: f64, to: f64| from <= a.1 && to >= a.0;
        let mut far: Option<f64> = None;
        for way in [&theirs.body, &theirs.let_on] {
            let mut ahead = 0.0;
            for place in way {
                for partner in partners.iter().filter(|p| {
                    p.link == place.link
                        && mine.is_none_or(|m| m == p.outlines.0)
                        && theirs.outline.is_none_or(|t| t == p.outlines.1)
                        && overlap(p.there_m, place.from_m, place.to_m)
                }) {
                    let past = ahead + partner.there_m.1 - place.from_m;
                    far = Some(far.map_or(past, |f: f64| f.max(past)));
                }
                ahead += place.to_m - place.from_m;
            }
        }
        far
    }
}

/// The top speed (m/s) `input`'s robot drives by on the link it is on, left
/// uncapped: the link's, or the robot's own where lower. A top the robot says
/// is held down for a while, as by the fleet's own cap, says nothing of it.
fn top_now(
    world: &WorldContext,
    input: &RobotInput,
    mine: &crate::drive_shadow::RobotPlaces,
) -> f64 {
    let link_top = mine
        .let_on
        .first()
        .or_else(|| mine.body.first())
        .map_or(UNLIMITED_LINK_SPEED_MPS, |place| {
            world.link_speed(&place.link.0, &place.link.1)
        });
    input
        .drive
        .top
        .filter(|_| !input.drive.top_passing)
        .map_or(link_top, |top| top.min(link_top))
}

#[cfg(test)]
mod tests;
