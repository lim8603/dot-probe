//! How this host describes itself.
//!
//! `agent_id` must stay the same across restarts. If it were minted on every boot, one host
//! would appear as a new candidate after each reboot and the operator would have to approve
//! a machine already approved. So it is kept on disk: that file is the host's identity.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use uuid::Uuid;

/// File name that holds the `agent_id`.
const ID_FILE: &str = "agent-id";

/// This host's identity as carried in a discovery reply.
///
/// It has no address: the source the receiver observed beats any address the responder
/// claims (NAT, several NICs, false claims). See `AgentAnnouncement` in `agent.proto`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentIdentity {
    /// Identifier persisted on the host.
    pub agent_id: Uuid,
    /// Name an operator recognises in the list.
    pub host_name: String,
    /// Port `AgentControlService` listens on.
    pub control_port: u16,
    /// Version of this agent binary.
    pub agent_version: String,
    /// `"windows"` / `"linux"` / `"macos"`: the axis a manifest picks its install steps by.
    pub os: String,
}

impl AgentIdentity {
    /// Reads the `agent_id` from `dir`, creating and saving one when absent.
    ///
    /// A stored value that does not parse as a UUID is an error, never overwritten. Someone
    /// edited it or the disk is damaged; minting a new identity silently would make the host a
    /// different machine that merely shares a name in the ledger.
    ///
    /// # Errors
    ///
    /// When the directory cannot be created or the file cannot be read or written, or when the
    /// stored value is not a UUID.
    pub fn load_or_create(dir: &Path, control_port: u16) -> io::Result<Self> {
        let agent_id = load_or_create_id(dir)?;
        Ok(Self {
            agent_id,
            host_name: host_name(),
            control_port,
            agent_version: env!("CARGO_PKG_VERSION").to_owned(),
            os: std::env::consts::OS.to_owned(),
        })
    }

    /// Builds an identity directly, without touching the disk.
    #[must_use]
    pub fn new(agent_id: Uuid, host_name: String, control_port: u16) -> Self {
        Self {
            agent_id,
            host_name,
            control_port,
            agent_version: env!("CARGO_PKG_VERSION").to_owned(),
            os: std::env::consts::OS.to_owned(),
        }
    }
}

/// The UUID in `dir/agent-id`, created when absent.
fn load_or_create_id(dir: &Path) -> io::Result<Uuid> {
    let path: PathBuf = dir.join(ID_FILE);
    match fs::read_to_string(&path) {
        Ok(raw) => raw.trim().parse::<Uuid>().map_err(|e| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "{} holds `{}`, which is not a UUID: {e}",
                    path.display(),
                    raw.trim()
                ),
            )
        }),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            fs::create_dir_all(dir)?;
            let fresh = Uuid::new_v4();
            crate::files::write_atomic(&path, fresh.to_string().as_bytes())?;
            Ok(fresh)
        }
        Err(e) => Err(e),
    }
}

/// The host name the OS knows. When it cannot be read, says so instead of returning an
/// empty name: an empty cell cannot tell *a machine with no name* from *a machine whose name
/// could not be read*.
fn host_name() -> String {
    sysinfo::System::host_name().unwrap_or_else(|| "unknown-host".to_owned())
}

#[cfg(test)]
mod tests {
    use super::{AgentIdentity, ID_FILE, load_or_create_id};

    /// A unique temporary directory per test. If sibling tests read each other's identity,
    /// *the same after a restart* would hold by accident.
    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("probe-agent-id-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("scratch dir");
        dir
    }

    #[test]
    fn id_survives_a_restart() {
        let dir = scratch("restart");
        let first = AgentIdentity::load_or_create(&dir, 1).expect("first boot");
        let second = AgentIdentity::load_or_create(&dir, 1).expect("second boot");
        assert_eq!(
            first.agent_id, second.agent_id,
            "a new identity on every boot makes an approved machine reappear as a candidate"
        );
    }

    #[test]
    fn missing_directory_is_created() {
        let dir = scratch("nested").join("deeper");
        assert!(AgentIdentity::load_or_create(&dir, 1).is_ok());
        assert!(dir.join(ID_FILE).exists());
    }

    #[test]
    fn a_corrupt_id_file_is_an_error_not_a_new_identity() {
        let dir = scratch("corrupt");
        std::fs::write(dir.join(ID_FILE), "not-a-uuid").expect("seed");
        let err = load_or_create_id(&dir).expect_err("must not mint a replacement");
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
        // The original stays so a person can see what was there.
        assert_eq!(
            std::fs::read_to_string(dir.join(ID_FILE)).expect("still there"),
            "not-a-uuid"
        );
    }

    #[test]
    fn identity_reports_this_platform() {
        let dir = scratch("platform");
        let id = AgentIdentity::load_or_create(&dir, 47412).expect("identity");
        assert_eq!(id.os, std::env::consts::OS);
        assert_eq!(id.control_port, 47412);
        assert!(!id.host_name.is_empty());
    }
}
