//! Runs `probe-cert-issue` against folders a site can really be left in.
//!
//! The installation moves `ca.key` away from the deployed certificates, so a folder
//! with `ca.crt` but no key is the normal state of a running site, not a corner case.
// Integration-test binary: a panic in setup is this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const ROBOT: &str = "6f1c3e2a-0b5d-4c7e-9a8f-1d2e3f4a5b6c";

fn fresh_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("cert_issue_cli_{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn issue(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_probe-cert-issue"))
        .arg("--out")
        .arg(dir)
        .args(args)
        .output()
        .expect("run probe-cert-issue")
}

/// File name → bytes of everything in `dir`.
fn snapshot(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .expect("read dir")
        .map(|e| {
            let e = e.expect("entry");
            (
                e.file_name().to_string_lossy().into_owned(),
                std::fs::read(e.path()).expect("read file"),
            )
        })
        .collect();
    files.sort();
    files
}

/// A site whose `ca.key` was moved away after issuance, as the installation says.
fn site_without_ca_key(name: &str) -> PathBuf {
    let dir = fresh_dir(name);
    let done = issue(&dir, &["--host", "probe.site.local"]);
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    std::fs::remove_file(dir.join("ca.key")).expect("move ca.key away");
    dir
}

#[test]
fn a_ca_without_its_key_is_never_replaced() {
    for (name, args) in [
        ("robot", vec!["--robot", ROBOT]),
        ("host", vec!["--host", "probe.site.local"]),
        ("reissue", vec!["--host", "probe.site.local", "--reissue"]),
    ] {
        let dir = site_without_ca_key(name);
        let before = snapshot(&dir);
        let done = issue(&dir, &args);
        assert!(!done.status.success(), "{args:?} must refuse");
        assert!(
            String::from_utf8_lossy(&done.stderr).contains("ca.key"),
            "{args:?}: the error names the missing key: {}",
            String::from_utf8_lossy(&done.stderr)
        );
        assert_eq!(snapshot(&dir), before, "{args:?} wrote into the folder");
    }
}

#[test]
fn a_key_without_its_ca_is_never_replaced() {
    let dir = fresh_dir("key_only");
    let done = issue(&dir, &["--host", "probe.site.local"]);
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    std::fs::remove_file(dir.join("ca.crt")).expect("lose ca.crt");
    let before = snapshot(&dir);
    let done = issue(&dir, &["--robot", ROBOT]);
    assert!(!done.status.success(), "must refuse");
    assert_eq!(snapshot(&dir), before);
}

#[test]
fn adding_a_robot_to_a_full_ca_leaves_the_other_certificates() {
    let dir = fresh_dir("add_robot");
    let done = issue(&dir, &["--host", "probe.site.local"]);
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let before = snapshot(&dir);
    let done = issue(&dir, &["--robot", ROBOT]);
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let after = snapshot(&dir);
    for (name, bytes) in &before {
        let kept = after.iter().find(|(n, _)| n == name).map(|(_, b)| b);
        assert_eq!(kept, Some(bytes), "{name} changed");
    }
    // The file stem is the broker tenant: the id without hyphens.
    let tenant = ROBOT.replace('-', "");
    assert!(dir.join(format!("robot-{tenant}.crt")).exists());
}
