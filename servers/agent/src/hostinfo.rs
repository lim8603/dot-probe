//! 호스트의 **정적 정보** 한 자리 (TASK-167 ③ · 잔여).
//!
//! # 왜 모듈이 됐나 — 두 경로가 같은 값을 말해야 한다
//!
//! `GetHostInfo` 는 사양 전체를 돌려주고, 헬스 프레임은 그 사양의 **해시 한 칸**만
//! 나른다. 둘이 다른 곳에서 해시를 만들면 **말이 갈린다** — 프레임은 *"안 바뀌었다"*
//! 하고 조회는 다른 `revision` 을 돌려주는 순간, 받는 쪽은 어느 쪽도 못 믿는다.
//!
//! #144 가 남긴 ⚠ *"이름이 세 곳에서 같아야 한다"* 와 같은 부류이고, 여기서는
//! **생산자를 하나로 두는 것**으로 그 자리를 없앤다.

/// 정적 정보의 짧은 해시.
///
/// **답하는 쪽이 만든다** — 부르는 쪽이 자기 방식으로 해싱하면, 캐시가 맞는지를
/// 판단하는 기준이 읽는 쪽마다 달라진다. 값이 아니라 **자리**만 정하는 계약이라
/// 해시 함수를 바꿔도 계약은 안 깨진다(한 릴리즈 안에서 한 번 다시 당길 뿐이다).
///
/// ⚠ **`host_name` 은 일부러 안 넣는다.** 승인자가 고칠 수 있는 값이고(§F-1R),
/// 복제 디스크에서는 여러 기계가 같은 것을 알린다 — 정체를 가르는 재료가 아니다.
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

/// 포트의 정적 정보를 전선 모양으로 옮긴다.
///
/// `revision` 은 [`revision`] 이 만든다 — 프레임이 나르는 그 값과 **같은 함수**여야
/// 두 경로가 같은 말을 한다.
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
        // 이 단언이 이 모듈의 존재 이유다. 두 경로가 각자 해싱하면 프레임은
        // "안 바뀌었다" 하고 조회는 다른 값을 돌려준다.
        assert_eq!(to_proto(&info()).revision, revision(&info()));
    }

    #[test]
    fn a_changed_spec_changes_the_revision() {
        let mut grown = info();
        grown.memory_total_bytes *= 2; // RAM 증설
        assert_ne!(revision(&info()), revision(&grown));
    }

    #[test]
    fn renaming_the_host_does_not_change_the_revision() {
        // 이름은 승인자가 고칠 수 있고 복제 디스크에서는 여러 기계가 같은 것을
        // 알린다 — 정체를 가르는 재료가 아니므로 해시에 안 든다.
        let mut renamed = info();
        renamed.host_name = Some("LOST-SRV-09".to_owned());
        assert_eq!(revision(&info()), revision(&renamed));
    }
}
