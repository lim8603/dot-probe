//! Fleet restart recovery: what a restart brings back. See ADR-051 and ADR-077 ⑧.
//!
//! The fleet's order ledger (the `ledger` schema, [`crate::ledger`]) is the only
//! durable copy of its orders. After a restart the unfinished rows are read back
//! as [`StoredOrder`]s, shaped here into one [`FleetPersistSnapshot`], and handed
//! to [`FleetCore::restore`](crate::FleetCore::restore) — the single way work in
//! progress re-enters the core.
//!
//! Kept free of the database driver, so the decision core and its tests restore
//! without one.

use std::collections::{BTreeMap, HashMap};

use probe_host_interface::{HostOrder, HostWithdrawal};
use serde::Deserialize as _;
use uuid::Uuid;

use crate::ids::MissionId;
use crate::mission::Mission;
use crate::order::OrderSource;
use crate::order_manager::OrderRecord;

/// What a robot's channel implies for its bindings across a fleet restart
/// (ADR-052).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryPolicy {
    /// The robot re-reports the task it is executing, so its binding is rebuilt
    /// from that report and the ledger does not keep it.
    UpstreamResubmit,
    /// The robot's report cannot say which Probe task it runs (VDA5050 drops
    /// that detail), so the ledger keeps its binding.
    FleetPersist,
}

/// The recovery policy a robot's capabilities imply. See ADR-052.
///
/// A robot on a full-fidelity channel ([`capability::FULL_FIDELITY_STATE`]) holds
/// its complete execution truth, so the fleet recovers its in-flight work from its
/// report ([`RecoveryPolicy::UpstreamResubmit`]). A robot on a lossy channel
/// (VDA5050, see `VDA5050_CEILING` in the VDA5050 adapter) cannot be fully
/// recovered from its report ([`RecoveryPolicy::FleetPersist`]).
///
/// [`capability::FULL_FIDELITY_STATE`]: probe_fleet_interface::capability::FULL_FIDELITY_STATE
#[must_use]
pub fn recovery_policy_for(caps: &probe_fleet_interface::Capabilities) -> RecoveryPolicy {
    if caps.has(probe_fleet_interface::capability::FULL_FIDELITY_STATE) {
        RecoveryPolicy::UpstreamResubmit
    } else {
        RecoveryPolicy::FleetPersist
    }
}

/// The work in progress a restart brings back. Master data (roster, world,
/// templates, deadlines) is not here: Solution re-pushes it with
/// `InitFleet`/`SyncFleet` (ADR-039).
#[derive(Debug, Clone, Default)]
pub struct FleetPersistSnapshot {
    /// The unfinished orders by id, the first received first: those taken in and
    /// those not, which the two lists below hold apart.
    pub received_order: Vec<Uuid>,
    /// Orders the tick had taken in.
    pub orders: Vec<OrderRecord>,
    /// The missions those orders became, with their task DAGs.
    pub missions: Vec<Mission>,
    /// task → robot pins (which robot is on which task).
    pub task_robot: HashMap<Uuid, Uuid>,
    /// mission → robot pins.
    pub mission_robot: HashMap<MissionId, Uuid>,
    /// mission → the robot its order named, whatever that robot's channel.
    pub named: HashMap<MissionId, Uuid>,
    /// Missions held because their robot may carry the payload (TASK-169).
    pub holds: BTreeMap<MissionId, crate::payload_hold::Hold>,
    /// Held missions a person sent on to another place, under way again.
    pub redirects: BTreeMap<MissionId, crate::payload_hold::Redirect>,
    /// By mission taken away: which robots may still have some of it and why it was taken
    /// away, as the fleet core shaped it.
    pub withdrawn: Vec<(MissionId, serde_json::Value)>,
    /// Missions that were to stop and wait for where their payload is to go, the upstream's
    /// withdrawal of their order refused, and had yet to.
    pub to_wait: Vec<MissionId>,
    /// Missions whose drive was out to where their payload is not to go any more.
    pub to_turn: Vec<MissionId>,
    /// Missions that went on from a hold, given here, with an order not wanted any more.
    pub winding_up: BTreeMap<MissionId, crate::payload_hold::Hold>,
    /// By mission that was given out again: how often, who failed it and who is left out of
    /// it, as the fleet core shaped it.
    pub given_again: Vec<(MissionId, serde_json::Value)>,
    /// By order: why it began to end and where its payload was, as the fleet
    /// core shaped it, for an order whose first mission ended with others
    /// still going.
    pub endings: Vec<(Uuid, serde_json::Value)>,
    /// Orders accepted into the ledger that no tick took in yet, with where
    /// they came from. The next tick takes them in as if just submitted.
    pub received: Vec<(OrderSource, HostOrder)>,
    /// Withdrawals of unfinished orders that the fleet acknowledged and no tick
    /// carried out or refused (ADR-077 Amendment 2). Not read from the order rows:
    /// whoever reads the ledger fills it in.
    pub withdrawals: Vec<HostWithdrawal>,
    /// Tasks of orders that finished lately. A robot still on one is told to
    /// stop rather than taken for a stranger (ADR-051). Filled in like
    /// [`withdrawals`](Self::withdrawals).
    pub ended_tasks: Vec<Uuid>,
    /// Robots the robot payload ledger last left carrying a payload. Filled in
    /// like [`withdrawals`](Self::withdrawals). See ADR-035 Amendment 2.
    pub laden: Vec<Uuid>,
    /// Robots whose last robot payload row is a person saying nothing is
    /// aboard: known empty on evidence. A drop the equipment confirmed leaves no
    /// such row, so after a restart those robots are not known empty until
    /// their next one. Filled in like [`withdrawals`](Self::withdrawals). See
    /// ADR-099.
    pub confirmed_empty: Vec<Uuid>,
    /// What the last row of each slot of the robots that work by slots says. Not among them
    /// a slot of a robot whose payload changed since with no word of its slots, as under a
    /// fleet that knows of none: that slot is not known, whatever the last word on the whole
    /// robot. Filled in like [`withdrawals`](Self::withdrawals). See ADR-115.
    pub slots: Vec<SlotPayloadRow>,
    /// What the fleet had decided about its robots that no robot report brings
    /// back. Filled in like [`withdrawals`](Self::withdrawals).
    pub fleet_state: Vec<FleetStateRow>,
    /// The saved settings the restored work goes by. Filled in like
    /// [`withdrawals`](Self::withdrawals).
    pub settings: SettingsAtRestore,
}

/// The settings saved from the console that a restart applies with the work it
/// brings back, ahead of the first tick: the others are read only after a
/// restore, by when work was judged by what the host gave the run. `None` =
/// never saved.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SettingsAtRestore {
    /// How long restored work waits for its robot.
    pub restart_claim_secs: Option<u64>,
    /// How long a robot is heard before a place nothing speaks for is believed.
    pub new_place_wait_secs: Option<u64>,
    /// The live-order guard, which orders no tick took in yet still meet.
    pub intake: Option<crate::intake_config::StoredIntake>,
    /// How far a robot may stand from the route network.
    pub network: Option<crate::network_config::StoredNetwork>,
}

/// What the ledger last said of one slot of a robot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotPayloadRow {
    /// The robot.
    pub robot_id: Uuid,
    /// The slot, as the robot's model names it; `None` = aboard the robot, and nobody knows
    /// in which.
    pub slot: Option<String>,
    /// Whether a payload was left in it.
    pub aboard: bool,
    /// Whether a person said so, and not an ending order: of a slot that is empty, the
    /// evidence of it.
    pub said: bool,
    /// The payload's type, where it is known.
    pub payload_type: Option<String>,
    /// The payload's identifier, where it is known.
    pub payload_id: Option<String>,
}

/// The identifier of a payload that a row keeps as `raw`, as every door takes one now
/// ([`payload_identifier`](probe_fleet_interface::payload_identifier)): an earlier build kept
/// the blanks around it, and by them it would be another payload than the one a robot reads.
/// One no door would take stands as it was kept, so that what names a payload does not come
/// back naming none.
pub(crate) fn payload_id_kept(raw: String) -> Option<String> {
    match probe_fleet_interface::payload_identifier(&raw) {
        Ok(id) => id.map(str::to_owned),
        Err(_) => Some(raw),
    }
}

/// `deserialize_with` of a field that holds a payload's identifier; see [`payload_id_kept`].
pub(crate) fn read_payload_id<'de, D: serde::Deserializer<'de>>(
    from: D,
) -> Result<String, D::Error> {
    let raw = String::deserialize(from)?;
    Ok(payload_id_kept(raw.clone()).unwrap_or(raw))
}

/// [`read_payload_id`] of one that may hold none.
pub(crate) fn read_payload_id_if_any<'de, D: serde::Deserializer<'de>>(
    from: D,
) -> Result<Option<String>, D::Error> {
    Ok(Option::<String>::deserialize(from)?.and_then(payload_id_kept))
}

/// [`read_payload_id`] of what a robot read.
pub(crate) fn read_scan<'de, D: serde::Deserializer<'de>>(
    from: D,
) -> Result<probe_fleet_interface::ScanReport, D::Error> {
    let mut scan = probe_fleet_interface::ScanReport::deserialize(from)?;
    scan.id = scan.id.and_then(payload_id_kept);
    Ok(scan)
}

/// One thing the fleet decided about a robot that the robot cannot say back
/// after a restart, as `ledger.fleet_state` holds it: its own moves, the work
/// it holds for a robot it did not hear answer, the cancels whose answer it
/// awaits, the way it let the robot drive, a door left open, what it remembers
/// of the robot's last charges. A robot has at most one row of each kind. See
/// ADR-051.
#[derive(Debug, Clone, PartialEq)]
pub struct FleetStateRow {
    /// The robot it is about.
    pub robot_id: Uuid,
    /// What `body` holds; one of the fleet core's state kinds.
    pub kind: String,
    /// The state, as the fleet core shapes it for that kind.
    pub body: serde_json::Value,
}

/// One unfinished `ledger.orders` row as a restart reads it back.
#[derive(Debug, Clone)]
pub struct StoredOrder {
    /// Probe order id (the row's key).
    pub order_id: Uuid,
    /// Where the order came from.
    pub source: OrderSource,
    /// `record`: an [`OrderRecord`] once a tick took the order in, the submitted
    /// [`HostOrder`] (without its id) until then.
    pub record: serde_json::Value,
    /// `missions`: the order's missions.
    pub missions: serde_json::Value,
    /// `bindings`: `{"missions": {id: robot}, "tasks": {id: robot}, "named":
    /// {id: robot}}`, with holds and redirects, the missions taken away that wait for their
    /// robots (`withdrawn`), those that are to wait for a new destination (`to_wait`) or to
    /// turn to one (`to_turn`), those that went on with an order not wanted any more
    /// (`winding_up`), those given out again (`given_again`) and the order's `ending`.
    pub bindings: serde_json::Value,
}

impl From<crate::fleet_core::OrderLedgerRow> for StoredOrder {
    fn from(row: crate::fleet_core::OrderLedgerRow) -> Self {
        Self {
            order_id: row.order_id,
            source: row.source,
            record: row.record,
            missions: row.missions,
            bindings: row.bindings,
        }
    }
}

impl FleetPersistSnapshot {
    /// Shape unfinished ledger rows, the first received first, into one snapshot.
    ///
    /// A row is one the tick took in when its `record` reads as an
    /// [`OrderRecord`] (it has the `order` aggregate the tick writes); otherwise
    /// it must read as the submitted [`HostOrder`] and is queued for intake under
    /// its minted id. The state column is not used for this: a report can move the
    /// state before the first snapshot of the order is written. Rows that read
    /// as neither are returned by id, for the caller to announce.
    #[must_use]
    pub fn from_stored(rows: impl IntoIterator<Item = StoredOrder>) -> (Self, Vec<Uuid>) {
        let mut snapshot = Self::default();
        let mut unreadable = Vec::new();
        for row in rows {
            snapshot.received_order.push(row.order_id);
            if let Ok(record) = serde_json::from_value::<OrderRecord>(row.record.clone()) {
                let Ok(missions) = serde_json::from_value::<Vec<Mission>>(row.missions) else {
                    unreadable.push(row.order_id);
                    continue;
                };
                snapshot.orders.push(record);
                snapshot.missions.extend(missions);
                snapshot.absorb_bindings(row.order_id, &row.bindings);
            } else if let Ok(mut order) = serde_json::from_value::<HostOrder>(row.record) {
                order.payload_id = order.payload_id.and_then(payload_id_kept);
                snapshot
                    .received
                    .push((row.source, order.with_order_id(row.order_id)));
            } else {
                unreadable.push(row.order_id);
            }
        }
        (snapshot, unreadable)
    }

    fn absorb_bindings(&mut self, order_id: Uuid, bindings: &serde_json::Value) {
        if let Some(ending) = bindings.get("ending") {
            self.endings.push((order_id, ending.clone()));
        }
        let pairs = |key: &str| {
            bindings
                .get(key)
                .and_then(serde_json::Value::as_object)
                .into_iter()
                .flatten()
                .filter_map(|(id, robot)| {
                    Some((
                        Uuid::parse_str(id).ok()?,
                        Uuid::parse_str(robot.as_str()?).ok()?,
                    ))
                })
                .collect::<Vec<_>>()
        };
        for (mission, robot) in pairs("missions") {
            self.mission_robot
                .insert(MissionId::from_uuid(mission), robot);
        }
        self.task_robot.extend(pairs("tasks"));
        for (mission, robot) in pairs("named") {
            self.named.insert(MissionId::from_uuid(mission), robot);
        }
        for (kind, into) in [
            ("holds", &mut self.holds),
            ("winding_up", &mut self.winding_up),
        ] {
            let holds = bindings.get(kind).and_then(serde_json::Value::as_object);
            for (mission, hold) in holds.into_iter().flatten() {
                if let (Ok(mission), Ok(hold)) = (
                    Uuid::parse_str(mission),
                    serde_json::from_value::<crate::payload_hold::Hold>(hold.clone()),
                ) {
                    into.insert(MissionId::from_uuid(mission), hold);
                } else {
                    tracing::warn!("order ledger: held mission {mission} unreadable ({kind})");
                }
            }
        }
        for (kind, into) in [
            ("withdrawn", &mut self.withdrawn),
            ("given_again", &mut self.given_again),
        ] {
            let rows = bindings.get(kind).and_then(serde_json::Value::as_object);
            for (mission, row) in rows.into_iter().flatten() {
                if let Ok(mission) = Uuid::parse_str(mission) {
                    into.push((MissionId::from_uuid(mission), row.clone()));
                }
            }
        }
        for (kind, into) in [
            ("to_wait", &mut self.to_wait),
            ("to_turn", &mut self.to_turn),
        ] {
            let missions = bindings.get(kind).and_then(serde_json::Value::as_array);
            let missions = missions.into_iter().flatten().filter_map(|id| id.as_str());
            let missions = missions.filter_map(|id| Uuid::parse_str(id).ok());
            into.extend(missions.map(MissionId::from_uuid));
        }
        let redirects = bindings
            .get("redirects")
            .and_then(serde_json::Value::as_object)
            .into_iter()
            .flatten();
        for (mission, redirect) in redirects {
            if let (Ok(mission), Ok(redirect)) = (
                Uuid::parse_str(mission),
                serde_json::from_value::<crate::payload_hold::Redirect>(redirect.clone()),
            ) {
                self.redirects
                    .insert(MissionId::from_uuid(mission), redirect);
            } else {
                tracing::warn!("order ledger: redirected mission {mission} unreadable");
            }
        }
    }
}

#[cfg(test)]
mod recovery_policy_tests {
    use super::{RecoveryPolicy, recovery_policy_for};
    use probe_fleet_interface::Capabilities;
    use probe_fleet_interface::capability;

    #[test]
    fn full_fidelity_channel_recovers_from_the_robot() {
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION)
            .add(capability::FULL_FIDELITY_STATE);
        // Holds full truth → no store needed (ADR-052 §6.1).
        assert_eq!(recovery_policy_for(&caps), RecoveryPolicy::UpstreamResubmit);
    }

    #[test]
    fn lossy_channel_must_persist() {
        // A VDA5050 robot: navigation but no full-fidelity channel.
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION);
        assert_eq!(recovery_policy_for(&caps), RecoveryPolicy::FleetPersist);
    }
}

#[cfg(test)]
mod from_stored_tests {
    use super::{FleetPersistSnapshot, StoredOrder};
    use crate::order::OrderSource;
    use probe_host_interface::HostOrder;
    use uuid::Uuid;

    fn stored(record: serde_json::Value) -> StoredOrder {
        StoredOrder {
            order_id: Uuid::new_v4(),
            source: OrderSource::Console,
            record,
            missions: serde_json::json!([]),
            bindings: serde_json::json!({}),
        }
    }

    /// A row still holding the submitted order is queued for intake under the
    /// row's id and keeps its source.
    #[test]
    fn a_submitted_order_is_queued_under_its_minted_id() {
        let order = HostOrder::new("X-1", "A", "B", "tote");
        let row = stored(serde_json::to_value(&order).unwrap());
        let id = row.order_id;
        let (snapshot, unreadable) = FleetPersistSnapshot::from_stored([row]);
        assert!(unreadable.is_empty());
        assert!(snapshot.orders.is_empty());
        assert_eq!(snapshot.received.len(), 1);
        let (source, queued) = &snapshot.received[0];
        assert_eq!(*source, OrderSource::Console);
        assert_eq!(queued.order_id, Some(id));
        assert_eq!(queued.external_id, "X-1");
    }

    /// An order not taken in yet names its payload as every door takes it now, whatever an
    /// earlier build kept around it. What no door would take stays: the order names a payload.
    #[test]
    fn a_submitted_order_names_its_payload_without_the_blanks_around_it() {
        let long = "7".repeat(101);
        for (kept, named) in [
            (" C-1\r\n", Some("C-1")),
            ("C-1", Some("C-1")),
            ("  ", None),
            ("C\t1", Some("C\t1")),
            (&*long, Some(&*long)),
        ] {
            let mut order = HostOrder::new("X-1", "A", "B", "tote");
            order.payload_id = Some(kept.to_owned());
            let row = stored(serde_json::to_value(&order).unwrap());
            let (snapshot, _) = FleetPersistSnapshot::from_stored([row]);
            let queued = &snapshot.received[0].1;
            assert_eq!(queued.payload_id.as_deref(), named, "{kept:?}");
        }
    }

    /// So does what a person said of a payload.
    #[test]
    fn a_persons_word_of_a_payload_names_it_without_the_blanks_around_it() {
        let said = serde_json::json!({
            "task_id": Uuid::nil(), "attempt": 1, "payload_id": " C-1 ", "at_ms": 1,
        });
        let said: crate::mission::PayloadConfirmation = serde_json::from_value(said).unwrap();
        assert_eq!(said.payload_id, "C-1");
        let place = crate::payload_moves::MovePlace::Unknown(None);
        let settled = serde_json::json!({
            "payload_id": " C-1 ", "robot_id": Uuid::nil(), "place": place, "at_ms": 1,
        });
        let settled: crate::mission::PayloadSettlement = serde_json::from_value(settled).unwrap();
        assert_eq!(settled.payload_id, "C-1");
    }

    #[test]
    fn a_row_that_reads_as_neither_is_returned_by_id() {
        let row = stored(serde_json::json!({"nothing": "known"}));
        let id = row.order_id;
        let (snapshot, unreadable) = FleetPersistSnapshot::from_stored([row]);
        assert_eq!(unreadable, [id]);
        assert!(snapshot.received.is_empty() && snapshot.orders.is_empty());
    }
}
