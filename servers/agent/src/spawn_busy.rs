//! Starting a program file that was written a moment ago.
//!
//! Linux refuses to run a file someone holds open for writing (`ETXTBSY`, "text
//! file busy"). The agent writes the files it then runs, an install's program or a
//! shipped file, and closes them first, but another of its threads may have forked
//! a child in between: the child holds a copy of every open descriptor, the write
//! one included, until it replaces itself with its own program a moment later. A
//! start refused that way is tried again after a short wait; the wait is bounded,
//! and a start still refused past it fails as any other start does.

use std::io;
use std::time::Duration;

/// Starts tried in all, the first included.
pub const TRIES: u32 = 6;

/// The wait after the first refusal; each one after it doubles, so a start is
/// given up 310 ms after the first refusal at most.
pub const FIRST_WAIT: Duration = Duration::from_millis(10);

/// Calls `spawn` until it does not fail with
/// [`io::ErrorKind::ExecutableFileBusy`], at most [`TRIES`] times, and returns
/// what the last call returned.
///
/// # Errors
///
/// What `spawn` returned on its last call.
pub async fn spawn_unbusy<T>(mut spawn: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut wait = FIRST_WAIT;
    for _ in 1..TRIES {
        match spawn() {
            Err(e) if e.kind() == io::ErrorKind::ExecutableFileBusy => {
                tracing::debug!(
                    wait_ms = wait.as_millis(),
                    "the program file is busy; trying again"
                );
                tokio::time::sleep(wait).await;
                wait *= 2;
            }
            done => return done,
        }
    }
    spawn()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_busy_file_is_tried_again_and_given_up_past_the_bound() {
        let mut calls = 0;
        let started = spawn_unbusy(|| {
            calls += 1;
            if calls < 3 {
                Err(io::Error::from(io::ErrorKind::ExecutableFileBusy))
            } else {
                Ok(calls)
            }
        })
        .await;
        assert_eq!(started.unwrap(), 3);

        let mut calls = 0;
        let refused = spawn_unbusy(|| -> io::Result<()> {
            calls += 1;
            Err(io::Error::from(io::ErrorKind::ExecutableFileBusy))
        })
        .await;
        assert_eq!(
            refused.unwrap_err().kind(),
            io::ErrorKind::ExecutableFileBusy
        );
        assert_eq!(calls, TRIES);

        let mut calls = 0;
        let missing = spawn_unbusy(|| -> io::Result<()> {
            calls += 1;
            Err(io::Error::from(io::ErrorKind::NotFound))
        })
        .await;
        assert_eq!(missing.unwrap_err().kind(), io::ErrorKind::NotFound);
        assert_eq!(calls, 1, "any other failure is not tried again");
    }

    /// Programs written and started at once while other threads keep forking all
    /// start. Without the retry some are refused as busy.
    #[cfg(target_os = "linux")]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn programs_written_while_others_fork_all_start() {
        use std::os::unix::fs::PermissionsExt as _;
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};

        const PROGRAMS: usize = 300;
        const FORKERS: usize = 4;

        let dir = std::env::temp_dir().join(format!("probe-agent-busy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let forkers: Vec<_> = (0..FORKERS)
            .map(|_| {
                let stop = Arc::clone(&stop);
                std::thread::spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        let _ = std::process::Command::new("true").status();
                    }
                })
            })
            .collect();

        let mut refused = Vec::new();
        for i in 0..PROGRAMS {
            let program = dir.join(format!("p{i}"));
            std::fs::write(&program, "#!/bin/sh\nexit 0\n").unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
            let started = spawn_unbusy(|| tokio::process::Command::new(&program).spawn()).await;
            match started {
                Ok(mut child) => {
                    child.wait().await.unwrap();
                }
                Err(e) => refused.push(e.to_string()),
            }
        }
        stop.store(true, Ordering::Relaxed);
        for forker in forkers {
            forker.join().unwrap();
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            refused.is_empty(),
            "{} of {PROGRAMS} refused: {:?}",
            refused.len(),
            refused.first()
        );
    }
}
