//! Reading the identifier of a payload a pick took on.
//!
//! The robot reads what the fleet asks it to and says what it read; which payload it
//! should have been is the fleet's to judge. A read that finds nothing is made again,
//! up to the tries the fleet asked for, and each has a time limit of its own, so a
//! reader that never answers ends the reading as one that found nothing would. See
//! ADR-115.

use std::time::Duration;

use probe_device::{IdSource, IdentificationCapability};
use probe_fleet_interface::{ScanRequest, ScanSource};
use probe_runtime::{IdentifierReader, ReadOutcome};

/// How long one read may take. A code reader answers within a second and gives up by
/// itself in about as long: one that has not by now does not answer.
pub const READ_LIMIT: Duration = Duration::from_secs(2);

/// How long after a read that found nothing the next one starts: the robot drives out
/// of the dock meanwhile, and a shake or a glare that hid the label passes.
pub const RETRY_AFTER: Duration = Duration::from_millis(300);

/// The most characters an identifier the robot reports may have. The fleet takes no
/// order naming a longer one, and a code can hold thousands, which would swell every
/// state frame that carries the reading.
pub const MAX_ID_CHARS: usize = 100;

/// How often the robot looks for a read's outcome.
const LOOK_EVERY: Duration = Duration::from_millis(20);

/// What became of reading a payload.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PayloadRead {
    /// The identifier read; `None` when it could not be.
    pub id: Option<String>,
    /// What it was read from; `None` when it was not, or the reader names a source the
    /// fleet has no word for.
    pub source: Option<ScanSource>,
    /// How many reads were made; 0 when the robot has nothing to read it with.
    pub tries: u32,
}

/// Reads with `reader` what `asked` asks for, until a read finds it or the tries are
/// spent. Returns `None` once `on_task` says the robot left the task.
///
/// Without a reader, or with one that reads none of the kinds asked for, the payload
/// is not read, at once.
pub async fn read(
    reader: Option<&mut IdentifierReader>,
    asked: &ScanRequest,
    on_task: impl Fn() -> bool,
) -> Option<PayloadRead> {
    let sources = asked
        .sources
        .iter()
        .fold(IdentificationCapability::empty(), |all, source| {
            all | capability_of(*source)
        });
    let Some(reader) = reader.filter(|reader| reader.capabilities().intersects(sources)) else {
        tracing::warn!(
            "payload scan: the robot has no reader for {:?}",
            asked.sources
        );
        return Some(PayloadRead::default());
    };
    let tries = u32::from(asked.tries.max(1));
    for made in 1..=tries {
        if made > 1 {
            tokio::time::sleep(RETRY_AFTER).await;
            if !on_task() {
                return None;
            }
        }
        reader.start(sources);
        let until = tokio::time::Instant::now() + READ_LIMIT;
        let outcome = loop {
            if !on_task() {
                return None;
            }
            let outcome = reader.outcome();
            if outcome.is_some() || tokio::time::Instant::now() >= until {
                break outcome;
            }
            tokio::time::sleep(LOOK_EVERY).await;
        };
        match outcome {
            Some(ReadOutcome::Found(code)) => {
                if let Some(id) = identifier(code.text()) {
                    return Some(PayloadRead {
                        id: Some(id.to_owned()),
                        source: source_of(code.source()),
                        tries: made,
                    });
                }
                tracing::warn!(
                    "payload scan: try {made} of {tries} read a code that is no identifier, {} \
                     characters long",
                    code.text().chars().count()
                );
            }
            Some(ReadOutcome::TooLong) => {
                tracing::warn!(
                    "payload scan: try {made} of {tries} read a code too long for an identifier"
                );
            }
            Some(ReadOutcome::Nothing) => {
                tracing::info!("payload scan: try {made} of {tries} found nothing");
            }
            None => tracing::warn!(
                "payload scan: try {made} of {tries} got no answer from the reader in {} ms",
                READ_LIMIT.as_millis()
            ),
        }
    }
    Some(PayloadRead {
        id: None,
        source: None,
        tries,
    })
}

/// The identifier in what a reader sent, without the control characters readers frame
/// a code with; `None` for one the fleet carries in no order: blank, over
/// [`MAX_ID_CHARS`], or with a control character inside. Cut short or cleaned, it
/// would name another payload.
fn identifier(raw: &str) -> Option<&str> {
    let id = raw.trim_matches(char::is_control);
    let named = !id.trim().is_empty()
        && id.chars().count() <= MAX_ID_CHARS
        && !id.chars().any(char::is_control);
    named.then_some(id)
}

/// What a reader must be able to read for `source`; nothing for a source this build
/// does not know.
fn capability_of(source: ScanSource) -> IdentificationCapability {
    match source {
        ScanSource::Qr => IdentificationCapability::QR_CODE,
        ScanSource::Barcode => IdentificationCapability::BARCODE,
        ScanSource::Rfid => IdentificationCapability::RFID,
        ScanSource::Nfc => IdentificationCapability::NFC,
        _ => IdentificationCapability::empty(),
    }
}

fn source_of(source: IdSource) -> Option<ScanSource> {
    match source {
        IdSource::QrCode => Some(ScanSource::Qr),
        IdSource::Barcode => Some(ScanSource::Barcode),
        IdSource::Rfid => Some(ScanSource::Rfid),
        IdSource::Nfc => Some(ScanSource::Nfc),
        IdSource::Custom(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use probe_device::{EntityId, IdentificationPort as _, ReadState, StubIdentification};
    use probe_runtime::identifier_reader::link;

    use super::*;

    const BARCODE: IdentificationCapability = IdentificationCapability::BARCODE;

    fn asked(tries: u8) -> ScanRequest {
        ScanRequest {
            sources: vec![ScanSource::Barcode],
            tries,
        }
    }

    /// Reads with a bar code reader whose reads end, one after the other, as `reads`
    /// says: with that label, or with nothing. One past the last never ends. Returns
    /// what was read and how long it took.
    async fn read_by(
        asked: &ScanRequest,
        reads: &'static [Option<&'static str>],
    ) -> (PayloadRead, Duration) {
        let (mut reader, mut device) = link(BARCODE);
        tokio::spawn(async move {
            let mut stub = StubIdentification::new("reader", BARCODE);
            let mut reads = reads.iter();
            loop {
                device.cycle(&mut stub);
                if stub.read_state() == ReadState::Reading
                    && let Some(found) = reads.next()
                {
                    stub.finish(found.map(|label| EntityId {
                        value: label.to_owned(),
                        source: IdSource::Barcode,
                        timestamp_ms: 0,
                    }));
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        });
        let began = tokio::time::Instant::now();
        let read = read(Some(&mut reader), asked, || true).await;
        (read.expect("the robot stays on the task"), began.elapsed())
    }

    #[tokio::test(start_paused = true)]
    async fn a_label_found_ends_the_reading_with_the_tries_it_took() {
        let (read, _) = read_by(&asked(3), &[Some("C-1")]).await;
        assert_eq!(
            read,
            PayloadRead {
                id: Some("C-1".to_owned()),
                source: Some(ScanSource::Barcode),
                tries: 1,
            }
        );
        let (read, _) = read_by(&asked(3), &[None, None, Some("C-1")]).await;
        assert_eq!((read.id.as_deref(), read.tries), (Some("C-1"), 3));
    }

    #[tokio::test(start_paused = true)]
    async fn a_label_never_found_is_not_read_once_the_tries_are_spent() {
        const FOUND: &[Option<&str>] = &[None, None, None, Some("late")];
        let (read, _) = read_by(&asked(3), FOUND).await;
        assert_eq!((read.id, read.source, read.tries), (None, None, 3));
        let (read, _) = read_by(&asked(0), FOUND).await;
        assert_eq!(
            (read.id, read.tries),
            (None, 1),
            "asked to read is read once"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_reader_that_never_answers_ends_the_reading_in_its_time() {
        let (read, took) = read_by(&asked(3), &[]).await;
        assert_eq!((read.id, read.tries), (None, 3));
        let most = 3 * READ_LIMIT + 2 * RETRY_AFTER;
        assert!(
            took >= most && took < most + Duration::from_secs(1),
            "{took:?}"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_robot_off_the_task_reads_on_no_more() {
        let (mut reader, _device) = link(BARCODE);
        let looks = AtomicU32::new(0);
        let on_task = || looks.fetch_add(1, Ordering::Relaxed) < 5;
        let began = tokio::time::Instant::now();
        assert_eq!(read(Some(&mut reader), &asked(3), on_task).await, None);
        assert!(began.elapsed() < READ_LIMIT);
    }

    /// The robot leaves the task as it waits to read again: it asks for no other read.
    #[tokio::test(start_paused = true)]
    async fn a_robot_that_leaves_between_two_reads_starts_no_other() {
        let (mut reader, mut device) = link(BARCODE);
        let reads = std::sync::Arc::new(AtomicU32::new(0));
        let made = std::sync::Arc::clone(&reads);
        tokio::spawn(async move {
            let mut stub = StubIdentification::new("reader", BARCODE);
            loop {
                device.cycle(&mut stub);
                if stub.read_state() == ReadState::Reading {
                    made.fetch_add(1, Ordering::Relaxed);
                    stub.finish(None);
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        });
        let left = tokio::time::Instant::now() + RETRY_AFTER / 2;
        let on_task = || tokio::time::Instant::now() < left;
        assert_eq!(read(Some(&mut reader), &asked(3), on_task).await, None);
        tokio::time::sleep(READ_LIMIT).await;
        assert_eq!(reads.load(Ordering::Relaxed), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn what_the_robot_cannot_read_is_not_read_at_once() {
        let (mut reader, _device) = link(BARCODE);
        let tag = ScanRequest {
            sources: vec![ScanSource::Rfid],
            tries: 3,
        };
        let nothing = ScanRequest {
            sources: Vec::new(),
            tries: 3,
        };
        let began = tokio::time::Instant::now();
        for (fitted, asked) in [(true, &tag), (true, &nothing), (false, &asked(3))] {
            let reader = Some(&mut reader).filter(|_| fitted);
            assert_eq!(
                read(reader, asked, || true).await,
                Some(PayloadRead::default())
            );
        }
        assert_eq!(began.elapsed(), Duration::ZERO);
    }

    #[test]
    fn only_what_an_order_could_name_is_an_identifier() {
        for (raw, id) in [
            ("C-1", Some("C-1")),
            ("\u{2}C-1\r\n", Some("C-1")),
            (" C-1", Some(" C-1")),
            ("", None),
            ("\r\n", None),
            ("  ", None),
            ("C\t1", None),
        ] {
            assert_eq!(identifier(raw), id, "{raw:?}");
        }
        let longest = "7".repeat(MAX_ID_CHARS);
        assert_eq!(identifier(&longest), Some(longest.as_str()));
        assert_eq!(identifier(&format!("{longest}7")), None);
    }
}
