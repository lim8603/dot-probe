//! The install phase: unpack, start, confirm, and roll back when that fails.
//!
//! It builds a real zip and starts a real process. Faking the unpack would test the
//! path-escape check only against our fake, and faking the start would drop the `Alive`
//! round trip; those two are exactly what this suite claims.
//!
//! What gets installed is a copy of this test binary. `sleep` does not exist on Windows and
//! `ping` takes different arguments per OS. Called as `--ignored --exact serve_lower_axis`,
//! the copy opens the lower axis.
//!
//! # What this suite guards
//!
//! | | What |
//! |---|---|
//! | End to end | signed zip, unpack, start, `Alive` answer, pointer move |
//! | Contract | without `probe-manifest.json` it is not a Probe release |
//! | Safety | only a person approves a first install (the fleet does not know the machine yet) |
//! | Boundary | archive entries cannot leave the install folder |
//! | Recovery | when the new version does not come up, the agent returns to the old one by itself |
//! | Recovery | reinstalling the current version is refused, so the running copy is never wiped |
//! | One copy | whatever runs of the program is stopped first, also a copy the agent holds no handle to |
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]` functions but
// not the fixture helpers they call, and a panic in setup is this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ed25519_dalek::{Signer as _, SigningKey};
use probe_proto::agent as pb;
use probe_proto::agent::agent_control_service_server::AgentControlService as _;
use uuid::Uuid;

use probe_agent_server::control::{AgentControl, StageContext};
use probe_agent_server::identity::AgentIdentity;
use probe_agent_server::install::{self, InstallError};
use probe_agent_server::manifest::{MANIFEST_FILE, SCHEMA_VERSION};
use probe_agent_server::peers::client::PeerClient;
use probe_agent_server::store::{ReleaseStore, StagedRelease};
use probe_agent_server::supervise::{Registry, SoftwareState, Supervisor};
use probe_agent_server::trust::TrustedKeys;

/// Port the installed copy opens the lower axis on. When unset it returns at once.
const PORT_ENV: &str = "PROBE_AGENT_INSTALL_TEST_PORT";
/// File the installed copy writes [`SET_ENV`] to as it was started with it, when set.
const SAID_ENV: &str = "PROBE_AGENT_INSTALL_TEST_SAID";
/// The value the overrides of these tests set.
const SET_ENV: &str = "FLEET_HA";
/// Set, the installed copy ends as soon as it is started.
const DIES_ENV: &str = "PROBE_AGENT_INSTALL_TEST_DIES";
/// How long the copy lingers. It leaves on its own even if a test never reaches the stop.
const LINGER_SECS: u64 = 60;
/// Package name this suite installs.
const PACKAGE: &str = "probe-install-fixture";

/// Stand-in for installed software: packed into the archive and run from the install folder.
#[test]
#[ignore = "helper — unpacked and started by the install tests, not run on its own"]
fn serve_lower_axis() {
    let Ok(port) = std::env::var(PORT_ENV) else {
        return;
    };
    if let Ok(said) = std::env::var(SAID_ENV) {
        std::fs::write(said, std::env::var(SET_ENV).unwrap_or_default()).expect("say the value");
    }
    if std::env::var_os(DIES_ENV).is_some() {
        std::process::exit(1);
    }
    let port: u16 = port.parse().expect("peer port");
    let runtime = tokio::runtime::Runtime::new().expect("child runtime");
    runtime.block_on(async move {
        if port != 0 {
            // The real order-sim surface. That the contract can be implemented is proven by the
            // lower-axis suite; what matters here is that the installed thing answers.
            let surface = probe_order_sim_server::managed::ManagedSurface::new(
                std::sync::Arc::new(NoWork),
            );
            tokio::spawn(async move {
                let _ = tonic::transport::Server::builder()
                    .add_service(
                        probe_proto::managedsw::managed_software_service_server::ManagedSoftwareServiceServer::new(surface),
                    )
                    .serve(([127, 0, 0, 1], port).into())
                    .await;
                // As the real programs do when their port is taken.
                std::process::exit(2);
            });
        }
        tokio::time::sleep(Duration::from_secs(LINGER_SECS)).await;
    });
}

struct NoWork;

impl probe_order_sim_server::managed::SafetySource for NoWork {
    fn outstanding(&self) -> Vec<String> {
        Vec::new()
    }
}

// --- fixtures ---------------------------------------------------------------

const SEED: [u8; 32] = [21_u8; 32];

fn signing_key() -> SigningKey {
    SigningKey::from_bytes(&SEED)
}

fn trusted() -> TrustedKeys {
    TrustedKeys::parse(&hex::encode(signing_key().verifying_key())).expect("one key")
}

fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("probe-agent-install-{tag}-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

/// Executable name. A copy, so it takes this platform's extension.
fn runner_name() -> String {
    format!("runner{}", std::env::consts::EXE_SUFFIX)
}

fn manifest_json(peer_port: u16, executable: &str) -> String {
    format!(
        r#"{{
  "schema_version": {SCHEMA_VERSION},
  "package_name": "{PACKAGE}",
  "executable": "{executable}",
  "args": ["--ignored", "--exact", "serve_lower_axis"],
  "peer_port": {peer_port}
}}"#
    )
}

/// One release zip. `entries` are what goes in besides the manifest.
fn build_zip(manifest: Option<&str>, entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut buffer = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        if let Some(manifest) = manifest {
            writer.start_file(MANIFEST_FILE, options).expect("manifest");
            writer.write_all(manifest.as_bytes()).expect("write");
        }
        for (name, bytes) in entries {
            writer.start_file(*name, options).expect("entry");
            writer.write_all(bytes).expect("write");
        }
        writer.finish().expect("finish");
    }
    buffer.into_inner()
}

/// A normal release carrying a copy of this test binary as its executable.
fn release_zip(peer_port: u16) -> Vec<u8> {
    let me = std::env::current_exe().expect("test binary");
    let bytes = std::fs::read(me).expect("read test binary");
    let runner = runner_name();
    build_zip(
        Some(&manifest_json(peer_port, &runner)),
        &[(&runner, bytes)],
    )
}

/// Puts a release in the store as if it had been staged; the transfer phase is not
/// exercised here.
fn stage(store: &ReleaseStore, version: &str, artifact: &[u8]) -> String {
    let release_id = Uuid::new_v4().to_string();
    let path = store.begin(&release_id).expect("staging");
    std::fs::write(path, artifact).expect("write artifact");
    store
        .commit(&StagedRelease {
            release_id: release_id.clone(),
            package_name: PACKAGE.to_owned(),
            version: version.to_owned(),
            package_hash: probe_agent_server::trust::sha256_hex(artifact),
            signature: hex::encode(signing_key().sign(artifact).to_bytes()),
            size_bytes: artifact.len() as u64,
            staged_at: "2026-08-08T00:00:00Z".to_owned(),
            staged_seq: 0,
        })
        .expect("commit");
    release_id
}

fn command(release_id: &str, basis: pb::SafetyBasis, port: u16) -> pb::InstallCommand {
    pb::InstallCommand {
        envelope: None,
        release_id: release_id.to_owned(),
        // The command says nothing about the manifest: the authoritative one is in the artifact.
        manifest: None,
        // Instance values flow into the child's environment.
        instance_config: [(PORT_ENV.to_owned(), port.to_string())]
            .into_iter()
            .collect(),
        safety_basis: basis as i32,
        instance_overrides: std::collections::HashMap::default(),
    }
}

fn sink() -> (
    install::ProgressSink,
    tokio::task::JoinHandle<Vec<pb::InstallState>>,
) {
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Result<pb::InstallProgress, tonic::Status>>(16);
    let drain = tokio::spawn(async move {
        let mut states = Vec::new();
        while let Some(Ok(frame)) = rx.recv().await {
            if let Ok(state) = pb::InstallState::try_from(frame.state) {
                states.push(state);
            }
        }
        states
    });
    (tx, drain)
}

struct Host {
    supervisor: Supervisor,
    store: ReleaseStore,
    install_root: PathBuf,
}

fn host(tag: &str) -> Host {
    let data_dir = temp(tag);
    Host {
        supervisor: Supervisor::new(Registry::default(), &data_dir),
        store: ReleaseStore::new(&data_dir),
        install_root: data_dir.join("apps"),
    }
}

async fn free_port() -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let port = listener.local_addr().expect("addr").port();
    drop(listener);
    port
}

// --- tests ------------------------------------------------------------------

/// End to end: a signed zip unpacks, starts, answers `Alive`, and the pointer moves.
#[tokio::test]
async fn a_signed_release_unpacks_starts_and_answers_before_it_counts_as_installed() {
    let host = host("through");
    let port = free_port().await;
    let release_id = stage(&host.store, "1.0.0", &release_zip(port));
    let (tx, drain) = sink();

    let installed = install::run(
        &host.store,
        &trusted(),
        &host.supervisor,
        &host.install_root,
        &BTreeMap::new(),
        &command(&release_id, pb::SafetyBasis::HumanAtSite, port),
        &tx,
    )
    .await
    .expect("install");
    drop(tx);

    assert_eq!(installed.package_name, PACKAGE);
    assert_eq!(installed.version, "1.0.0");
    assert_eq!(installed.previous_version, None);

    // Layout: version folders plus a pointer. This shape is what makes rollback a pointer
    // move rather than a copy.
    let site = host.install_root.join(PACKAGE);
    assert!(
        site.join("versions")
            .join("1.0.0")
            .join(runner_name())
            .exists()
    );
    let pointer: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(site.join("current.json")).expect("pointer"))
            .expect("json");
    assert_eq!(pointer["version"], "1.0.0");

    // The installed entry is in the supervisor ledger.
    assert!(host.supervisor.registry().get(PACKAGE).is_some());

    // Progress starts at the safety check, passes the health check and ends completed.
    let states = drain.await.expect("drain");
    assert_eq!(states.first(), Some(&pb::InstallState::InstallSafetyCheck));
    assert_eq!(states.last(), Some(&pb::InstallState::InstallCompleted));
    assert!(states.contains(&pb::InstallState::InstallHealthCheck));

    let _ = host.supervisor.stop(PACKAGE).await;
}

/// Only a person approves a first install. The fleet does not know the machine yet, so it
/// cannot have established safety.
#[tokio::test]
async fn the_fleet_cannot_vouch_for_a_host_it_has_never_seen() {
    let host = host("first-install");
    let port = free_port().await;
    let release_id = stage(&host.store, "1.0.0", &release_zip(port));
    let (tx, drain) = sink();

    let err = install::run(
        &host.store,
        &trusted(),
        &host.supervisor,
        &host.install_root,
        &BTreeMap::new(),
        &command(&release_id, pb::SafetyBasis::FleetPrepared, port),
        &tx,
    )
    .await
    .expect_err("the fleet cannot have prepared this");
    drop(tx);
    let _ = drain.await;

    assert!(matches!(err, InstallError::Held { .. }), "{err}");
    assert!(
        !host.install_root.exists(),
        "a held install must not have unpacked anything"
    );
}

/// Clear the first time it is asked, at work every time after.
struct WorkBegunSince(std::sync::atomic::AtomicBool);

impl probe_order_sim_server::managed::SafetySource for WorkBegunSince {
    fn outstanding(&self) -> Vec<String> {
        if self.0.swap(true, std::sync::atomic::Ordering::SeqCst) {
            vec!["order-1".to_owned()]
        } else {
            Vec::new()
        }
    }
}

/// Unpacking and the post-install script take time, and the software may take work up in it:
/// it is asked again right before it is stopped, and nothing is stopped or started on a
/// refusal.
#[tokio::test]
async fn work_begun_while_unpacking_holds_the_install() {
    let host = host("begun-since");
    let running = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let asked = running.local_addr().expect("addr").port();
    tokio::spawn(
        tonic::transport::Server::builder()
            .add_service(
                probe_proto::managedsw::managed_software_service_server::ManagedSoftwareServiceServer::new(
                    probe_order_sim_server::managed::ManagedSurface::new(std::sync::Arc::new(
                        WorkBegunSince(std::sync::atomic::AtomicBool::new(false)),
                    )),
                ),
            )
            .serve_with_incoming(tonic::transport::server::TcpIncoming::from(running)),
    );
    let peer = PeerClient::connect_lazy(
        probe_order_sim_server::managed::PACKAGE_NAME,
        &format!("http://127.0.0.1:{asked}"),
    )
    .expect("peer endpoint");
    let port = free_port().await;
    let release_id = stage(&host.store, "1.0.0", &release_zip(port));
    let (tx, drain) = sink();

    let outcome = install::run(
        &host.store,
        &trusted(),
        &host.supervisor,
        &host.install_root,
        &BTreeMap::from([(PACKAGE.to_owned(), peer)]),
        &command(&release_id, pb::SafetyBasis::HumanAtSite, port),
        &tx,
    )
    .await;
    drop(tx);
    let states = drain.await.expect("drain");
    let _ = host.supervisor.stop(PACKAGE).await;

    assert!(
        matches!(outcome, Err(InstallError::Held { .. })),
        "{:?}",
        outcome.map(|i| i.version)
    );
    assert!(states.contains(&pb::InstallState::InstallExtracting));
    assert!(!states.contains(&pb::InstallState::InstallStarting));
    assert!(
        host.supervisor.registry().get(PACKAGE).is_none(),
        "a held install must not have touched what runs"
    );
}

/// An archive without the manifest is not a Probe release (ADR-048).
#[tokio::test]
async fn an_archive_without_the_manifest_is_not_a_release() {
    let host = host("no-manifest");
    let release_id = stage(
        &host.store,
        "1.0.0",
        &build_zip(None, &[("readme.txt", b"hello".to_vec())]),
    );
    let (tx, drain) = sink();

    let err = install::run(
        &host.store,
        &trusted(),
        &host.supervisor,
        &host.install_root,
        &BTreeMap::new(),
        &command(&release_id, pb::SafetyBasis::HumanAtSite, 0),
        &tx,
    )
    .await
    .expect_err("no manifest");
    drop(tx);
    let _ = drain.await;

    assert!(
        err.to_string().contains(MANIFEST_FILE),
        "the reason must name the file a vendor has to add: {err}"
    );
}

/// Archive entries cannot leave the install folder. The check is needed even with a valid
/// signature: a signature says *we made this*, not *the contents are safe*.
#[tokio::test]
async fn an_entry_that_escapes_the_install_directory_stops_the_install() {
    let host = host("escape");
    let runner = runner_name();
    let artifact = build_zip(
        Some(&manifest_json(0, &runner)),
        &[
            (&runner, b"not really a binary".to_vec()),
            ("../escaped.txt", b"should never be written".to_vec()),
        ],
    );
    let release_id = stage(&host.store, "1.0.0", &artifact);
    let (tx, drain) = sink();

    let err = install::run(
        &host.store,
        &trusted(),
        &host.supervisor,
        &host.install_root,
        &BTreeMap::new(),
        &command(&release_id, pb::SafetyBasis::HumanAtSite, 0),
        &tx,
    )
    .await
    .expect_err("path traversal");
    drop(tx);
    let _ = drain.await;

    assert!(
        matches!(err, InstallError::Manifest(_)),
        "expected a refusal from the path check, got {err}"
    );
    assert!(
        !host.install_root.join("escaped.txt").exists()
            && !host
                .install_root
                .parent()
                .unwrap()
                .join("escaped.txt")
                .exists(),
        "nothing may be written outside the install directory"
    );
}

/// Recovery: when the second version does not come up, the agent returns to the old one by
/// itself, and the old one answers again.
#[tokio::test]
async fn a_version_that_cannot_start_is_rolled_back_to_the_one_that_could() {
    let host = host("rollback");
    let port = free_port().await;
    let first = stage(&host.store, "1.0.0", &release_zip(port));
    let (tx, drain) = sink();
    install::run(
        &host.store,
        &trusted(),
        &host.supervisor,
        &host.install_root,
        &BTreeMap::new(),
        &command(&first, pb::SafetyBasis::HumanAtSite, port),
        &tx,
    )
    .await
    .expect("first install");
    drop(tx);
    let _ = drain.await;

    // The second version's manifest points at an executable that is not there: the archive
    // is fine and the start fails. This shows how far the install goes before coming back.
    let broken = build_zip(
        Some(&manifest_json(port, "missing-binary")),
        &[("readme.txt", b"no executable here".to_vec())],
    );
    let second = stage(&host.store, "2.0.0", &broken);
    let (tx, drain) = sink();
    let err = install::run(
        &host.store,
        &trusted(),
        &host.supervisor,
        &host.install_root,
        &BTreeMap::new(),
        &command(&second, pb::SafetyBasis::HumanAtSite, port),
        &tx,
    )
    .await
    .expect_err("the second version cannot start");
    drop(tx);

    let states = drain.await.expect("drain");
    assert!(
        states.contains(&pb::InstallState::InstallRollingBack),
        "the operator has to see that it rolled back: {states:?} ({err})"
    );

    // The ledger holds the old version again...
    let entry = host
        .supervisor
        .registry()
        .get(PACKAGE)
        .cloned()
        .expect("the previous entry is restored");
    assert_eq!(entry.version, "1.0.0");

    // ...and the pointer never moved: moving it is the last step of an install, which was
    // never reached.
    let pointer: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(host.install_root.join(PACKAGE).join("current.json"))
            .expect("pointer"),
    )
    .expect("json");
    assert_eq!(pointer["version"], "1.0.0");

    // The old version really runs again; the evidence is that it answers, not that we say it
    // rolled back.
    let peer = probe_agent_server::peers::client::PeerClient::connect_lazy(
        PACKAGE,
        &format!("http://127.0.0.1:{port}"),
    )
    .expect("peer address");
    let mut answered = false;
    for _ in 0..150 {
        if peer.alive().await.is_some() {
            answered = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(answered, "the rolled-back version must be serving again");

    let _ = host.supervisor.stop(PACKAGE).await;
}

/// An operator-requested rollback goes to the previous version.
#[tokio::test]
async fn a_requested_rollback_returns_to_the_previous_version() {
    let host = host("requested");
    let port = free_port().await;
    for version in ["1.0.0", "2.0.0"] {
        let release_id = stage(&host.store, version, &release_zip(port));
        let (tx, drain) = sink();
        install::run(
            &host.store,
            &trusted(),
            &host.supervisor,
            &host.install_root,
            &BTreeMap::new(),
            &command(&release_id, pb::SafetyBasis::HumanAtSite, port),
            &tx,
        )
        .await
        .unwrap_or_else(|e| panic!("install {version}: {e}"));
        drop(tx);
        let _ = drain.await;
    }
    assert_eq!(
        host.supervisor
            .registry()
            .get(PACKAGE)
            .expect("entry")
            .version,
        "2.0.0"
    );

    let (tx, drain) = sink();
    let restored =
        install::roll_back_to_previous(&host.supervisor, &host.install_root, PACKAGE, &tx)
            .await
            .expect("rollback");
    drop(tx);
    let _ = drain.await;

    assert_eq!(restored.version, "1.0.0");
    assert!(
        restored
            .working_dir
            .as_deref()
            .expect("working dir")
            .ends_with(Path::new("versions").join("1.0.0"))
    );
    // The pointer remembers only one step back: what preceded the restored version is unknown.
    let pointer: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(host.install_root.join(PACKAGE).join("current.json"))
            .expect("pointer"),
    )
    .expect("json");
    assert_eq!(pointer["version"], "1.0.0");
    assert!(pointer["previous_version"].is_null());

    let _ = host.supervisor.stop(PACKAGE).await;
}

/// An update that carries no instance values keeps the host's: they are facts of the host,
/// not of the version, and Solution's updates send none. Without them this helper would not
/// know its port, never answer, and the update would be rolled back.
#[tokio::test]
async fn an_update_without_instance_values_keeps_the_hosts() {
    let host = host("keep-values");
    let port = free_port().await;
    for (version, values) in [("1.0.0", true), ("2.0.0", false)] {
        let release_id = stage(&host.store, version, &release_zip(port));
        let mut command = command(&release_id, pb::SafetyBasis::HumanAtSite, port);
        if !values {
            command.instance_config.clear();
        }
        let (tx, drain) = sink();
        install::run(
            &host.store,
            &trusted(),
            &host.supervisor,
            &host.install_root,
            &BTreeMap::new(),
            &command,
            &tx,
        )
        .await
        .unwrap_or_else(|e| panic!("install {version}: {e}"));
        drop(tx);
        let _ = drain.await;
    }
    let entry = host
        .supervisor
        .registry()
        .get(PACKAGE)
        .cloned()
        .expect("entry");
    assert_eq!(entry.version, "2.0.0");
    assert_eq!(
        entry.env.get(PORT_ENV).map(String::as_str),
        Some(port.to_string().as_str())
    );

    let _ = host.supervisor.stop(PACKAGE).await;
}

/// Installing the version that is already current is refused before anything is unpacked:
/// unpacking would wipe the running version's folder and leave nothing to roll back to.
#[tokio::test]
async fn reinstalling_the_current_version_is_refused_and_leaves_it_running() {
    let host = host("same-version");
    let port = free_port().await;
    let first = stage(&host.store, "1.0.0", &release_zip(port));
    let (tx, drain) = sink();
    install::run(
        &host.store,
        &trusted(),
        &host.supervisor,
        &host.install_root,
        &BTreeMap::new(),
        &command(&first, pb::SafetyBasis::HumanAtSite, port),
        &tx,
    )
    .await
    .expect("first install");
    drop(tx);
    let _ = drain.await;

    let again = stage(&host.store, "1.0.0", &release_zip(port));
    let (tx, drain) = sink();
    let err = install::run(
        &host.store,
        &trusted(),
        &host.supervisor,
        &host.install_root,
        &BTreeMap::new(),
        &command(&again, pb::SafetyBasis::HumanAtSite, port),
        &tx,
    )
    .await
    .expect_err("the same version is already current");
    drop(tx);
    let _ = drain.await;

    assert!(matches!(err, InstallError::Invalid(_)), "{err}");
    assert!(
        err.to_string().contains("already the current version"),
        "{err}"
    );

    // The running version's folder is untouched and the pointer did not move.
    let site = host.install_root.join(PACKAGE);
    assert!(
        site.join("versions")
            .join("1.0.0")
            .join(runner_name())
            .exists()
    );
    let pointer: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(site.join("current.json")).expect("pointer"))
            .expect("json");
    assert_eq!(pointer["version"], "1.0.0");
    assert!(pointer["previous_version"].is_null());

    let peer = probe_agent_server::peers::client::PeerClient::connect_lazy(
        PACKAGE,
        &format!("http://127.0.0.1:{port}"),
    )
    .expect("peer address");
    let mut answered = false;
    for _ in 0..150 {
        if peer.alive().await.is_some() {
            answered = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(answered, "the current version must still be serving");

    let _ = host.supervisor.stop(PACKAGE).await;
}

/// An install of a release this host has not staged is refused before anything starts, so an
/// install never runs without holding its package against a concurrent run or rollback.
#[tokio::test]
async fn an_install_of_a_release_that_is_not_staged_is_refused_up_front() {
    let dir = temp("unstaged");
    let agent = AgentControl::new(
        AgentIdentity::new(Uuid::new_v4(), "h".to_owned(), 0),
        Supervisor::new(Registry::default(), &dir),
    )
    .with_stage(StageContext {
        store: ReleaseStore::new(&dir),
        keys: trusted(),
        delivery_endpoint: String::new(),
        install_root: dir.join("apps"),
    });
    let release_id = Uuid::new_v4().to_string();
    let Err(status) = agent
        .install(tonic::Request::new(command(
            &release_id,
            pb::SafetyBasis::HumanAtSite,
            0,
        )))
        .await
    else {
        panic!("an unstaged release must be refused before the install stream opens");
    };
    assert_eq!(status.code(), tonic::Code::FailedPrecondition);
    assert!(
        status.message().contains(&release_id),
        "{}",
        status.message()
    );
}

/// Runs one install whose command carries `values` and `overrides`, and returns how it
/// ended with the states it went through.
async fn install_with(
    host: &Host,
    release_id: &str,
    values: &[(&str, &str)],
    overrides: &[(&str, &str)],
) -> (
    Result<install::Installed, InstallError>,
    Vec<pb::InstallState>,
) {
    let map = |of: &[(&str, &str)]| {
        of.iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    };
    let mut command = command(release_id, pb::SafetyBasis::HumanAtSite, 0);
    command.instance_config = map(values);
    command.instance_overrides = map(overrides);
    let (tx, drain) = sink();
    let ended = install::run(
        &host.store,
        &trusted(),
        &host.supervisor,
        &host.install_root,
        &BTreeMap::new(),
        &command,
        &tx,
    )
    .await;
    drop(tx);
    (ended, drain.await.expect("drain"))
}

/// What the ledger holds of the program's values.
fn held(host: &Host) -> BTreeMap<String, String> {
    host.supervisor
        .registry()
        .get(PACKAGE)
        .expect("entry")
        .env
        .clone()
}

/// The value the running copy was started with, as it wrote it.
async fn said(path: &Path) -> String {
    for _ in 0..150 {
        if let Ok(value) = std::fs::read_to_string(path) {
            return value;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the copy wrote nothing to {}", path.display());
}

/// An update that overrides one value sets it for the program and in the ledger, and
/// leaves the host's other values as they were.
#[tokio::test]
async fn an_override_is_laid_over_the_hosts_values() {
    let host = host("override");
    let port = free_port().await.to_string();
    let out = temp("override-said").join("said");
    let at = out.to_string_lossy().into_owned();
    let release = release_zip(port.parse().unwrap());
    let values = [(PORT_ENV, port.as_str()), (SAID_ENV, at.as_str())];

    let first = stage(&host.store, "1.0.0", &release);
    let (ended, _) = install_with(&host, &first, &values, &[(SET_ENV, "external")]).await;
    ended.expect("first install");
    assert_eq!(
        said(&out).await,
        "external",
        "over the command's own values"
    );

    std::fs::remove_file(&out).expect("forget");
    let second = stage(&host.store, "2.0.0", &release);
    let (ended, _) = install_with(&host, &second, &[], &[(SET_ENV, "builtin")]).await;
    ended.expect("update");
    assert_eq!(said(&out).await, "builtin", "the program got it");
    let expected: BTreeMap<_, _> = values
        .iter()
        .chain(&[(SET_ENV, "builtin")])
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    assert_eq!(
        held(&host),
        expected,
        "the ledger holds all that was applied"
    );

    let _ = host.supervisor.stop(PACKAGE).await;
}

/// The version already current takes a changed value: the program is started again on it
/// from the same files.
#[tokio::test]
async fn the_current_version_is_started_again_on_a_changed_value() {
    let host = host("override-same");
    let port = free_port().await.to_string();
    let out = temp("override-same-said").join("said");
    let at = out.to_string_lossy().into_owned();
    let release = release_zip(port.parse().unwrap());
    let values = [(PORT_ENV, port.as_str()), (SAID_ENV, at.as_str())];
    let id = stage(&host.store, "1.0.0", &release);
    let (ended, _) = install_with(&host, &id, &values, &[]).await;
    ended.expect("first install");
    let site = host.install_root.join(PACKAGE);
    let pointer = std::fs::read_to_string(site.join("current.json")).expect("pointer");
    let mark = site.join("versions").join("1.0.0").join("kept.txt");
    std::fs::write(&mark, "written since the install").expect("mark");

    std::fs::remove_file(&out).expect("forget");
    let (ended, states) = install_with(&host, &id, &[], &[(SET_ENV, "builtin")]).await;
    ended.expect("the same version with a new value");
    assert_eq!(said(&out).await, "builtin");
    assert_eq!(
        held(&host).get(SET_ENV).map(String::as_str),
        Some("builtin")
    );
    assert_eq!(held(&host).get(PORT_ENV), Some(&port));
    assert!(mark.exists(), "the version's folder is not unpacked again");
    assert_eq!(
        std::fs::read_to_string(site.join("current.json")).expect("pointer"),
        pointer,
        "no version came or went"
    );
    assert_eq!(states.last(), Some(&pb::InstallState::InstallCompleted));

    let _ = host.supervisor.stop(PACKAGE).await;
}

/// An install that does not come up goes back to the values from before it, whether it
/// was a new version or only a new value.
#[tokio::test]
async fn a_failed_install_goes_back_to_the_values_before_its_overrides() {
    let host = host("override-back");
    let port = free_port().await.to_string();
    let out = temp("override-back-said").join("said");
    let at = out.to_string_lossy().into_owned();
    let release = release_zip(port.parse().unwrap());
    let values = [
        (PORT_ENV, port.as_str()),
        (SAID_ENV, at.as_str()),
        (SET_ENV, "off"),
    ];
    let first = stage(&host.store, "1.0.0", &release);
    let (ended, _) = install_with(&host, &first, &values, &[]).await;
    ended.expect("first install");
    let before = held(&host);

    let broken = build_zip(
        Some(&manifest_json(port.parse().unwrap(), "missing-binary")),
        &[("readme.txt", b"no executable here".to_vec())],
    );
    let second = stage(&host.store, "2.0.0", &broken);
    // The copy answers on no port: the version is the same and only the value fails it.
    let mute = [(SET_ENV, "builtin"), (PORT_ENV, "0")];
    for (id, overrides) in [(&second, &mute[..1]), (&first, &mute[..])] {
        std::fs::remove_file(&out).expect("forget");
        let (ended, states) = install_with(&host, id, &[], overrides).await;
        ended.expect_err("it does not come up");
        assert!(states.contains(&pb::InstallState::InstallRollingBack));
        assert_eq!(held(&host), before, "the ledger holds the old values");
        let mut back = said(&out).await;
        for _ in 0..150 {
            if back == "off" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
            back = said(&out).await;
        }
        assert_eq!(back, "off", "the program runs on the old values");
    }

    let _ = host.supervisor.stop(PACKAGE).await;
}

/// A program someone stopped stays stopped when an install of it fails: it goes back to its
/// version and values, not to running on them.
#[tokio::test]
async fn a_failed_install_leaves_a_stopped_program_stopped() {
    let host = host("stopped-back");
    let port = free_port().await.to_string();
    let out = temp("stopped-back-said").join("said");
    let at = out.to_string_lossy().into_owned();
    let release = release_zip(port.parse().unwrap());
    let values = [
        (PORT_ENV, port.as_str()),
        (SAID_ENV, at.as_str()),
        (SET_ENV, "off"),
    ];
    let first = stage(&host.store, "1.0.0", &release);
    let (ended, _) = install_with(&host, &first, &values, &[]).await;
    ended.expect("first install");
    assert_eq!(said(&out).await, "off");
    let before = held(&host);
    host.supervisor.stop(PACKAGE).await.expect("stop");

    // The copy answers on no port: only the value fails it.
    let mute = [(SET_ENV, "builtin"), (PORT_ENV, "0")];
    let (ended, states) = install_with(&host, &first, &[], &mute).await;
    ended.expect_err("it does not come up");
    assert!(states.contains(&pb::InstallState::InstallRollingBack));
    assert_eq!(held(&host), before, "the ledger holds the old values");
    assert_eq!(
        host.supervisor.tracked_state(PACKAGE).await,
        SoftwareState::Stopped
    );
    assert_eq!(said(&out).await, "builtin", "not started on the old values");
}

/// Whether process `pid` of this suite's program is there.
fn runs(pid: u32) -> bool {
    use probe_system::SystemMonitorPort as _;
    probe_system::SysinfoBackend::new()
        .expect("backend")
        .process_matches(pid, &runner_name())
        .expect("process list")
}

/// Version 1.0.0 of the program running on `off`: its port and its release.
async fn running_on_off(host: &Host) -> (String, String) {
    let port = free_port().await.to_string();
    let id = stage(&host.store, "1.0.0", &release_zip(port.parse().unwrap()));
    let values = [(PORT_ENV, port.as_str()), (SET_ENV, "off")];
    let (ended, _) = install_with(host, &id, &values, &[]).await;
    ended.expect("first install");
    (port, id)
}

/// The same host after its agent was started again: the program outlived the old one, and
/// the new one holds no handle to it.
fn agent_started_again(host: Host) -> Host {
    let data_dir = host.install_root.parent().expect("data dir").to_owned();
    let Host {
        supervisor,
        store,
        install_root,
    } = host;
    drop(supervisor);
    Host {
        supervisor: Supervisor::new(Registry::load(&data_dir).expect("ledger"), &data_dir),
        store,
        install_root,
    }
}

fn agent_of(host: Host) -> AgentControl {
    AgentControl::new(
        AgentIdentity::new(Uuid::new_v4(), "h".to_owned(), 0),
        host.supervisor,
    )
    .with_stage(StageContext {
        store: host.store,
        keys: trusted(),
        delivery_endpoint: String::new(),
        install_root: host.install_root,
    })
}

/// A copy an earlier run of the agent started is stopped before the install puts another in
/// its place: left running it would keep the port, answer for the new one and go on on the
/// old values.
#[tokio::test]
async fn an_install_replaces_a_copy_an_earlier_agent_run_started() {
    let host = host("unheld");
    let (_, id) = running_on_off(&host).await;
    let old = host.supervisor.persisted_pid(PACKAGE).expect("pid");
    let host = agent_started_again(host);

    let (ended, _) = install_with(&host, &id, &[], &[(SET_ENV, "builtin")]).await;
    let old_runs = runs(old);
    let state = host.supervisor.tracked_state(PACKAGE).await;
    let _ = host.supervisor.stop(PACKAGE).await;
    ended.expect("install");
    assert!(!old_runs, "the copy on the old values is gone");
    assert_eq!(state, SoftwareState::Running, "the one started answers");
    assert_eq!(
        held(&host).get(SET_ENV).map(String::as_str),
        Some("builtin")
    );
}

/// A copy nobody here started and that does not stop when asked keeps running, so the
/// install ends as failed with nothing changed.
#[tokio::test]
async fn an_install_beside_a_copy_it_cannot_stop_fails_and_changes_nothing() {
    let host = host("by-hand");
    let (port, id) = running_on_off(&host).await;
    host.supervisor.stop(PACKAGE).await.expect("stop");
    let before = held(&host);
    let entry = host.supervisor.registry().get(PACKAGE).cloned().unwrap();
    let mut by_hand = std::process::Command::new(&entry.executable)
        .args(&entry.args)
        .envs(&entry.env)
        .spawn()
        .expect("started by hand");
    let peer = PeerClient::connect_lazy(PACKAGE, &format!("http://127.0.0.1:{port}"))
        .expect("peer address");
    for _ in 0..150 {
        if peer.alive().await.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    let (ended, _) = install_with(&host, &id, &[], &[(SET_ENV, "builtin")]).await;
    let still = by_hand.try_wait().expect("try wait").is_none();
    let _ = by_hand.kill();
    let _ = by_hand.wait();
    let after = held(&host);
    let _ = host.supervisor.stop(PACKAGE).await;
    ended.expect_err("the copy that answers is not the one an install started");
    assert!(still, "what was not started here is not killed");
    assert_eq!(after, before);
}

/// A program that ends as it is started is no completed install, with no lower axis to ask
/// either.
#[tokio::test]
async fn a_program_that_ends_as_it_starts_is_not_installed() {
    let host = host("dies");
    let id = stage(&host.store, "1.0.0", &release_zip(0));
    let (ended, _) = install_with(&host, &id, &[(PORT_ENV, "0"), (DIES_ENV, "1")], &[]).await;
    ended.expect_err("nothing runs");
}

/// A stop and a forced stop reach a copy an earlier run of the agent started.
#[tokio::test]
async fn a_copy_an_earlier_agent_run_started_is_stopped_on_request() {
    for forced in [false, true] {
        let host = host("unheld-stop");
        running_on_off(&host).await;
        let old = host.supervisor.persisted_pid(PACKAGE).expect("pid");
        let agent = agent_of(agent_started_again(host));
        let stopped = if forced {
            agent.supervisor().force_stop(PACKAGE).await
        } else {
            agent.supervisor().stop(PACKAGE).await
        };
        let still = runs(old);
        let row = agent.managed_snapshot().await.remove(0);
        let _ = agent.supervisor().force_stop(PACKAGE).await;
        stopped.unwrap_or_else(|e| panic!("forced {forced}: {e}"));
        assert!(!still, "forced {forced}: it is gone");
        assert_eq!(
            row.state(),
            pb::SoftwareState::SoftwareStopped,
            "forced {forced}"
        );
    }
}

/// A start beside a copy an earlier run of the agent started is refused: the second would
/// only take the record of the first.
#[tokio::test]
async fn a_start_beside_a_copy_that_runs_is_refused() {
    let host = host("unheld-start");
    running_on_off(&host).await;
    let old = host.supervisor.persisted_pid(PACKAGE).expect("pid");
    let host = agent_started_again(host);
    let started = host.supervisor.start(PACKAGE).await;
    let recorded = host.supervisor.persisted_pid(PACKAGE);
    let _ = host.supervisor.force_stop(PACKAGE).await;
    assert_eq!(recorded, Some(old), "the first is still on record");
    started.expect_err("it runs already");
}

/// The values a program already runs on are taken as they are: it is not started again, and
/// the install says it has them.
#[tokio::test]
async fn values_a_program_already_runs_on_are_taken_without_a_restart() {
    let host = host("same-values");
    let (_, id) = running_on_off(&host).await;
    let before = host.supervisor.persisted_pid(PACKAGE);
    let (ended, states) = install_with(&host, &id, &[], &[(SET_ENV, "off")]).await;
    let after = host.supervisor.persisted_pid(PACKAGE);
    let _ = host.supervisor.stop(PACKAGE).await;
    ended.expect("it has them");
    assert_eq!(states.last(), Some(&pb::InstallState::InstallCompleted));
    assert_eq!(after, before, "the same process");
}

/// A program that does not run has nobody to ask whether it may be replaced, and no work to
/// endanger: it takes an install.
#[tokio::test]
async fn a_stopped_program_takes_an_install() {
    use tokio_stream::StreamExt as _;

    let host = host("stopped-install");
    let (_, id) = running_on_off(&host).await;
    host.supervisor.stop(PACKAGE).await.expect("stop");
    let agent = agent_of(agent_started_again(host));
    let mut command = command(&id, pb::SafetyBasis::HumanAtSite, 0);
    command.instance_config.clear();
    command
        .instance_overrides
        .insert(SET_ENV.to_owned(), "builtin".to_owned());
    let mut frames = agent
        .install(tonic::Request::new(command))
        .await
        .expect("the stream opens")
        .into_inner();
    let mut last = pb::InstallProgress::default();
    while let Some(frame) = frames.next().await {
        last = frame.expect("frame");
    }
    let _ = agent.supervisor().stop(PACKAGE).await;
    assert_eq!(
        last.state(),
        pb::InstallState::InstallCompleted,
        "{}",
        last.message
    );
}

/// Puts a folder where the agent writes the new `file` before it renames it, so that it
/// cannot be written.
fn unwritable(file: &Path) {
    let mut tmp = file.as_os_str().to_owned();
    tmp.push(".tmp");
    std::fs::create_dir_all(PathBuf::from(tmp)).expect("in its way");
}

/// A new version whose install cannot be recorded does not stay running: the version before
/// it does.
#[tokio::test]
async fn an_install_that_cannot_be_recorded_goes_back() {
    let host = host("no-pointer");
    let (port, _) = running_on_off(&host).await;
    let before = held(&host);
    let second = stage(&host.store, "2.0.0", &release_zip(port.parse().unwrap()));
    unwritable(&host.install_root.join(PACKAGE).join("current.json"));

    let (ended, states) = install_with(&host, &second, &[], &[(SET_ENV, "builtin")]).await;
    let entry = host.supervisor.registry().get(PACKAGE).cloned().unwrap();
    let state = host.supervisor.tracked_state(PACKAGE).await;
    let _ = host.supervisor.stop(PACKAGE).await;
    ended.expect_err("the pointer was not moved");
    assert!(states.contains(&pb::InstallState::InstallRollingBack));
    assert_eq!((entry.version.as_str(), entry.env), ("1.0.0", before));
    assert_eq!(state, SoftwareState::Running);
}

/// A program stopped for new values that cannot be recorded runs again on the ones it had.
#[tokio::test]
async fn a_program_whose_new_values_cannot_be_recorded_is_not_left_stopped() {
    let host = host("no-ledger");
    let (_, id) = running_on_off(&host).await;
    let before = held(&host);
    unwritable(&host.install_root.parent().unwrap().join("managed.json"));

    let (ended, _) = install_with(&host, &id, &[], &[(SET_ENV, "builtin")]).await;
    let state = host.supervisor.tracked_state(PACKAGE).await;
    let _ = host.supervisor.stop(PACKAGE).await;
    ended.expect_err("the values were not recorded");
    assert_eq!(held(&host), before);
    assert_eq!(state, SoftwareState::Running);
}
