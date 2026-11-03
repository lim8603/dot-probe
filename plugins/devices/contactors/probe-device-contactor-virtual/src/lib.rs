//! `VirtualContactorBank` — behavioural virtual [`ContactorPort`].
//!
//! Models the contactor bank of a powered robot and the PLC behind its main
//! contactor. It starts with the main contactor closed and the precharge relay and
//! the charge contactor open, no fault. A request to open the main contactor is the
//! robot asking the PLC for a cut: the contactor drops out over a few cycles
//! (`Opening`, then `Open`). Withdrawing the request stands in for a person pressing
//! the reset button: the PLC precharges (`PreCharging`, the precharge relay closed)
//! and closes the contactor again. The robot never closes it itself. The charge
//! contactor follows the robot's commands, and the PLC alone drives the precharge
//! relay. Every read refreshes the frame's timestamp, so the safety thread watches it
//! like a real controller. A bank given a charge mirror shows on it whether the
//! charge contactor is closed, for whatever simulates the circuit behind it. A bank
//! built with [`VirtualContactorBank::welded_main`], or while its [`ContactorCause`]
//! says so, keeps its main contactor closed through a cut, as a welded one reads, for
//! the robot to find. Its [`LinkCause`] makes it go silent or drop off. A bank built
//! [`VirtualContactorBank::with_aux_feedback`] reports each contactor's auxiliary
//! contact, and one built [`VirtualContactorBank::charge_aux_hangs`] has the charge
//! contactor's hang closed, for the check after a charge to find. See ADR-079 and
//! ADR-090.

use probe_device::contactor::{
    ContactorCapability, ContactorCommandError, ContactorId, ContactorPort,
    ContactorProtectionFlags, ContactorSnapshot, ContactorState, ContactorTelemetry,
    RequestableState, TransitionResult,
};
use probe_device::{
    Connectable, DeviceDriver, DeviceError, DeviceInfo, SensorHealth, SensorStatus,
};
use probe_device_link_virtual::LinkCause;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// What a simulation does to a [`VirtualContactorBank`] from outside its device
/// thread: welds its main contactor's contacts, so a cut leaves it closed. A clone
/// acts on the same bank.
#[derive(Debug, Clone, Default)]
pub struct ContactorCause(Arc<AtomicBool>);

impl ContactorCause {
    /// Welds the main contactor, or frees it.
    pub fn weld_main(&self, welded: bool) {
        self.0.store(welded, Ordering::Release);
    }

    fn welded(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// The bank's contactors in report order, and the state each starts in.
const BANK: [(ContactorId, ContactorState); 3] = [
    (ContactorId::Main, ContactorState::Closed),
    (ContactorId::Precharge, ContactorState::Open),
    (ContactorId::Charge, ContactorState::Open),
];
const MAIN: usize = 0;
const PRECHARGE: usize = 1;
const CHARGE: usize = 2;

/// A contactor on its way to `target`, which it reaches on the read after `remaining`
/// more.
#[derive(Debug, Clone, Copy)]
struct Move {
    target: ContactorState,
    remaining: u32,
}

/// Behavioural virtual contactor bank.
#[derive(Debug)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each flag is a separate state, fitting or fault of the simulated bank"
)]
pub struct VirtualContactorBank {
    id: String,
    ids: [ContactorId; 3],
    /// The state each contactor is in, by position in [`BANK`].
    states: [ContactorState; 3],
    /// The move each contactor is making, by position in [`BANK`].
    moves: [Option<Move>; 3],
    /// What the robot last asked for the main and the charge contactor.
    desired: [Option<RequestableState>; 3],
    transition_cycles: u32,
    /// Built with the bank and changed in place on every read, so a device cycle does
    /// not allocate; published from the first read on.
    telemetry: ContactorTelemetry,
    published: bool,
    epoch: std::time::Instant,
    connected: bool,
    /// Set on every read while the charge contactor is closed.
    charge_closed: Option<Arc<AtomicBool>>,
    /// The main contactor does not drop out on a cut.
    main_welded: bool,
    /// The bank reports each contactor's auxiliary contact.
    aux_feedback: bool,
    /// The charge contactor's auxiliary contact hangs closed.
    charge_aux_hangs: bool,
    cause: ContactorCause,
    link: LinkCause,
}

impl VirtualContactorBank {
    /// A bank reporting a powered robot, whose contactors take `transition_cycles`
    /// reads (at least one) to open, precharge, or close.
    #[must_use]
    pub fn new(id: impl Into<String>, transition_cycles: u32) -> Self {
        Self {
            id: id.into(),
            ids: BANK.map(|(id, _)| id),
            states: BANK.map(|(_, state)| state),
            moves: [None; 3],
            desired: [None; 3],
            transition_cycles: transition_cycles.max(1),
            telemetry: ContactorTelemetry {
                timestamp_ms: 0,
                snapshots: BANK
                    .iter()
                    .map(|&(id, state)| ContactorSnapshot {
                        id,
                        state,
                        coil_current_ma: None,
                        coil_temperature_c: None,
                        aux_feedback_matches: None,
                        cycle_count: None,
                        last_transition_result: None,
                    })
                    .collect(),
                protection_flags: ContactorProtectionFlags::empty(),
                controller_temperature_c: None,
                controller_supply_voltage_v: None,
                estop_asserted: None,
            },
            published: false,
            epoch: std::time::Instant::now(),
            connected: false,
            charge_closed: None,
            main_welded: false,
            aux_feedback: false,
            charge_aux_hangs: false,
            cause: ContactorCause::default(),
            link: LinkCause::default(),
        }
    }

    /// A bank that reads `cause` each cycle.
    #[must_use]
    pub fn with_cause(mut self, cause: ContactorCause) -> Self {
        self.cause = cause;
        self
    }

    /// A bank whose link is `link`.
    #[must_use]
    pub fn with_link(mut self, link: LinkCause) -> Self {
        self.link = link;
        self
    }

    /// A bank whose main contactor stays closed through a cut request, its contacts
    /// welded. It reports itself closed, not welded: finding the weld is the robot's.
    #[must_use]
    pub fn welded_main(mut self) -> Self {
        self.main_welded = true;
        self
    }

    /// A bank that reports each contactor's auxiliary contact: agreeing with the
    /// contactor, but for the reads while it moves.
    #[must_use]
    pub fn with_aux_feedback(mut self) -> Self {
        self.aux_feedback = true;
        self
    }

    /// A bank whose charge contactor's auxiliary contact hangs closed: it agrees
    /// while the contactor is closed and disagrees once it is not. The bank flags
    /// nothing itself: finding it is the robot's. Reports the auxiliary contacts.
    #[must_use]
    pub fn charge_aux_hangs(mut self) -> Self {
        self.aux_feedback = true;
        self.charge_aux_hangs = true;
        self
    }

    /// Shows on `mirror`, from the next read on, whether the charge contactor is
    /// closed.
    #[must_use]
    pub fn with_charge_mirror(mut self, mirror: Arc<AtomicBool>) -> Self {
        self.charge_closed = Some(mirror);
        self
    }

    fn position(&self, id: ContactorId) -> Result<usize, ContactorCommandError> {
        self.ids
            .iter()
            .position(|&c| c == id)
            .ok_or_else(|| ContactorCommandError::UnknownId { id: id.to_string() })
    }

    fn start(&mut self, i: usize, now: ContactorState, target: ContactorState) {
        self.states[i] = now;
        self.moves[i] = Some(Move {
            target,
            remaining: self.transition_cycles,
        });
    }

    /// The PLC's sequence for the main contactor: drop out on a cut request, abandon a
    /// precharge it interrupts, and precharge and close once no cut is asked for. A
    /// precharge starts only with the precharge relay fully open: a relay still dropping
    /// out from an abandoned precharge finishes first, as a real relay must.
    fn sequence_main(&mut self) {
        let cut = self.desired[MAIN] == Some(RequestableState::Open);
        match (self.states[MAIN], cut) {
            (ContactorState::Closed, true) if self.main_welded || self.cause.welded() => {}
            (ContactorState::Closed, true) => {
                self.start(MAIN, ContactorState::Opening, ContactorState::Open);
            }
            (ContactorState::PreCharging, true) => {
                self.states[MAIN] = ContactorState::Open;
                self.moves[MAIN] = None;
            }
            (ContactorState::Open, false) if self.states[PRECHARGE] == ContactorState::Open => {
                self.start(MAIN, ContactorState::PreCharging, ContactorState::Closed);
            }
            _ => {}
        }
    }

    /// The charge contactor closes or opens as the robot last asked; open until asked.
    /// One asked open while it pulls in closes first and opens after, as a real
    /// contactor whose contacts are already on their way does: an open request is
    /// no sign the circuit never closed. See ADR-108.
    fn sequence_charge(&mut self) {
        let close = self.desired[CHARGE] == Some(RequestableState::Closed);
        match (self.states[CHARGE], close) {
            (ContactorState::Open, true) if self.moves[CHARGE].is_none() => {
                self.start(CHARGE, ContactorState::Open, ContactorState::Closed);
            }
            (ContactorState::Closed, false) => {
                self.start(CHARGE, ContactorState::Opening, ContactorState::Open);
            }
            _ => {}
        }
    }

    /// Moves every contactor one read on.
    fn advance(&mut self) {
        for i in 0..BANK.len() {
            let Some(m) = self.moves[i].as_mut() else {
                continue;
            };
            // Reported in its transient state for `transition_cycles` reads first.
            if m.remaining == 0 {
                self.states[i] = m.target;
                self.moves[i] = None;
            } else {
                m.remaining -= 1;
            }
        }
    }

    /// Refreshes the frame in place, with the precharge relay closed while the main
    /// contactor precharges, and dropping out for a read once it stops.
    fn report(&mut self) {
        self.states[PRECHARGE] = match (self.states[MAIN], self.states[PRECHARGE]) {
            (ContactorState::PreCharging, _) => ContactorState::Closed,
            (_, ContactorState::Closed) => ContactorState::Opening,
            _ => ContactorState::Open,
        };
        // Lossless: u64 milliseconds outlast any uptime.
        #[allow(clippy::cast_possible_truncation)]
        let now = self.epoch.elapsed().as_millis() as u64;
        let frame = &mut self.telemetry;
        for (i, snapshot) in frame.snapshots.iter_mut().enumerate() {
            if snapshot.state != self.states[i] || self.moves[i].is_some() {
                snapshot.last_transition_result = Some(if self.moves[i].is_some() {
                    TransitionResult::Pending
                } else {
                    TransitionResult::Completed
                });
            }
            snapshot.state = self.states[i];
            snapshot.aux_feedback_matches = self.aux_feedback.then(|| {
                let hangs = i == CHARGE
                    && self.charge_aux_hangs
                    && self.states[i] != ContactorState::Closed;
                self.moves[i].is_none() && !hangs
            });
        }
        frame.timestamp_ms = frame.timestamp_ms.max(now);
        self.published = true;
        if let Some(mirror) = &self.charge_closed {
            mirror.store(
                self.states[CHARGE] == ContactorState::Closed,
                Ordering::Release,
            );
        }
    }
}

impl DeviceInfo for VirtualContactorBank {
    fn device_id(&self) -> &str {
        &self.id
    }
    fn update_rate_hz(&self) -> f64 {
        20.0
    }
    fn health(&self) -> SensorHealth {
        SensorHealth {
            status: if self.connected {
                SensorStatus::Ok
            } else {
                SensorStatus::Error
            },
            last_update_ms: 0,
            error_count: 0,
        }
    }
}

impl DeviceDriver for VirtualContactorBank {
    fn read(&mut self) -> Result<(), DeviceError> {
        if !self.connected {
            return Err(DeviceError::NotConnected);
        }
        self.link.request(&mut self.connected)?;
        self.advance();
        self.report();
        Ok(())
    }

    /// Hands the robot's requests to the PLC, which starts the moves they call for.
    fn write(&mut self) -> Result<(), DeviceError> {
        if !self.connected {
            return Err(DeviceError::NotConnected);
        }
        self.link.request(&mut self.connected)?;
        self.sequence_main();
        self.sequence_charge();
        Ok(())
    }
}

impl Connectable for VirtualContactorBank {
    fn connect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
        self.link.connect()?;
        self.connected = true;
        Ok(())
    }
    fn disconnect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
        self.connected = false;
        Ok(())
    }
    fn is_connected(&self) -> bool {
        self.connected
    }
    /// Drops the link only: the contactors and the PLC keep the state they are in.
    fn reset(&mut self) -> Result<(), DeviceError> {
        self.connected = false;
        Ok(())
    }
}

impl ContactorPort for VirtualContactorBank {
    fn capabilities(&self) -> ContactorCapability {
        if self.aux_feedback {
            ContactorCapability::PRECHARGE | ContactorCapability::AUX_FEEDBACK
        } else {
            ContactorCapability::PRECHARGE
        }
    }
    fn supported_ids(&self) -> &[ContactorId] {
        &self.ids
    }
    fn latest_telemetry(&self) -> Option<&ContactorTelemetry> {
        self.published.then_some(&self.telemetry)
    }
    fn set_desired_state(
        &mut self,
        id: ContactorId,
        state: RequestableState,
    ) -> Result<(), ContactorCommandError> {
        let i = self.position(id)?;
        if i == PRECHARGE {
            return Err(ContactorCommandError::PortUnavailable {
                reason: "the PLC drives the precharge relay".into(),
            });
        }
        self.desired[i] = Some(state);
        Ok(())
    }
    fn desired_state(&self, id: ContactorId) -> Option<RequestableState> {
        self.position(id).ok().and_then(|i| self.desired[i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn connected_bank(transition_cycles: u32) -> VirtualContactorBank {
        let mut b = VirtualContactorBank::new("contactor-v", transition_cycles);
        b.connect(Duration::from_millis(1)).unwrap();
        b
    }

    /// One device cycle: read, then write what was asked.
    fn cycle(b: &mut VirtualContactorBank) -> [ContactorState; 3] {
        b.read().unwrap();
        let frame = b.latest_telemetry().unwrap();
        frame.validate().unwrap();
        frame
            .validate_for_capabilities(b.capabilities(), b.supported_ids())
            .unwrap();
        let states = [MAIN, PRECHARGE, CHARGE].map(|i| frame.snapshots[i].state);
        b.write().unwrap();
        states
    }

    /// Cycles until the main contactor reports `state`, checking every step is a
    /// transition a real contactor makes; returns how many cycles it took.
    fn main_reaches(b: &mut VirtualContactorBank, state: ContactorState) -> usize {
        let mut last = cycle(b);
        for n in 1..=20 {
            if last[MAIN] == state {
                return n;
            }
            let next = cycle(b);
            for i in 0..3 {
                assert!(
                    last[i].allows_transition_to(next[i]),
                    "{:?} -> {:?}",
                    last[i],
                    next[i]
                );
            }
            last = next;
        }
        panic!("the main contactor never reached {state:?}");
    }

    #[test]
    fn each_read_publishes_a_valid_powered_frame() {
        let mut b = connected_bank(2);
        assert!(b.latest_telemetry().is_none(), "nothing read yet");
        let first_states = cycle(&mut b);
        assert_eq!(
            first_states,
            [
                ContactorState::Closed,
                ContactorState::Open,
                ContactorState::Open
            ]
        );
        let first = b.latest_telemetry().unwrap().timestamp_ms;
        std::thread::sleep(Duration::from_millis(2));
        cycle(&mut b);
        assert!(b.latest_telemetry().unwrap().timestamp_ms > first);
    }

    #[test]
    fn a_cut_request_drops_the_main_contactor_out() {
        let mut b = connected_bank(3);
        cycle(&mut b);
        b.set_desired_state(ContactorId::Main, RequestableState::Open)
            .unwrap();
        assert_eq!(main_reaches(&mut b, ContactorState::Opening), 2);
        assert!(main_reaches(&mut b, ContactorState::Open) >= 3);
        for _ in 0..5 {
            assert_eq!(cycle(&mut b)[MAIN], ContactorState::Open, "stays cut");
        }
    }

    #[test]
    fn withdrawing_the_cut_precharges_and_closes_again() {
        let mut b = connected_bank(3);
        b.set_desired_state(ContactorId::Main, RequestableState::Open)
            .unwrap();
        main_reaches(&mut b, ContactorState::Open);

        b.set_desired_state(ContactorId::Main, RequestableState::Closed)
            .unwrap();
        main_reaches(&mut b, ContactorState::PreCharging);
        assert_eq!(
            cycle(&mut b)[PRECHARGE],
            ContactorState::Closed,
            "the precharge relay conducts while the main contactor precharges"
        );
        main_reaches(&mut b, ContactorState::Closed);
        assert_eq!(
            b.latest_telemetry().unwrap().snapshots[PRECHARGE].state,
            ContactorState::Opening,
            "the relay drops out as the main contactor closes"
        );
        assert_eq!(cycle(&mut b)[PRECHARGE], ContactorState::Open);
    }

    #[test]
    fn a_weld_cause_holds_the_main_contactor_through_a_cut_until_it_is_lifted() {
        let cause = ContactorCause::default();
        let mut b = connected_bank(1).with_cause(cause.clone());
        cause.weld_main(true);
        b.set_desired_state(ContactorId::Main, RequestableState::Open)
            .unwrap();
        for _ in 0..5 {
            assert_eq!(cycle(&mut b)[MAIN], ContactorState::Closed, "welded");
        }
        cause.weld_main(false);
        main_reaches(&mut b, ContactorState::Open);
    }

    #[test]
    fn a_lost_link_drops_the_bank_and_keeps_its_contactors_as_they_are() {
        let link = LinkCause::default();
        let mut b = connected_bank(1).with_link(link.clone());
        cycle(&mut b);
        link.set(probe_device_link_virtual::LinkState::Disconnected);
        assert_eq!(b.read().unwrap_err(), DeviceError::NotConnected);
        assert!(b.connect(Duration::from_millis(1)).is_err());
        link.set(probe_device_link_virtual::LinkState::Up);
        b.connect(Duration::from_millis(1)).unwrap();
        assert_eq!(cycle(&mut b)[MAIN], ContactorState::Closed);
    }

    #[test]
    fn a_cut_during_the_precharge_abandons_it() {
        let mut b = connected_bank(5);
        b.set_desired_state(ContactorId::Main, RequestableState::Open)
            .unwrap();
        main_reaches(&mut b, ContactorState::Open);
        b.set_desired_state(ContactorId::Main, RequestableState::Closed)
            .unwrap();
        main_reaches(&mut b, ContactorState::PreCharging);
        b.set_desired_state(ContactorId::Main, RequestableState::Open)
            .unwrap();
        main_reaches(&mut b, ContactorState::Open);
        cycle(&mut b);
        for _ in 0..8 {
            assert_eq!(cycle(&mut b), [ContactorState::Open; 3]);
        }
    }

    /// The charge contactor's auxiliary contact, read over the cycles it is asked
    /// closed and then open.
    fn charge_aux_over_a_charge(
        b: &mut VirtualContactorBank,
    ) -> Vec<(ContactorState, Option<bool>)> {
        let mut seen = Vec::new();
        let mut read = |b: &mut VirtualContactorBank| {
            cycle(b);
            let snapshot = &b.latest_telemetry().unwrap().snapshots[CHARGE];
            seen.push((snapshot.state, snapshot.aux_feedback_matches));
        };
        read(b);
        b.set_desired_state(ContactorId::Charge, RequestableState::Closed)
            .unwrap();
        for _ in 0..6 {
            read(b);
        }
        b.set_desired_state(ContactorId::Charge, RequestableState::Open)
            .unwrap();
        for _ in 0..6 {
            read(b);
        }
        seen
    }

    #[test]
    fn a_bank_reports_its_aux_contacts_only_when_built_to() {
        let seen = charge_aux_over_a_charge(&mut connected_bank(2));
        assert!(seen.iter().all(|(_, aux)| aux.is_none()), "{seen:?}");

        let mut b = VirtualContactorBank::new("contactor-v", 2).with_aux_feedback();
        b.connect(Duration::from_millis(1)).unwrap();
        assert!(b.capabilities().contains(ContactorCapability::AUX_FEEDBACK));
        let seen = charge_aux_over_a_charge(&mut b);
        assert!(
            seen.contains(&(ContactorState::Opening, Some(false))),
            "a moving contact disagrees: {seen:?}"
        );
        assert_eq!(seen.first(), Some(&(ContactorState::Open, Some(true))));
        assert_eq!(seen.last(), Some(&(ContactorState::Open, Some(true))));
        assert!(
            seen.contains(&(ContactorState::Closed, Some(true))),
            "{seen:?}"
        );
    }

    #[test]
    fn a_hanging_charge_aux_contact_disagrees_once_the_contactor_is_open() {
        let mut b = VirtualContactorBank::new("contactor-v", 2).charge_aux_hangs();
        b.connect(Duration::from_millis(1)).unwrap();
        let seen = charge_aux_over_a_charge(&mut b);
        assert!(
            seen.contains(&(ContactorState::Closed, Some(true))),
            "{seen:?}"
        );
        assert_eq!(seen.last(), Some(&(ContactorState::Open, Some(false))));
        assert!(
            b.latest_telemetry().unwrap().protection_flags == ContactorProtectionFlags::empty(),
            "the bank flags nothing itself"
        );
    }

    #[test]
    fn the_charge_contactor_follows_the_robot() {
        let mut b = connected_bank(2);
        cycle(&mut b);
        b.set_desired_state(ContactorId::Charge, RequestableState::Closed)
            .unwrap();
        let mut closed = false;
        for _ in 0..5 {
            closed |= cycle(&mut b)[CHARGE] == ContactorState::Closed;
        }
        assert!(closed);
        b.set_desired_state(ContactorId::Charge, RequestableState::Open)
            .unwrap();
        let mut states = Vec::new();
        for _ in 0..5 {
            states.push(cycle(&mut b)[CHARGE]);
        }
        assert!(states.contains(&ContactorState::Opening), "{states:?}");
        assert_eq!(states.last(), Some(&ContactorState::Open));
        assert_eq!(cycle(&mut b)[MAIN], ContactorState::Closed);
    }

    /// A charge contactor asked open while it pulls in closes first, then opens.
    #[test]
    fn a_charge_contactor_asked_open_while_closing_closes_before_it_opens() {
        let mut b = connected_bank(2);
        cycle(&mut b);
        b.set_desired_state(ContactorId::Charge, RequestableState::Closed)
            .unwrap();
        cycle(&mut b);
        b.set_desired_state(ContactorId::Charge, RequestableState::Open)
            .unwrap();
        let states: Vec<_> = (0..8).map(|_| cycle(&mut b)[CHARGE]).collect();
        let closed = states.iter().position(|&s| s == ContactorState::Closed);
        let opening = states.iter().position(|&s| s == ContactorState::Opening);
        assert!(
            closed.is_some_and(|c| opening.is_some_and(|o| c < o)),
            "{states:?}"
        );
        assert_eq!(states.last(), Some(&ContactorState::Open));
    }

    #[test]
    fn the_charge_mirror_shows_the_charge_contactor_closed_and_nothing_between() {
        let mirror = Arc::new(AtomicBool::new(false));
        let mut b = connected_bank(2).with_charge_mirror(Arc::clone(&mirror));
        cycle(&mut b);
        b.set_desired_state(ContactorId::Charge, RequestableState::Closed)
            .unwrap();
        for _ in 0..5 {
            let state = cycle(&mut b)[CHARGE];
            assert_eq!(
                mirror.load(Ordering::Acquire),
                state == ContactorState::Closed
            );
        }
        assert!(mirror.load(Ordering::Acquire));
        b.set_desired_state(ContactorId::Charge, RequestableState::Open)
            .unwrap();
        for _ in 0..5 {
            let state = cycle(&mut b)[CHARGE];
            assert_eq!(
                mirror.load(Ordering::Acquire),
                state == ContactorState::Closed
            );
        }
        assert!(!mirror.load(Ordering::Acquire));
    }

    #[test]
    fn the_precharge_relay_is_not_commanded_and_unknown_ids_are_refused() {
        let mut b = connected_bank(2);
        assert!(matches!(
            b.set_desired_state(ContactorId::Precharge, RequestableState::Closed),
            Err(ContactorCommandError::PortUnavailable { .. })
        ));
        assert!(matches!(
            b.set_desired_state(ContactorId::Custom(1), RequestableState::Open),
            Err(ContactorCommandError::UnknownId { .. })
        ));
        assert_eq!(b.desired_state(ContactorId::Main), None);
    }

    #[test]
    fn a_disconnected_bank_fails_its_cycle() {
        let mut b = VirtualContactorBank::new("contactor-v", 2);
        assert_eq!(b.read().unwrap_err(), DeviceError::NotConnected);
    }

    #[test]
    fn a_precharge_cut_short_and_resumed_at_once_waits_for_the_relay_to_drop_out() {
        let mut b = connected_bank(5);
        b.set_desired_state(ContactorId::Main, RequestableState::Open)
            .unwrap();
        main_reaches(&mut b, ContactorState::Open);
        b.set_desired_state(ContactorId::Main, RequestableState::Closed)
            .unwrap();
        main_reaches(&mut b, ContactorState::PreCharging);
        b.set_desired_state(ContactorId::Main, RequestableState::Open)
            .unwrap();
        b.write().unwrap();
        b.read().unwrap();
        let before = b.latest_telemetry().unwrap().snapshots[PRECHARGE].state;
        assert_eq!(before, ContactorState::Opening);
        b.set_desired_state(ContactorId::Main, RequestableState::Closed)
            .unwrap();
        b.write().unwrap();
        b.read().unwrap();
        let after = b.latest_telemetry().unwrap().snapshots[PRECHARGE].state;
        assert!(
            before.allows_transition_to(after),
            "{before:?} -> {after:?}"
        );
        main_reaches(&mut b, ContactorState::Closed);
    }

    #[test]
    fn cuts_and_withdrawals_at_any_moment_keep_every_contactor_to_real_transitions() {
        for transition_cycles in [1, 2, 4] {
            // Several fixed patterns of asking and withdrawing, one request per cycle.
            for seed in 1..=24_u32 {
                let mut b = connected_bank(transition_cycles);
                let mut last = cycle(&mut b);
                let mut bits = seed.wrapping_mul(2_654_435_761);
                for _ in 0..64 {
                    bits = bits.rotate_left(5) ^ 0x9E37_79B9;
                    let state = if bits & 1 == 0 {
                        RequestableState::Open
                    } else {
                        RequestableState::Closed
                    };
                    b.set_desired_state(ContactorId::Main, state).unwrap();
                    let charge = if bits & 2 == 0 {
                        RequestableState::Open
                    } else {
                        RequestableState::Closed
                    };
                    b.set_desired_state(ContactorId::Charge, charge).unwrap();
                    let next = cycle(&mut b);
                    for i in 0..3 {
                        assert!(
                            last[i].allows_transition_to(next[i]),
                            "cycles {transition_cycles}, seed {seed}: {i}: {:?} -> {:?}",
                            last[i],
                            next[i]
                        );
                    }
                    last = next;
                }
                // Withdrawn for good, the PLC closes the main contactor in the end.
                b.set_desired_state(ContactorId::Main, RequestableState::Closed)
                    .unwrap();
                main_reaches(&mut b, ContactorState::Closed);
            }
        }
    }
}
