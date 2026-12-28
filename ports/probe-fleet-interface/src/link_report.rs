//! What a robot reports of its wireless link, once a second with its state: for
//! the console, the recording and the fleet's dead-spot map, never for traffic,
//! assignment or speed. See ADR-110.

use serde::{Deserialize, Serialize};

/// The kind of link a sample was read from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkMedium {
    /// The robot did not say.
    #[default]
    Unknown,
    Wifi,
    Cellular,
}

/// One link sample. A value the robot could not read is `None` or empty, never
/// a placeholder: a zero signal would read as the strongest there is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkSample {
    pub medium: LinkMedium,
    /// Wi-Fi: the RSSI. Cellular: the RSRP. dBm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signal_dbm: Option<i32>,
    /// Wi-Fi: the SNR. Cellular: the SINR. dB.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality_db: Option<i32>,
    /// Cellular only: the RSRQ, dB.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rsrq_db: Option<i32>,
    /// Wi-Fi: the access point's BSSID. Cellular: the cell id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attach_id: Option<String>,
    /// Wi-Fi: the channel, as `ch36`. Cellular: the band, as `n78`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub band: Option<String>,
    /// Retries since the robot booted. Totals rather than differences, so the
    /// frames lost in a weak spot still count there once one gets through.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retries: Option<u64>,
    /// Failures since the robot booted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failures: Option<u64>,
    /// Moves to another access point or cell since the robot booted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attach_changes: Option<u64>,
}
