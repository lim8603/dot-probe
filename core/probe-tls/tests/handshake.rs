//! 실제 핸드셰이크로 확인한다 — 설정이 조립된다는 것과 연결이 선다는 것은 다르다.
//!
//! 특히 **음성 대조**가 요점이다. mTLS 를 켰다고 적어 놓고 실제로는 인증서 없는
//! 연결을 받아 주면, 우리는 인가가 있다고 믿으면서 없는 상태로 운영하게 된다.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing (RSK-014 (3) / TASK-140).
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::Arc;

use probe_tls::issue::{LeafKind, new_ca, new_leaf};
use probe_tls::{ClientTlsMaterial, ServerTlsMaterial, TlsListener};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls::pki_types::ServerName;

struct Site {
    ca_pem: String,
    server: (String, String),
    client: (String, String),
}

fn issue_site() -> Site {
    let ca = new_ca("handshake-test", 30).expect("CA");
    let server = new_leaf(
        &ca.cert_pem,
        &ca.key_pem,
        LeafKind::Server,
        &["localhost".to_owned()],
        7,
    )
    .expect("server leaf");
    let client =
        new_leaf(&ca.cert_pem, &ca.key_pem, LeafKind::Client, &[], 7).expect("client leaf");
    Site {
        ca_pem: ca.cert_pem,
        server: (server.cert_pem, server.key_pem),
        client: (client.cert_pem, client.key_pem),
    }
}

/// 한 번 받고 한 줄 돌려주는 최소 서버. axum 을 통과시키지 않는 이유는
/// 여기서 재는 것이 **전송 계층**이기 때문이다.
async fn spawn_echo(site: &Site, mutual: bool) -> std::net::SocketAddr {
    let material = ServerTlsMaterial {
        cert_pem: site.server.0.clone().into_bytes(),
        key_pem: site.server.1.clone().into_bytes(),
        client_ca_pem: mutual.then(|| site.ca_pem.clone().into_bytes()),
    };
    let config = probe_tls::rustls_server_config(&material).expect("server config");

    let tcp = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = tcp.local_addr().expect("addr");
    let mut listener = TlsListener::from_listener(tcp, config).expect("listener");

    tokio::spawn(async move {
        use axum::serve::Listener as _;
        loop {
            let (mut stream, _peer) = listener.accept().await;
            tokio::spawn(async move {
                let mut buf = [0_u8; 16];
                if stream.read(&mut buf).await.is_ok() {
                    let _ = stream.write_all(b"pong").await;
                    let _ = stream.flush().await;
                }
            });
        }
    });
    addr
}

async fn dial(
    addr: std::net::SocketAddr,
    site: &Site,
    with_identity: bool,
) -> Result<String, String> {
    let material = ClientTlsMaterial {
        ca_pem: site.ca_pem.clone().into_bytes(),
        identity: with_identity.then(|| {
            (
                site.client.0.clone().into_bytes(),
                site.client.1.clone().into_bytes(),
            )
        }),
    };
    let config = probe_tls::rustls_client_config(&material).map_err(|e| e.to_string())?;
    let connector = TlsConnector::from(Arc::clone(&config));
    let tcp = TcpStream::connect(addr).await.map_err(|e| e.to_string())?;
    let name = ServerName::try_from("localhost").map_err(|e| e.to_string())?;

    let mut tls = connector
        .connect(name, tcp)
        .await
        .map_err(|e| format!("handshake: {e}"))?;
    tls.write_all(b"ping").await.map_err(|e| e.to_string())?;
    tls.flush().await.map_err(|e| e.to_string())?;

    let mut buf = [0_u8; 8];
    let n = tls.read(&mut buf).await.map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&buf[..n]).into_owned())
}

#[tokio::test]
async fn a_client_holding_the_site_ca_completes_the_handshake() {
    let site = issue_site();
    let addr = spawn_echo(&site, false).await;
    assert_eq!(dial(addr, &site, false).await.as_deref(), Ok("pong"));
}

#[tokio::test]
async fn mutual_tls_accepts_a_client_that_presents_a_certificate() {
    let site = issue_site();
    let addr = spawn_echo(&site, true).await;
    assert_eq!(dial(addr, &site, true).await.as_deref(), Ok("pong"));
}

/// 음성 대조 — 이것이 통과하면 mTLS 는 이름만 있는 것이다.
#[tokio::test]
async fn mutual_tls_refuses_a_client_that_presents_none() {
    let site = issue_site();
    let addr = spawn_echo(&site, true).await;
    let outcome = dial(addr, &site, false).await;
    assert!(
        outcome.is_err(),
        "a client with no certificate reached an mTLS listener: {outcome:?}"
    );
}

/// 다른 사이트의 CA 로는 서버를 믿지 못한다 — CA 검증이 실제로 걸려 있다는 확인.
#[tokio::test]
async fn a_certificate_from_another_site_is_not_trusted() {
    let site = issue_site();
    let stranger = issue_site();
    let addr = spawn_echo(&site, false).await;

    let mixed = Site {
        ca_pem: stranger.ca_pem,
        server: site.server.clone(),
        client: site.client.clone(),
    };
    let outcome = dial(addr, &mixed, false).await;
    assert!(
        outcome.is_err(),
        "a server signed by a different CA was trusted: {outcome:?}"
    );
}
