//! The settings a redundant pair's two fleets start on, and their way to them.
//! See ADR-081.
//!
//! A fleet reads them before it can hear anyone, so they reach it as its environment: each
//! install of a fleet of the pair carries them to its host's agent, laid over the values
//! the host already has. One record serves both fleets, so both are sent the same.
//!
//! What a save is not is what a fleet runs on: the install in between is a person's, on one
//! host and then the other. What went with the last install is noted on each
//! ([`Outgoing::record`]), and each fleet says in its own `GET /status` what it started on.
//!
//! Nothing is sent to a pair whose settings were never saved, nor to any other install. An
//! install that leaves its pair is sent one value more, that it is a single fleet again.

use std::collections::HashMap;

use probe_fleet_interface::pair_settings::{ENV_HA, HaDb, HaMode, PairSettings};
use sqlx::PgPool;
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

/// What an install carries to the fleet it installs.
#[derive(Debug)]
pub(crate) struct Outgoing {
    install: Uuid,
    settings: PairSettings,
    /// The variables laid over the ones the host has.
    pub(crate) variables: HashMap<String, String>,
}

#[derive(sqlx::FromRow)]
struct FleetRow {
    id: Uuid,
    paired: bool,
    ha: Option<String>,
    ha_db: Option<String>,
    lease_ttl_secs: Option<i32>,
    fleet_pair_sent: Option<serde_json::Value>,
}

impl FleetRow {
    fn outgoing(self) -> Option<Outgoing> {
        if self.paired {
            let settings = saved(
                self.ha.as_deref(),
                self.ha_db.as_deref(),
                self.lease_ttl_secs,
            )?;
            return Some(Outgoing {
                install: self.id,
                settings,
                variables: settings
                    .variables()
                    .map(|(name, value)| (name.to_owned(), value))
                    .into(),
            });
        }
        let sent: PairSettings = serde_json::from_value(self.fleet_pair_sent?).ok()?;
        (sent.ha != HaMode::Off).then(|| Outgoing {
            install: self.id,
            settings: PairSettings {
                ha: HaMode::Off,
                ..sent
            },
            variables: [(ENV_HA.to_owned(), HaMode::Off.as_str().to_owned())].into(),
        })
    }
}

/// What installing build `artifact` on the host of agent `agent_id` carries to the fleet
/// it installs; `None` when that is no fleet of a pair, or nothing was saved for it.
///
/// Found by the host and the family being installed, not by the install a person clicked:
/// any install of a host addresses it.
///
/// # Errors
///
/// A database error.
pub(crate) async fn outgoing(
    pool: &PgPool,
    agent_id: &str,
    artifact: Uuid,
) -> Result<Option<Outgoing>, sqlx::Error> {
    let row: Option<FleetRow> = sqlx::query_as(
        "SELECT si.id, p.id IS NOT NULL AS paired, p.ha, p.ha_db, p.lease_ttl_secs,
                si.fleet_pair_sent
           FROM sw_instances si
           JOIN sw_instances ag ON ag.id = COALESCE(si.agent_instance_id, si.id)
           JOIN sw_release_artifacts a ON a.id = si.artifact_id
           JOIN sw_releases r ON r.id = a.release_id
           LEFT JOIN fleet_pairs p ON si.id IN (p.main_install_id, p.backup_install_id)
          WHERE ag.agent_id = $1
            AND r.package_id = (SELECT nr.package_id FROM sw_release_artifacts na
                                  JOIN sw_releases nr ON nr.id = na.release_id
                                 WHERE na.id = $2)
            AND (p.id IS NOT NULL OR si.fleet_pair_sent IS NOT NULL)
          ORDER BY p.id IS NULL, si.created_at
          LIMIT 1",
    )
    .bind(agent_id)
    .bind(artifact)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(FleetRow::outgoing))
}

impl Outgoing {
    /// Notes on the install that this went with it, once its agent said it completed.
    ///
    /// # Errors
    ///
    /// A database error.
    pub(crate) async fn record(&self, pool: &PgPool) -> Result<(), sqlx::Error> {
        let sent =
            serde_json::to_value(self.settings).map_err(|e| sqlx::Error::Encode(e.into()))?;
        sqlx::query("UPDATE sw_instances SET fleet_pair_sent = $2 WHERE id = $1")
            .bind(self.install)
            .bind(sent)
            .execute(pool)
            .await?;
        Ok(())
    }
}
