//! The settings a redundant pair's two fleets start on, and their way to them.
//! See ADR-081.
//!
//! A fleet reads them before it can hear anyone, so they reach it as its environment: each
//! install of a fleet of the pair carries them to its host's agent, laid over the values
//! the host already has. One record serves both fleets, so both are sent the same.
//!
//! What a save is not is what a fleet runs on: the install in between is a person's, on one
//! host and then the other. What the last install gave a fleet is noted on it ([`Sent`]), and
//! each fleet says in its own `GET /status` what it started on. Until both have the same, an
//! action that starts one of them is judged against the other ([`crate::fleet_pair_guard`]).
//!
//! Nothing is sent to a pair whose settings were never saved, nor to any other install. An
//! install that leaves its pair is sent one value more, that it is a single fleet again.

use probe_fleet_interface::pair_settings::{HaDb, HaMode, PairSettings};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

/// The settings the columns of a pair hold; `None` when none were ever saved.
#[must_use]
pub fn saved(
    ha: Option<&str>,
    ha_db: Option<&str>,
    lease_ttl_secs: Option<i32>,
) -> Option<PairSettings> {
    Some(PairSettings {
        ha: HaMode::from_env_value(Some(ha?)).ok()?,
        ha_db: HaDb::from_env_value(Some(ha_db?)).ok()?,
        lease_ttl_secs: u32::try_from(lease_ttl_secs?).ok()?,
    })
}

/// What an install from here last gave a fleet, as `sw_instances.fleet_pair_sent` keeps it.
/// It outlives the pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent {
    #[serde(flatten)]
    settings: PairSettings,
    /// The pair they are of.
    #[serde(default)]
    pair_id: Option<Uuid>,
    /// The pair's other fleet install.
    #[serde(default)]
    other: Option<Uuid>,
    /// Whether the agent said the install completed. False from before it is sent, and for
    /// good when nobody heard how it ended.
    #[serde(default)]
    landed: bool,
}

impl Sent {
    pub(crate) fn new(settings: PairSettings, pair_id: Option<Uuid>, other: Option<Uuid>) -> Self {
        Self {
            settings,
            pair_id,
            other,
            landed: true,
        }
    }

    /// Reads the column; `None` when nothing was ever sent.
    #[must_use]
    pub fn read(column: Option<&Value>) -> Option<Self> {
        serde_json::from_value(column?.clone()).ok()
    }

    pub(crate) fn to_value(self) -> Result<Value, sqlx::Error> {
        serde_json::to_value(self).map_err(|e| sqlx::Error::Encode(e.into()))
    }

    /// The same, not known to have landed.
    pub(crate) fn unconfirmed(self) -> Self {
        Self {
            landed: false,
            ..self
        }
    }

    /// The settings the fleet has; `None` when it is not known whether they landed.
    #[must_use]
    pub fn settings(&self) -> Option<PairSettings> {
        self.landed.then_some(self.settings)
    }

    /// The settings that were sent, landed or not.
    pub(crate) fn named(&self) -> PairSettings {
        self.settings
    }

    /// The pair they are of.
    #[must_use]
    pub fn pair_id(&self) -> Option<Uuid> {
        self.pair_id
    }

    pub(crate) fn other(&self) -> Option<Uuid> {
        self.other
    }
}
