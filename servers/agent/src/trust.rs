//! Integrity and signatures: the agent installs because the signature is valid, not
//! because it trusts the sender. See ADR-047.
//!
//! The agent checks received bytes twice: once on receipt (it does not keep something
//! corrupt) and again right before installing (the file may have changed while it sat on
//! disk). The same functions answer both times, so the question *which check is the real
//! one* never arises.
//!
//! # Keys are a list
//!
//! `OTA_PUBLIC_KEY` takes several keys (separated by commas or whitespace). With a single
//! public key, rotation would depend on reinstall order: an agent that only knows the old key
//! rejects a release signed with the new one, and fixing that agent needs exactly that path.
//! A window in which both keys are trusted makes rotation a one-way operation.
//!
//! Any trusted key verifying is a pass, and which key it was is not recorded: the fact
//! worth keeping is *it was a signature we trust*, not which generation.

use ed25519_dalek::{Signature, Verifier as _, VerifyingKey};
use sha2::{Digest as _, Sha256};

/// Why this release cannot be accepted.
#[derive(Debug, thiserror::Error)]
pub enum TrustError {
    /// No trusted key at all. This error must surface at startup: discovering it at install
    /// time means the host has already downloaded every file.
    #[error("no trusted OTA public key configured (set OTA_PUBLIC_KEY)")]
    NoKeys,
    /// The key string is not an Ed25519 public key.
    #[error("OTA public key `{key}` is not a 32-byte hex Ed25519 point")]
    BadKey {
        /// The value that could not be read.
        key: String,
    },
    /// The signature string is not an Ed25519 signature.
    #[error("signature is not 64-byte hex: {0}")]
    BadSignature(String),
    /// What arrived differs from what was expected.
    #[error("hash mismatch — expected {expected}, got {actual}")]
    HashMismatch {
        /// What the command said.
        expected: String,
        /// What actually arrived.
        actual: String,
    },
    /// The signature does not verify against any key we trust.
    #[error("signature does not verify against any trusted key")]
    Untrusted,
}

/// Signing keys this agent trusts.
#[derive(Debug, Clone, Default)]
pub struct TrustedKeys {
    keys: Vec<VerifyingKey>,
}

impl TrustedKeys {
    /// Reads `OTA_PUBLIC_KEY` from the environment (comma- or whitespace-separated).
    ///
    /// # Errors
    ///
    /// [`TrustError::NoKeys`] when unset or empty, [`TrustError::BadKey`] when an unreadable
    /// value is among them.
    pub fn from_env() -> Result<Self, TrustError> {
        let raw = std::env::var(ENV_PUBLIC_KEY).map_err(|_| TrustError::NoKeys)?;
        Self::parse(&raw)
    }

    /// Builds from a separated hex list.
    ///
    /// # Errors
    ///
    /// [`TrustError::NoKeys`] when there is no valid key, [`TrustError::BadKey`] when any entry
    /// cannot be read. Nothing is skipped silently: the worst outcome is a typo halving the
    /// rotation window without a word.
    pub fn parse(raw: &str) -> Result<Self, TrustError> {
        let mut keys = Vec::new();
        for token in raw.split([',', ' ', '\t', '\n']).filter(|t| !t.is_empty()) {
            keys.push(parse_key(token)?);
        }
        if keys.is_empty() {
            return Err(TrustError::NoKeys);
        }
        Ok(Self { keys })
    }

    /// Number of trusted keys, which tells whether a rotation window is open.
    #[must_use]
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// Whether there are no keys. Always `false`, since [`Self::parse`] never builds an empty
    /// set; clippy asks for it alongside `len`.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// Whether these bytes carry a signature we trust.
    ///
    /// # Errors
    ///
    /// [`TrustError::BadSignature`] when it is not a signature, [`TrustError::Untrusted`] when
    /// no key verifies it.
    pub fn verify(&self, bytes: &[u8], signature_hex: &str) -> Result<(), TrustError> {
        let raw = hex::decode(signature_hex.trim())
            .map_err(|e| TrustError::BadSignature(e.to_string()))?;
        let raw: [u8; 64] = raw
            .try_into()
            .map_err(|_| TrustError::BadSignature("expected 64 bytes".to_owned()))?;
        let signature = Signature::from_bytes(&raw);

        if self
            .keys
            .iter()
            .any(|key| key.verify(bytes, &signature).is_ok())
        {
            Ok(())
        } else {
            Err(TrustError::Untrusted)
        }
    }
}

/// Environment variable holding the trusted signing keys. Same name as in Solution: it is
/// the same fact, and two names would let a deployment change only one.
pub const ENV_PUBLIC_KEY: &str = "OTA_PUBLIC_KEY";

fn parse_key(token: &str) -> Result<VerifyingKey, TrustError> {
    let bad = || TrustError::BadKey {
        key: token.to_owned(),
    };
    let raw = hex::decode(token).map_err(|_| bad())?;
    let raw: [u8; 32] = raw.try_into().map_err(|_| bad())?;
    VerifyingKey::from_bytes(&raw).map_err(|_| bad())
}

/// SHA-256 as hex; the same function Solution uses when it records an upload in the ledger.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Streaming hasher that computes while receiving.
///
/// Hashing the file after it has fully arrived would read the disk twice. Signature
/// verification needs all bytes and reads once more anyway (see below), but the hash is done
/// by the time receipt ends.
///
/// Signature verification holds the whole release in memory. Ed25519 is a pure signature
/// with no partial verification, and that holds up while uploads are capped at 256 MiB
/// (Solution `sw_releases`). Handling larger artifacts would mean switching to prehashed
/// signatures (Ed25519ph), a change the signing side and every verifier must make together.
#[derive(Debug, Default)]
pub struct Hasher {
    inner: Sha256,
    received: u64,
}

impl Hasher {
    /// A new hasher.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds one chunk.
    pub fn update(&mut self, chunk: &[u8]) {
        self.inner.update(chunk);
        self.received += chunk.len() as u64;
    }

    /// Bytes received so far.
    #[must_use]
    pub fn received(&self) -> u64 {
        self.received
    }

    /// Finishes and returns hex.
    #[must_use]
    pub fn finish(self) -> String {
        hex::encode(self.inner.finalize())
    }
}

/// Whether what arrived matches what was expected.
///
/// # Errors
///
/// [`TrustError::HashMismatch`] when they differ.
pub fn expect_hash(expected: &str, actual: &str) -> Result<(), TrustError> {
    if expected.trim().eq_ignore_ascii_case(actual) {
        Ok(())
    } else {
        Err(TrustError::HashMismatch {
            expected: expected.trim().to_owned(),
            actual: actual.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer as _, SigningKey};

    fn key_pair(seed: u8) -> (SigningKey, String) {
        let signing = SigningKey::from_bytes(&[seed; 32]);
        let public = hex::encode(signing.verifying_key().to_bytes());
        (signing, public)
    }

    #[test]
    fn a_signature_from_a_trusted_key_verifies() {
        let (signing, public) = key_pair(7);
        let keys = TrustedKeys::parse(&public).expect("one key");
        let payload = b"release bytes";
        let signature = hex::encode(signing.sign(payload).to_bytes());

        assert!(keys.verify(payload, &signature).is_ok());
    }

    /// Negative control: a pass means nothing unless verification is shown to reject too.
    #[test]
    fn a_signature_from_an_unknown_key_is_refused() {
        let (_, trusted) = key_pair(7);
        let (stranger, _) = key_pair(9);
        let keys = TrustedKeys::parse(&trusted).expect("one key");
        let payload = b"release bytes";
        let signature = hex::encode(stranger.sign(payload).to_bytes());

        assert!(matches!(
            keys.verify(payload, &signature),
            Err(TrustError::Untrusted)
        ));
    }

    #[test]
    fn tampered_bytes_do_not_verify() {
        let (signing, public) = key_pair(7);
        let keys = TrustedKeys::parse(&public).expect("one key");
        let signature = hex::encode(signing.sign(b"release bytes").to_bytes());

        assert!(matches!(
            keys.verify(b"release bytez", &signature),
            Err(TrustError::Untrusted)
        ));
    }

    /// Rotation window: two keys are trusted at once. Without it, an agent that knows only
    /// the old key rejects a release signed with the new one, and that release path is the very
    /// one needed to fix the agent.
    #[test]
    fn either_key_in_the_rotation_window_passes() {
        let (old, old_pub) = key_pair(1);
        let (new, new_pub) = key_pair(2);
        let keys = TrustedKeys::parse(&format!("{old_pub},{new_pub}")).expect("two keys");
        assert_eq!(keys.len(), 2);

        for signer in [&old, &new] {
            let signature = hex::encode(signer.sign(b"payload").to_bytes());
            assert!(keys.verify(b"payload", &signature).is_ok());
        }
    }

    /// A typo is not skipped silently; otherwise the agent would start with half the rotation
    /// window and nobody would know.
    #[test]
    fn one_unreadable_key_fails_the_whole_list() {
        let (_, good) = key_pair(3);
        assert!(matches!(
            TrustedKeys::parse(&format!("{good},not-a-key")),
            Err(TrustError::BadKey { .. })
        ));
    }

    #[test]
    fn an_empty_list_is_no_keys() {
        assert!(matches!(TrustedKeys::parse("  "), Err(TrustError::NoKeys)));
    }

    #[test]
    fn the_streaming_hash_matches_the_whole_buffer() {
        let mut hasher = Hasher::new();
        hasher.update(b"abc");
        hasher.update(b"def");
        assert_eq!(hasher.received(), 6);
        assert_eq!(hasher.finish(), sha256_hex(b"abcdef"));
    }

    #[test]
    fn hash_comparison_ignores_case_but_not_content() {
        assert!(expect_hash("ABCD", "abcd").is_ok());
        assert!(matches!(
            expect_hash("abcd", "abce"),
            Err(TrustError::HashMismatch { .. })
        ));
    }
}
