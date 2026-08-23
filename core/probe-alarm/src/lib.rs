//! Alarm management for Probe.
//!
//! Tracks active alarms, handles debounced state transitions, and
//! provides timeout-based auto-clearing.
//!
//! Uses [`AlarmGrade`](probe_robot::AlarmGrade) as the unified severity
//! enum across the system.

mod alarm;
mod manager;

pub use alarm::{Alarm, AlarmCode, AlarmOrigin, AlarmRecovery};
pub use manager::{AlarmManager, AlarmTransition};
/// Severity grade — re-exported so consumers of the alarm store need not depend
/// on `probe-robot` directly just to name the grade an [`Alarm`] carries.
pub use probe_robot::AlarmGrade;
