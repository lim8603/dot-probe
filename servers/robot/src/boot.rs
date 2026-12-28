//! What this run of the robot server is: a boot id new on every start, and the
//! local time zone it found.
//!
//! The fleet tells a reconnect apart from a restart by the boot id, and keeps a
//! robot out of work while its clock is off; both arrive in the robot's
//! announcement. Logs carry UTC only, so the offset is written once at start for
//! a reader to turn them into local time; the state frame reports the offset in
//! use when it is sent ([`local_offset`]). See ADR-088.

use chrono::{FixedOffset, Local, Offset};
use uuid::Uuid;

/// This run of the robot server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Boot {
    /// New on every start. Nothing survives a restart under it.
    pub id: Uuid,
    /// The local offset from UTC at start, as the operating system's time zone
    /// gave it then.
    pub utc_offset: FixedOffset,
}

impl Boot {
    /// A new boot, starting now.
    #[must_use]
    pub fn start() -> Self {
        Self {
            id: Uuid::new_v4(),
            utc_offset: local_offset(),
        }
    }
}

/// The local offset from UTC now, as the operating system's time zone gives it.
#[must_use]
pub fn local_offset() -> FixedOffset {
    Local::now().offset().fix()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_start_is_a_new_boot() {
        let (a, b) = (Boot::start(), Boot::start());
        assert_ne!(a.id, b.id);
        assert_eq!(a.utc_offset, b.utc_offset);
    }
}
