//! The second discovery path: mDNS advertisement. See ADR-047.
//!
//! Its blind spots differ from UDP broadcast: broadcast cannot cross a subnet, and many
//! sites block multicast. That is why both run, and why manual registration stays as a
//! permanent path for hosts neither reaches.
//!
//! This side only advertises. There is no query, so no nonce to echo; browsing is done by
//! the discovering side (Solution).

use std::collections::HashMap;

use mdns_sd::{ServiceDaemon, ServiceInfo};

use crate::discovery::{SERVICE_TYPE, advertise, to_txt};
use crate::identity::AgentIdentity;

/// Handle that keeps the advertisement up.
///
/// It must be held: with a temporary `ServiceDaemon`, the daemon ends right after
/// registering and the advertisement is one nobody sees.
pub struct Advertisement {
    daemon: ServiceDaemon,
    full_name: String,
}

impl Advertisement {
    /// Takes the advertisement down and closes the daemon. Call it where the advertisement
    /// must be known to be gone.
    pub fn shutdown(self) {
        let _ = self.daemon.unregister(&self.full_name);
        let _ = self.daemon.shutdown();
    }
}

/// Advertises this host as `_probe-agent._tcp`.
///
/// The instance name is the `agent_id`. With the host name, two machines of the same name
/// on one site would overwrite each other's advertisement; and `agent_id` is exactly the
/// value that survives restarts, which makes it the key for merging candidates.
///
/// # Errors
///
/// When the daemon cannot start or registration is refused. On a site that blocks
/// multicast this failure is normal, and the caller must keep the UDP path running.
pub fn advertise_service(identity: &AgentIdentity) -> Result<Advertisement, mdns_sd::Error> {
    let daemon = ServiceDaemon::new()?;
    let announcement = advertise(identity);
    let properties: HashMap<String, String> = to_txt(&announcement)
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();

    let instance = identity.agent_id.to_string();
    let info = ServiceInfo::new(
        SERVICE_TYPE,
        &instance,
        // mDNS host names must end in `.local.`. Addresses are filled in automatically: which
        // NIC the host is seen on is not ours to choose.
        &format!("{instance}.local."),
        "",
        identity.control_port,
        properties,
    )?
    .enable_addr_auto();

    let full_name = info.get_fullname().to_owned();
    daemon.register(info)?;
    tracing::info!(service = SERVICE_TYPE, %instance, "agent: advertising over mDNS");
    Ok(Advertisement { daemon, full_name })
}

#[cfg(test)]
mod tests {
    use crate::discovery::{advertise, to_txt, txt};
    use crate::identity::AgentIdentity;
    use uuid::Uuid;

    #[test]
    fn txt_carries_everything_the_udp_reply_does() {
        // Both paths must carry the same fields so the ledger sees a single shape (ADR-047).
        let id = AgentIdentity::new(Uuid::new_v4(), "host-b".to_owned(), 47412);
        let props: std::collections::HashMap<_, _> = to_txt(&advertise(&id)).into_iter().collect();

        assert_eq!(props[txt::AGENT_ID], id.agent_id.to_string());
        assert_eq!(props[txt::HOST_NAME], "host-b");
        assert_eq!(props[txt::OS], std::env::consts::OS);
        assert_eq!(props[txt::AGENT_VERSION], id.agent_version);
        assert_eq!(
            props[txt::PROTOCOL_VERSION],
            crate::PROTOCOL_VERSION.to_string()
        );
        // The port travels in the SRV record, not TXT; carrying it twice lets the two diverge.
        assert!(!props.contains_key("port"));
    }
}
