//! What the simulator does once the fleet refuses a withdrawal.
//!
//! The fleet refuses one while a robot carries, or may carry, the payload, and the order
//! goes on. An upstream that no longer wants the payload where it was to go says where else
//! it is to go. So does the simulator: to the scenario's own place for such payloads, or back
//! to where the order took the payload from. See ADR-035.

use serde::Serialize;

/// How many times one request is sent before the simulator lets it be.
///
/// The waits between them grow from a second to ten, so the last goes out some four and a
/// half minutes after the first: past a fleet that restarts or hands over to its pair, and
/// time for a person to look at a held payload, but not without end where nobody does.
pub const CHANGE_SENDS: u32 = 30;

/// The longest wait before a request is sent again, ms.
const LONGEST_WAIT_MS: u64 = 10_000;

/// How long a request sent `sent` times waits before it is sent again, ms: a second, then
/// twice as long each time, up to [`LONGEST_WAIT_MS`].
fn wait_after(sent: u32) -> u64 {
    let doubled = 1_000_u64.checked_shl(sent.saturating_sub(1));
    doubled.map_or(LONGEST_WAIT_MS, |ms| ms.min(LONGEST_WAIT_MS))
}

/// Why the fleet refused a withdrawal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CancelRefusalReason {
    /// A robot carries the payload.
    PayloadAboard,
    /// The payload is being handed over, or nothing tells where it is.
    PayloadMayBeAboard,
}

/// The fleet's refusal of one withdrawal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CancelRefusal {
    /// The message id of the withdrawal it answers. The fleet tells of the last refusal
    /// again with a snapshot of the order, and this says it is the same one.
    pub message_id: String,
    /// `None` for a reason this build does not know.
    pub reason: Option<CancelRefusalReason>,
}

/// Withdrawals refused per reason, cumulative over the run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct CancelRefusalTally {
    /// A robot carried the payload.
    pub payload_aboard: u64,
    /// A robot may have carried it.
    pub payload_may_be_aboard: u64,
}

impl CancelRefusalTally {
    pub(crate) const fn record(&mut self, reason: CancelRefusalReason) {
        let slot = match reason {
            CancelRefusalReason::PayloadAboard => &mut self.payload_aboard,
            CancelRefusalReason::PayloadMayBeAboard => &mut self.payload_may_be_aboard,
        };
        *slot += 1;
    }
}

/// Why the fleet did not change where an order's payload goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DestinationRefusal {
    /// The fleet holds no such order.
    UnknownOrder,
    /// The order has ended, or is ending.
    Ended,
    /// The order is not taken in yet, or the fleet has yet to hear of its site.
    NotTakenIn,
    /// No such place, or the payload cannot be put down there.
    Unavailable,
    /// No way leads there.
    NoRoute,
    /// The payload is being put down where it was to go, or has been.
    HandoverStarted,
    /// The order is held, and a person has to look for the payload first.
    NotConfirmedAboard,
    /// What is left of the order is not one payload to put down at one place.
    NotOneDrop,
}

impl DestinationRefusal {
    /// Whether the same request may be carried out later: the fleet has yet to take the
    /// order in, or a person to look at its payload.
    #[must_use]
    pub const fn may_clear(self) -> bool {
        matches!(self, Self::NotTakenIn | Self::NotConfirmedAboard)
    }

    /// Whether it is that the payload cannot go there, the order under way as before: it can
    /// still go on to where it was to.
    const fn is_of_the_place(self) -> bool {
        matches!(self, Self::Unavailable | Self::NoRoute | Self::NotOneDrop)
    }
}

/// Refused changes of a destination per reason, cumulative over the run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct DestinationRefusalTally {
    /// The fleet held no such order.
    pub unknown_order: u64,
    /// The order had ended, or was ending.
    pub ended: u64,
    /// Not taken in, however often it was asked.
    pub not_taken_in: u64,
    /// No such place, or none for the payload.
    pub unavailable: u64,
    /// No way there.
    pub no_route: u64,
    /// The payload was being put down already.
    pub handover_started: u64,
    /// No person had confirmed the payload, however often it was asked.
    pub not_confirmed_aboard: u64,
    /// Not one payload for one place.
    pub not_one_drop: u64,
}

impl DestinationRefusalTally {
    pub(crate) const fn record(&mut self, reason: DestinationRefusal) {
        let slot = match reason {
            DestinationRefusal::UnknownOrder => &mut self.unknown_order,
            DestinationRefusal::Ended => &mut self.ended,
            DestinationRefusal::NotTakenIn => &mut self.not_taken_in,
            DestinationRefusal::Unavailable => &mut self.unavailable,
            DestinationRefusal::NoRoute => &mut self.no_route,
            DestinationRefusal::HandoverStarted => &mut self.handover_started,
            DestinationRefusal::NotConfirmedAboard => &mut self.not_confirmed_aboard,
            DestinationRefusal::NotOneDrop => &mut self.not_one_drop,
        };
        *slot += 1;
    }
}

/// One request to take an order's payload elsewhere, as it goes to the fleet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeRequest {
    /// The order as the journal keys it.
    pub order_id: String,
    /// The order as the fleet is asked about it.
    pub external_id: String,
    /// Where its payload is to go.
    pub destination: String,
    /// The same each time the request is sent: the fleet does not act on it twice.
    pub message_id: String,
    /// It has the payload go on to where it was going: no change, and not counted as one.
    pub goes_on: bool,
}

/// What came of sending a [`ChangeRequest`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeAnswer {
    /// The payload goes there.
    Accepted,
    /// It does not; `None` for a reason this build does not know.
    Refused(Option<DestinationRefusal>),
    /// No answer came. The fleet may have carried it out.
    Unanswered,
}

/// Where a payload is to go, once the fleet is asked.
#[derive(Debug, Clone, PartialEq, Eq)]
enum To {
    /// Away from where it was to go: the place is chosen as the request first goes out.
    Away,
    /// The place the request names.
    Place(String),
    /// On to where the order has it go now.
    On,
}

/// A request that is to have an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Diversion {
    message_id: String,
    to: To,
    sent: u32,
    due_ms: u64,
}

/// An accepted order with no final state yet.
#[derive(Debug, Clone)]
pub(crate) struct OpenOrder {
    /// The fleet's id for it, by which it reports.
    pub(crate) order_id: String,
    external_id: String,
    origin: String,
    /// Where the fleet takes its payload, as far as the simulator knows.
    destination: String,
    /// The withdrawals of it known to be refused.
    refused: Vec<String>,
    /// How many requests to take it elsewhere it has had, for their message ids.
    requests: u32,
    diversion: Option<Diversion>,
}

/// What an answer settled, for the counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Settled {
    /// The payload goes elsewhere.
    Changed,
    /// It does not, and is not asked for again.
    Refused(Option<DestinationRefusal>),
    /// The fleet never said.
    Unanswered,
}

impl OpenOrder {
    pub(crate) const fn new(
        order_id: String,
        external_id: String,
        origin: String,
        destination: String,
    ) -> Self {
        Self {
            order_id,
            external_id,
            origin,
            destination,
            refused: Vec::new(),
            requests: 0,
            diversion: None,
        }
    }

    /// Hears that a withdrawal is refused, and is to ask for the payload to go elsewhere.
    /// `false` for one heard of before.
    ///
    /// The request is a new one, in place of any still waiting for an answer: where the site
    /// has a robot stop and wait once a withdrawal is refused, it waits for a word that comes
    /// after the last.
    pub(crate) fn hear_refused(&mut self, message_id: String) -> bool {
        if self.refused.contains(&message_id) {
            return false;
        }
        self.refused.push(message_id);
        self.ask(To::Away, 0);
        true
    }

    fn ask(&mut self, to: To, due_ms: u64) {
        self.requests += 1;
        self.diversion = Some(Diversion {
            message_id: format!("{}-to-{}", self.external_id, self.requests),
            to,
            sent: 0,
            due_ms,
        });
    }

    /// The request to send at `now_ms`, if one is due. `place` is where the scenario has
    /// such payloads go; `None` = back to where each came from. A request sent before goes
    /// where it did then, whatever the scenario says by now.
    pub(crate) fn request_due(
        &mut self,
        now_ms: u64,
        place: Option<&str>,
    ) -> Option<ChangeRequest> {
        let waiting = self.diversion.as_mut().filter(|d| d.due_ms <= now_ms)?;
        let destination = match &waiting.to {
            To::Place(place) => place.clone(),
            To::On => self.destination.clone(),
            To::Away => {
                let chosen = place.unwrap_or(&self.origin).to_owned();
                waiting.to = To::Place(chosen.clone());
                chosen
            }
        };
        waiting.sent += 1;
        waiting.due_ms = now_ms.saturating_add(wait_after(waiting.sent));
        Some(ChangeRequest {
            order_id: self.order_id.clone(),
            external_id: self.external_id.clone(),
            destination,
            message_id: waiting.message_id.clone(),
            goes_on: waiting.to == To::On,
        })
    }

    /// Takes in what came of `request`. `None` while it is to be sent again, and for a
    /// request that only had the payload go on to where it was going.
    ///
    /// A place the payload cannot go to is not asked for again, and the fleet is told
    /// to go on to where the payload was to go. For a robot that goes on by itself that
    /// changes nothing; one that waits for a word would stand there until a person came.
    pub(crate) fn hear_answer(
        &mut self,
        request: &ChangeRequest,
        answer: ChangeAnswer,
    ) -> Option<Settled> {
        let ours = |d: &&mut Diversion| d.message_id == request.message_id;
        let waiting = self.diversion.as_mut().filter(ours);
        let settled = match answer {
            ChangeAnswer::Accepted => {
                self.destination.clone_from(&request.destination);
                Settled::Changed
            }
            ChangeAnswer::Refused(why) => {
                let again = why.is_some_and(DestinationRefusal::may_clear);
                if again && waiting.as_ref()?.sent < CHANGE_SENDS {
                    return None;
                }
                Settled::Refused(why)
            }
            ChangeAnswer::Unanswered => {
                if waiting.as_ref()?.sent < CHANGE_SENDS {
                    return None;
                }
                Settled::Unanswered
            }
        };
        if waiting.is_some() {
            self.diversion = None;
            let elsewhere = matches!(settled, Settled::Refused(Some(why)) if why.is_of_the_place());
            if elsewhere && !request.goes_on {
                self.ask(To::On, 0);
            }
        }
        (!request.goes_on).then_some(settled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use DestinationRefusal::{
        Ended, HandoverStarted, NoRoute, NotConfirmedAboard, NotOneDrop, NotTakenIn, Unavailable,
        UnknownOrder,
    };

    fn order() -> OpenOrder {
        let [order_id, external_id] = ["o-1", "OSIM-1"].map(str::to_owned);
        OpenOrder::new(order_id, external_id, "P-1".to_owned(), "P-4".to_owned())
    }

    /// One whose withdrawal has just been refused.
    fn refused() -> OpenOrder {
        let mut order = order();
        assert!(order.hear_refused("c-1".to_owned()));
        order
    }

    /// Sends the request whenever it is due and answers it `answer`, until it is settled.
    /// Returns what settled it and each request with when it went out.
    fn ask_until_settled(
        order: &mut OpenOrder,
        answer: ChangeAnswer,
    ) -> (Settled, Vec<(u64, ChangeRequest)>) {
        let mut sent = Vec::new();
        for now_ms in (0..3_600_000).step_by(500) {
            let Some(request) = order.request_due(now_ms, None) else {
                continue;
            };
            let settled = order.hear_answer(&request, answer);
            sent.push((now_ms, request));
            if let Some(settled) = settled {
                return (settled, sent);
            }
        }
        panic!("not settled in an hour: {sent:?}");
    }

    #[test]
    fn a_refused_withdrawal_has_the_payload_go_to_the_place_or_back_to_its_origin() {
        assert_eq!(order().request_due(0, None), None, "nothing to ask");
        for (place, goes) in [(None, "P-1"), (Some("P-9"), "P-9")] {
            let request = refused().request_due(0, place).expect("due at once");
            assert_eq!(request.destination, goes);
            assert_eq!(request.external_id, "OSIM-1");
        }
    }

    /// The fleet tells of the last refusal again with every snapshot of the order.
    #[test]
    fn a_refusal_heard_again_asks_for_nothing_more() {
        let mut order = refused();
        let request = order.request_due(0, None).expect("due");
        assert!(!order.hear_refused("c-1".to_owned()));
        let changed = order.hear_answer(&request, ChangeAnswer::Accepted);
        assert_eq!(changed, Some(Settled::Changed));
        assert!(!order.hear_refused("c-1".to_owned()));
        assert_eq!(order.request_due(u64::MAX, None), None);
    }

    /// Where its answer was lost the fleet may have carried it out: it is the same request,
    /// to the same place though the scenario names another by now, that goes out again.
    #[test]
    fn a_request_whose_answer_is_lost_is_sent_again_as_it_was() {
        let mut order = refused();
        let first = order.request_due(0, None).expect("due");
        assert_eq!(order.hear_answer(&first, ChangeAnswer::Unanswered), None);
        assert_eq!(order.request_due(999, Some("P-9")), None, "not at once");
        let again = order.request_due(1_000, Some("P-9"));
        assert_eq!(again, Some(first));
    }

    /// Only what may clear is asked for again; each other reason ends it at the first answer.
    #[test]
    fn only_a_refusal_that_may_clear_is_asked_again() {
        for why in [UnknownOrder, Ended, HandoverStarted] {
            let mut order = refused();
            let answer = ChangeAnswer::Refused(Some(why));
            let (settled, sent) = ask_until_settled(&mut order, answer);
            assert_eq!(settled, Settled::Refused(Some(why)));
            assert_eq!(sent.len(), 1, "{why:?}");
            assert_eq!(order.request_due(u64::MAX, None), None, "{why:?}");
        }
        let (settled, sent) = ask_until_settled(&mut refused(), ChangeAnswer::Refused(None));
        assert_eq!((settled, sent.len()), (Settled::Refused(None), 1));
    }

    /// Asked again it is, a second after the first and ten seconds apart in the end, but not
    /// without end.
    #[test]
    fn asking_again_ends() {
        for answer in [
            ChangeAnswer::Refused(Some(NotTakenIn)),
            ChangeAnswer::Refused(Some(NotConfirmedAboard)),
            ChangeAnswer::Unanswered,
        ] {
            let mut order = refused();
            let (settled, sent) = ask_until_settled(&mut order, answer);
            assert_eq!(sent.len(), 30, "{answer:?}");
            let at: Vec<u64> = sent.iter().map(|(at, _)| *at).collect();
            assert_eq!(at[..6], [0, 1_000, 3_000, 7_000, 15_000, 25_000]);
            assert_eq!(at[29], 265_000);
            assert!(sent.iter().all(|(_, request)| *request == sent[0].1));
            let expected = match answer {
                ChangeAnswer::Refused(why) => Settled::Refused(why),
                _ => Settled::Unanswered,
            };
            assert_eq!(settled, expected);
            assert_eq!(order.request_due(u64::MAX, None), None);
        }
    }

    /// An origin that only hands payloads out does not take one back, on a site of one-way
    /// links no way may lead there, and an order of several steps cannot be sent elsewhere.
    /// The fleet is told once to go on to where the payload was to go, which is no change and
    /// is not counted.
    #[test]
    fn a_payload_that_cannot_go_elsewhere_goes_on() {
        for why in [Unavailable, NoRoute, NotOneDrop] {
            let mut order = refused();
            let back = order.request_due(0, None).expect("due");
            let no = ChangeAnswer::Refused(Some(why));
            let settled = order.hear_answer(&back, no);
            assert_eq!(settled, Some(Settled::Refused(Some(why))));

            let on = order.request_due(0, None).expect("due at once");
            assert_eq!(on.destination, "P-4", "{why:?}");
            assert!(on.goes_on);
            assert_ne!(on.message_id, back.message_id);
            assert_eq!(order.hear_answer(&on, no), None);
            assert_eq!(order.request_due(u64::MAX, None), None, "asked once");
        }
    }

    /// A robot that waits once a withdrawal is refused does so for each: the one refused after
    /// the payload was sent elsewhere is answered with a request of its own, and what comes of
    /// the one before does not end it.
    #[test]
    fn each_refused_withdrawal_has_a_request_of_its_own() {
        let mut order = refused();
        let first = order.request_due(0, None).expect("due");
        assert!(order.hear_refused("c-2".to_owned()));
        let changed = order.hear_answer(&first, ChangeAnswer::Accepted);
        assert_eq!(changed, Some(Settled::Changed));
        let second = order.request_due(0, None).expect("still to go out");
        assert_ne!(second.message_id, first.message_id);
        assert_eq!(second.destination, "P-1");
    }
}
