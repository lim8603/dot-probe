//! 두 번째 발견 갈래 — mDNS 광고 (ADR-047 §Decision 1).
//!
//! UDP 브로드캐스트와 **사각이 서로 다르다**: 브로드캐스트는 서브넷을 못 넘고,
//! 멀티캐스트를 막는 현장이 흔하다. 둘을 같이 도는 이유가 그것이고, 그래도 안 닿는
//! 곳을 위해 **수동 등록이 영구 경로로 남는다.**
//!
//! 여기서는 **알리기만** 한다 — 질의가 없으므로 되돌릴 nonce 도 없고, 브라우즈는
//! 발견하는 쪽(Solution)이 한다.

use std::collections::HashMap;

use mdns_sd::{ServiceDaemon, ServiceInfo};

use crate::discovery::{SERVICE_TYPE, advertise, to_txt};
use crate::identity::AgentIdentity;

/// 광고를 유지하는 손잡이. 떨어뜨리면 광고가 내려간다.
///
/// 값을 들고 있어야 하는 이유가 계약이다 — `ServiceDaemon` 을 임시값으로 쓰면
/// 등록 직후 종료되어 **아무도 못 보는 광고**가 된다.
pub struct Advertisement {
    daemon: ServiceDaemon,
    full_name: String,
}

impl Advertisement {
    /// 광고를 내리고 데몬을 닫는다. `Drop` 으로도 내려가지만, 내려간 것을
    /// 확인해야 하는 자리에서는 이쪽을 부른다.
    pub fn shutdown(self) {
        let _ = self.daemon.unregister(&self.full_name);
        let _ = self.daemon.shutdown();
    }
}

/// `_probe-agent._tcp` 로 이 호스트를 알린다.
///
/// 인스턴스 이름은 **`agent_id`** 다. 호스트 이름을 쓰면 같은 이름의 기계가 둘
/// 있는 현장에서 광고가 서로를 덮어쓴다 — 그리고 `agent_id` 야말로 재시작을 넘어
/// 같은 값이라 후보를 합치는 열쇠다.
///
/// # Errors
///
/// 데몬을 못 띄우거나 등록이 거절될 때. **멀티캐스트가 막힌 현장에서 이것이
/// 실패하는 것은 정상**이고, 호출자는 UDP 갈래를 계속 돌려야 한다.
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
        // mDNS 호스트 이름은 `.local.` 로 끝나야 한다. 주소는 아래에서 자동으로
        // 채운다 — 어느 NIC 로 보일지는 우리가 고를 일이 아니다.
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
        // 두 갈래가 같은 것을 날라야 원장이 보는 모양이 하나가 된다
        // (ADR-047 §1 — "둘은 같은 등록 표면으로 들어온다").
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
        // 포트는 TXT 가 아니라 SRV 레코드가 나른다 — 중복해서 실으면 둘이 갈린다.
        assert!(!props.contains_key("port"));
    }
}
