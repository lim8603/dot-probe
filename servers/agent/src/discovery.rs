//! 발견 — 무엇을 답할지 정하는 부분.
//!
//! 소켓은 [`crate::net`] 에 있다. 여기 있는 것은 **네트워크 없이 시험되는 판단**뿐이다.
//!
//! # 누가 판정하는가
//!
//! agent 는 **읽을 수 있는 질의라면 답한다** — 질의의 프로토콜 버전이 자기 것과
//! 달라도 그렇다. 대신 응답에 **자기 버전을 실어** 보내고, 맞출지 버릴지는 받는
//! 쪽이 정한다.
//!
//! 반대로 하면(agent 가 모르는 버전을 무시하면) **새 Solution 이 낡은 agent 를
//! 영영 못 본다.** 그런데 낡은 agent 야말로 업데이트가 필요한 쪽이다. 판정을
//! 새것 쪽에 두면 그 막다른 길이 생기지 않는다.
//!
//! 읽을 수 없는 질의만 버린다 — 그때는 되돌릴 nonce 조차 없다.

use crate::identity::AgentIdentity;

/// 이 호스트가 질의에 되돌려 보내는 것.
///
/// proto 로의 변환은 [`crate::net`] 에 있다 — 이 타입은 protoc 없이 선다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Announcement {
    /// 이 호스트의 정체.
    pub identity: AgentIdentity,
    /// 질의에서 그대로 되돌리는 값. mDNS 경로에는 질의가 없어 비어 있다.
    pub nonce: String,
    /// 이 agent 가 말하는 발견 계약의 버전.
    pub protocol_version: u32,
}

/// 읽어 낸 질의.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    /// 질의자가 말하는 계약 버전. **답할지 말지를 가르지 않는다**(모듈 문서 참조).
    pub protocol_version: u32,
    /// 이번 라운드의 표식.
    pub nonce: String,
}

/// 질의 하나에 대한 응답을 만든다.
#[must_use]
pub fn answer(identity: &AgentIdentity, probe: &Probe) -> Announcement {
    Announcement {
        identity: identity.clone(),
        nonce: probe.nonce.clone(),
        protocol_version: crate::PROTOCOL_VERSION,
    }
}

/// 질의 없이 스스로 알릴 때(mDNS). 되돌릴 nonce 가 없다.
#[must_use]
pub fn advertise(identity: &AgentIdentity) -> Announcement {
    Announcement {
        identity: identity.clone(),
        nonce: String::new(),
        protocol_version: crate::PROTOCOL_VERSION,
    }
}

/// mDNS 로 광고할 서비스 종류.
pub const SERVICE_TYPE: &str = "_probe-agent._tcp.local.";

/// mDNS TXT 레코드의 키.
///
/// **읽을 수 있는 키를 쓴다.** 같은 내용을 protobuf 로 접어 한 칸에 넣는 편이
/// 드리프트가 원천적으로 없지만, 그러면 `dns-sd -B` 같은 현장 도구로 들여다볼 때
/// 불투명한 바이트만 보인다 — ADR-047 이 mDNS 의 강점으로 꼽은 *"도구가 많다"* 가
/// 바로 그 자리에서 사라진다.
///
/// ⚠ **이 상수들은 Solution 쪽에도 복제된다**(`entities::agent_discovery`).
/// 서버 크레이트끼리 런타임 의존을 만들지 않으려는 선택이고, 대신 그쪽 스위트가
/// dev-dependency 로 이 모듈을 읽어 **값이 같은지 단언한다** — 복제는 남기되
/// 어긋남은 못 남게 (이월 B23 의 관용구에 가드를 붙인 형태).
pub mod txt {
    /// 호스트에 영속하는 식별자.
    pub const AGENT_ID: &str = "id";
    /// 운영자가 알아볼 이름.
    pub const HOST_NAME: &str = "host";
    /// agent 바이너리 버전.
    pub const AGENT_VERSION: &str = "ver";
    /// 플랫폼.
    pub const OS: &str = "os";
    /// 발견 계약의 버전.
    pub const PROTOCOL_VERSION: &str = "proto";
}

/// 광고를 TXT 속성으로.
#[must_use]
pub fn to_txt(a: &Announcement) -> Vec<(&'static str, String)> {
    vec![
        (txt::AGENT_ID, a.identity.agent_id.to_string()),
        (txt::HOST_NAME, a.identity.host_name.clone()),
        (txt::AGENT_VERSION, a.identity.agent_version.clone()),
        (txt::OS, a.identity.os.clone()),
        (txt::PROTOCOL_VERSION, a.protocol_version.to_string()),
    ]
}

#[cfg(test)]
mod tests {
    use super::{Probe, advertise, answer};
    use crate::PROTOCOL_VERSION;
    use crate::identity::AgentIdentity;
    use uuid::Uuid;

    fn identity() -> AgentIdentity {
        AgentIdentity::new(Uuid::nil(), "host-a".to_owned(), 47412)
    }

    #[test]
    fn the_nonce_comes_back_unchanged() {
        let probe = Probe {
            protocol_version: PROTOCOL_VERSION,
            nonce: "round-7".to_owned(),
        };
        assert_eq!(answer(&identity(), &probe).nonce, "round-7");
    }

    #[test]
    fn an_unknown_probe_version_still_gets_an_answer() {
        // 낡은 agent 가 새 Solution 에게 안 보이면, 정작 업데이트가 필요한 쪽이
        // 영영 발견되지 않는다. 판정은 받는 쪽이 한다.
        let probe = Probe {
            protocol_version: PROTOCOL_VERSION + 99,
            nonce: "future".to_owned(),
        };
        let reply = answer(&identity(), &probe);
        assert_eq!(reply.nonce, "future");
        assert_eq!(
            reply.protocol_version, PROTOCOL_VERSION,
            "우리가 말하는 버전을 실어 보내야 받는 쪽이 판정할 수 있다"
        );
    }

    #[test]
    fn advertising_carries_no_nonce() {
        assert!(advertise(&identity()).nonce.is_empty());
    }
}
