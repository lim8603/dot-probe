//! The contactor bank's commands: the main contactor's cut request, which safety
//! decides, and the charge contactor, which the charge sequence asks for and a full
//! stop opens. The bank's device thread writes both.
//!
//! The PLC closes the main contactor and the hardware safety circuit opens it; the
//! robot never closes it. Whenever safety demands a full stop (software E-Stop /
//! [`AlarmGrade::Emergency`] / [`AlarmGrade::Critical`]) the device thread asks the PLC
//! to cut the drive's power, besides whatever the hardware circuit does. It withdraws
//! the request once a safety cycle after a person's reset demands no full stop: the
//! brake's rule, on the same verdict. Withdrawing only lets the PLC close the
//! contactor again; on a real robot its sequence starts from the reset button.
//!
//! The one cut asked for without a full stop is the start-up check's, on a model that
//! tests its main contactor: asked when the check finds it conducting, withdrawn once
//! it reads open. See ADR-090.
//!
//! A main contactor that does not conduct raises `CONTACTOR_MAIN_OPEN` from the bank's
//! own report. It is [`AlarmGrade::Danger`] and does not latch, so it neither holds the
//! verdict that withdraws a cut nor needs a reset of its own once the contactor closes.
//!
//! Stopping the process neither asks for a cut nor withdraws one: shutting the
//! software down is not a full stop, and the request in force stays with the PLC.
//!
//! The charge contactor is the robot's own (ADR-079 Amendment 5): it closes only
//! while the charge sequence asks for it on a verdict demanding no full stop, and
//! opens otherwise, at once on a full stop and when the process stops, where the
//! robot rests uncoupled. See ADR-079.
//!
//! [`AlarmGrade::Emergency`]: probe_robot::AlarmGrade::Emergency
//! [`AlarmGrade::Critical`]: probe_robot::AlarmGrade::Critical
//! [`AlarmGrade::Danger`]: probe_robot::AlarmGrade::Danger

use probe_device::contactor::{ContactorId, ContactorPort, RequestableState};

use crate::safety_thread::SafetyInputs;
use crate::thread::ShutdownSignal;

/// Stages the main contactor's cut request for the next write, as the last safety
/// verdict wants it, and leaves the request as it is while there is no fresh verdict
/// or the process is stopping. A bank without a main contactor is left alone.
pub(crate) fn command<C: ContactorPort + ?Sized>(
    bank: &mut C,
    inputs: &SafetyInputs,
    shutdown: &ShutdownSignal,
) {
    command_charge(bank, inputs, shutdown);
    // The verdict before the shutdown flag: the safety loop demands a full stop only
    // after the flag is set, so a verdict that came from stopping always finds it.
    let cut = inputs.main_cut_wanted();
    if shutdown.is_triggered() || !bank.supported_ids().contains(&ContactorId::Main) {
        return;
    }
    let Some(cut) = cut else {
        return;
    };
    let state = if cut {
        RequestableState::Open
    } else {
        RequestableState::Closed
    };
    if let Err(e) = bank.set_desired_state(ContactorId::Main, state) {
        tracing::warn!("contactor: failed to ask for the main contactor {state:?}: {e}");
    }
}

/// Stages the charge contactor for the next write when it is to change. A bank
/// without one is left alone.
fn command_charge<C: ContactorPort + ?Sized>(
    bank: &mut C,
    inputs: &SafetyInputs,
    shutdown: &ShutdownSignal,
) {
    if !bank.supported_ids().contains(&ContactorId::Charge) {
        return;
    }
    let state = if inputs.charge_close_wanted() && !shutdown.is_triggered() {
        RequestableState::Closed
    } else {
        RequestableState::Open
    };
    if bank.desired_state(ContactorId::Charge) == Some(state) {
        return;
    }
    if let Err(e) = bank.set_desired_state(ContactorId::Charge, state) {
        tracing::warn!("contactor: failed to ask for the charge contactor {state:?}: {e}");
    }
}

/// The charge sequence's end of the robot's charge contactor: it asks for the
/// contactor closed or open and reads what the bank reports, and holds the robot
/// still while a charger's contacts may be out against it. The bank's device
/// thread carries the request out, and safety overrides it. See ADR-079.
#[derive(Clone)]
pub struct ChargeContactor {
    inputs: std::sync::Arc<SafetyInputs>,
}

impl ChargeContactor {
    pub(crate) fn new(inputs: std::sync::Arc<SafetyInputs>) -> Self {
        Self { inputs }
    }

    /// Asks for the contactor closed or open. See [`SafetyInputs::want_charge`].
    pub fn want(&self, closed: bool) {
        self.inputs.want_charge(closed);
    }

    /// Holds the robot still at the charger, or lets it go. See
    /// [`SafetyInputs::hold_at_charger`].
    pub fn hold(&self, held: bool) {
        self.inputs.hold_at_charger(held);
    }

    /// Whether the request for the contactor closed stands, uncut by a full stop.
    #[must_use]
    pub fn requested(&self) -> bool {
        self.inputs.charge_requested()
    }

    /// Whether the bank reports the contactor conducting.
    #[must_use]
    pub fn conducting(&self) -> bool {
        self.inputs.contactor_status().charge_conducting()
    }

    /// Whether the bank reports the contactor open with its auxiliary contact
    /// agreeing: `Some(false)` when the auxiliary contact reports otherwise, `None`
    /// when it says nothing.
    #[must_use]
    pub fn open_confirmed(&self) -> Option<bool> {
        let status = self.inputs.contactor_status();
        status.charge_aux_matches.map(|agrees| {
            agrees && status.charge_state == Some(probe_device::contactor::ContactorState::Open)
        })
    }
}

impl std::fmt::Debug for ChargeContactor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChargeContactor")
            .field("requested", &self.requested())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_device::contactor::{ContactorCapability, StubContactorBank};

    fn bank(ids: &[ContactorId]) -> StubContactorBank {
        StubContactorBank::new("mc", ContactorCapability::empty(), ids.to_vec(), 20.0)
    }

    fn main_request(inputs: &SafetyInputs, shutdown: &ShutdownSignal) -> Option<RequestableState> {
        let mut b = bank(&[ContactorId::Main]);
        command(&mut b, inputs, shutdown);
        b.desired_state(ContactorId::Main)
    }

    #[test]
    fn a_full_stop_asks_for_the_cut_and_a_clear_verdict_after_a_reset_withdraws_it() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let running = ShutdownSignal::new();
        assert_eq!(main_request(&inputs, &running), None, "no verdict yet");
        inputs.decide_full_stop(false, inputs.estop_clears());
        assert_eq!(
            main_request(&inputs, &running),
            Some(RequestableState::Closed),
            "a healthy start asks for no cut"
        );

        inputs.decide_full_stop(true, inputs.estop_clears());
        assert_eq!(
            main_request(&inputs, &running),
            Some(RequestableState::Open)
        );
        inputs.clear_estop();
        inputs.decide_full_stop(false, inputs.estop_clears());
        assert_eq!(
            main_request(&inputs, &running),
            Some(RequestableState::Closed)
        );
    }

    #[test]
    fn a_cause_that_goes_away_keeps_the_cut_until_a_person_resets() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let running = ShutdownSignal::new();
        let mut b = bank(&[ContactorId::Main]);
        let before = inputs.estop_clears();
        inputs.decide_full_stop(true, before);
        command(&mut b, &inputs, &running);
        assert_eq!(
            b.desired_state(ContactorId::Main),
            Some(RequestableState::Open)
        );

        // The sensor clears; nobody has reset.
        inputs.decide_full_stop(false, before);
        command(&mut b, &inputs, &running);
        assert_eq!(
            b.desired_state(ContactorId::Main),
            Some(RequestableState::Open),
            "the cut stays asked for without a reset"
        );

        inputs.clear_estop();
        inputs.decide_full_stop(false, inputs.estop_clears());
        command(&mut b, &inputs, &running);
        assert_eq!(
            b.desired_state(ContactorId::Main),
            Some(RequestableState::Closed)
        );
    }

    #[test]
    fn a_verdict_from_before_the_reset_keeps_the_request() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let running = ShutdownSignal::new();
        let mut b = bank(&[ContactorId::Main]);

        // A cut stands; the reset lands while a cycle that sampled the old count
        // grades the robot clear.
        inputs.request_estop();
        inputs.decide_full_stop(true, inputs.estop_clears());
        command(&mut b, &inputs, &running);
        let before = inputs.estop_clears();
        inputs.clear_estop();
        inputs.decide_full_stop(false, before);
        command(&mut b, &inputs, &running);
        assert_eq!(
            b.desired_state(ContactorId::Main),
            Some(RequestableState::Open),
            "a cycle from before the reset does not withdraw the cut"
        );

        // With nothing standing, a reset does not cut the power for a cycle either.
        inputs.decide_full_stop(false, inputs.estop_clears());
        command(&mut b, &inputs, &running);
        let before = inputs.estop_clears();
        inputs.clear_estop();
        command(&mut b, &inputs, &running);
        assert_eq!(
            b.desired_state(ContactorId::Main),
            Some(RequestableState::Closed)
        );
        inputs.decide_full_stop(false, before);
        command(&mut b, &inputs, &running);
        assert_eq!(
            b.desired_state(ContactorId::Main),
            Some(RequestableState::Closed)
        );
    }

    #[test]
    fn stopping_the_process_leaves_the_request_alone() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let stopping = ShutdownSignal::new();
        stopping.trigger();
        inputs.decide_full_stop(false, inputs.estop_clears());
        assert_eq!(main_request(&inputs, &stopping), None);
        inputs.demand_full_stop();
        assert_eq!(main_request(&inputs, &stopping), None);
    }

    #[test]
    fn a_bank_without_a_main_contactor_is_not_asked_for_a_cut() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        inputs.decide_full_stop(true, inputs.estop_clears());
        let mut b = bank(&[ContactorId::Charge]);
        command(&mut b, &inputs, &ShutdownSignal::new());
        assert_eq!(b.desired_state(ContactorId::Main), None);
    }

    fn charge(
        inputs: &SafetyInputs,
        b: &mut StubContactorBank,
        shutdown: &ShutdownSignal,
    ) -> Option<RequestableState> {
        command(b, inputs, shutdown);
        b.desired_state(ContactorId::Charge)
    }

    #[test]
    fn the_charge_contactor_closes_only_on_request_and_a_verdict_with_no_full_stop() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let running = ShutdownSignal::new();
        let mut b = bank(&[ContactorId::Main, ContactorId::Charge]);
        assert_eq!(
            charge(&inputs, &mut b, &running),
            Some(RequestableState::Open),
            "nobody asked"
        );
        inputs.want_charge(true);
        assert_eq!(
            charge(&inputs, &mut b, &running),
            Some(RequestableState::Open),
            "no verdict yet"
        );
        inputs.decide_full_stop(false, inputs.estop_clears());
        assert_eq!(
            charge(&inputs, &mut b, &running),
            Some(RequestableState::Closed)
        );
        assert!(inputs.charge_requested());

        inputs.want_charge(false);
        assert_eq!(
            charge(&inputs, &mut b, &running),
            Some(RequestableState::Open)
        );
        assert!(!inputs.charge_held());
    }

    #[test]
    fn a_full_stop_opens_the_charge_contactor_until_the_sequence_asks_anew() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let running = ShutdownSignal::new();
        let mut b = bank(&[ContactorId::Charge]);
        inputs.decide_full_stop(false, inputs.estop_clears());
        inputs.want_charge(true);
        assert_eq!(
            charge(&inputs, &mut b, &running),
            Some(RequestableState::Closed)
        );

        inputs.request_estop();
        inputs.decide_full_stop(true, inputs.estop_clears());
        assert_eq!(
            charge(&inputs, &mut b, &running),
            Some(RequestableState::Open)
        );
        assert!(!inputs.charge_requested(), "the request is cut");
        assert!(
            inputs.charge_held(),
            "the sequence still holds the robot still"
        );

        inputs.clear_estop();
        inputs.decide_full_stop(false, inputs.estop_clears());
        inputs.want_charge(true);
        assert_eq!(
            charge(&inputs, &mut b, &running),
            Some(RequestableState::Open),
            "a reset does not close a cut contactor, nor does asking again while held"
        );

        inputs.want_charge(false);
        inputs.want_charge(true);
        assert_eq!(
            charge(&inputs, &mut b, &running),
            Some(RequestableState::Closed)
        );
    }

    #[test]
    fn a_full_stop_the_device_never_saw_still_cuts_the_request() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let running = ShutdownSignal::new();
        let mut b = bank(&[ContactorId::Charge]);
        inputs.decide_full_stop(false, inputs.estop_clears());
        inputs.want_charge(true);
        assert_eq!(
            charge(&inputs, &mut b, &running),
            Some(RequestableState::Closed)
        );

        inputs.request_estop();
        inputs.decide_full_stop(true, inputs.estop_clears());
        assert!(
            !inputs.charge_requested(),
            "cut as the full stop is decided"
        );
        // The bank's device thread reads nothing until after the person resets.
        inputs.clear_estop();
        inputs.decide_full_stop(false, inputs.estop_clears());
        assert!(
            !inputs.charge_requested(),
            "the full stop cut the request itself"
        );
        assert_eq!(
            charge(&inputs, &mut b, &running),
            Some(RequestableState::Open)
        );

        inputs.want_charge(false);
        inputs.want_charge(true);
        assert_eq!(
            charge(&inputs, &mut b, &running),
            Some(RequestableState::Closed),
            "asked anew"
        );
    }

    #[test]
    fn a_request_made_while_a_full_stop_stands_is_cut_with_it() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let running = ShutdownSignal::new();
        let mut b = bank(&[ContactorId::Charge]);
        inputs.decide_full_stop(false, inputs.estop_clears());
        inputs.request_estop();
        inputs.decide_full_stop(true, inputs.estop_clears());
        inputs.want_charge(true);
        inputs.clear_estop();
        inputs.decide_full_stop(false, inputs.estop_clears());
        assert!(!inputs.charge_requested(), "asked under the full stop");
        assert_eq!(
            charge(&inputs, &mut b, &running),
            Some(RequestableState::Open)
        );

        inputs.want_charge(false);
        inputs.want_charge(true);
        assert_eq!(
            charge(&inputs, &mut b, &running),
            Some(RequestableState::Closed),
            "asked after the reset"
        );
    }

    #[test]
    fn stopping_the_process_opens_the_charge_contactor() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let stopping = ShutdownSignal::new();
        let mut b = bank(&[ContactorId::Charge]);
        inputs.decide_full_stop(false, inputs.estop_clears());
        inputs.want_charge(true);
        assert_eq!(
            charge(&inputs, &mut b, &ShutdownSignal::new()),
            Some(RequestableState::Closed)
        );
        stopping.trigger();
        assert_eq!(
            charge(&inputs, &mut b, &stopping),
            Some(RequestableState::Open)
        );
    }

    #[test]
    fn the_charge_contactor_reads_open_only_with_its_aux_contact_agreeing() {
        use probe_device::contactor::ContactorState;
        use probe_robot::snapshot::ContactorBankStatus;
        let (inputs, mut feeds) = SafetyInputs::new(1.0);
        let charge = ChargeContactor::new(std::sync::Arc::new(inputs));
        let mut read = |charge_state, charge_aux_matches| {
            feeds.set_contactor_status(ContactorBankStatus {
                charge_state: Some(charge_state),
                charge_aux_matches,
                ..ContactorBankStatus::UNKNOWN
            });
            charge.open_confirmed()
        };
        assert_eq!(read(ContactorState::Open, Some(true)), Some(true));
        assert_eq!(read(ContactorState::Open, Some(false)), Some(false));
        assert_eq!(
            read(ContactorState::Opening, Some(true)),
            Some(false),
            "not open yet"
        );
        assert_eq!(read(ContactorState::Closed, Some(true)), Some(false));
        assert_eq!(read(ContactorState::Open, None), None, "nothing said");
    }
}
