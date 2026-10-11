//! The set of lower-axis handles, which installs change.
//!
//! Installing software can open a lower axis, and the handle has to be taken right then. If
//! it were not, the next stop command would read as *nobody to ask* and stop without a veto:
//! the place where BR-AGT-01 would silently stop working.
//!
//! # The two kinds of absence show up here too
//!
//! An entry with `peer_port = 0` is not put in the list. It is not a handle that failed to
//! connect but a declaration that the lower axis is not implemented, and the decision tells
//! the two apart. So a refresh both adds and removes: if a new version drops the contract,
//! the old handle must not linger (it would wait out the timeout asking a peer that is not
//! there).

use std::collections::BTreeMap;
use std::sync::{PoisonError, RwLock};

use crate::peers::client::PeerClient;
use crate::supervise::{ManagedEntry, Registry};

/// Lower-axis handles per managed program.
///
/// A poisoned lock does not stop the agent ([`PoisonError::into_inner`]). Poisoning means a
/// thread holding the map panicked, but the map holds plain handles that cannot be left
/// broken. Killing the agent here would cost the host its means of repair, the same reason
/// this crate avoids failing at startup.
#[derive(Default)]
pub struct PeerBook {
    peers: RwLock<BTreeMap<String, PeerClient>>,
}

impl PeerBook {
    /// Takes handles for a whole registry.
    ///
    /// An entry with a malformed address logs a warning instead of blocking startup: if one
    /// managed program's typo stopped the whole agent, the host would lose its means of repair.
    #[must_use]
    pub fn from_registry(registry: &Registry) -> Self {
        let book = Self::default();
        for entry in registry.entries() {
            book.refresh(entry);
        }
        book
    }

    /// Takes the handle of one managed program again (or lets it go).
    pub fn refresh(&self, entry: &ManagedEntry) {
        let mut peers = self.peers.write().unwrap_or_else(PoisonError::into_inner);
        let Some(endpoint) = entry.peer_endpoint() else {
            // A declaration that the contract is not implemented. Drop any old handle.
            peers.remove(&entry.package_name);
            return;
        };
        match PeerClient::connect_lazy(&entry.package_name, &endpoint) {
            Ok(client) => {
                peers.insert(entry.package_name.clone(), client);
            }
            Err(e) => {
                peers.remove(&entry.package_name);
                tracing::warn!(
                    package = %entry.package_name,
                    %endpoint,
                    error = %e,
                    "agent: unusable lower-axis address — this package cannot be asked before a stop"
                );
            }
        }
    }

    /// Handle of one managed program.
    #[must_use]
    pub fn get(&self, package_name: &str) -> Option<PeerClient> {
        self.peers
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(package_name)
            .cloned()
    }

    /// Copy of the current list, taken without holding the lock across calls.
    #[must_use]
    pub fn snapshot(&self) -> BTreeMap<String, PeerClient> {
        self.peers
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Number of handles.
    #[must_use]
    pub fn len(&self) -> usize {
        self.peers
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    /// Whether there are no handles.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn entry(name: &str, port: u16) -> ManagedEntry {
        ManagedEntry {
            package_name: name.to_owned(),
            version: "1.0.0".to_owned(),
            executable: PathBuf::from("./x"),
            args: Vec::new(),
            env: BTreeMap::new(),
            working_dir: None,
            peer_port: port,
            peer_host: "127.0.0.1".to_owned(),
            peer_url: None,
            stop_grace_secs: None,
            restart: crate::supervise::RestartPolicy::default(),
            respawn_exit_codes: Vec::new(),
            memory_protected: false,
            sw_instance_id: None,
            autostart: crate::autostart::AutostartOptions::default(),
        }
    }

    #[tokio::test]
    async fn a_declared_absence_is_not_a_handle() {
        let registry = Registry::from_entries(
            vec![entry("silent", 0), entry("talker", 51091)],
            Path::new("t"),
        )
        .expect("registry");
        let book = PeerBook::from_registry(&registry);

        assert!(book.get("talker").is_some());
        assert!(
            book.get("silent").is_none(),
            "peer_port = 0 declares no lower axis — it must not look like a missed connection"
        );
        assert_eq!(book.len(), 1);
    }

    /// A new version that drops the contract lets go of the old handle. Keeping it would wait
    /// out the timeout every time, asking a peer that is not there.
    #[tokio::test]
    async fn an_update_that_drops_the_lower_axis_drops_the_handle() {
        let book = PeerBook::default();
        book.refresh(&entry("app", 51091));
        assert!(book.get("app").is_some());

        book.refresh(&entry("app", 0));
        assert!(book.get("app").is_none());
        assert!(book.is_empty());
    }

    #[tokio::test]
    async fn an_update_that_moves_the_port_moves_the_handle() {
        let book = PeerBook::default();
        book.refresh(&entry("app", 51091));
        book.refresh(&entry("app", 51092));

        let peer = book.get("app").expect("handle");
        assert_eq!(peer.endpoint(), "http://127.0.0.1:51092");
    }
}
