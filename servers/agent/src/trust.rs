//! 무결성과 서명 — **보낸 쪽을 믿어서 설치하는 것이 아니다** (ADR-047, TASK-064 ③-a).
//!
//! agent 는 받은 바이트를 두 번 본다: 받을 때 한 번(썩은 것을 보관하지 않는다),
//! 설치 직전에 또 한 번(디스크에 있던 사이에 바뀌었을 수 있다). 두 번 다 같은
//! 함수가 답하므로 *"어느 쪽 판정이 진짜인가"* 라는 질문이 생기지 않는다.
//!
//! # 키는 목록이다
//!
//! `OTA_PUBLIC_KEY` 는 **여러 개**를 받는다(쉼표 또는 공백). 공개키가 하나뿐이면
//! 회전이 **재설치 순서에 의존한다** — 새 키로 서명한 릴리즈를 아직 옛 키만 아는
//! agent 가 거부하고, 그 agent 를 고치려면 바로 그 경로가 필요하다. 두 키를 동시에
//! 믿는 창을 두면 회전이 한 방향 작업이 된다 (TASK-064 §착수 결정 3).
//!
//! **믿는 키 중 하나라도 맞으면 통과**이고, 어느 키였는지는 남기지 않는다 — 남겨야
//! 할 사실은 *"우리가 믿는 서명이었다"* 이지 어느 판이었는지가 아니다.

use ed25519_dalek::{Signature, Verifier as _, VerifyingKey};
use sha2::{Digest as _, Sha256};

/// 이 릴리즈를 받아들일 수 없는 이유.
#[derive(Debug, thiserror::Error)]
pub enum TrustError {
    /// 믿는 키가 하나도 없다. **이것은 기동 시점에 걸려야 하는 오류다** — 설치할
    /// 때 알게 되면 그 호스트는 이미 파일을 다 받아 놓은 뒤다.
    #[error("no trusted OTA public key configured (set OTA_PUBLIC_KEY)")]
    NoKeys,
    /// 키 문자열이 Ed25519 공개키가 아니다.
    #[error("OTA public key `{key}` is not a 32-byte hex Ed25519 point")]
    BadKey {
        /// 읽을 수 없던 값.
        key: String,
    },
    /// 서명 문자열이 Ed25519 서명이 아니다.
    #[error("signature is not 64-byte hex: {0}")]
    BadSignature(String),
    /// 받은 것이 기대한 것과 다르다.
    #[error("hash mismatch — expected {expected}, got {actual}")]
    HashMismatch {
        /// 명령이 말한 것.
        expected: String,
        /// 실제로 받은 것.
        actual: String,
    },
    /// 서명이 우리가 믿는 어느 키로도 맞지 않는다.
    #[error("signature does not verify against any trusted key")]
    Untrusted,
}

/// 이 agent 가 믿는 서명 키들.
#[derive(Debug, Clone, Default)]
pub struct TrustedKeys {
    keys: Vec<VerifyingKey>,
}

impl TrustedKeys {
    /// 환경변수 `OTA_PUBLIC_KEY` 에서 읽는다 (쉼표 또는 공백 구분).
    ///
    /// # Errors
    ///
    /// 값이 없거나 비었으면 [`TrustError::NoKeys`], 읽을 수 없는 값이 섞여 있으면
    /// [`TrustError::BadKey`].
    pub fn from_env() -> Result<Self, TrustError> {
        let raw = std::env::var(ENV_PUBLIC_KEY).map_err(|_| TrustError::NoKeys)?;
        Self::parse(&raw)
    }

    /// 구분된 hex 목록에서 만든다.
    ///
    /// # Errors
    ///
    /// 유효한 키가 하나도 없으면 [`TrustError::NoKeys`], 하나라도 읽히지 않으면
    /// [`TrustError::BadKey`] — **조용히 건너뛰지 않는다.** 오타 하나가 회전 창을
    /// 반으로 줄여 놓고 아무 말도 안 하는 것이 가장 나쁘다.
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

    /// 믿는 키 수. 회전 창이 열려 있는지를 기동 배너가 말할 때 쓴다.
    #[must_use]
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// 비었는가. [`Self::parse`] 가 빈 것을 만들지 않으므로 항상 `false` 다 —
    /// `len` 이 있으면 clippy 가 이것도 요구한다.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// 이 바이트가 **우리가 믿는 서명**을 달고 있는지.
    ///
    /// # Errors
    ///
    /// 서명 형식이 아니면 [`TrustError::BadSignature`], 어느 키로도 맞지 않으면
    /// [`TrustError::Untrusted`].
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

/// 믿는 서명 키를 싣는 환경변수. **Solution 과 같은 이름이다** — 같은 사실이라
/// 이름이 둘이면 배포할 때 한쪽만 바뀐다.
pub const ENV_PUBLIC_KEY: &str = "OTA_PUBLIC_KEY";

fn parse_key(token: &str) -> Result<VerifyingKey, TrustError> {
    let bad = || TrustError::BadKey {
        key: token.to_owned(),
    };
    let raw = hex::decode(token).map_err(|_| bad())?;
    let raw: [u8; 32] = raw.try_into().map_err(|_| bad())?;
    VerifyingKey::from_bytes(&raw).map_err(|_| bad())
}

/// SHA-256 을 hex 로. Solution 이 업로드 때 계산해 원장에 적은 것과 같은 함수다.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// 스트리밍 해셔 — 받으면서 계산한다.
///
/// 다 받은 뒤 파일을 다시 읽어 해시하면 **디스크를 두 번 읽는다.** 서명 검증은
/// 전체 바이트가 필요해 어차피 한 번 더 읽지만(⚠ 아래), 해시만은 받는 김에 끝난다.
///
/// ⚠ **서명 검증은 전체를 메모리에 든다.** Ed25519 는 순수 서명이라 부분 검증이
/// 없고, 업로드 상한이 256 MiB 라(Solution `sw_packages`) 지금은 성립한다. 더
/// 큰 물건을 다루게 되면 **사전해시 서명**(Ed25519ph)으로 바꿔야 하고, 그것은
/// 서명을 만드는 쪽(TASK-149)과 검증하는 쪽 셋이 함께 움직이는 변경이다.
#[derive(Debug, Default)]
pub struct Hasher {
    inner: Sha256,
    received: u64,
}

impl Hasher {
    /// 새 해셔.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 청크 하나를 먹인다.
    pub fn update(&mut self, chunk: &[u8]) {
        self.inner.update(chunk);
        self.received += chunk.len() as u64;
    }

    /// 지금까지 받은 바이트 수.
    #[must_use]
    pub fn received(&self) -> u64 {
        self.received
    }

    /// 마무리해서 hex 로.
    #[must_use]
    pub fn finish(self) -> String {
        hex::encode(self.inner.finalize())
    }
}

/// 받은 것이 기대한 것과 같은지.
///
/// # Errors
///
/// 다르면 [`TrustError::HashMismatch`].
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

    /// 양성 대조 — 검증이 실제로 **거절도 한다**는 것을 확인하지 않으면
    /// "통과했다"는 사실에 의미가 없다.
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

    /// 회전 창 — **두 키를 동시에 믿는다.** 이것이 없으면 새 키로 서명한 릴리즈를
    /// 옛 키만 아는 agent 가 거부하고, 그 agent 를 고칠 경로가 바로 그 경로다.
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

    /// 오타는 **조용히 건너뛰지 않는다** — 그랬다면 회전 창이 반으로 줄어든 채
    /// 기동하고, 아무도 그 사실을 모른다.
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
