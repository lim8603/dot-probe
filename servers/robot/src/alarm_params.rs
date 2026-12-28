//! The numbers and names behind the robot's raised alarms that the fleet reads:
//! what raised one, filled into the console's words for its code.
//!
//! The raised alarms themselves stay a bit per code on the real-time path, which
//! allocates nothing; their params live here, off it. Only work off the real-time
//! path writes them, each time before it raises its code, and the state frame
//! reads them for the codes it reports. A code's params stand once its alarm
//! clears, as a code not raised is not reported: dropping them as it clears would
//! leave the alarm standing without them until the real-time loop takes its bit
//! down. A code the real-time loops raise reports none. See ADR-079.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};

use probe_robot::AlarmCode;

/// Each alarm code's params, shared between the work that raises the code and
/// the state frame. Cloning shares the same table.
#[derive(Debug, Clone, Default)]
pub struct AlarmParams {
    by_code: Arc<Mutex<HashMap<AlarmCode, BTreeMap<String, String>>>>,
}

impl AlarmParams {
    /// Sets `code`'s params, in place of any it had.
    pub fn set(&self, code: AlarmCode, params: BTreeMap<String, String>) {
        self.held().insert(code, params);
    }

    /// `code`'s params; empty when it has none.
    #[must_use]
    pub fn of(&self, code: AlarmCode) -> BTreeMap<String, String> {
        self.held().get(&code).cloned().unwrap_or_default()
    }

    /// The table, whatever a writer that panicked left in it: params only add
    /// words to an alarm, and a stale one is better than none.
    fn held(&self) -> MutexGuard<'_, HashMap<AlarmCode, BTreeMap<String, String>>> {
        self.by_code
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_robot::alarm::codes;

    #[test]
    fn a_code_s_params_are_the_last_set_and_shared_by_clones() {
        let params = AlarmParams::default();
        let shared = params.clone();
        assert!(params.of(codes::RT_TICKS_LATE).is_empty());
        shared.set(
            codes::RT_TICKS_LATE,
            BTreeMap::from([("window_s".to_owned(), "10".to_owned())]),
        );
        assert_eq!(params.of(codes::RT_TICKS_LATE)["window_s"], "10");
        params.set(codes::RT_TICKS_LATE, BTreeMap::new());
        assert!(shared.of(codes::RT_TICKS_LATE).is_empty());
        assert!(params.of(codes::HOST_MEMORY_DANGER).is_empty(), "per code");
    }
}
