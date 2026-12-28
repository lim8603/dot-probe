//! Running a file of an installed release: only the signed release's own bytes run, the
//! output and exit code come back, and a run past its time limit is killed. See ADR-083.
//!
//! A real signed zip is installed first, carrying a copy of this test binary; the run then
//! starts that copy on a helper test, so the file that runs is exactly the one the release
//! shipped.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use ed25519_dalek::{Signer as _, SigningKey};
use probe_proto::agent as pb;
use uuid::Uuid;

use probe_agent_server::exec::{self, ExecError};
use probe_agent_server::install;
use probe_agent_server::manifest::{MANIFEST_FILE, SCHEMA_VERSION};
use probe_agent_server::store::{ReleaseStore, StagedRelease};
use probe_agent_server::supervise::{Registry, Supervisor};
use probe_agent_server::trust::TrustedKeys;

const PACKAGE: &str = "probe-exec-fixture";
/// What the helper does when run: `print` or `sleep`.
const MODE_ENV: &str = "PROBE_AGENT_EXEC_TEST_MODE";
/// Exit code the `print` helper ends with.
const PRINT_EXIT: i32 = 7;
/// Marker the `print` helper writes, split across both streams.
const MARKER: &str = "exec-fixture-says-hello";
/// Line prefix the `orphan` helper prints the lingering copy's pid after.
const ORPHAN_PID: &str = "orphan-pid=";

/// Stand-in for the installed program: it lingers so the install sees it start.
#[test]
#[ignore = "helper — started by the install in these tests, not run on its own"]
fn linger() {
    std::thread::sleep(Duration::from_secs(10));
}

/// What the run starts.
#[test]
#[ignore = "helper — started through `exec`, not run on its own"]
fn exec_helper() {
    match std::env::var(MODE_ENV).as_deref() {
        Ok("print") => {
            println!("{MARKER}");
            eprintln!("{MARKER} on stderr");
            std::process::exit(PRINT_EXIT);
        }
        Ok("sleep") => std::thread::sleep(Duration::from_mins(1)),
        // Leaves a sleeping copy behind that inherits both output streams, then ends.
        Ok("orphan") => {
            let left = std::process::Command::new(std::env::current_exe().expect("self"))
                .args(["--ignored", "--exact", "exec_helper"])
                .env(MODE_ENV, "sleep")
                .spawn()
                .expect("spawn the lingering copy");
            println!("{ORPHAN_PID}{}", left.id());
            std::process::exit(0);
        }
        _ => {}
    }
}

// --- fixtures ---------------------------------------------------------------

const SEED: [u8; 32] = [33_u8; 32];

fn signing_key() -> SigningKey {
    SigningKey::from_bytes(&SEED)
}

fn trusted() -> TrustedKeys {
    TrustedKeys::parse(&hex::encode(signing_key().verifying_key())).expect("one key")
}

fn runner_name() -> String {
    format!("runner{}", std::env::consts::EXE_SUFFIX)
}

fn release_zip() -> Vec<u8> {
    let runner = runner_name();
    let manifest = format!(
        r#"{{
  "schema_version": {SCHEMA_VERSION},
  "package_name": "{PACKAGE}",
  "executable": "{runner}",
  "args": ["--ignored", "--exact", "linger"],
  "peer_port": 0
}}"#
    );
    let me = std::fs::read(std::env::current_exe().expect("test binary")).expect("read");
    let mut buffer = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, bytes) in [
            (MANIFEST_FILE, manifest.into_bytes()),
            (runner.as_str(), me),
            ("tools/note.sh", b"echo shipped\n".to_vec()),
        ] {
            writer.start_file(name, options).expect("entry");
            writer.write_all(&bytes).expect("write");
        }
        writer.finish().expect("finish");
    }
    buffer.into_inner()
}

struct Host {
    supervisor: Supervisor,
    store: ReleaseStore,
    install_root: PathBuf,
}

/// A host with the fixture release installed; `mode` reaches the helper as an instance value.
async fn installed(tag: &str, mode: &str) -> Host {
    let data_dir = std::env::temp_dir().join(format!("probe-agent-exec-{tag}-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).expect("temp dir");
    let host = Host {
        supervisor: Supervisor::new(Registry::default(), &data_dir),
        store: ReleaseStore::new(&data_dir),
        install_root: data_dir.join("apps"),
    };
    let artifact = release_zip();
    let release_id = Uuid::new_v4().to_string();
    std::fs::write(host.store.begin(&release_id).expect("staging"), &artifact).expect("write");
    host.store
        .commit(&StagedRelease {
            release_id: release_id.clone(),
            package_name: PACKAGE.to_owned(),
            version: "1.0.0".to_owned(),
            package_hash: probe_agent_server::trust::sha256_hex(&artifact),
            signature: hex::encode(signing_key().sign(&artifact).to_bytes()),
            size_bytes: artifact.len() as u64,
            staged_at: "2026-09-28T00:00:00Z".to_owned(),
            staged_seq: 0,
        })
        .expect("commit");
    let (tx, mut rx) = tokio::sync::mpsc::channel(16);
    let drain = tokio::spawn(async move { while rx.recv().await.is_some() {} });
    install::run(
        &host.store,
        &trusted(),
        &host.supervisor,
        &host.install_root,
        &BTreeMap::new(),
        &pb::InstallCommand {
            envelope: None,
            release_id,
            manifest: None,
            instance_config: [(MODE_ENV.to_owned(), mode.to_owned())]
                .into_iter()
                .collect(),
            instance_overrides: std::collections::HashMap::default(),
            safety_basis: pb::SafetyBasis::HumanAtSite as i32,
        },
        &tx,
    )
    .await
    .expect("install");
    drop(tx);
    drain.await.expect("drain");
    host
}

fn command(path: &str, args: &[&str], timeout_secs: u32) -> pb::ExecCommand {
    pb::ExecCommand {
        envelope: None,
        package_name: PACKAGE.to_owned(),
        path: path.to_owned(),
        args: args.iter().map(|s| (*s).to_owned()).collect(),
        timeout_secs,
        descendants: pb::ExecDescendants::Unspecified as i32,
    }
}

/// The lingering copy's pid, from what the `orphan` helper printed.
fn orphan_pid(out: &str) -> Option<String> {
    out.lines()
        .find_map(|line| line.trim().strip_prefix(ORPHAN_PID))
        .map(str::to_owned)
}

fn alive(pid: &str) -> bool {
    #[cfg(windows)]
    {
        let listed = std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .output()
            .expect("tasklist");
        String::from_utf8_lossy(&listed.stdout).contains(pid)
    }
    // Through `sh`: `kill` is a shell builtin, and a slim image has no `/bin/kill`.
    #[cfg(unix)]
    {
        std::process::Command::new("sh")
            .args(["-c", "kill -0 \"$1\"", "sh", pid])
            .status()
            .is_ok_and(|s| s.success())
    }
}

fn kill(pid: &str) {
    #[cfg(windows)]
    let _ = std::process::Command::new("taskkill")
        .args(["/F", "/PID", pid])
        .output();
    #[cfg(unix)]
    let _ = std::process::Command::new("sh")
        .args(["-c", "kill -KILL \"$1\"", "sh", pid])
        .output();
}

async fn prepare(host: &Host, command: &pb::ExecCommand) -> Result<exec::Prepared, ExecError> {
    let entry = host.supervisor.registry().get(PACKAGE).cloned();
    exec::prepare(&host.store, &trusted(), entry.as_ref(), command).await
}

/// Runs to the end and returns (stdout, stderr, end).
async fn run(prepared: exec::Prepared) -> (String, String, pb::ExecEnd) {
    let (tx, mut rx) = tokio::sync::mpsc::channel(16);
    let task = tokio::spawn(async move { exec::run(prepared, &tx).await });
    let (mut out, mut err, mut end) = (Vec::new(), Vec::new(), None);
    while let Some(Ok(frame)) = rx.recv().await {
        out.extend(frame.stdout);
        err.extend(frame.stderr);
        if frame.end.is_some() {
            end = frame.end;
        }
    }
    task.await.expect("run");
    (
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&err).into_owned(),
        end.expect("an end frame"),
    )
}

// --- tests ------------------------------------------------------------------

/// The shipped file runs with the package's instance values, and both streams and the exit
/// code come back.
#[tokio::test]
async fn a_shipped_file_runs_and_its_output_and_exit_code_come_back() {
    let host = installed("print", "print").await;
    let prepared = prepare(
        &host,
        &command(
            &runner_name(),
            &["--ignored", "--exact", "exec_helper", "--nocapture"],
            60,
        ),
    )
    .await
    .expect("prepare");
    let (out, err, end) = run(prepared).await;

    assert!(out.contains(MARKER), "stdout: {out}");
    assert!(
        err.contains(&format!("{MARKER} on stderr")),
        "stderr: {err}"
    );
    assert_eq!(end.exit_code, Some(PRINT_EXIT));
    assert!(!end.timed_out && !end.truncated && end.error.is_empty());
}

/// A file changed on disk after the install does not run, nor does one the release never
/// shipped or a path that leaves the version folder.
#[tokio::test]
async fn only_the_bytes_the_signed_release_shipped_run() {
    let host = installed("verify", "").await;
    prepare(&host, &command("tools/note.sh", &[], 0))
        .await
        .expect("the shipped script verifies");

    let site = host
        .install_root
        .join(PACKAGE)
        .join("versions")
        .join("1.0.0");
    std::fs::write(site.join("tools/note.sh"), b"echo swapped\n").expect("tamper");
    assert!(matches!(
        prepare(&host, &command("tools/note.sh", &[], 0)).await,
        Err(ExecError::NotShipped { .. })
    ));

    std::fs::write(site.join("tools/extra.sh"), b"echo never shipped\n").expect("add");
    assert!(matches!(
        prepare(&host, &command("tools/extra.sh", &[], 0)).await,
        Err(ExecError::NotShipped { .. })
    ));

    for escaping in [
        "../../outside.sh",
        "/etc/passwd",
        "C:/Windows/System32/cmd.exe",
    ] {
        assert!(
            matches!(
                prepare(&host, &command(escaping, &[], 0)).await,
                Err(ExecError::Invalid(_))
            ),
            "{escaping} must be refused"
        );
    }
}

/// A package this host does not manage is refused, and so is a time limit past the maximum.
#[tokio::test]
async fn an_unknown_package_and_an_overlong_limit_are_refused() {
    let host = installed("unknown", "").await;
    let mut other = command(&runner_name(), &[], 0);
    other.package_name = "not-installed".to_owned();
    let store = &host.store;
    assert!(matches!(
        exec::prepare(store, &trusted(), None, &other).await,
        Err(ExecError::Unknown(_))
    ));
    assert!(matches!(
        prepare(&host, &command(&runner_name(), &[], 86_401)).await,
        Err(ExecError::Invalid(_))
    ));
}

/// A run past its time limit is killed and says so, instead of holding the caller.
#[tokio::test]
async fn a_run_past_its_limit_is_killed() {
    let host = installed("sleep", "sleep").await;
    let prepared = prepare(
        &host,
        &command(&runner_name(), &["--ignored", "--exact", "exec_helper"], 1),
    )
    .await
    .expect("prepare");
    let started = Instant::now();
    let (_, _, end) = run(prepared).await;

    assert!(end.timed_out, "{end:?}");
    assert_eq!(end.exit_code, None);
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "the kill did not end the run: {:?}",
        started.elapsed()
    );
}

/// A run ends when its file ends, even if something it started still holds the output open;
/// otherwise the caller waits and the package stays busy for as long as that descendant lives.
#[tokio::test]
async fn a_run_ends_with_its_file_even_if_a_descendant_holds_the_output() {
    let host = installed("orphan", "orphan").await;
    let prepared = prepare(
        &host,
        &command(
            &runner_name(),
            &["--ignored", "--exact", "exec_helper", "--nocapture"],
            60,
        ),
    )
    .await
    .expect("prepare");
    let started = Instant::now();
    let finished = tokio::time::timeout(Duration::from_secs(30), run(prepared)).await;
    let elapsed = started.elapsed();
    let (out, _, end) = finished.expect("the run must end without waiting for the descendant");

    let pid = orphan_pid(&out).expect("the helper printed the lingering copy's pid");
    let kept = alive(&pid);
    kill(&pid);
    assert!(kept, "by default what the file started goes on running");
    assert_eq!(end.exit_code, Some(0), "{end:?}");
    assert!(!end.timed_out, "{end:?}");
    assert!(end.error.contains("held open"), "{end:?}");
    assert!(
        elapsed < Duration::from_secs(20),
        "the run waited for the descendant: {elapsed:?}"
    );
}

/// A run that asks for it leaves nothing behind: what the file started ends with it.
#[tokio::test]
async fn a_run_asking_to_end_what_it_started_leaves_nothing_behind() {
    let host = installed("orphan-end", "orphan").await;
    let mut asked = command(
        &runner_name(),
        &["--ignored", "--exact", "exec_helper", "--nocapture"],
        60,
    );
    asked.descendants = pb::ExecDescendants::End as i32;
    let prepared = prepare(&host, &asked).await.expect("prepare");
    let finished = tokio::time::timeout(Duration::from_secs(30), run(prepared)).await;
    let (out, _, end) = finished.expect("the run must end");

    let pid = orphan_pid(&out).expect("the helper printed the lingering copy's pid");
    let mut gone = false;
    for _ in 0..50 {
        if !alive(&pid) {
            gone = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    kill(&pid);
    assert!(gone, "what the file started must have ended with it");
    assert_eq!(end.exit_code, Some(0), "{end:?}");
    assert!(end.error.is_empty(), "{end:?}");
}
