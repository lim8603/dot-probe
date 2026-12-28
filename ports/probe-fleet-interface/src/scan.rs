//! Reading which payload a robot took on: what a pick asks the robot to read and
//! what the robot reports of it. The fleet names no identifier it expects: the
//! robot says what it read and the fleet judges it. See ADR-115.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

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
