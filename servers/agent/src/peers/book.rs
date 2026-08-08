//! 아래 축 손잡이 묶음 — **설치가 이 목록을 바꾼다** (TASK-064 ③-b).
//!
//! ②까지는 기동 시점의 `managed.json` 이 전부였고 목록은 불변이었다. 설치가 서면
//! 그렇지 않다: 방금 깐 소프트웨어가 아래 축을 열면 **그 손잡이를 그 자리에서
//! 잡아야 한다.** 안 잡으면 다음 정지 명령이 *"물어볼 상대가 없다"* 로 읽혀
//! **거부권 없이 멈춘다** — BR-AGT-01 이 조용히 무력해지는 자리다.
//!
//! # 없음의 두 종류가 여기서도 나온다
//!
//! `peer_port = 0` 인 항목은 **목록에 넣지 않는다.** 그것은 못 잡은 손잡이가
//! 아니라 *"아래 축을 구현하지 않겠다"* 는 선언이고, 판정은 그 차이를 본다(KB #48).
//! 그래서 갱신은 **넣기와 빼기 둘 다** 한다: 새 판이 계약을 접었으면 옛 손잡이를
//! 남겨 두면 안 된다(있지도 않은 상대에게 물으며 5초씩 기다린다).

use std::collections::BTreeMap;
use std::sync::{PoisonError, RwLock};

use crate::peers::client::PeerClient;
use crate::supervise::{ManagedEntry, Registry};

/// 관리 대상별 아래 축 손잡이.
///
/// **잠금이 오염돼도 세우지 않는다**([`PoisonError::into_inner`]). 오염은 이 맵을
/// 들고 있던 스레드가 패닉했다는 뜻인데, 담긴 것은 평범한 손잡이 맵이라 값이 깨질
/// 일이 없다. 여기서 agent 를 죽이면 **그 호스트는 고칠 수단까지 잃는다** — 이
/// 크레이트가 기동 실패를 피하는 것과 같은 이유다.
#[derive(Default)]
pub struct PeerBook {
    peers: RwLock<BTreeMap<String, PeerClient>>,
}

impl PeerBook {
    /// 원장 한 벌로 손잡이를 잡는다.
    ///
    /// 주소가 엉망인 항목은 **기동을 막지 않고 경고만 남긴다** — 관리 대상 하나의
    /// 오타가 agent 전체를 세우면 그 호스트는 고칠 수단까지 잃는다.
    #[must_use]
    pub fn from_registry(registry: &Registry) -> Self {
        let book = Self::default();
        for entry in registry.entries() {
            book.refresh(entry);
        }
        book
    }

    /// 한 관리 대상의 손잡이를 다시 잡는다(또는 놓는다).
    pub fn refresh(&self, entry: &ManagedEntry) {
        let mut peers = self.peers.write().unwrap_or_else(PoisonError::into_inner);
        let Some(endpoint) = entry.peer_endpoint() else {
            // 계약을 구현하지 않겠다는 선언. 옛 손잡이가 있었다면 놓는다.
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

    /// 한 관리 대상의 손잡이.
    #[must_use]
    pub fn get(&self, package_name: &str) -> Option<PeerClient> {
        self.peers
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(package_name)
            .cloned()
    }

    /// 지금 목록의 사본. 헬스 틱이 호스트 지표를 밀어 넣을 때 쓴다.
    #[must_use]
    pub fn snapshot(&self) -> BTreeMap<String, PeerClient> {
        self.peers
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// 손잡이 수.
    #[must_use]
    pub fn len(&self) -> usize {
        self.peers
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    /// 비었는가.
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

    /// **새 판이 계약을 접으면 옛 손잡이를 놓는다.** 남겨 두면 있지도 않은 상대에게
    /// 물으며 매번 상한까지 기다린다.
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
