//! The settings of a redundant fleet pair that a fleet reads before anything else:
//! whether it is one of a pair, where the pair keeps its ledger and how long the lease
//! lasts. See ADR-081.
//!
//! They come as environment variables, because a standby knows nothing but its
//! environment. Whoever saves them for a fleet judges them by the one function a fleet
//! boots by ([`PairSettings::read`]), so a value that is saved is not one the fleet
//! refuses to start on.

use serde::{Deserialize, Serialize};

/// Whether this fleet is one of a redundant pair.
pub const ENV_HA: &str = "FLEET_HA";

/// Whether the pair shares one ledger database or keeps two.
pub const ENV_HA_DB: &str = "FLEET_HA_DB";

/// How long a lease lasts after each renewal, in whole seconds.
pub const ENV_LEASE_TTL: &str = "FLEET_LEASE_TTL_SECS";

/// The pair as Solution knows it (`/fleet-pairs`): a fleet of a pair that keeps two databases
/// asks Solution for the lease by it. Empty reads as none.
pub const ENV_PAIR_ID: &str = "FLEET_PAIR_ID";

/// Lease length, seconds, of a fleet given none.
pub const DEFAULT_LEASE_TTL_SECS: u32 = 10;

/// Shortest lease a fleet starts on, seconds: renewal and margin are fifths of it.
pub const MIN_LEASE_TTL_SECS: u32 = 5;

/// Longest lease that is saved for a fleet, seconds. It is how long a site stands still
/// after its active fleet is lost. A fleet's own environment is not held to it.
pub const MAX_SAVED_LEASE_TTL_SECS: u32 = 300;

/// How a fleet stands in a redundant pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum HaMode {
    /// A single fleet: no lease, and it drives robots without its ledger.
    Off,
    /// One of a pair started and stopped by the site's own failover (a
    /// commercial cluster or a person). It holds the lease while it runs.
    External,
    /// One of a pair with no failover of the site's: both run, the lease picks
    /// the active one, and clients hold both addresses and reach whichever
    /// answers. Inside the fleet it behaves as [`HaMode::External`].
    Builtin,
}

impl HaMode {
    /// Reads `FLEET_HA`: unset or `off` is [`HaMode::Off`], `external` is
    /// [`HaMode::External`], `builtin` is [`HaMode::Builtin`].
    ///
    /// # Errors
    ///
    /// Any other value.
    pub fn from_env_value(raw: Option<&str>) -> Result<Self, String> {
        match raw.map(str::trim) {
            None | Some("") => Ok(Self::Off),
            Some(v) if v.eq_ignore_ascii_case("off") => Ok(Self::Off),
            Some(v) if v.eq_ignore_ascii_case("external") => Ok(Self::External),
            Some(v) if v.eq_ignore_ascii_case("builtin") => Ok(Self::Builtin),
            Some(v) => Err(format!(
                "{ENV_HA}=`{v}`: expected `off`, `external` or `builtin`"
            )),
        }
    }

    /// The value as `FLEET_HA` spells it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::External => "external",
            Self::Builtin => "builtin",
        }
    }
}

/// Where a pair keeps its ledger.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum HaDb {
    /// One database both fleets reach: the lease is a row in it.
    Shared,
    /// A database per host, replicated synchronously: the lease is at Solution.
    Replicated,
}

impl HaDb {
    /// Reads `FLEET_HA_DB`: unset or `shared` is [`HaDb::Shared`].
    ///
    /// # Errors
    ///
    /// Any other value than `shared` or `replicated`.
    pub fn from_env_value(raw: Option<&str>) -> Result<Self, String> {
        match raw.map(str::trim) {
            None | Some("") => Ok(Self::Shared),
            Some(v) if v.eq_ignore_ascii_case("shared") => Ok(Self::Shared),
            Some(v) if v.eq_ignore_ascii_case("replicated") => Ok(Self::Replicated),
            Some(v) => Err(format!(
                "{ENV_HA_DB}=`{v}`: expected `shared` or `replicated`"
            )),
        }
    }

    /// The value as `FLEET_HA_DB` spells it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Shared => "shared",
            Self::Replicated => "replicated",
        }
    }
}

/// Reads `FLEET_LEASE_TTL_SECS`: whole seconds, at least [`MIN_LEASE_TTL_SECS`];
/// [`DEFAULT_LEASE_TTL_SECS`] when unset.
///
/// # Errors
///
/// A value that is not a whole number of seconds, or is shorter than the shortest.
pub fn lease_ttl_from_env_value(raw: Option<&str>) -> Result<u32, String> {
    let Some(raw) = raw else {
        return Ok(DEFAULT_LEASE_TTL_SECS);
    };
    match raw.trim().parse::<u32>() {
        Ok(secs) if secs >= MIN_LEASE_TTL_SECS => Ok(secs),
        _ => Err(format!(
            "{ENV_LEASE_TTL} must be a whole number of seconds, at least {MIN_LEASE_TTL_SECS}, \
             got `{raw}`"
        )),
    }
}

/// The three settings, both fleets of a pair on the same ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct PairSettings {
    /// Automatic failover.
    pub ha: HaMode,
    /// Where the pair keeps its ledger. While `ha` is `off`, `replicated` says that the standby of
    /// this fleet's database is the other host's, and the fleet keeps its synchronous list in
    /// step with it.
    pub ha_db: HaDb,
    /// How long the lease lasts after a renewal, seconds: about how long nothing drives the
    /// robots once the active fleet is lost. Not used while `ha` is `off`.
    pub lease_ttl_secs: u32,
}

impl PairSettings {
    /// The settings a fleet boots on from its three variables; `None` for a single
    /// fleet, which reads neither of the other two.
    ///
    /// # Errors
    ///
    /// The first value a fleet does not start on.
    pub fn read(
        ha: Option<&str>,
        ha_db: Option<&str>,
        lease_ttl: Option<&str>,
    ) -> Result<Option<Self>, String> {
        let ha = HaMode::from_env_value(ha)?;
        if ha == HaMode::Off {
            return Ok(None);
        }
        Ok(Some(Self {
            ha,
            ha_db: HaDb::from_env_value(ha_db)?,
            lease_ttl_secs: lease_ttl_from_env_value(lease_ttl)?,
        }))
    }

    /// Whether a fleet on these settings and the pair's other one on `other` may both be
    /// started: whichever does not hold the lease then waits for the one that does.
    ///
    /// They may not when either drives without a lease, both of them included, nor when each
    /// takes its lease in another place. The lease lengths may differ, and `external` stands
    /// beside `builtin`: there is one lease, and the standby says when it would not take over.
    #[must_use]
    pub fn may_run_beside(self, other: Self) -> bool {
        self.ha != HaMode::Off && other.ha != HaMode::Off && self.ha_db == other.ha_db
    }

    /// The settings as a fleet's variables, `(name, value)`.
    #[must_use]
    pub fn variables(&self) -> [(&'static str, String); 3] {
        [
            (ENV_HA, self.ha.as_str().to_owned()),
            (ENV_HA_DB, self.ha_db.as_str().to_owned()),
            (ENV_LEASE_TTL, self.lease_ttl_secs.to_string()),
        ]
    }

    /// Whether these settings may be saved for a fleet: one that is given them starts, also
    /// once failover is turned on, and the lease is no longer than
    /// [`MAX_SAVED_LEASE_TTL_SECS`].
    ///
    /// # Errors
    ///
    /// Why not.
    pub fn check_saved(&self) -> Result<(), String> {
        let on = Self {
            ha: HaMode::Builtin,
            ..*self
        };
        let [ha, ha_db, lease_ttl] = on.variables().map(|(_, value)| value);
        Self::read(Some(&ha), Some(&ha_db), Some(&lease_ttl))?;
        if self.lease_ttl_secs > MAX_SAVED_LEASE_TTL_SECS {
            return Err(format!(
                "{ENV_LEASE_TTL} must be at most {MAX_SAVED_LEASE_TTL_SECS}, got `{}`",
                self.lease_ttl_secs
            ));
        }
        Ok(())
    }
}

/// How the ledger database of a fleet that holds no lease stands to a pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaselessDb {
    /// The fleet is one of a pair that keeps a database per host, with automatic failover
    /// off: the standby of its database is the other host's.
    OfThePair,
    /// The fleet was one of such a pair and now runs alone.
    LeftThePair,
}

/// How the database of a fleet with these variables stands to a pair, when the fleet
/// holds no lease; `None` for a fleet that waits for a lease, and for a database that was
/// never kept for a pair: what that one replicates to is the site's own affair.
///
/// A fleet taken out of its pair is given `FLEET_HA=off` and an empty id, and keeps
/// `FLEET_HA_DB=replicated`, as a value cannot be taken off a host. That is what tells its
/// database from one the site replicates for itself.
#[must_use]
pub fn without_a_lease(
    ha: Option<&str>,
    ha_db: Option<&str>,
    pair_id: Option<&str>,
) -> Option<LeaselessDb> {
    if HaMode::from_env_value(ha) != Ok(HaMode::Off)
        || HaDb::from_env_value(ha_db) != Ok(HaDb::Replicated)
    {
        return None;
    }
    Some(match pair_id.map(str::trim) {
        None | Some("") => LeaselessDb::LeftThePair,
        Some(_) => LeaselessDb::OfThePair,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ha_is_off_unless_asked() {
        assert_eq!(HaMode::from_env_value(None), Ok(HaMode::Off));
        assert_eq!(HaMode::from_env_value(Some("OFF")), Ok(HaMode::Off));
        assert_eq!(
            HaMode::from_env_value(Some(" external ")),
            Ok(HaMode::External)
        );
        assert_eq!(HaMode::from_env_value(Some("Builtin")), Ok(HaMode::Builtin));
        assert!(HaMode::from_env_value(Some("on")).is_err());
    }

    #[test]
    fn a_pair_shares_its_database_unless_told_otherwise() {
        assert_eq!(HaDb::from_env_value(None), Ok(HaDb::Shared));
        assert_eq!(
            HaDb::from_env_value(Some(" Replicated ")),
            Ok(HaDb::Replicated)
        );
        assert!(HaDb::from_env_value(Some("two")).is_err());
    }

    #[test]
    fn a_single_fleet_reads_only_whether_it_is_one() {
        assert_eq!(PairSettings::read(None, Some("two"), Some("ten")), Ok(None));
        let read = PairSettings::read(Some("builtin"), None, None);
        assert_eq!(
            read,
            Ok(Some(PairSettings {
                ha: HaMode::Builtin,
                ha_db: HaDb::Shared,
                lease_ttl_secs: DEFAULT_LEASE_TTL_SECS,
            }))
        );
        assert!(PairSettings::read(Some("builtin"), Some("two"), None).is_err());
        assert!(PairSettings::read(Some("external"), None, Some("4")).is_err());
        assert!(PairSettings::read(Some("external"), None, Some("ten")).is_err());
    }

    #[test]
    fn only_fleets_that_wait_for_one_lease_run_beside_each_other() {
        let on = |ha, ha_db, lease_ttl_secs| PairSettings {
            ha,
            ha_db,
            lease_ttl_secs,
        };
        let shared = on(HaMode::Builtin, HaDb::Shared, 10);
        assert!(shared.may_run_beside(shared));
        assert!(shared.may_run_beside(on(HaMode::Builtin, HaDb::Shared, 30)));
        assert!(shared.may_run_beside(on(HaMode::External, HaDb::Shared, 10)));
        let off = on(HaMode::Off, HaDb::Shared, 10);
        assert!(!off.may_run_beside(off), "neither waits for the other");
        for other in [off, on(HaMode::Builtin, HaDb::Replicated, 10)] {
            assert!(!shared.may_run_beside(other), "{other:?}");
            assert!(!other.may_run_beside(shared), "{other:?}");
        }
    }

    #[test]
    fn only_a_database_kept_for_a_pair_is_kept_in_step_without_a_lease() {
        let id = Some("6b1f0f0e-6a44-4f0f-9a43-2f0c1c1b7a11");
        for off in [None, Some(""), Some("off"), Some(" OFF ")] {
            let of = |ha_db, pair_id| without_a_lease(off, ha_db, pair_id);
            assert_eq!(of(Some("replicated"), id), Some(LeaselessDb::OfThePair));
            for none in [None, Some(""), Some("  ")] {
                assert_eq!(of(Some("replicated"), none), Some(LeaselessDb::LeftThePair));
            }
            for ha_db in [None, Some(""), Some("shared"), Some("two")] {
                for pair_id in [None, Some(""), id] {
                    assert_eq!(of(ha_db, pair_id), None, "{ha_db:?} {pair_id:?}");
                }
            }
        }
        for leased in ["external", "builtin", "on"] {
            assert_eq!(
                without_a_lease(Some(leased), Some("replicated"), id),
                None,
                "{leased}"
            );
        }
    }

    /// What is written for a fleet is what it reads back.
    #[test]
    fn saved_settings_are_read_back_as_they_were_saved() {
        for ha in [HaMode::External, HaMode::Builtin] {
            for ha_db in [HaDb::Shared, HaDb::Replicated] {
                let saved = PairSettings {
                    ha,
                    ha_db,
                    lease_ttl_secs: 20,
                };
                let [ha, ha_db, ttl] = saved.variables().map(|(_, value)| value);
                assert_eq!(
                    PairSettings::read(Some(&ha), Some(&ha_db), Some(&ttl)),
                    Ok(Some(saved))
                );
            }
        }
    }

    /// A lease no fleet starts on is not saved, not even while failover is off: turning it
    /// on would stop both fleets.
    #[test]
    fn a_lease_no_fleet_starts_on_is_not_saved() {
        for ha in [HaMode::Off, HaMode::Builtin] {
            for (secs, taken) in [(4, false), (5, true), (300, true), (301, false)] {
                let settings = PairSettings {
                    ha,
                    ha_db: HaDb::Shared,
                    lease_ttl_secs: secs,
                };
                assert_eq!(settings.check_saved().is_ok(), taken, "{ha:?} {secs}");
            }
        }
    }
}
