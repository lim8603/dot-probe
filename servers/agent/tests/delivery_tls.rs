//! The transfer phase over the same mTLS that guards Solution's agent surface.
//!
//! `DownloadRelease` and `ReportHealth` live on one listener, so once it requires client
//! certificates both calls must present one. A plaintext suite cannot see a call that skips
//! the TLS material, which is why this one stands up a listener that refuses anonymous
//! clients.
//!
//! The TLS material is read from the process environment, and `set_var` is process-wide
//! (and `unsafe`, which the workspace forbids). So the stage itself runs in a child copy of
//! this test binary that is given the variables at spawn.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]` functions but
// not the fixture helpers they call, and a panic in setup is this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ed25519_dalek::{Signer as _, SigningKey};
use probe_proto::agent as pb;
use probe_proto::agent::release_delivery_service_server::{
    ReleaseDeliveryService, ReleaseDeliveryServiceServer,
};
use probe_tls::issue::{LeafKind, new_ca, new_leaf};
use tonic::transport::{Certificate, Identity, Server, ServerTlsConfig};
use tonic::{Request, Response, Status};
use uuid::Uuid;

use probe_agent_server::stage;
use probe_agent_server::store::ReleaseStore;
use probe_agent_server::trust::{self, TrustedKeys};

/// Delivery URL handed to the child. When unset the child returns at once.
const URL_ENV: &str = "PROBE_AGENT_DELIVERY_TEST_URL";
/// Data directory the child stages into.
const DIR_ENV: &str = "PROBE_AGENT_DELIVERY_TEST_DIR";

const SEED: [u8; 32] = [33_u8; 32];
const RELEASE_ID: &str = "rel-mtls";
const ARTIFACT: &[u8] = b"release bytes pulled over mutual TLS";

fn signing_key() -> SigningKey {
    SigningKey::from_bytes(&SEED)
}

/// Runs one stage with the environment it was spawned with.
#[test]
#[ignore = "helper — spawned as a child by the mTLS delivery test, not run on its own"]
fn stage_in_child() {
    let (Ok(url), Ok(dir)) = (std::env::var(URL_ENV), std::env::var(DIR_ENV)) else {
        return;
    };
    let runtime = tokio::runtime::Runtime::new().expect("child runtime");
    runtime.block_on(async move {
        let store = ReleaseStore::new(Path::new(&dir));
        let keys = TrustedKeys::parse(&hex::encode(signing_key().verifying_key())).expect("key");
        let (tx, mut rx) = tokio::sync::mpsc::channel(16);
        let drain = tokio::spawn(async move { while rx.recv().await.is_some() {} });
        let command = pb::StageCommand {
            envelope: None,
            release_id: RELEASE_ID.to_owned(),
            download_url: String::new(),
            package_hash: String::new(),
            signature: String::new(),
            package_name: String::new(),
            version: String::new(),
        };
        let staged = stage::run(
            &store,
            &keys,
            url,
            "agent-under-test".to_owned(),
            command,
            None,
            &tx,
        )
        .await;
        drop(tx);
        let _ = drain.await;
        let staged = staged.unwrap_or_else(|e| panic!("stage over mTLS failed: {e}"));
        assert_eq!(staged.size_bytes, ARTIFACT.len() as u64);
    });
}

/// Serves one fixed release and records whether the caller presented a certificate.
struct OneRelease {
    saw_client_cert: Arc<AtomicBool>,
}

#[tonic::async_trait]
impl ReleaseDeliveryService for OneRelease {
    type DownloadReleaseStream =
        tokio_stream::Iter<std::vec::IntoIter<Result<pb::ReleaseChunk, Status>>>;

    async fn download_release(
        &self,
        request: Request<pb::DownloadReleaseRequest>,
    ) -> Result<Response<Self::DownloadReleaseStream>, Status> {
        if request.peer_certs().is_some_and(|certs| !certs.is_empty()) {
            self.saw_client_cert.store(true, Ordering::SeqCst);
        }
        let chunk = pb::ReleaseChunk {
            data: ARTIFACT.to_vec(),
            total_bytes: ARTIFACT.len() as u64,
            package_hash: trust::sha256_hex(ARTIFACT),
            signature: hex::encode(signing_key().sign(ARTIFACT).to_bytes()),
            package_name: "probe-delivery-fixture".to_owned(),
            version: "1.0.0".to_owned(),
        };
        Ok(Response::new(tokio_stream::iter(vec![Ok(chunk)])))
    }
}

fn write(dir: &Path, name: &str, pem: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, pem).expect("write pem");
    path
}

/// A listener that requires client certificates, as Solution's agent surface does when the
/// agent client CA is configured, must still deliver the release.
#[tokio::test]
async fn staging_pulls_the_release_through_a_listener_that_requires_client_certificates() {
    let dir = std::env::temp_dir().join(format!("probe-agent-delivery-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("temp dir");

    let ca = new_ca("delivery-test", 30).expect("CA");
    let server = new_leaf(
        &ca.cert_pem,
        &ca.key_pem,
        LeafKind::Server,
        &["localhost".to_owned()],
        7,
    )
    .expect("server leaf");
    let client =
        new_leaf(&ca.cert_pem, &ca.key_pem, LeafKind::AgentClient, &[], 7).expect("client");

    let tls = ServerTlsConfig::new()
        .identity(Identity::from_pem(&server.cert_pem, &server.key_pem))
        .client_ca_root(Certificate::from_pem(&ca.cert_pem));
    let saw_client_cert = Arc::new(AtomicBool::new(false));
    let service = OneRelease {
        saw_client_cert: Arc::clone(&saw_client_cert),
    };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let port = listener.local_addr().expect("addr").port();
    tokio::spawn(async move {
        let _ = Server::builder()
            .tls_config(tls)
            .expect("server tls")
            .add_service(ReleaseDeliveryServiceServer::new(service))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await;
    });

    let child = tokio::process::Command::new(std::env::current_exe().expect("test binary"))
        .args(["--ignored", "--exact", "stage_in_child", "--nocapture"])
        .env(URL_ENV, format!("https://localhost:{port}"))
        .env(DIR_ENV, dir.join("data"))
        .env(probe_tls::ENV_CA, write(&dir, "ca.pem", &ca.cert_pem))
        .env(
            probe_tls::ENV_CLIENT_CERT,
            write(&dir, "client.pem", &client.cert_pem),
        )
        .env(
            probe_tls::ENV_CLIENT_KEY,
            write(&dir, "client.key", &client.key_pem),
        )
        .output()
        .await
        .expect("spawn child");

    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        child.status.success(),
        "the stage did not complete over mTLS:\n{}{}",
        String::from_utf8_lossy(&child.stdout),
        String::from_utf8_lossy(&child.stderr)
    );
    assert!(
        saw_client_cert.load(Ordering::SeqCst),
        "the delivery call reached the listener without a client certificate"
    );
}
