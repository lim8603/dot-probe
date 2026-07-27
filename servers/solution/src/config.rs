//! OTA configuration — package storage root + trusted Ed25519 verifying key
//! (TASK-017, CON-010).
//!
//! Every OTA upload and deploy verifies the package signature against
//! [`OtaConfig::verifying_key`]; a failed check rejects the request with no
//! exception (BR-SOL-04). The key is the OTA signing authority's public key,
//! supplied out of band — the server never holds a private key.

use std::path::PathBuf;

use anyhow::Context as _;
use ed25519_dalek::VerifyingKey;

/// Runtime configuration for authentication (TASK-136).
///
/// Backs JWT issuance/verification (`interface_contract` §5.2.1) and the
/// account-lock policy (BR-SOL-06): after [`AuthConfig::max_failed_logins`]
/// consecutive failures an account is locked for [`AuthConfig::lock_duration`]
/// seconds.
#[derive(Clone)]
pub struct AuthConfig {
    /// HMAC secret used to sign/verify JWTs. Never leaves the server.
    pub secret: Vec<u8>,
    /// Access-token lifetime, in seconds.
    pub access_ttl_secs: i64,
    /// Refresh-token lifetime, in seconds.
    pub refresh_ttl_secs: i64,
    /// Consecutive failed logins that trigger a temporary lock (BR-SOL-06).
    pub max_failed_logins: i32,
    /// How long an account stays locked once tripped, in seconds.
    pub lock_duration_secs: i64,
    /// Reverse proxies whose `X-Forwarded-For` is honored when resolving the
    /// audit client IP (#102). Empty (the default) = never trust the header
    /// from a connected peer; a deployment behind a proxy lists that proxy's
    /// address here (e.g. `127.0.0.1/32` for a local vite/nginx front).
    /// List **proxy host addresses only** — a range that also covers clients
    /// (e.g. a whole `10.0.0.0/8` VPC) lets any client inside it spoof the
    /// audit IP, because its own hop gets skipped as "trusted" (#102 Sage).
    pub trusted_proxies: Vec<ipnet::IpNet>,
}

impl AuthConfig {
    /// Build from the environment.
    ///
    /// `JWT_SECRET` (required, ≥ 32 bytes) signs tokens. Optional overrides:
    /// `AUTH_ACCESS_TTL_SECS` (default 900 = 15 min), `AUTH_REFRESH_TTL_SECS`
    /// (default 604800 = 7 days), `AUTH_MAX_FAILED_LOGINS` (default 5),
    /// `AUTH_LOCK_DURATION_SECS` (default 900),
    /// `AUTH_TRUSTED_PROXY_CIDRS` (comma-separated CIDRs or bare IPs whose
    /// `X-Forwarded-For` is honored; default empty = header ignored).
    ///
    /// # Errors
    ///
    /// Returns an error if `JWT_SECRET` is unset, shorter than 32 bytes, or if
    /// an override is present but not a valid integer / CIDR list.
    pub fn from_env() -> anyhow::Result<Self> {
        let secret = std::env::var("JWT_SECRET")
            .context("JWT_SECRET must be set (≥ 32 bytes, HMAC signing key)")?;
        anyhow::ensure!(
            secret.len() >= 32,
            "JWT_SECRET must be at least 32 bytes, got {}",
            secret.len()
        );
        Ok(Self {
            secret: secret.into_bytes(),
            access_ttl_secs: env_i64("AUTH_ACCESS_TTL_SECS", 900)?,
            refresh_ttl_secs: env_i64("AUTH_REFRESH_TTL_SECS", 604_800)?,
            max_failed_logins: env_i64("AUTH_MAX_FAILED_LOGINS", 5)?
                .try_into()
                .context("AUTH_MAX_FAILED_LOGINS out of range")?,
            lock_duration_secs: env_i64("AUTH_LOCK_DURATION_SECS", 900)?,
            trusted_proxies: parse_trusted_proxies(
                &std::env::var("AUTH_TRUSTED_PROXY_CIDRS").unwrap_or_default(),
            )?,
        })
    }

    /// A deterministic config for tests / local development: a fixed secret and
    /// the default policy. NOT for production — the secret is public.
    #[must_use]
    pub fn for_tests() -> Self {
        Self {
            secret: b"test-secret-please-do-not-use-in-prod".to_vec(),
            access_ttl_secs: 900,
            refresh_ttl_secs: 604_800,
            max_failed_logins: 5,
            lock_duration_secs: 900,
            trusted_proxies: Vec::new(),
        }
    }
}

/// Parse a comma-separated trusted-proxy list. Each entry may be a CIDR
/// (`10.0.0.5/32`) or a bare address (`127.0.0.1`, treated as a host route).
/// Keep entries narrow — proxy hosts, never client ranges (see
/// [`AuthConfig::trusted_proxies`]).
///
/// # Errors
///
/// Returns an error naming the first entry that is neither.
pub fn parse_trusted_proxies(raw: &str) -> anyhow::Result<Vec<ipnet::IpNet>> {
    raw.split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            entry
                .parse::<ipnet::IpNet>()
                .or_else(|_| entry.parse::<std::net::IpAddr>().map(ipnet::IpNet::from))
                .with_context(|| format!("AUTH_TRUSTED_PROXY_CIDRS: invalid entry '{entry}'"))
        })
        .collect()
}

/// Read an optional integer env var, falling back to `default` when unset.
fn env_i64(key: &str, default: i64) -> anyhow::Result<i64> {
    match std::env::var(key) {
        Ok(raw) => raw
            .parse()
            .with_context(|| format!("{key} must be an integer")),
        Err(_) => Ok(default),
    }
}

/// Runtime configuration for OTA package handling.
#[derive(Clone)]
pub struct OtaConfig {
    /// Directory under which uploaded package files are written.
    pub storage_root: PathBuf,
    /// Trusted signing-authority public key; uploads/deploys verify against it.
    pub verifying_key: VerifyingKey,
}

impl OtaConfig {
    /// Build from the environment: `OTA_STORAGE_ROOT` (default `./storages/ota`)
    /// and `OTA_PUBLIC_KEY` (64 hex chars = 32-byte Ed25519 public key, required).
    ///
    /// # Errors
    ///
    /// Returns an error if `OTA_PUBLIC_KEY` is unset or is not a valid 32-byte
    /// hex-encoded Ed25519 public key.
    pub fn from_env() -> anyhow::Result<Self> {
        let storage_root = std::env::var("OTA_STORAGE_ROOT")
            .unwrap_or_else(|_| "./storages/ota".to_owned())
            .into();
        let key_hex = std::env::var("OTA_PUBLIC_KEY")
            .context("OTA_PUBLIC_KEY must be set (64 hex chars, Ed25519 public key)")?;
        let verifying_key = verifying_key_from_hex(&key_hex)?;
        Ok(Self {
            storage_root,
            verifying_key,
        })
    }

    /// A deterministic config for tests / local development: a fixed, well-known
    /// key plus the given storage directory.
    ///
    /// NOT for production — the seed is public, so anything it "verifies" is
    /// trivially forgeable.
    #[must_use]
    pub fn for_tests(storage_root: impl Into<PathBuf>) -> Self {
        let signing = ed25519_dalek::SigningKey::from_bytes(&[7u8; 32]);
        Self {
            storage_root: storage_root.into(),
            verifying_key: signing.verifying_key(),
        }
    }
}

/// Runtime configuration for background (map) assets — ADR-028 축 B.
///
/// Source drawings and rendered tiles are filesystem assets; the database only
/// keeps the pointer (`map_versions.storage_path`), the same split
/// [`OtaConfig`] uses for packages. Swapping this root for object storage later
/// stays a local change because nothing else knows where the bytes live.
#[derive(Clone)]
pub struct MapConfig {
    /// Directory under which staged uploads and published version assets live.
    pub storage_root: PathBuf,
}

impl MapConfig {
    /// Build from the environment: `MAP_STORAGE_ROOT` (default `./storages/map`).
    #[must_use]
    pub fn from_env() -> Self {
        Self {
            storage_root: std::env::var("MAP_STORAGE_ROOT")
                .unwrap_or_else(|_| "./storages/map".to_owned())
                .into(),
        }
    }

    /// A config rooted at the given directory, for tests / local development.
    #[must_use]
    pub fn for_tests(storage_root: impl Into<PathBuf>) -> Self {
        Self {
            storage_root: storage_root.into(),
        }
    }
}

/// Decode a 32-byte Ed25519 public key from a hex string.
///
/// # Errors
///
/// Returns an error if the hex is malformed, not exactly 32 bytes, or not a
/// valid Ed25519 point.
pub fn verifying_key_from_hex(hex_str: &str) -> anyhow::Result<VerifyingKey> {
    let bytes = hex::decode(hex_str.trim()).context("OTA public key is not valid hex")?;
    let arr: [u8; 32] = bytes
        .as_slice()
        .try_into()
        .map_err(|_| anyhow::anyhow!("OTA public key must be 32 bytes, got {}", bytes.len()))?;
    VerifyingKey::from_bytes(&arr).context("OTA public key is not a valid Ed25519 point")
}

#[cfg(test)]
mod tests {
    use super::{OtaConfig, parse_trusted_proxies, verifying_key_from_hex};

    #[test]
    fn trusted_proxies_accept_cidrs_and_bare_ips() {
        let nets = parse_trusted_proxies("10.0.0.0/8, 127.0.0.1, ::1").expect("valid list");
        assert_eq!(nets.len(), 3);
        assert!(nets[0].contains(&"10.1.2.3".parse::<std::net::IpAddr>().unwrap()));
        assert!(nets[1].contains(&"127.0.0.1".parse::<std::net::IpAddr>().unwrap()));
        assert!(!nets[1].contains(&"127.0.0.2".parse::<std::net::IpAddr>().unwrap()));
    }

    #[test]
    fn trusted_proxies_empty_and_invalid() {
        assert!(parse_trusted_proxies("").expect("empty ok").is_empty());
        assert!(parse_trusted_proxies(" , ").expect("blank ok").is_empty());
        assert!(parse_trusted_proxies("not-a-cidr").is_err());
    }

    /// A well-known public key hex round-trips back to the same verifying key
    /// `from_env` would build.
    #[test]
    fn valid_hex_round_trips() {
        let expected = OtaConfig::for_tests(".").verifying_key;
        let hex_key = hex::encode(expected.to_bytes());
        let parsed = verifying_key_from_hex(&hex_key).expect("valid key");
        assert_eq!(parsed.to_bytes(), expected.to_bytes());
    }

    #[test]
    fn whitespace_is_tolerated() {
        let hex_key = hex::encode(OtaConfig::for_tests(".").verifying_key.to_bytes());
        assert!(verifying_key_from_hex(&format!("  {hex_key}\n")).is_ok());
    }

    #[test]
    fn malformed_hex_is_rejected() {
        assert!(verifying_key_from_hex("not-hex").is_err());
    }

    #[test]
    fn wrong_length_is_rejected() {
        // 16 bytes of hex — too short for a 32-byte key.
        assert!(verifying_key_from_hex(&"ab".repeat(16)).is_err());
    }
}
