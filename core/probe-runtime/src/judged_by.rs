//! What the real-time loops judge the robot by that may change while they run.
//!
//! The safety loop and the control loop grade the same alarms, each on its own thread, so
//! both read one value and never a table of their own. It is plain data, copied whole
//! ([`crate::exchange`]): a loop takes a new one with no lock, and nothing of the old one
//! is left to free.
//!
//! The two loops take a new value within a cycle of each other, not at one instant.
//! Whoever changes it does so while the robot stands with no work, and no alarm it grades
//! worse is raised. See ADR-079 and ADR-088.

use probe_robot::{AlarmTable, BatteryTemperatureLimits};

use crate::exchange::{BroadcastHandle, BroadcastWriter};

/// See the module.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct JudgedBy {
    /// How this model grades its alarms.
    pub alarm_table: AlarmTable,
    /// The cell temperatures the battery is judged by.
    pub battery_temperature: BatteryTemperatureLimits,
    /// The drive slows the robot without feeding the pack.
    pub brakes_without_regen: bool,
}

/// Changes what the loops judge by: the one writer of it.
pub struct Judge(BroadcastWriter<JudgedBy>);

impl Judge {
    /// One to write what `loops` loops read, which judge by `by` until told otherwise.
    #[must_use]
    pub fn new(by: JudgedBy, loops: usize) -> Self {
        Self(crate::exchange::broadcast(by, loops))
    }

    /// Has the loops judge the robot by `by` from their next cycle on.
    pub fn judge_by(&mut self, by: JudgedBy) {
        if self.0.handle().peek() != by {
            self.0.publish(by);
        }
    }

    pub(crate) fn handle(&self) -> BroadcastHandle<JudgedBy> {
        self.0.handle()
    }
}

impl std::fmt::Debug for Judge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Judge").finish_non_exhaustive()
    }
}

/// Reads what the loops judge by now, for whoever has to grade as they do.
#[derive(Clone)]
pub struct Judged(BroadcastHandle<JudgedBy>);

impl Judged {
    pub(crate) const fn new(handle: BroadcastHandle<JudgedBy>) -> Self {
        Self(handle)
    }

    /// One that never changes from `by`, for a reader with no loops running.
    #[must_use]
    pub fn fixed(by: JudgedBy) -> Self {
        Self(Judge::new(by, 1).handle())
    }

    #[must_use]
    pub fn now(&self) -> JudgedBy {
        self.0.peek()
    }
}
