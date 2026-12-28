//! Access tokens the REST surface accepts, signed with the suites' one secret.

use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use uuid::Uuid;

/// The secret the suites' `WsAuth` is built with.
pub const SECRET: &[u8] = b"an-integration-test-secret-of-32-bytes-plus";

/// The claims `WsAuth` reads.
#[derive(serde::Serialize)]
pub struct Claims {
    pub sub: Uuid,
    pub role: String,
    pub token_type: &'static str,
    pub exp: i64,
    pub iat: i64,
}

/// A fleet access token for `sub` with `role`, valid for 15 minutes.
pub fn token(sub: Uuid, role: &str) -> String {
    let iat = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock after epoch")
            .as_secs(),
    )
    .expect("timestamp fits i64");
    encode(
        &Header::new(Algorithm::HS256),
        &Claims {
            sub,
            role: role.to_owned(),
            token_type: "fleet_access",
            exp: iat + 900,
            iat,
        },
        &EncodingKey::from_secret(SECRET),
    )
    .expect("encode")
}

/// A fleet access token with `role` for a subject made up for the call.
pub fn token_as(role: &str) -> String {
    token(Uuid::new_v4(), role)
}
