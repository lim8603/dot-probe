//! Runtime configuration read from the environment: authentication, OTA
//! package handling, background (map) asset storage and the database pool.
//!
//! Every OTA upload and deploy verifies the package signature against
//! [`OtaConfig::verifying_keys`]; a failed check rejects the request with no
//! exception (BR-SOL-04). The keys are the OTA signing authority's public keys,
//! supplied out of band — the server never holds a private key.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::Context as _;
use ed25519_dalek::VerifyingKey;

/// Access-token lifetime when neither the host nor an administrator set one, in
/// seconds: 15 minutes.
pub const DEFAULT_ACCESS_TTL_SECS: i64 = 900;
/// The same for a refresh token: 7 days.
pub const DEFAULT_REFRESH_TTL_SECS: i64 = 604_800;
/// Consecutive failed logins that lock an account when none was set.
pub const DEFAULT_MAX_FAILED_LOGINS: i32 = 5;
/// How long an account stays locked when none was set, in seconds: 15 minutes.
pub const DEFAULT_LOCK_DURATION_SECS: i64 = 900;

/// Runtime configuration for authentication.
///
/// The lifetimes and the lock policy are what the host gave the server. A value
/// saved from the console stands over the host's: read them through
/// [`auth_in_force`](crate::entities::settings::auth_in_force).
///
/// Backs JWT issuance/verification (`interface_contract` §5.2.1) and the
/// account-lock policy (BR-SOL-06): after [`AuthConfig::max_failed_logins`]
/// consecutive failures an account is locked for
/// [`AuthConfig::lock_duration_secs`] seconds.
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
    /// audit client IP. Empty (the default) = never trust the header from a
    /// connected peer; a deployment behind a proxy lists that proxy's address here
    /// (e.g. `127.0.0.1/32` for a local vite/nginx front).
    /// List **proxy host addresses only** — a range that also covers clients
    /// (e.g. a whole `10.0.0.0/8` VPC) lets any client inside it spoof the
    /// audit IP, because its own hop gets skipped as "trusted".
    pub trusted_proxies: Vec<ipnet::IpNet>,
}

impl AuthConfig {
    /// Build from the environment.
    ///
    /// `JWT_SECRET` (required, ≥ 32 bytes) signs tokens. Optional overrides:
    /// `AUTH_ACCESS_TTL_SECS` (default 900 = 15 min), `AUTH_REFRESH_TTL_SECS`
    /// (default 604800 = 7 days), `AUTH_MAX_FAILED_LOGINS` (default 5),
    /// `AUTH_LOCK_DURATION_SECS` (default 900) — each until one is saved from the
    /// console, and not held to the console's range —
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
            access_ttl_secs: env_i64("AUTH_ACCESS_TTL_SECS", DEFAULT_ACCESS_TTL_SECS)?,
            refresh_ttl_secs: env_i64("AUTH_REFRESH_TTL_SECS", DEFAULT_REFRESH_TTL_SECS)?,
            max_failed_logins: env_i64("AUTH_MAX_FAILED_LOGINS", DEFAULT_MAX_FAILED_LOGINS.into())?
                .try_into()
                .context("AUTH_MAX_FAILED_LOGINS out of range")?,
            lock_duration_secs: env_i64("AUTH_LOCK_DURATION_SECS", DEFAULT_LOCK_DURATION_SECS)?,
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
            access_ttl_secs: DEFAULT_ACCESS_TTL_SECS,
            refresh_ttl_secs: DEFAULT_REFRESH_TTL_SECS,
            max_failed_logins: DEFAULT_MAX_FAILED_LOGINS,
            lock_duration_secs: DEFAULT_LOCK_DURATION_SECS,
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

/// Database pool settings. The defaults suit one site server; each one can be overridden from
/// the environment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoolConfig {
    /// Connections kept at most (`DATABASE_POOL_MAX`, default 5).
    pub max_connections: u32,
    /// How long a request waits for a free connection before it fails
    /// (`DATABASE_ACQUIRE_TIMEOUT_SECS`, default 30).
    pub acquire_timeout: Duration,
    /// An idle connection is closed after this (`DATABASE_IDLE_TIMEOUT_SECS`, default 600).
    pub idle_timeout: Duration,
    /// The database cancels a statement that runs longer than this
    /// (`DATABASE_STATEMENT_TIMEOUT_SECS`, default 60, 0 = no limit), so a slow database fails
    /// requests instead of queueing them without end. Migrations run without it.
    pub statement_timeout: Duration,
}

impl Default for PoolConfig {
    fn default() -> Self {
        Self {
            max_connections: 5,
            acquire_timeout: Duration::from_secs(30),
            idle_timeout: Duration::from_mins(10),
            statement_timeout: Duration::from_mins(1),
        }
    }
}

impl PoolConfig {
    /// Build from the environment; unset variables keep the defaults.
    ///
    /// # Errors
    ///
    /// When a variable is set but is not a non-negative integer, or the pool size is 0.
    pub fn from_env() -> anyhow::Result<Self> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> anyhow::Result<Self> {
        let number = |key: &str, default: u64| -> anyhow::Result<u64> {
            lookup(key).map_or(Ok(default), |raw| {
                raw.trim()
                    .parse()
                    .with_context(|| format!("{key} must be a non-negative integer"))
            })
        };
        let defaults = Self::default();
        let max_connections = u32::try_from(number(
            "DATABASE_POOL_MAX",
            defaults.max_connections.into(),
        )?)
        .context("DATABASE_POOL_MAX is too large")?;
        anyhow::ensure!(max_connections > 0, "DATABASE_POOL_MAX must be at least 1");
        Ok(Self {
            max_connections,
            acquire_timeout: Duration::from_secs(number(
                "DATABASE_ACQUIRE_TIMEOUT_SECS",
                defaults.acquire_timeout.as_secs(),
            )?),
            idle_timeout: Duration::from_secs(number(
                "DATABASE_IDLE_TIMEOUT_SECS",
                defaults.idle_timeout.as_secs(),
            )?),
            statement_timeout: Duration::from_secs(number(
                "DATABASE_STATEMENT_TIMEOUT_SECS",
                defaults.statement_timeout.as_secs(),
            )?),
        })
    }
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
    /// Trusted signing-authority public keys; an upload or deploy passes when any of them
    /// verifies the signature. More than one is trusted while a key is being rotated.
    pub verifying_keys: Vec<VerifyingKey>,
}

impl OtaConfig {
    /// Build from the environment: `OTA_STORAGE_ROOT` (default `./storages/ota`)
    /// and `OTA_PUBLIC_KEY` (required): one or more 64-hex-char Ed25519 public keys separated
    /// by commas or whitespace, the same list the agent reads.
    ///
    /// # Errors
    ///
    /// Returns an error if `OTA_PUBLIC_KEY` is unset, holds no key, or any entry is not a
    /// valid 32-byte hex-encoded Ed25519 public key.
    pub fn from_env() -> anyhow::Result<Self> {
        let storage_root = std::env::var("OTA_STORAGE_ROOT")
            .unwrap_or_else(|_| "./storages/ota".to_owned())
            .into();
        let key_hex = std::env::var("OTA_PUBLIC_KEY")
            .context("OTA_PUBLIC_KEY must be set (64 hex chars, Ed25519 public key)")?;
        let verifying_keys = verifying_keys_from_list(&key_hex)?;
        Ok(Self {
            storage_root,
            verifying_keys,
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
            verifying_keys: vec![signing.verifying_key()],
        }
    }
}

/// Runtime configuration for background (map) assets (ADR-028).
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

/// Decode a list of Ed25519 public keys separated by commas or whitespace.
///
/// # Errors
///
/// Returns an error if the list is empty or any entry fails [`verifying_key_from_hex`]. No
/// entry is skipped: a typo would otherwise shrink a rotation window without a word.
pub fn verifying_keys_from_list(raw: &str) -> anyhow::Result<Vec<VerifyingKey>> {
    let keys = raw
        .split([',', ' ', '\t', '\r', '\n'])
        .filter(|t| !t.is_empty())
        .map(verifying_key_from_hex)
        .collect::<anyhow::Result<Vec<_>>>()?;
    if keys.is_empty() {
        anyhow::bail!("OTA_PUBLIC_KEY holds no key");
    }
    Ok(keys)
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
    use super::{
        OtaConfig, PoolConfig, parse_trusted_proxies, verifying_key_from_hex,
        verifying_keys_from_list,
    };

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
        let expected = OtaConfig::for_tests(".").verifying_keys[0];
        let hex_key = hex::encode(expected.to_bytes());
        let parsed = verifying_key_from_hex(&hex_key).expect("valid key");
        assert_eq!(parsed.to_bytes(), expected.to_bytes());
    }

    #[test]
    fn whitespace_is_tolerated() {
        let hex_key = hex::encode(OtaConfig::for_tests(".").verifying_keys[0].to_bytes());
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

    #[test]
    fn key_list_takes_commas_and_whitespace() {
        let a = hex::encode(
            ed25519_dalek::SigningKey::from_bytes(&[1u8; 32])
                .verifying_key()
                .to_bytes(),
        );
        let b = hex::encode(
            ed25519_dalek::SigningKey::from_bytes(&[2u8; 32])
                .verifying_key()
                .to_bytes(),
        );
        assert_eq!(verifying_keys_from_list(&a).expect("one key").len(), 1);
        assert_eq!(
            verifying_keys_from_list(&format!("{a},{b}"))
                .expect("comma")
                .len(),
            2
        );
        assert_eq!(
            verifying_keys_from_list(&format!(" {a} ,\n{b}\t"))
                .expect("mixed")
                .len(),
            2
        );
    }

    #[test]
    fn pool_settings_keep_the_defaults_and_take_overrides() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |key: &str| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, v)| (*v).to_owned())
            }
        };
        assert_eq!(
            PoolConfig::from_lookup(env(&[])).expect("defaults"),
            PoolConfig::default()
        );
        let set = PoolConfig::from_lookup(env(&[
            ("DATABASE_POOL_MAX", "12"),
            ("DATABASE_STATEMENT_TIMEOUT_SECS", "0"),
        ]))
        .expect("overrides");
        assert_eq!(set.max_connections, 12);
        assert!(set.statement_timeout.is_zero());
        assert_eq!(set.acquire_timeout, PoolConfig::default().acquire_timeout);

        assert!(PoolConfig::from_lookup(env(&[("DATABASE_POOL_MAX", "0")])).is_err());
        assert!(PoolConfig::from_lookup(env(&[("DATABASE_IDLE_TIMEOUT_SECS", "-1")])).is_err());
        assert!(
            PoolConfig::from_lookup(env(&[("DATABASE_ACQUIRE_TIMEOUT_SECS", "soon")])).is_err()
        );
    }

    #[test]
    fn key_list_refuses_empty_and_bad_entries() {
        let a = hex::encode(
            ed25519_dalek::SigningKey::from_bytes(&[1u8; 32])
                .verifying_key()
                .to_bytes(),
        );
        assert!(verifying_keys_from_list("").is_err());
        assert!(verifying_keys_from_list(" , ").is_err());
        assert!(verifying_keys_from_list(&format!("{a},not-hex")).is_err());
    }
}
