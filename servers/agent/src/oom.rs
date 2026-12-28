//! How the kernel's out-of-memory killer weighs the programs on this host.
//!
//! A robot that runs short of memory must lose an extra, never the drive server or the agent
//! that keeps it: the agent and a program whose manifest says `memory_protected` are given
//! [`PROTECTED_OOM_SCORE_ADJ`], and every other program [`ORDINARY_OOM_SCORE_ADJ`]. The ordinary
//! value is written too, not left alone: a child inherits its parent's value, so without it the
//! agent's own protection would spread to everything it starts. See ADR-078.
//!
//! Lowering a value below 0 needs `CAP_SYS_RESOURCE` (root on an installed robot). Without it the
//! write fails and the program runs unprotected: running unprotected beats not running. Only
//! Linux has the knob; elsewhere these calls do nothing.

use std::io;

/// Score adjustment for the agent and the programs a robot cannot do without. Not -1000, which
/// would exempt them outright: a runaway drive server must still be stoppable by the kernel
/// rather than take the whole host down with it.
pub const PROTECTED_OOM_SCORE_ADJ: i32 = -900;

/// Score adjustment for every other program the agent starts: the kernel's default.
pub const ORDINARY_OOM_SCORE_ADJ: i32 = 0;

/// The adjustment a program gets.
#[must_use]
pub const fn score_adj(memory_protected: bool) -> i32 {
    if memory_protected {
        PROTECTED_OOM_SCORE_ADJ
    } else {
        ORDINARY_OOM_SCORE_ADJ
    }
}

/// Writes `value` as the OOM score adjustment of process `pid`, or of this process when `None`.
///
/// # Errors
///
/// What writing `/proc/<pid>/oom_score_adj` fails with: `PermissionDenied` when lowering below 0
/// without `CAP_SYS_RESOURCE`, `NotFound` when the process is gone. Never on other platforms.
pub fn set_score_adj(pid: Option<u32>, value: i32) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    {
        let path = match pid {
            Some(pid) => format!("/proc/{pid}/oom_score_adj"),
            None => "/proc/self/oom_score_adj".to_owned(),
        };
        std::fs::write(path, value.to_string())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (pid, value);
        Ok(())
    }
}

/// The OOM score adjustment of process `pid`, or of this process when `None`; `None` where the
/// platform has none or it cannot be read.
#[must_use]
pub fn score_adj_of(pid: Option<u32>) -> Option<i32> {
    #[cfg(target_os = "linux")]
    {
        let path = match pid {
            Some(pid) => format!("/proc/{pid}/oom_score_adj"),
            None => "/proc/self/oom_score_adj".to_owned(),
        };
        std::fs::read_to_string(path).ok()?.trim().parse().ok()
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = pid;
        None
    }
}

/// Protects the agent itself, warning once when the host does not allow it.
pub fn protect_self() {
    if let Err(e) = set_score_adj(None, PROTECTED_OOM_SCORE_ADJ) {
        tracing::warn!(
            error = %e,
            "the agent could not protect itself from the out-of-memory killer; \
             it needs CAP_SYS_RESOURCE"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_protected_program_is_spared() {
        assert_eq!(score_adj(true), PROTECTED_OOM_SCORE_ADJ);
        assert_eq!(score_adj(false), ORDINARY_OOM_SCORE_ADJ);
    }

    /// Raising a value needs no privilege, so a child can be made more killable than its
    /// parent and read back.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_written_value_is_read_back() {
        let mut child = std::process::Command::new("sleep")
            .arg("5")
            .spawn()
            .expect("sleep");
        set_score_adj(Some(child.id()), 500).expect("raise");
        assert_eq!(score_adj_of(Some(child.id())), Some(500));
        let _ = child.kill();
        let _ = child.wait();
    }
}
