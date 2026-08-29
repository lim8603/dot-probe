//! Probe 서버의 전송 보안 — TLS 재료 적재, mTLS 정책, 사이트 CA 발급.
//!
//! **왜 크레이트 하나인가.** 네 수신 표면(Solution HTTP · Fleet gRPC · Fleet WS ·
//! order-sim HTTP)이 같은 판정을 해야 한다. 각자 구현하면 언젠가 한 곳이 조금
//! 다르게 판단하고, **다르게 판단한 그 한 곳이 평문으로 뜬다.** B23(JWT 검증이
//! 세 곳에 복제된 것)이 같은 실패의 앞선 사례다.
//!
//! # 쓰는 법
//!
//! 수신 쪽(axum):
//!
//! ```no_run
//! # async fn demo(app: axum::Router, addr: std::net::SocketAddr) -> anyhow::Result<()> {
//! match probe_tls::server_transport()? {
//!     probe_tls::ServerTransport::Tls(material) => {
//!         let config = probe_tls::rustls_server_config(&material)?;
//!         let listener = probe_tls::TlsListener::bind(addr, config).await?;
//!         axum::serve(listener, app).await?;
//!     }
//!     probe_tls::ServerTransport::Plaintext => {
//!         let listener = tokio::net::TcpListener::bind(addr).await?;
//!         axum::serve(listener, app).await?;
//!     }
//! }
//! # Ok(()) }
//! ```
//!
//! [`ServerTransport::Plaintext`] 는 `insecure-plaintext` feature 없이는
//! **어떤 입력으로도 만들어지지 않는다** — 그 값을 내놓는 함수가 feature 뒤에만
//! 존재하기 때문이다. 호출부의 분기 자체는 늘 컴파일되므로 서버 코드에 `cfg` 가
//! 번지지 않고, 대신 **설정 실수로 평문이 되는 경로가 없다**는 성질을 얻는다.

pub mod expiry;
#[cfg(feature = "grpc")]
pub mod grpc;
#[cfg(feature = "issue")]
pub mod issue;
mod listener;
mod material;

pub use expiry::{WARN_WITHIN_DAYS, days_until_expiry};
pub use listener::{PeerAddr, TlsListener};
pub use material::{
    ClientTlsMaterial, ENV_AGENT_CLIENT_CA, ENV_CA, ENV_CERT, ENV_CLIENT_CA, ENV_CLIENT_CERT,
    ENV_CLIENT_KEY, ENV_KEY, ServerTlsMaterial, ServerTransport, client_material,
    rustls_client_config, rustls_server_config, server_transport, server_transport_with_client_ca,
};
