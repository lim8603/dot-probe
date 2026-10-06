//! The main contactor's cut request: safety decides, the contactor bank's device
//! thread asks.
//!
//! The PLC closes the main contactor and the hardware safety circuit opens it; the
//! robot never closes it. Whenever safety demands a full stop (software E-Stop /
//! [`AlarmGrade::Emergency`] / [`AlarmGrade::Critical`]) the device thread asks the PLC
//! to cut the drive's power, besides whatever the hardware circuit does. It withdraws
//! the request once a safety cycle after a person's reset demands no full stop: the
//! brake's rule, on the same verdict. Withdrawing only lets the PLC close the
//! contactor again; on a real robot its sequence starts from the reset button.
//!
//! A main contactor that does not conduct raises `CONTACTOR_MAIN_OPEN` from the bank's
//! own report. It is [`AlarmGrade::Danger`] and does not latch, so it neither holds the
//! verdict that withdraws a cut nor needs a reset of its own once the contactor closes.
//!
//! Stopping the process neither asks for a cut nor withdraws one: shutting the
//! software down is not a full stop, and the request in force stays with the PLC.
//! See ADR-079.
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
    fn a_bank_without_a_main_contactor_is_not_asked() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        inputs.decide_full_stop(true, inputs.estop_clears());
        let mut b = bank(&[ContactorId::Charge]);
        command(&mut b, &inputs, &ShutdownSignal::new());
        assert_eq!(b.desired_state(ContactorId::Charge), None);
    }
}
