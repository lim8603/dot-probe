//! A reader of payload identifiers (bar codes, tags), shared between its device
//! thread and the robot's work that asks it to read.
//!
//! The work holds an [`IdentifierReader`]: it starts a read and looks for that
//! read's outcome, both without waiting on the device. The device thread, after
//! every cycle, hands the device a read asked for since and tells the outcome of
//! the one under way. Both sides hand over the latest value only, with no lock.
//! Each read has a number, so the outcome of an earlier one is never taken for the
//! one asked for last. A silent reader gives no outcome: how long to wait is the
//! work's to say. See ADR-115.

use probe_device::{EntityId, IdSource, IdentificationCapability, IdentificationPort, ReadState};

use crate::exchange::{LatestReader, LatestWriter, latest};

/// The longest code the device thread hands over, in bytes: several times what any
/// payload identifier takes.
pub const CODE_BYTES: usize = 512;

/// A code a reader read.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Code {
    bytes: [u8; CODE_BYTES],
    len: usize,
    source: IdSource,
}

impl Code {
    /// The code in `read`; `None` for one over [`CODE_BYTES`].
    fn of(read: &EntityId) -> Option<Self> {
        let text = read.value.as_bytes();
        let mut bytes = [0; CODE_BYTES];
        bytes.get_mut(..text.len())?.copy_from_slice(text);
        Some(Self {
            bytes,
            len: text.len(),
            source: read.source,
        })
    }

    /// What it says.
    #[must_use]
    pub fn text(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len]).unwrap_or_default()
    }

    /// What it was read from.
    #[must_use]
    pub const fn source(&self) -> IdSource {
        self.source
    }
}

impl std::fmt::Debug for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Code")
            .field(&self.text())
            .field(&self.source)
            .finish()
    }
}

/// How a read ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(
    clippy::large_enum_variant,
    reason = "a boxed code would allocate on the device thread"
)]
pub enum ReadOutcome {
    Found(Code),
    /// A code over [`CODE_BYTES`] was found.
    TooLong,
    /// The reader gave up without finding a label or tag.
    Nothing,
}

/// A read asked for. Numbers start at 1; 0 asks for none.
#[derive(Debug, Clone, Copy)]
struct Ask {
    number: u64,
    sources: IdentificationCapability,
}

/// How the read `number` ended; `None` before the first did.
#[derive(Debug, Clone, Copy)]
struct Answer {
    number: u64,
    outcome: Option<ReadOutcome>,
}

/// The work's end of a reader.
pub struct IdentifierReader {
    asks: LatestWriter<Ask>,
    answers: LatestReader<Answer>,
    /// The number of the read asked for last.
    asked: u64,
    capabilities: IdentificationCapability,
}

impl std::fmt::Debug for IdentifierReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IdentifierReader")
            .field("capabilities", &self.capabilities)
            .finish_non_exhaustive()
    }
}

impl IdentifierReader {
    /// What the reader can read.
    #[must_use]
    pub const fn capabilities(&self) -> IdentificationCapability {
        self.capabilities
    }

    /// Asks for one read for a label or tag of `sources`, in place of any under way.
    pub fn start(&mut self, sources: IdentificationCapability) {
        self.asked += 1;
        self.asks.publish(Ask {
            number: self.asked,
            sources,
        });
    }

    /// How the read asked for last ended; `None` while it is under way.
    pub fn outcome(&mut self) -> Option<ReadOutcome> {
        let answer = self.answers.read();
        answer.outcome.filter(|_| answer.number == self.asked)
    }
}

/// The device thread's end.
pub struct ReaderDevice {
    asks: LatestReader<Ask>,
    answers: LatestWriter<Answer>,
    /// The read the device was handed last.
    handed: u64,
    /// The read whose outcome was told last.
    told: u64,
}

/// Both ends of a reader that can read `capabilities`.
#[must_use]
pub fn link(capabilities: IdentificationCapability) -> (IdentifierReader, ReaderDevice) {
    let (asks, asked) = latest(Ask {
        number: 0,
        sources: IdentificationCapability::empty(),
    });
    let (told, answers) = latest(Answer {
        number: 0,
        outcome: None,
    });
    (
        IdentifierReader {
            asks,
            answers,
            asked: 0,
            capabilities,
        },
        ReaderDevice {
            asks: asked,
            answers: told,
            handed: 0,
            told: 0,
        },
    )
}

impl ReaderDevice {
    /// Hands `reader` a read asked for since the last cycle, or tells the outcome of
    /// the one it was handed.
    pub fn cycle<D: IdentificationPort + ?Sized>(&mut self, reader: &mut D) {
        let ask = self.asks.read();
        if ask.number != self.handed {
            self.handed = ask.number;
            reader.start_read(ask.sources);
        } else if self.told != self.handed && reader.read_state() == ReadState::Done {
            self.told = self.handed;
            let outcome = reader.latest_id().map_or(ReadOutcome::Nothing, |id| {
                Code::of(id).map_or(ReadOutcome::TooLong, ReadOutcome::Found)
            });
            self.answers.publish(Answer {
                number: self.told,
                outcome: Some(outcome),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use probe_device::StubIdentification;

    use super::*;

    const BARCODE: IdentificationCapability = IdentificationCapability::BARCODE;

    fn label(value: &str) -> EntityId {
        EntityId {
            value: value.into(),
            source: IdSource::Barcode,
            timestamp_ms: 7,
        }
    }

    #[test]
    fn a_read_asked_for_reaches_the_device_and_its_outcome_the_work() {
        let (mut reader, mut device) = link(BARCODE);
        let mut stub = StubIdentification::new("reader", BARCODE);
        device.cycle(&mut stub);
        assert_eq!(stub.asked(), None, "nothing is read unasked");
        assert_eq!(reader.outcome(), None);

        reader.start(IdentificationCapability::all());
        device.cycle(&mut stub);
        assert_eq!(stub.asked(), Some(BARCODE));
        device.cycle(&mut stub);
        assert_eq!(reader.outcome(), None, "under way");
        stub.finish(Some(label("C-1")));
        device.cycle(&mut stub);
        let Some(ReadOutcome::Found(code)) = reader.outcome() else {
            panic!("a label was found: {:?}", reader.outcome());
        };
        assert_eq!((code.text(), code.source()), ("C-1", IdSource::Barcode));

        reader.start(BARCODE);
        assert_eq!(reader.outcome(), None, "the read before is not this one");
        device.cycle(&mut stub);
        stub.finish(None);
        device.cycle(&mut stub);
        assert_eq!(reader.outcome(), Some(ReadOutcome::Nothing));
        assert_eq!(reader.outcome(), Some(ReadOutcome::Nothing), "it stands");
    }

    /// A read given up on may end after the next was asked for: its outcome is not the
    /// next one's.
    #[test]
    fn a_late_outcome_is_not_taken_for_the_next_read() {
        let (mut reader, mut device) = link(BARCODE);
        let mut stub = StubIdentification::new("reader", BARCODE);
        reader.start(BARCODE);
        device.cycle(&mut stub);
        stub.finish(Some(label("late")));
        device.cycle(&mut stub);
        reader.start(BARCODE);
        assert_eq!(reader.outcome(), None, "told before the next was asked for");
        stub.finish(Some(label("later")));
        device.cycle(&mut stub);
        device.cycle(&mut stub);
        assert_eq!(
            reader.outcome(),
            None,
            "ended before the next was handed on"
        );
    }

    #[test]
    fn a_code_too_long_to_hand_over_is_told_as_one() {
        let (mut reader, mut device) = link(BARCODE);
        let mut stub = StubIdentification::new("reader", BARCODE);
        for (length, fits) in [(CODE_BYTES, true), (CODE_BYTES + 1, false)] {
            reader.start(BARCODE);
            device.cycle(&mut stub);
            stub.finish(Some(label(&"7".repeat(length))));
            assert_no_alloc::assert_no_alloc(|| device.cycle(&mut stub));
            match reader.outcome() {
                Some(ReadOutcome::Found(code)) => {
                    assert_eq!((code.text().len(), fits), (length, true));
                }
                outcome => assert_eq!((outcome, fits), (Some(ReadOutcome::TooLong), false)),
            }
        }
    }
}
