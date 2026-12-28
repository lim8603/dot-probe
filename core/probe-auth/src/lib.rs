//! The access token the Solution Server mints and every server beside it reads.
//!
//! One payload shape ([`Claims`]) and one verifier ([`TokenVerifier`]) for the issuer,
//! the Fleet and both simulators, so a token one of them takes is a token all of them
//! take. Only what is common lives here: which token types a server accepts and which
//! roles it allows stay with the server that gates on them (ADR-029).

use jsonwebtoken::errors::{Error, ErrorKind};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// How far the issuer's clock and the verifying host's may differ before a token reads
/// as expired or not yet issued. Stated here rather than left to the library default:
/// two hosts' clocks are compared, and the gap is theirs to keep inside it by time
/// synchronisation.
pub const CLOCK_LEEWAY_S: u64 = 60;

/// Which kind of token a set of claims represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenType {
    /// Short-lived token authorizing API calls.
    Access,
    /// Long-lived token used only to mint fresh access tokens.
    Refresh,
    /// Short-lived token for the servers beside Solution (the fleet, the order
    /// simulator). Solution refuses it: the console sends it to the fleet address master
    /// data names, so whoever answers there must not be handed a credential for
    /// Solution's own API. See ADR-029.
    FleetAccess,
}

/// The JWT payload, written by the issuer and read by [`TokenVerifier`]. Unknown claims
/// are ignored on reading, so the issuer can add fields without breaking a verifier.
#[derive(Debug, Serialize)]
pub struct Claims {
    /// User id.
    pub sub: Uuid,
    /// The caller's role (a `ROLE_LADDER` rung), carried so authorization needs no
    /// round-trip to the issuer's database.
    pub role: String,
    /// Which kind of token; each server accepts the one it is for.
    pub token_type: TokenType,
    /// Expiry (Unix seconds).
    pub exp: i64,
    /// Issued at (Unix seconds), by the issuer's clock. When the claim is present it is
    /// a whole number; a token without it reads as `0`.
    pub iat: i64,
}

/// The payload as read: `iat` stays optional here so a verifier can tell a token that
/// carries no `iat` from one that carries `0`.
#[derive(Deserialize)]
struct Wire {
    sub: Uuid,
    role: String,
    token_type: TokenType,
    exp: i64,
    #[serde(default, deserialize_with = "present_integer")]
    iat: Option<i64>,
}

/// A claim that may be absent but, when present, is a whole number: `null` is not
/// "absent".
fn present_integer<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
    i64::deserialize(d).map(Some)
}

/// Verifier for HS256 tokens signed with one shared secret.
pub struct TokenVerifier {
    key: DecodingKey,
    validation: Validation,
    require_iat: bool,
}

impl std::fmt::Debug for TokenVerifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print the key material.
        f.debug_struct("TokenVerifier").finish_non_exhaustive()
    }
}

impl TokenVerifier {
    /// A verifier for tokens signed with `secret`: HS256, `exp` required and checked
    /// within [`CLOCK_LEEWAY_S`].
    #[must_use]
    pub fn from_secret(secret: &[u8]) -> Self {
        let mut validation = Validation::new(Algorithm::HS256);
        validation.leeway = CLOCK_LEEWAY_S;
        Self {
            key: DecodingKey::from_secret(secret),
            validation,
            require_iat: false,
        }
    }

    /// The same verifier, refusing a token that carries no `iat` at all. The issuer
    /// reads its own tokens this way; a server that only verifies takes a token
    /// without it.
    #[must_use]
    pub fn requiring_iat(mut self) -> Self {
        self.require_iat = true;
        self
    }

    /// Verify the signature and expiry of `token` and read its claims.
    ///
    /// # Errors
    ///
    /// The library's error when the token is malformed, signed with another key,
    /// expired, or carries a claim of the wrong shape (an `iat` that is not an
    /// integer, say). Whether the token is of the type a server takes is the caller's
    /// to check.
    pub fn decode(&self, token: &str) -> Result<Claims, Error> {
        self.read(token, &self.validation)
    }

    /// Read the claims of a token that is signed with this key whether or not it has
    /// expired — for explaining a refusal, never for granting access.
    ///
    /// # Errors
    ///
    /// As [`TokenVerifier::decode`], except that expiry is not checked.
    pub fn decode_ignoring_expiry(&self, token: &str) -> Result<Claims, Error> {
        let mut validation = self.validation.clone();
        validation.validate_exp = false;
        self.read(token, &validation)
    }

    fn read(&self, token: &str, validation: &Validation) -> Result<Claims, Error> {
        let wire = decode::<Wire>(token, &self.key, validation)?.claims;
        if self.require_iat && wire.iat.is_none() {
            return Err(ErrorKind::MissingRequiredClaim("iat".to_owned()).into());
        }
        Ok(Claims {
            sub: wire.sub,
            role: wire.role,
            token_type: wire.token_type,
            exp: wire.exp,
            iat: wire.iat.unwrap_or_default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Claims, ErrorKind, TokenType, TokenVerifier};
    use jsonwebtoken::{EncodingKey, Header, encode};
    use serde_json::{Value, json};
    use uuid::Uuid;

    const SECRET: &[u8] = b"probe-auth-test-secret-at-least-32-bytes";

    fn now() -> i64 {
        i64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("after epoch")
                .as_secs(),
        )
        .expect("fits i64")
    }

    /// A payload as it appears on the wire, so each test says exactly which claims it
    /// carries and in what shape.
    fn sign(payload: &Value) -> String {
        encode(
            &Header::default(),
            payload,
            &EncodingKey::from_secret(SECRET),
        )
        .expect("encode")
    }

    fn payload(exp: i64, iat: Option<Value>) -> Value {
        let mut payload = json!({
            "sub": Uuid::new_v4(),
            "role": "Operator",
            "token_type": "fleet_access",
            "exp": exp,
        });
        if let Some(iat) = iat {
            payload["iat"] = iat;
        }
        payload
    }

    #[test]
    fn a_token_is_read_back_as_issued() {
        let token = sign(&payload(now() + 300, Some(json!(now()))));
        let claims = TokenVerifier::from_secret(SECRET)
            .decode(&token)
            .expect("verified");
        assert_eq!(claims.role, "Operator");
        assert_eq!(claims.token_type, TokenType::FleetAccess);
    }

    #[test]
    fn claims_written_and_read_are_the_same_claims() {
        let issued = Claims {
            sub: Uuid::new_v4(),
            role: "Manager".to_owned(),
            token_type: TokenType::Refresh,
            exp: now() + 300,
            iat: now(),
        };
        let token = encode(
            &Header::default(),
            &issued,
            &EncodingKey::from_secret(SECRET),
        )
        .expect("encode");
        let read = TokenVerifier::from_secret(SECRET)
            .requiring_iat()
            .decode(&token)
            .expect("verified");
        assert_eq!(
            (read.sub, read.role, read.token_type, read.exp, read.iat),
            (
                issued.sub,
                issued.role,
                issued.token_type,
                issued.exp,
                issued.iat
            )
        );
    }

    /// Only the algorithm the secret signs with is taken.
    #[test]
    fn a_token_signed_with_another_algorithm_is_refused() {
        let token = encode(
            &Header::new(jsonwebtoken::Algorithm::HS384),
            &payload(now() + 300, Some(json!(now()))),
            &EncodingKey::from_secret(SECRET),
        )
        .expect("encode");
        let refused = TokenVerifier::from_secret(SECRET)
            .decode(&token)
            .expect_err("refused");
        assert!(matches!(refused.kind(), ErrorKind::InvalidAlgorithm));
    }

    /// `iat` is optional, but when present it is a whole number of seconds.
    #[test]
    fn an_iat_that_is_not_an_integer_is_refused() {
        let verifier = TokenVerifier::from_secret(SECRET);
        for iat in [json!("1700000000"), json!(1.5), json!(null), json!(true)] {
            let token = sign(&payload(now() + 300, Some(iat.clone())));
            assert!(verifier.decode(&token).is_err(), "iat {iat}");
        }
    }

    #[test]
    fn a_token_without_iat_is_taken_unless_it_is_required() {
        let token = sign(&payload(now() + 300, None));
        let claims = TokenVerifier::from_secret(SECRET)
            .decode(&token)
            .expect("verified");
        assert_eq!(claims.iat, 0);
        let refused = TokenVerifier::from_secret(SECRET)
            .requiring_iat()
            .decode(&token)
            .expect_err("refused");
        assert!(matches!(
            refused.kind(),
            ErrorKind::MissingRequiredClaim(claim) if claim == "iat"
        ));
    }

    #[test]
    fn a_token_without_exp_is_refused() {
        let mut body = payload(0, Some(json!(now())));
        body.as_object_mut().expect("object").remove("exp");
        assert!(
            TokenVerifier::from_secret(SECRET)
                .decode(&sign(&body))
                .is_err()
        );
    }

    /// An `exp` of the wrong type is no expiry at all, so it is refused like a missing
    /// one. jsonwebtoken before 10.3 skips the check of such a claim unless it is
    /// required, as `exp` is here (GHSA-h395-gr6q-cpjc).
    #[test]
    fn an_exp_that_is_not_a_number_is_refused() {
        for exp in [json!("99999999999"), json!(null), json!(true), json!([1])] {
            let mut payload = payload(now() + 300, Some(json!(now())));
            payload["exp"] = exp.clone();
            let refused = TokenVerifier::from_secret(SECRET).decode(&sign(&payload));
            assert!(refused.is_err(), "exp {exp}");
        }
    }

    #[test]
    fn expiry_is_checked_past_the_leeway() {
        let verifier = TokenVerifier::from_secret(SECRET);
        let within = sign(&payload(now() - 30, Some(json!(now() - 400))));
        assert!(verifier.decode(&within).is_ok(), "inside the leeway");
        let past = sign(&payload(now() - 120, Some(json!(now() - 500))));
        let err = verifier.decode(&past).expect_err("expired");
        assert!(matches!(err.kind(), ErrorKind::ExpiredSignature));
        assert!(verifier.decode_ignoring_expiry(&past).is_ok());
    }

    #[test]
    fn another_secret_is_refused() {
        let token = sign(&payload(now() + 300, Some(json!(now()))));
        assert!(
            TokenVerifier::from_secret(b"a-completely-different-secret-key-value")
                .decode(&token)
                .is_err()
        );
    }
}
