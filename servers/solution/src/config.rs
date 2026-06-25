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

/// Runtime configuration for OTA package handling.
#[derive(Clone)]
pub struct OtaConfig {
    /// Directory under which uploaded package files are written.
    pub storage_root: PathBuf,
    /// Trusted signing-authority public key; uploads/deploys verify against it.
    pub verifying_key: VerifyingKey,
}

impl OtaConfig {
    /// Build from the environment: `OTA_STORAGE_ROOT` (default `./ota-storage`)
    /// and `OTA_PUBLIC_KEY` (64 hex chars = 32-byte Ed25519 public key, required).
    ///
    /// # Errors
    ///
    /// Returns an error if `OTA_PUBLIC_KEY` is unset or is not a valid 32-byte
    /// hex-encoded Ed25519 public key.
    pub fn from_env() -> anyhow::Result<Self> {
        let storage_root = std::env::var("OTA_STORAGE_ROOT")
            .unwrap_or_else(|_| "./ota-storage".to_owned())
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
    use super::{OtaConfig, verifying_key_from_hex};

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
