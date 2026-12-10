//! A robot's lifetime counters as it reports them: the newest row of its report
//! chain. See ADR-091.

use uuid::Uuid;

/// What a row of a robot's report chain records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CounterRowKind {
    /// The values as the robot committed them.
    Report,
    /// A part was replaced: the old part keeps its count.
    PartReplaced,
    /// The values at this moment became the baseline.
    Baseline,
    /// The robot's copy from elsewhere was added to what this store counted.
    Restored,
    /// A kind this build does not know, by its number: a newer robot's row is
    /// still kept as it came.
    Other(i32),
}

impl CounterRowKind {
    /// The name the fleet stores the kind under.
    #[must_use]
    pub fn as_str(self) -> std::borrow::Cow<'static, str> {
        match self {
            Self::Report => "report".into(),
            Self::PartReplaced => "part_replaced".into(),
            Self::Baseline => "baseline".into(),
            Self::Restored => "restored".into(),
            Self::Other(n) => format!("kind_{n}").into(),
        }
    }
}

/// The newest row of a robot's report chain, as the robot sent it.
///
/// The fleet keeps it as a copy and judges nothing by it: the robot counts and
/// keeps the whole chain, and the Solution checks the chain. `body` is the
/// robot's encoding of the counters and `hash` its SHA-256; both are kept as the
/// bytes that came, never encoded again, so the hash still checks against them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RobotCounters {
    /// Taken from the channel the row came on, not from what the robot wrote.
    pub robot_id: Uuid,
    /// The row's number in the robot's chain; it only rises while the robot's
    /// store lives.
    pub seq: u64,
    /// What the row records.
    pub kind: CounterRowKind,
    /// The robot's encoding of the counters.
    pub body: Vec<u8>,
    /// The SHA-256 of `body`.
    pub hash: Vec<u8>,
}

/// A command on a robot's lifetime counters. The robot keeps the counters, so
/// what the fleet or the Solution needs of them beyond the newest row it asks
/// the robot for. See ADR-091.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CountersCommand {
    /// The report chain's rows after `seq`, oldest first, at most `limit` of them;
    /// `limit` 0 = as many as the robot gives in one reply. Fills a gap in the
    /// chain a reader holds.
    ChainAfter { seq: u64, limit: u32 },
    /// The part fitted under `name` was replaced, by one of `serial` when people
    /// know it: the old part keeps what it counted and the new one counts from
    /// zero.
    ///
    /// The robot carries `request_id` out once; sent again, it answers with the
    /// rows it made the first time. The id is the asker's, kept across its
    /// retries, so an answer lost on the way does not replace the part twice.
    ReplacePart {
        request_id: String,
        name: String,
        serial: Option<String>,
    },
    /// The values at this moment become the baseline, the factory's "since
    /// delivery". Carried out once per `request_id`, as [`Self::ReplacePart`] is.
    SetBaseline { request_id: String },
    /// The robot's counters as kept elsewhere before this controller: `head` is
    /// the last row the Solution holds of the robot's chain before it, and
    /// `first_hash` that chain's row 1 hash when held, `chain_id` that chain's
    /// identity when the asker knows it (empty when not). A store whose own chain
    /// is only its own start adds the copy to what it counted and goes on from
    /// `head`. Carried out once per `request_id`, as [`Self::ReplacePart`] is.
    Restore {
        request_id: String,
        head: RobotCounters,
        first_hash: Option<Vec<u8>>,
        chain_id: String,
    },
}

impl CountersCommand {
    /// The asker's id of a command that writes chain rows; `None` for one that
    /// only reads, which the adapter names itself.
    #[must_use]
    pub fn request_id(&self) -> Option<&str> {
        match self {
            Self::ChainAfter { .. } => None,
            Self::ReplacePart { request_id, .. }
            | Self::SetBaseline { request_id }
            | Self::Restore { request_id, .. } => Some(request_id),
        }
    }

    /// The software feature a robot announces when it answers this command.
    #[must_use]
    pub fn feature(&self) -> &'static str {
        use crate::handover::features;
        match self {
            Self::ChainAfter { .. } => features::COUNTERS_CHAIN_AFTER,
            Self::ReplacePart { .. } => features::COUNTERS_REPLACE_PART,
            Self::SetBaseline { .. } => features::COUNTERS_SET_BASELINE,
            Self::Restore { .. } => features::COUNTERS_RESTORE,
        }
    }
}

/// A robot's answer to a [`CountersCommand`].
///
/// The robot not answering at all is an [`AdapterError`](crate::AdapterError),
/// not one of these: a robot cannot say it is not connected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CountersAnswer {
    /// Carried out. For [`CountersCommand::ChainAfter`], `rows` are the rows
    /// oldest first and `more` says rows after the last one remain; for a command
    /// that writes, `rows` are the rows it made, oldest first, and `more` is false.
    Done {
        rows: Vec<RobotCounters>,
        more: bool,
    },
    /// The robot's software does not carry the command.
    Unsupported(String),
    /// The robot's store failed; the same command may succeed later.
    Failed(String),
    /// The command cannot be carried out as given, and sent again it never will:
    /// a part the robot does not count, or the serial of the part already fitted.
    Refused(String),
}
