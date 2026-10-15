//! What a payload sensor last read, shared with the robot's work at equipment.
//!
//! The sensor's device thread writes it after every read; the work reads it when it
//! judges a transfer without signals. One atomic carries the reading, so neither
//! side waits on the other. A sensor that falls silent reads as no reading, so the
//! work never judges by a value the sensor no longer stands behind. See ADR-085.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

const NONE: u8 = 0;
const EMPTY: u8 = 1;
const LOADED: u8 = 2;

/// What a payload sensor last read. Clones read the same sensor.
#[derive(Debug, Clone, Default)]
pub struct PayloadReading {
    value: Arc<AtomicU8>,
}

impl PayloadReading {
    /// `Some(true)` for a payload there, `Some(false)` for none, `None` before the
    /// first read, when the sensor cannot tell, or once it has fallen silent.
    #[must_use]
    pub fn payload(&self) -> Option<bool> {
        match self.value.load(Ordering::Acquire) {
            EMPTY => Some(false),
            LOADED => Some(true),
            _ => None,
        }
    }

    pub(crate) fn store(&self, payload: Option<bool>) {
        let value = match payload {
            None => NONE,
            Some(false) => EMPTY,
            Some(true) => LOADED,
        };
        self.value.store(value, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reading_carries_each_value_and_clones_share_it() {
        let reading = PayloadReading::default();
        let seen = reading.clone();
        assert_eq!(seen.payload(), None);
        for value in [Some(true), Some(false), None] {
            reading.store(value);
            assert_eq!(seen.payload(), value);
        }
    }
}
