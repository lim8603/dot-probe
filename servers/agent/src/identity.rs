//! 이 호스트가 자기를 말하는 법.
//!
//! `agent_id` 는 **재시작을 넘어 같아야 한다.** 매번 새로 만들면 호스트 하나가
//! 재부팅마다 새 후보로 뜨고, 운영자는 승인한 적 있는 기계를 다시 승인하게 된다.
//! 그래서 디스크에 남긴다 — 이 파일이 곧 그 호스트의 정체다.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use uuid::Uuid;

/// `agent_id` 를 담는 파일 이름.
const ID_FILE: &str = "agent-id";

/// 발견 응답에 실리는 이 호스트의 정체.
///
/// **주소는 없다** — 응답자가 주장하는 주소보다 수신자가 관측한 출처가 낫다
/// (NAT · 다중 NIC · 거짓 주장). `agent.proto` `AgentAnnouncement` 참조.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentIdentity {
    /// 호스트에 영속하는 식별자.
    pub agent_id: Uuid,
    /// 운영자가 목록에서 알아볼 이름.
    pub host_name: String,
    /// `AgentControlService` 가 듣는 포트.
    pub control_port: u16,
    /// 이 agent 바이너리의 버전.
    pub agent_version: String,
    /// `"windows"` / `"linux"` / `"macos"` — 매니페스트가 고를 설치 절차의 축.
    pub os: String,
}

impl AgentIdentity {
    /// `dir` 에서 `agent_id` 를 읽고, 없으면 만들어 남긴다.
    ///
    /// 읽은 값이 UUID 로 파싱되지 않으면 **덮어쓰지 않고 오류를 낸다.** 사람이
    /// 손댔거나 디스크가 상한 것인데, 조용히 새 정체를 발급하면 그 호스트는
    /// 원장에서 이름만 같은 다른 기계가 된다.
    ///
    /// # Errors
    ///
    /// 디렉터리를 만들거나 파일을 읽고 쓸 수 없을 때, 또는 저장된 값이 UUID 가
    /// 아닐 때.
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

    /// 테스트·호출자가 정체를 직접 세울 때. 디스크를 건드리지 않는다.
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

/// `dir/agent-id` 의 UUID — 없으면 만들어 쓴다.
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
            fs::write(&path, fresh.to_string())?;
            Ok(fresh)
        }
        Err(e) => Err(e),
    }
}

/// OS 가 아는 호스트 이름. 못 읽으면 빈 이름 대신 그렇게 말한다 — 목록에서
/// 빈칸은 *"이름 없는 기계"* 와 *"이름을 못 읽은 기계"* 를 구별하지 못한다.
fn host_name() -> String {
    sysinfo::System::host_name().unwrap_or_else(|| "unknown-host".to_owned())
}

#[cfg(test)]
mod tests {
    use super::{AgentIdentity, ID_FILE, load_or_create_id};

    /// 테스트마다 고유한 임시 디렉터리 — 형제 테스트가 서로의 정체를 읽으면
    /// "재시작해도 같다"가 우연히 참이 된다.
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
            "재부팅마다 새 정체를 발급하면 승인한 기계가 다시 후보로 뜬다"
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
        // 원본이 남아 있어야 사람이 무엇이 있었는지 볼 수 있다.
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
