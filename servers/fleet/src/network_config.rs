//! How far a robot may stand from the route network, and how far an idle one may
//! be moved onto a new network before a world swap.
//!
//! The host sets what a run starts with (`FLEET_OFF_GRAPH_SIZE_FACTOR`,
//! `FLEET_OFF_GRAPH_TOLERANCE_M`, `FLEET_WORLD_SWAP_PARK_LIMIT_M`), and each value
//! saved from the console replaces the host's, at later starts too. They are kept
//! in the fleet's own database, which a redundant pair replicates, and the next
//! tick goes by a change. See ADR-039.

use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use crate::fleet_core::{
    DEFAULT_OFF_GRAPH_SIZE_FACTOR, DEFAULT_OFF_GRAPH_TOLERANCE_M, DEFAULT_PARK_LIMIT_M,
};

/// Smallest factor accepted: half the longer side, a robot whose body still
/// reaches the network.
pub const MIN_SIZE_FACTOR: f64 = 0.5;

/// Largest factor accepted. A route is planned from the nearest node, so a robot
/// taken as on the network from farther away would cut across the floor to it.
pub const MAX_SIZE_FACTOR: f64 = 3.0;

/// Smallest distance accepted for a robot of unknown size, m. Tighter would take
/// localization error for a robot off the network.
pub const MIN_TOLERANCE_M: f64 = 0.3;

/// Largest distance accepted for a robot of unknown size, m, for the reason
/// [`MAX_SIZE_FACTOR`] gives.
pub const MAX_TOLERANCE_M: f64 = 3.0;

/// Shortest park limit accepted, m of route.
pub const MIN_PARK_LIMIT_M: f64 = 1.0;

/// Longest park limit accepted, m of route. The swap waits for every robot it
/// moves.
pub const MAX_PARK_LIMIT_M: f64 = 100.0;

/// A value outside its accepted range.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[error("{name} must be between {min} and {max}, got {got}")]
pub struct OutOfRange {
    /// The setting's key.
    pub name: &'static str,
    /// Smallest accepted.
    pub min: f64,
    /// Largest accepted.
    pub max: f64,
    /// What was given.
    pub got: f64,
}

/// The values a tick judges by.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NetworkLimits {
    /// Times a model's longer side a robot may stand from the network.
    pub off_graph_size_factor: f64,
    /// The same for a robot whose model has no size, m.
    pub off_graph_tolerance_m: f64,
    /// How far an idle robot may be moved before a world swap, m of route.
    pub world_swap_park_limit_m: f64,
}

impl Default for NetworkLimits {
    fn default() -> Self {
        Self {
            off_graph_size_factor: DEFAULT_OFF_GRAPH_SIZE_FACTOR,
            off_graph_tolerance_m: DEFAULT_OFF_GRAPH_TOLERANCE_M,
            world_swap_park_limit_m: DEFAULT_PARK_LIMIT_M,
        }
    }
}

/// The values an administrator chose, as stored; `None` = never chosen, and the
/// host's stands. The units are those of [`NetworkLimits`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct StoredNetwork {
    /// See [`NetworkLimits::off_graph_size_factor`].
    #[serde(default)]
    pub off_graph_size_factor: Option<f64>,
    /// See [`NetworkLimits::off_graph_tolerance_m`].
    #[serde(default)]
    pub off_graph_tolerance_m: Option<f64>,
    /// See [`NetworkLimits::world_swap_park_limit_m`].
    #[serde(default)]
    pub world_swap_park_limit_m: Option<f64>,
}

impl StoredNetwork {
    /// These values, with `earlier`'s where one is left out.
    #[must_use]
    pub fn or(self, earlier: Self) -> Self {
        Self {
            off_graph_size_factor: self.off_graph_size_factor.or(earlier.off_graph_size_factor),
            off_graph_tolerance_m: self.off_graph_tolerance_m.or(earlier.off_graph_tolerance_m),
            world_swap_park_limit_m: self
                .world_swap_park_limit_m
                .or(earlier.world_swap_park_limit_m),
        }
    }
}

/// Checks every value given against its range.
///
/// # Errors
///
/// [`OutOfRange`] for the first one outside it.
pub fn check(chosen: &StoredNetwork) -> Result<(), OutOfRange> {
    for (name, got, min, max) in [
        (
            "off_graph_size_factor",
            chosen.off_graph_size_factor,
            MIN_SIZE_FACTOR,
            MAX_SIZE_FACTOR,
        ),
        (
            "off_graph_tolerance_m",
            chosen.off_graph_tolerance_m,
            MIN_TOLERANCE_M,
            MAX_TOLERANCE_M,
        ),
        (
            "world_swap_park_limit_m",
            chosen.world_swap_park_limit_m,
            MIN_PARK_LIMIT_M,
            MAX_PARK_LIMIT_M,
        ),
    ] {
        if let Some(got) = got.filter(|got| !(min..=max).contains(got)) {
            return Err(OutOfRange {
                name,
                min,
                max,
                got,
            });
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, Default)]
struct Values {
    host: NetworkLimits,
    saved: StoredNetwork,
}

/// The live values, shared by the REST surface that writes them and the tick
/// that reads them.
#[derive(Debug, Default)]
pub struct NetworkConfig {
    values: Mutex<Values>,
}

impl NetworkConfig {
    fn values(&self) -> MutexGuard<'_, Values> {
        self.values.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The off-graph values the host gave its run, without the range check. A
    /// saved one stands over its own.
    pub fn set_host_off_graph(&self, tolerance_m: f64, size_factor: f64) {
        let mut values = self.values();
        values.host.off_graph_tolerance_m = tolerance_m;
        values.host.off_graph_size_factor = size_factor;
    }

    /// The park limit the host gave its run, as
    /// [`set_host_off_graph`](Self::set_host_off_graph).
    pub fn set_host_park_limit(&self, limit_m: f64) {
        self.values().host.world_swap_park_limit_m = limit_m;
    }

    /// The values in force.
    #[must_use]
    pub fn limits(&self) -> NetworkLimits {
        let Values { host, saved } = *self.values();
        NetworkLimits {
            off_graph_size_factor: saved
                .off_graph_size_factor
                .unwrap_or(host.off_graph_size_factor),
            off_graph_tolerance_m: saved
                .off_graph_tolerance_m
                .unwrap_or(host.off_graph_tolerance_m),
            world_swap_park_limit_m: saved
                .world_swap_park_limit_m
                .unwrap_or(host.world_swap_park_limit_m),
        }
    }

    /// The values saved from the console. What a change that leaves one out keeps
    /// saved: the host's is never saved as one an administrator chose.
    #[must_use]
    pub fn saved(&self) -> StoredNetwork {
        self.values().saved
    }

    /// Applies the values given; one left out stays as it is.
    ///
    /// # Errors
    ///
    /// [`OutOfRange`] as [`check`]; nothing changes then.
    pub fn apply(&self, chosen: StoredNetwork) -> Result<(), OutOfRange> {
        check(&chosen)?;
        let mut values = self.values();
        values.saved = chosen.or(values.saved);
        Ok(())
    }

    /// Applies what the fleet database holds over what the run started with. With
    /// none saved, or one out of range, that stands.
    pub fn apply_saved(&self, saved: Option<StoredNetwork>) {
        if let Some(Err(e)) = saved.map(|chosen| self.apply(chosen)) {
            tracing::warn!("fleet settings: saved network limits refused ({e})");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_value_stands_over_the_hosts_and_the_rest_stay_the_hosts() {
        let config = NetworkConfig::default();
        assert_eq!(config.limits(), NetworkLimits::default());
        config
            .apply(StoredNetwork {
                off_graph_size_factor: Some(2.0),
                ..StoredNetwork::default()
            })
            .expect("in range");
        config.set_host_off_graph(5.0, 9.0);
        config.set_host_park_limit(200.0);
        assert_eq!(
            config.limits(),
            NetworkLimits {
                off_graph_size_factor: 2.0,
                off_graph_tolerance_m: 5.0,
                world_swap_park_limit_m: 200.0,
            },
            "the host is not held to the ranges"
        );
        config
            .apply(StoredNetwork {
                world_swap_park_limit_m: Some(25.0),
                ..StoredNetwork::default()
            })
            .expect("in range");
        assert_eq!(
            config.saved(),
            StoredNetwork {
                off_graph_size_factor: Some(2.0),
                off_graph_tolerance_m: None,
                world_swap_park_limit_m: Some(25.0),
            }
        );
    }

    #[test]
    fn one_value_outside_its_range_refuses_them_all() {
        let config = NetworkConfig::default();
        for (factor, tolerance, park) in [
            (0.49, 1.0, 10.0),
            (3.01, 1.0, 10.0),
            (f64::NAN, 1.0, 10.0),
            (1.0, 0.29, 10.0),
            (1.0, 3.01, 10.0),
            (1.0, 1.0, 0.99),
            (1.0, 1.0, 100.1),
        ] {
            let chosen = StoredNetwork {
                off_graph_size_factor: Some(factor),
                off_graph_tolerance_m: Some(tolerance),
                world_swap_park_limit_m: Some(park),
            };
            assert!(config.apply(chosen).is_err(), "{chosen:?}");
            config.apply_saved(Some(chosen));
        }
        assert_eq!(config.limits(), NetworkLimits::default());
        assert_eq!(config.saved(), StoredNetwork::default());
    }
}
