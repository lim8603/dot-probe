//! Alarm management for Probe.
//!
//! Tracks active alarms, handles debounced state transitions, and
//! provides timeout-based auto-clearing.
//!
//! Uses [`AlarmGrade`](probe_robot::AlarmGrade) as the unified severity
//! enum across the system.

mod alarm;
mod manager;

pub use alarm::{Alarm, AlarmCode};
pub use manager::AlarmManager;
