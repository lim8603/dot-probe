//! `probe-agent` — 각 호스트에 하나씩 도는 대리인 (TASK-064, MS-008).
//!
//! **심부름꾼이 아니라 대리인이다** (Master #142 — *"agent 단어 그 자체로써의
//! 행위"*). 위로는 Solution 에게 위임받고, 아래로는 그 위임을 근거로 관리 대상
//! 소프트웨어에게 명령하고 질의한다. 계약 세 줄이 이미 그 성질을 적고 있다 —
//! 안전 미충족 시 **절대 진행하지 않고**(BR-AGT-01, 거부권), 헬스체크가 실패하면
//! **스스로 롤백하며**(BR-AGT-02), 설치 직전 **서명을 스스로 재검증한다**
//! (ADR-047 — 보낸 쪽을 믿어서가 아니라 서명이 맞아서 설치한다).
//!
//! 그래서 상위와 연결이 끊겨도 **위임 범위는 끝낸다**: 설치 도중 Solution 이
//! 사라져도 롤백까지 마치고 나중에 보고한다.
//!
//! # 발견은 입구일 뿐이다
//!
//! 이 크레이트의 본체는 INT-006 이 적은 **코디네이션 계층**이고, 발견은 그 입구다.
//! 발견이 전부라면 `systemd` 로 충분했을 것이다.
//!
//! # 층
//!
//! 이 모듈(그리고 [`identity`] · [`discovery`] 의 판단 부분)은 **`serve` feature
//! 없이 선다** — 소켓도 protoc 도 필요 없다. tonic · UDP · 프로세스 기동은 전부
//! feature 뒤에 있고, 그래서 *"어떤 질의에 답할 것인가"* 를 네트워크 없이 시험할
//! 수 있다(`servers/order-sim` 과 같은 형상).
//!
//! # 슬라이스
//!
//! 서 있는 것은 **①(발견 → 후보 → 승인 → 원장)** · **②(아래 축 3 RPC · 기동·정지 ·
//! 헬스)** · **③-a(전송 국면 — 받아 두고 검증까지)** 다. 설치 국면은 ③-b, 오더 축
//! 결선은 ④ — 상세는 `.cowork/04_implementation/tasks/TASK-064.md`.

#![deny(missing_docs)]

pub mod discovery;
pub mod health;
pub mod hostinfo;
pub mod identity;
#[cfg(feature = "serve")]
pub mod install;
pub mod manifest;
pub mod peers;
#[cfg(feature = "serve")]
pub mod reporting;
pub mod store;
pub mod supervise;
pub mod trust;

#[cfg(feature = "serve")]
pub mod control;
#[cfg(feature = "serve")]
pub mod mdns;
#[cfg(feature = "serve")]
pub mod net;
#[cfg(feature = "serve")]
pub mod stage;

/// 발견 페이로드의 계약 버전.
///
/// 응답을 받은 쪽은 이것으로 **모르는 판을 조용히 버리지 않고** 사유와 함께
/// 남긴다 — 안 보이는 호스트와 못 읽은 호스트는 운영자에게 전혀 다른 사건이다.
pub const PROTOCOL_VERSION: u32 = 1;

/// UDP 발견 질의를 듣는 기본 포트.
///
/// IANA 미할당 대역(49152 이상은 임시 포트라 피한다). 환경변수로 덮을 수 있어야
/// 하는 이유는 현장 방화벽이 대역을 좁게 여는 경우가 있기 때문이다.
pub const DEFAULT_DISCOVERY_PORT: u16 = 27411;

/// `AgentControlService` 가 듣는 기본 포트.
pub const DEFAULT_CONTROL_PORT: u16 = 27412;

/// UDP 페이로드 상한. 발견 응답이 이보다 커지면 **단편화되어 조용히 사라지는
/// 현장이 생긴다** — 커지려 할 때 그 자리에서 걸리게 상한을 둔다.
pub const MAX_DATAGRAM_BYTES: usize = 1200;
