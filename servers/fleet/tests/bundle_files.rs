//! The bundle listener over real mTLS handshakes: a robot certificate fetches,
//! resumes with `Range`, and is told 404 for a bundle the fleet does not hold;
//! a certificate that names no robot, a missing certificate and another site's
//! CA get nothing.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::sync::Arc;

use probe_fleet_server::bundle_files::serve_bundle_files;
use probe_fleet_server::bundle_shelf::BundleShelf;
use probe_tls::issue::{Issued, LeafKind, new_ca, new_leaf, new_robot_leaf};
use probe_tls::{ClientTlsMaterial, ServerTlsMaterial, ServerTransport};
use probe_world::{BUNDLE_KIND_LAYOUT, BundleRef};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls::pki_types::ServerName;

const HASH: &str = "5e1f0c3a9b7d2e4f6a8c0b1d3e5f7a9c1b3d5e7f9a0c2e4f6b8d0a1c3e5f7b9d";
const BYTES: &[u8] = b"{\"format\":\"probe.layout.v1\"}";
const ROBOT: &str = "1b4e28ba-2fa1-11d2-883f-0016d3cca427";

struct Site {
    ca: Issued,
    server: Issued,
}

fn site(name: &str) -> Site {
    let ca = new_ca(name, 30).unwrap();
    let server = new_leaf(
        &ca.cert_pem,
        &ca.key_pem,
        LeafKind::Server,
        &["localhost".to_owned()],
        7,
    )
    .unwrap();
    Site { ca, server }
}

fn transport(site: &Site, client_ca: bool) -> ServerTransport {
    ServerTransport::Tls(Box::new(ServerTlsMaterial {
        cert_pem: site.server.cert_pem.clone().into_bytes(),
        key_pem: site.server.key_pem.clone().into_bytes(),
        client_ca_pem: client_ca.then(|| site.ca.cert_pem.clone().into_bytes()),
    }))
}

async fn serve(site: &Site) -> std::net::SocketAddr {
    let shelf = Arc::new(BundleShelf::default());
    let layout = BundleRef {
        kind: BUNDLE_KIND_LAYOUT.to_owned(),
        map: "m1".to_owned(),
        hash: HASH.to_owned(),
    };
    shelf.refresh(Some(&layout), None, |_| Some(BYTES.to_vec()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let transport = transport(site, true);
    tokio::spawn(async move {
        let _ = serve_bundle_files(listener, transport, shelf).await;
    });
    addr
}

struct Fetched {
    status: u16,
    headers: String,
    body: Vec<u8>,
}

/// One GET over TLS, presenting `identity` when given; `Err` when the
/// connection yields no response.
async fn get(
    addr: std::net::SocketAddr,
    trust: &Site,
    identity: Option<&Issued>,
    path: &str,
    range: Option<&str>,
) -> Result<Fetched, String> {
    let config = probe_tls::rustls_client_config(&ClientTlsMaterial {
        ca_pem: trust.ca.cert_pem.clone().into_bytes(),
        identity: identity.map(|i| {
            (
                i.cert_pem.clone().into_bytes(),
                i.key_pem.clone().into_bytes(),
            )
        }),
    })
    .unwrap();
    // HTTP/1.1 only: the request below is written by hand.
    let mut config = (*config).clone();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    let tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
    let mut tls = TlsConnector::from(Arc::new(config))
        .connect(ServerName::try_from("localhost").unwrap(), tcp)
        .await
        .map_err(|e| format!("handshake: {e}"))?;
    let range = range.map_or(String::new(), |r| format!("Range: {r}\r\n"));
    let request =
        format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n{range}\r\n");
    tls.write_all(request.as_bytes())
        .await
        .map_err(|e| e.to_string())?;

    let mut raw = Vec::new();
    let mut buf = [0_u8; 4096];
    loop {
        match tls.read(&mut buf).await {
            Ok(0) => break,
            Ok(n) => raw.extend_from_slice(&buf[..n]),
            // A peer that closes without close_notify still sent what it sent.
            Err(e) if raw.is_empty() => return Err(e.to_string()),
            Err(_) => break,
        }
    }
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| format!("no response: {}", String::from_utf8_lossy(&raw)))?;
    let headers = String::from_utf8_lossy(&raw[..split]).to_ascii_lowercase();
    let status = headers
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap();
    Ok(Fetched {
        status,
        headers,
        body: raw[split + 4..].to_vec(),
    })
}

fn path(hash: &str) -> String {
    format!("/files/v1/layout/{hash}")
}

#[tokio::test]
async fn a_robot_fetches_the_bundle_and_resumes_where_it_stopped() {
    let site = site("bundle-site");
    let robot = new_robot_leaf(&site.ca.cert_pem, &site.ca.key_pem, ROBOT, 7).unwrap();
    let addr = serve(&site).await;

    let whole = get(addr, &site, Some(&robot), &path(HASH), None)
        .await
        .unwrap();
    assert_eq!(whole.status, 200);
    assert_eq!(whole.body, BYTES);
    assert!(
        whole.headers.contains(&format!("etag: \"{HASH}\"")),
        "{}",
        whole.headers
    );
    assert!(
        whole.headers.contains("accept-ranges: bytes"),
        "{}",
        whole.headers
    );
    assert!(whole.headers.contains("immutable"), "{}", whole.headers);

    let rest = get(addr, &site, Some(&robot), &path(HASH), Some("bytes=10-"))
        .await
        .unwrap();
    assert_eq!(rest.status, 206);
    assert_eq!(rest.body, &BYTES[10..]);
    let total = BYTES.len();
    assert!(
        rest.headers
            .contains(&format!("content-range: bytes 10-{}/{total}", total - 1)),
        "{}",
        rest.headers
    );

    let past = get(addr, &site, Some(&robot), &path(HASH), Some("bytes=999-"))
        .await
        .unwrap();
    assert_eq!(past.status, 416);
    assert!(
        past.headers
            .contains(&format!("content-range: bytes */{total}")),
        "{}",
        past.headers
    );

    let other = "0".repeat(64);
    let unknown = get(addr, &site, Some(&robot), &path(&other), None)
        .await
        .unwrap();
    assert_eq!(unknown.status, 404, "a bundle the fleet does not hold");
    let kind = get(
        addr,
        &site,
        Some(&robot),
        &format!("/files/v1/work-instructions/{HASH}"),
        None,
    )
    .await
    .unwrap();
    assert_eq!(kind.status, 404, "the hash under another kind");
}

#[tokio::test]
async fn a_certificate_of_the_site_that_names_no_robot_is_refused() {
    let site = site("bundle-site");
    let addr = serve(&site).await;
    for kind in [LeafKind::Client, LeafKind::SolutionClient] {
        let service = new_leaf(&site.ca.cert_pem, &site.ca.key_pem, kind, &[], 7).unwrap();
        let refused = get(addr, &site, Some(&service), &path(HASH), None)
            .await
            .unwrap();
        assert_eq!(refused.status, 403, "{kind:?}");
        let body: serde_json::Value = serde_json::from_slice(&refused.body).unwrap();
        assert_eq!(
            body["error"], "the client certificate names no robot",
            "{kind:?}"
        );
    }
}

#[tokio::test]
async fn no_certificate_or_another_sites_robot_gets_no_response() {
    let site = site("bundle-site");
    let addr = serve(&site).await;

    let anonymous = get(addr, &site, None, &path(HASH), None).await;
    assert!(
        anonymous.is_err(),
        "no certificate: {:?}",
        anonymous.map(|f| f.status)
    );

    let elsewhere = self::site("another-site");
    let stranger = new_robot_leaf(&elsewhere.ca.cert_pem, &elsewhere.ca.key_pem, ROBOT, 7).unwrap();
    let foreign = get(addr, &site, Some(&stranger), &path(HASH), None).await;
    assert!(
        foreign.is_err(),
        "another CA: {:?}",
        foreign.map(|f| f.status)
    );
}

#[tokio::test]
async fn tls_without_a_client_ca_does_not_start() {
    let site = site("bundle-site");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let err = serve_bundle_files(
        listener,
        transport(&site, false),
        Arc::new(BundleShelf::default()),
    )
    .await
    .expect_err("TLS without mTLS");
    assert!(err.to_string().contains(probe_tls::ENV_CLIENT_CA), "{err}");
}
