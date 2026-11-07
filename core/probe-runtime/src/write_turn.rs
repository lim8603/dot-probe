//! Which request a device's sample answers.
//!
//! A device answers late: what the robot asks of it shows in a sample only a cycle
//! or two later, and the samples in between show the device as it was before the
//! request. A value compared with a value cannot tell the two apart, least of all
//! when a request goes back to a value it asked for before. So each request carries
//! a turn, a number its owner raises whenever what it asks for changes
//! ([`RequestTurns`]), and the device thread stamps each sample with the latest
//! turn written before the sample was read. A sample confirms a
//! request only when its stamp has reached the request's turn
//! ([`WriteTurn::answers`]).
//!
//! The stamp says the request was on the wire before the read, nothing about how
//! long the device behind it takes to act on it: a device with a reaction time of
//! its own still needs that time added by whoever judges its answer. See ADR-108.

/// A request's place in the order its owner asked for them: a later request has a
/// larger turn. Turn zero is what a device stands with before anything was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct WriteTurn(u64);

impl WriteTurn {
    /// Whether a sample stamped `self` was read after request `asked` was written,
    /// and so may confirm it. A later request's stamp confirms every earlier one.
    #[must_use]
    pub fn answers(self, asked: Self) -> bool {
        self >= asked
    }

    /// The `n`-th request's turn: for an owner that counts its requests itself, as a
    /// fake device in a test does.
    #[must_use]
    pub const fn nth(n: u64) -> Self {
        Self(n)
    }

    /// The turn's number: how many requests up to and including it.
    pub(crate) const fn get(self) -> u64 {
        self.0
    }
}

/// The owner's end: numbers what it asks of a device, a new turn for each change.
///
/// Asking for the same thing again keeps its turn, so an owner that restates its
/// request every cycle does not push its confirmation away.
#[derive(Debug, Clone, Copy)]
pub struct RequestTurns<T> {
    last: Option<T>,
    turn: WriteTurn,
}

impl<T> Default for RequestTurns<T> {
    fn default() -> Self {
        Self {
            last: None,
            turn: WriteTurn::default(),
        }
    }
}

impl<T: Copy + PartialEq> RequestTurns<T> {
    /// The turn of `request`: the last one's if it asks the same, a new one if not.
    /// The first request always takes a new turn, as nothing confirms it yet.
    pub fn ask(&mut self, request: T) -> WriteTurn {
        if self.last != Some(request) {
            self.last = Some(request);
            self.turn = WriteTurn(self.turn.0 + 1);
        }
        self.turn
    }

    /// The turn of the latest request; zero before the first.
    #[must_use]
    pub fn asked(&self) -> WriteTurn {
        self.turn
    }
}

/// The device thread's end: which turn each read answers.
///
/// The device thread reads, then writes, then hands the sample over and stages the
/// latest request for the next write. A request staged at one hand-over goes out
/// with the next cycle's write, which comes after that cycle's read, so the first
/// read that follows it is the one after that: two hand-overs on. Hand-overs come
/// only after a cycle whose read and write both succeeded, so the count holds
/// across failed cycles and reconnects.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct WriteTurns {
    /// Staged at the last hand-over, written by the write just done.
    staged: WriteTurn,
    /// Written by the write before the read just done.
    written: WriteTurn,
}

impl WriteTurns {
    /// At a hand-over, with `staged` staged for the next write: the turn the read
    /// just done answers.
    pub(crate) fn cycle(&mut self, staged: WriteTurn) -> WriteTurn {
        let answers = self.written;
        self.written = self.staged;
        self.staged = staged;
        answers
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_is_new_only_when_the_request_changes() {
        let mut turns = RequestTurns::default();
        assert_eq!(turns.asked(), WriteTurn(0));
        let first = turns.ask(3_u8);
        assert_eq!(turns.ask(3), first, "the same request keeps its turn");
        let second = turns.ask(5);
        let back = turns.ask(3);
        assert!(
            first < second && second < back,
            "going back is a new request"
        );
        assert_eq!(turns.asked(), back);
    }

    #[test]
    fn a_read_answers_the_request_staged_two_hand_overs_before() {
        let mut device = WriteTurns::default();
        assert_eq!(device.cycle(WriteTurn(1)), WriteTurn(0), "staged now");
        assert_eq!(
            device.cycle(WriteTurn(1)),
            WriteTurn(0),
            "written after this read"
        );
        assert_eq!(
            device.cycle(WriteTurn(2)),
            WriteTurn(1),
            "read after it was written"
        );
        assert_eq!(device.cycle(WriteTurn(2)), WriteTurn(1));
        assert_eq!(device.cycle(WriteTurn(2)), WriteTurn(2));
    }

    #[test]
    fn a_stamp_confirms_its_own_turn_and_every_earlier_one() {
        assert!(WriteTurn(4).answers(WriteTurn(4)));
        assert!(WriteTurn(4).answers(WriteTurn(2)));
        assert!(!WriteTurn(3).answers(WriteTurn(4)));
    }
}
