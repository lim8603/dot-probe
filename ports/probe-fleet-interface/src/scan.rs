//! Reading which payload a robot took on: what a pick asks the robot to read and
//! what the robot reports of it. The fleet names no identifier it expects: the
//! robot says what it read and the fleet judges it. See ADR-115.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The most characters a payload's identifier may have: what the Solution keeps of a payload
/// instance's serial number.
pub const MAX_PAYLOAD_ID_CHARS: usize = 100;

/// The identifier of a payload in `raw`, without the blanks and control characters around it:
/// readers frame a code with them and label printers pad it. `Ok(None)` where nothing is
/// left, which names no payload.
///
/// Identifiers are compared letter for letter, so whatever says one goes through here (an
/// order, a person, a robot's reading and the registration of a unit): one that kept a blank
/// the others drop would name another payload.
///
/// # Errors
/// Why no payload can have it: over [`MAX_PAYLOAD_ID_CHARS`] characters, or a control
/// character inside. Cut short or cleaned, it would name another payload.
pub fn payload_identifier(raw: &str) -> Result<Option<&str>, &'static str> {
    let id = raw.trim_matches(|c: char| c.is_whitespace() || c.is_control());
    if id.chars().count() > MAX_PAYLOAD_ID_CHARS {
        return Err("payload_id is longer than 100 characters");
    }
    if id.chars().any(char::is_control) {
        return Err("payload_id holds a control character");
    }
    Ok(Some(id).filter(|id| !id.is_empty()))
}

/// A kind of label or tag that carries a payload's identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ScanSource {
    Qr,
    Barcode,
    Rfid,
    Nfc,
}

impl ScanSource {
    /// The source a payload type's label rule names; `None` for `none` and for a
    /// word this build does not know.
    #[must_use]
    pub fn from_word(word: &str) -> Option<Self> {
        match word {
            "qr" => Some(Self::Qr),
            "barcode" => Some(Self::Barcode),
            "rfid" => Some(Self::Rfid),
            "nfc" => Some(Self::Nfc),
            _ => None,
        }
    }
}

/// What a pick asks the robot to read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanRequest {
    /// The kinds of label or tag to read.
    pub sources: Vec<ScanSource>,
    /// How many readings to make before giving up.
    pub tries: u8,
}

/// When a payload was read, relative to taking it on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScanMoment {
    BeforeLoading,
    /// The payload sits on the robot. Also what a report that does not say reads
    /// as: the careful reading takes the payload to be aboard.
    #[default]
    Seated,
}

/// What a robot read of a payload's label or tag, for one try of one task. See
/// ADR-115.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanReport {
    /// The pick the reading belongs to.
    pub task_id: Uuid,
    /// That pick's try, as [`TaskSpec::attempt`](crate::TaskSpec::attempt) gave it.
    pub attempt: u32,
    /// The slot of the payload deck. `None` = the robot's one slot, or not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<String>,
    /// The identifier read. `None` = it could not be read, which says nothing
    /// about whether a payload is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// What it was read from; `None` = not said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<ScanSource>,
    /// How many readings were made; 0 = not said.
    #[serde(default)]
    pub tries: u32,
    #[serde(default)]
    pub moment: ScanMoment,
}

impl ScanReport {
    /// The report with its identifier, and the name of its slot, as [`payload_identifier`]
    /// takes them. What it refuses is none: the payload counts as one nobody could read.
    #[must_use]
    pub fn cleaned(&self) -> Self {
        let clean = |said: &Option<String>| {
            let id = payload_identifier(said.as_deref()?).ok()?;
            id.map(str::to_owned)
        };
        Self {
            slot: clean(&self.slot),
            id: clean(&self.id),
            ..self.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_identifier_is_what_is_left_of_a_code_without_its_padding() {
        let longest = "7".repeat(MAX_PAYLOAD_ID_CHARS);
        for (raw, id) in [
            ("C-1", Some("C-1")),
            ("\u{2} C-1 \r\n\0", Some("C-1")),
            ("C 1", Some("C 1")),
            (&format!("{longest}  "), Some(&*longest)),
            ("", None),
            (" \r\n ", None),
        ] {
            assert_eq!(payload_identifier(raw), Ok(id), "{raw:?}");
        }
        for raw in ["C\t1", "C\u{0}1", &format!("{longest}7")] {
            assert!(payload_identifier(raw).is_err(), "{raw:?}");
        }
    }
}
