//! Static information about the host, produced in one place.
//!
//! `GetHostInfo` returns the full spec, while the health frame carries only a hash of it.
//! If the two computed the hash in different places they would disagree: the moment the
//! frame says *unchanged* and the query returns a different `revision`, the receiver can
//! trust neither. One producer removes that possibility.

/// Short hash of the static information.
///
/// The answering side computes it: if each caller hashed in its own way, the test for a
/// valid cache would differ per reader. The contract fixes only where the value comes from,
/// not the value, so changing the hash function does not break it (readers re-fetch once
/// after an upgrade).
///
/// `host_name` is left out on purpose. The approver can edit it, and on cloned disks
/// several machines report the same one, so it does not distinguish identity.
#[must_use]
pub fn revision(info: &probe_system::PlatformInfo) -> String {
    use std::hash::{Hash as _, Hasher as _};

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    info.os.hash(&mut hasher);
    info.arch.hash(&mut hasher);
    info.os_version.hash(&mut hasher);
    info.cpu_model.hash(&mut hasher);
    info.core_count.hash(&mut hasher);
    info.memory_total_bytes.hash(&mut hasher);
    info.disk_total_bytes.hash(&mut hasher);
    info.mac_addresses.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// Converts the static information to its wire shape.
///
/// `revision` comes from [`revision`], the same function the health frame uses, so both
/// paths say the same thing.
#[cfg(feature = "serve")]
#[must_use]
pub fn to_proto(info: &probe_system::PlatformInfo) -> probe_proto::agent::HostInfo {
    probe_proto::agent::HostInfo {
        envelope: None,
        os: info.os.clone(),
        arch: info.arch.clone(),
        os_version: info.os_version.clone().unwrap_or_default(),
        os_name: info.os_name.clone().unwrap_or_default(),
        host_name: info.host_name.clone().unwrap_or_default(),
        cpu_model: info.cpu_model.clone().unwrap_or_default(),
        core_count: u32::try_from(info.core_count).unwrap_or(u32::MAX),
        memory_total_bytes: info.memory_total_bytes,
        disk_total_bytes: info.disk_total_bytes,
        mac_addresses: info.mac_addresses.clone(),
        revision: revision(info),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info() -> probe_system::PlatformInfo {
        probe_system::PlatformInfo {
            os: "linux".to_owned(),
            arch: "x86_64".to_owned(),
            os_version: Some("6.3.0".to_owned()),
            os_name: Some("Ubuntu".to_owned()),
            host_name: Some("FACTORY-SRV-01".to_owned()),
            cpu_model: Some("AMD Ryzen 9".to_owned()),
            core_count: 32,
            memory_total_bytes: 32 * 1024 * 1024 * 1024,
            disk_total_bytes: 6 * 1024 * 1024 * 1024 * 1024,
            mac_addresses: vec!["aa:bb:cc:dd:ee:ff".to_owned()],
        }
    }

    #[cfg(feature = "serve")]
    #[test]
    fn the_frame_and_the_query_say_the_same_revision() {
        // This assertion is why the module exists. If the two paths hashed separately, the
        // frame would say unchanged while the query returned a different value.
        assert_eq!(to_proto(&info()).revision, revision(&info()));
    }

    #[test]
    fn a_changed_spec_changes_the_revision() {
        let mut grown = info();
        grown.memory_total_bytes *= 2;
        assert_ne!(revision(&info()), revision(&grown));
    }

    #[test]
    fn renaming_the_host_does_not_change_the_revision() {
        // The name is editable by the approver and shared by clones of one disk, so it is not
        // part of the identity hash.
        let mut renamed = info();
        renamed.host_name = Some("LOST-SRV-09".to_owned());
        assert_eq!(revision(&info()), revision(&renamed));
    }
}
