//! Payload exposure deadlines — the maximum time a payload type may stay
//! exposed before its order is judged overdue.
//!
//! A transport order carries a `payload_type` (`OrderIntent::Transport`). Some
//! payloads spoil, cool, or breach a quality window if they ride too long — a
//! property of the **payload type**, not of any one order, so it lives in
//! payload master data (Solution's `payloads` table) and is delivered here at
//! `InitFleet` alongside the robot roster and job templates. The fleet reads it
//! the same way it reads those: master data **delivered, not authored here**.
//!
//! A payload type absent from this registry has **no deadline** — the honest
//! reading of "the master data set no exposure limit". Only types that declare
//! one are delivered (the wire omits the unlimited ones), so a lookup miss and
//! "unlimited" are the same answer, which is what [`max_exposure_secs`] returns
//! `None` for.
//!
//! [`max_exposure_secs`]: PayloadDeadlines::max_exposure_secs

use std::collections::HashMap;

/// Per-payload-type maximum exposure time (seconds), delivered at `InitFleet`
/// and again by `SyncFleet` whenever master data changes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PayloadDeadlines {
    /// `payload_type` → maximum exposure time in seconds. A type not present
    /// has no deadline.
    limits: HashMap<String, u64>,
}

impl PayloadDeadlines {
    /// An empty registry — every payload type is unlimited until delivery.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Build from `(payload_type, max_exposure_secs)` pairs. A repeated type
    /// keeps the last, matching `HashMap` — delivery is a whole snapshot, not a
    /// merge, the same discipline the roster and templates follow.
    pub fn from_pairs<I>(pairs: I) -> Self
    where
        I: IntoIterator<Item = (String, u64)>,
    {
        Self {
            limits: pairs.into_iter().collect(),
        }
    }

    /// Number of payload types with a declared deadline.
    #[must_use]
    pub fn len(&self) -> usize {
        self.limits.len()
    }

    /// Whether no payload type declares a deadline.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.limits.is_empty()
    }

    /// The maximum exposure time for `payload_type`, or `None` when the type
    /// declares none (its order is never judged overdue on exposure).
    #[must_use]
    pub fn max_exposure_secs(&self, payload_type: &str) -> Option<u64> {
        self.limits.get(payload_type).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_registry_gives_every_type_no_deadline() {
        let d = PayloadDeadlines::new();
        assert!(d.is_empty());
        assert_eq!(d.max_exposure_secs("tote"), None);
    }

    #[test]
    fn a_declared_type_reports_its_limit_and_others_none() {
        let d = PayloadDeadlines::from_pairs([("wafer".to_owned(), 300), ("foup".to_owned(), 900)]);
        assert_eq!(d.len(), 2);
        assert_eq!(d.max_exposure_secs("wafer"), Some(300));
        assert_eq!(d.max_exposure_secs("foup"), Some(900));
        // A type with no declared limit is unlimited, not zero.
        assert_eq!(d.max_exposure_secs("tote"), None);
    }

    /// Delivery is a whole snapshot — a repeated type keeps the last value, so a
    /// re-`InitFleet` cannot leave two limits for one type.
    #[test]
    fn a_repeated_type_keeps_the_last_value() {
        let d =
            PayloadDeadlines::from_pairs([("wafer".to_owned(), 300), ("wafer".to_owned(), 120)]);
        assert_eq!(d.len(), 1);
        assert_eq!(d.max_exposure_secs("wafer"), Some(120));
    }
}
