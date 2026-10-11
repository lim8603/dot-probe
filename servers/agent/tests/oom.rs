//! The agent sets the out-of-memory score of every program it starts: a protected one is
//! spared, any other starts at the kernel's default whatever the agent's own score.
//!
//! Linux only. The drill (`ignored`) needs root and a memory limit around the test binary:
//!
//! ```text
//! systemd-run --scope -p MemoryMax=500M -p MemorySwapMax=0 -p OOMPolicy=continue \
//!     <test binary> --ignored --exact \
//!     a_protected_program_outlives_a_hog_when_memory_runs_out
//! ```
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(all(feature = "serve", target_os = "linux"))]

use std::time::{Duration, Instant};

use probe_agent_server::oom::{self, ORDINARY_OOM_SCORE_ADJ, PROTECTED_OOM_SCORE_ADJ};
use probe_agent_server::supervise::{
    ManagedEntry, Registry, RestartPolicy, SoftwareState, Supervisor,
};
use uuid::Uuid;

fn entry(package: &str, protected: bool, program: &str, args: &[&str]) -> ManagedEntry {
    ManagedEntry {
        package_name: package.to_owned(),
        version: "0.1.0".to_owned(),
        executable: program.into(),
        args: args.iter().map(|a| (*a).to_owned()).collect(),
        env: std::collections::BTreeMap::new(),
        working_dir: None,
        peer_port: 0,
        peer_host: "127.0.0.1".to_owned(),
        peer_url: None,
        stop_grace_secs: Some(1),
        restart: RestartPolicy::default(),
        respawn_exit_codes: Vec::new(),
        memory_protected: protected,
        sw_instance_id: None,
        autostart: probe_agent_server::autostart::AutostartOptions::default(),
    }
}

fn supervisor(entries: Vec<ManagedEntry>) -> Supervisor {
    let registry = Registry::from_entries(entries, std::path::Path::new("test")).expect("registry");
    let data_dir = std::env::temp_dir().join(format!("probe-agent-oom-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).expect("data dir");
    Supervisor::new(registry, &data_dir)
}

fn is_root() -> bool {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("Uid:"))
                .and_then(|l| l.split_whitespace().nth(2).map(|euid| euid == "0"))
        })
        .unwrap_or(false)
}

/// A program the agent starts does not inherit the agent's score: raised here, as a protected
/// agent's lowered score would otherwise spread the same way.
#[tokio::test]
async fn an_ordinary_program_starts_at_the_default_score_whatever_the_agents() {
    oom::set_score_adj(None, 300).expect("raising needs no privilege");
    let supervisor = supervisor(vec![entry("extra", false, "sleep", &["30"])]);
    supervisor.start("extra").await.expect("start");
    let pid = supervisor.persisted_pid("extra").expect("pid");
    assert_eq!(oom::score_adj_of(Some(pid)), Some(ORDINARY_OOM_SCORE_ADJ));
    supervisor.force_stop("extra").await.expect("stop");
}

/// A protected program is spared when the agent may lower its score, and runs all the same when
/// it may not.
#[tokio::test]
async fn a_protected_program_is_spared_or_runs_unprotected() {
    let supervisor = supervisor(vec![entry("drive", true, "sleep", &["30"])]);
    supervisor.start("drive").await.expect("start");
    let pid = supervisor.persisted_pid("drive").expect("pid");
    let adj = oom::score_adj_of(Some(pid));
    if is_root() {
        assert_eq!(adj, Some(PROTECTED_OOM_SCORE_ADJ));
    } else {
        assert_eq!(
            supervisor.tracked_state("drive").await,
            SoftwareState::Running
        );
    }
    supervisor.force_stop("drive").await.expect("stop");
}

/// Which of `holder` (300 MB held) and `hog` (grows until memory runs out) the kernel kills
/// under the limit around this binary, from the first death the agent sees to a second
/// after it, in the order the agent saw them.
///
/// Not "the first one killed": the agent reaps by package name, and a real-time kernel can
/// kill a second process a millisecond after the first, before the first one's memory is
/// freed, so two deaths may come from one reap.
async fn killed(holder_protected: bool) -> Vec<String> {
    let holder = "import time; b = b'a' * (300 * 2**20); time.sleep(120)";
    let hog = "import time\nl = []\nwhile True:\n    l.append(b'x' * 2**20); time.sleep(0.002)";
    let supervisor = supervisor(vec![
        entry("holder", holder_protected, "python3", &["-c", holder]),
        entry("hog", false, "python3", &["-c", hog]),
    ]);
    supervisor.start("holder").await.expect("holder");
    // The holder has its memory before the hog starts growing.
    tokio::time::sleep(Duration::from_secs(2)).await;
    supervisor.start("hog").await.expect("hog");
    let deadline = Instant::now() + Duration::from_mins(1);
    let mut killed: Vec<String> = Vec::new();
    let mut until = None;
    loop {
        killed.extend(supervisor.reap().await.into_iter().map(|d| d.package_name));
        let now = Instant::now();
        match until {
            None if !killed.is_empty() => until = Some(now + Duration::from_secs(1)),
            None => assert!(now < deadline, "nothing was killed"),
            Some(end) if now >= end => break,
            Some(_) => {}
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let _ = supervisor.force_stop("holder").await;
    let _ = supervisor.force_stop("hog").await;
    killed
}

/// Under memory pressure the kernel kills the biggest process unless it is protected: the
/// unprotected holder of 300 MB is killed, the protected one outlives the hog.
#[tokio::test]
#[ignore = "drill — root, inside a memory limit (see the module docs)"]
async fn a_protected_program_outlives_a_hog_when_memory_runs_out() {
    assert!(is_root(), "the drill lowers scores, which needs root");
    oom::protect_self();
    let unprotected = killed(false).await;
    assert!(unprotected.iter().any(|p| p == "holder"), "{unprotected:?}");
    assert_eq!(killed(true).await, ["hog"]);
}
