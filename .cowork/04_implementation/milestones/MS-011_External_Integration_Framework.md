# MS-011: External Integration Framework

> 로봇과 외부 시스템(관제, 고객 MES/SCADA, 현장 UI, 시설 설비) 사이의 모든 통신을 플러그인 구조로 관리하는 프레임워크.

---

## 개요

| 항목 | 내용 |
|------|------|
| Milestone ID | MS-011 |
| 관련 Intent | INT-001 ~ INT-007 |
| 관련 ADR | ADR-006 (Robot Port Architecture) |
| 의존 | MS-005 (Fleet Server MVP) |
| 상태 | Planned |
| Task 범위 | TBD (TASK-090~) |
| 4 Phase | 통신 Port → 서비스 Port → 알고리즘 SDK → 영상 스트리밍 |

---

## 배경 및 의도

### 해결하려는 문제

현실의 AGV/AMR 프로젝트에서 "로봇 자체"만 개발하면 끝나지 않는다. 고객마다 다른 외부 연동 요구가 존재한다:

1. **관제 프로토콜**: VDA5050일 수도, 자체 개발 프로토콜일 수도 있다
2. **주행 UI**: 관제 통신과 별개 채널 — 현장 엔지니어가 직접 로봇을 조작/튜닝
3. **오퍼레이터 패널**: 물리 버튼/키 패널일 수도, 터치 LCD일 수도, 없을 수도 있다
4. **고객 서비스 프로토콜**: OPC UA로 로봇 데이터를 자사 MES/SCADA에 직접 연동
5. **시설 연동**: 차단문 PLC 직접 제어, 엘리베이터 호출, 충전 스테이션 도킹
6. **간이 MCS/WMS**: 중소 고객은 별도 상위 시스템 없이 관제에서 모든 걸 원한다
7. **영상**: DVR/블랙박스 요구(상시), 관제에서 로봇 카메라 라이브 뷰(온디맨드)
8. **알고리즘 외부 제공**: 고객/파트너가 자체 키네마틱스, 경로 추종 등을 플러그인으로

### 핵심 원칙

**모든 외부 인터페이스도 Port Trait + 별도 크레이트.**
새 프로토콜/연동 = 새 어댑터 크레이트, core 무변경. (ADR-006)

---

## Phase 1: 통신 Port Traits (수신 방향)

### 1.1 FleetInterfacePort 확장

기존 `probe-adapter`의 `RobotAdapter` trait을 양방향 전체로 확장:

```
FleetInterfacePort
  ├── 명령 수신 (order, interrupt, mission)
  ├── 상태 보고 (pose, battery, state)
  ├── 이벤트 보고 (task 완료, 에러)
  └── 프로토콜 독립
```

구현체:
| 어댑터 | 프로토콜 | 대상 |
|--------|---------|------|
| probe-adapter-vda5050 (기존) | MQTT + VDA5050 3.0 | 표준 관제 |
| probe-adapter-custom-* | 자체 프로토콜 | 고객별 |
| probe-adapter-rest | REST/WebSocket | 범용 |

### 1.2 OperatorInterfacePort (주행 UI)

관제 통신과 **별개 채널** — 현장 엔지니어용:

```
OperatorInterfacePort
  ├── 수동 모드 전환 (Auto/Manual/Maintenance)
  ├── 수동 속도 명령
  ├── 파라미터 튜닝
  ├── 디바이스 상태 확인
  └── 진단/로그 접근
```

### 1.3 OperatorPanelPort (물리 패널)

| 타입 | 구현 | UI 필요 |
|------|------|---------|
| 물리 패널 (키/버튼) | IoMapPort 경유, relay 읽기 | No |
| 터치 LCD | 로컬 웹서버 (경량 Axum) | **Yes** |
| 패널 없음 | 더미 구현 (항상 Auto) | No |

### 1.4 우선순위 규칙

| 상황 | 우선 | 이유 |
|------|------|------|
| E-Stop (어디서든) | 최우선 | 안전 |
| Operator → Manual 전환 | Fleet보다 우선 | 현장 판단 |
| Fleet 미션 중 UI 모니터링 | 공존 | 읽기는 항상 가능 |
| Maintenance 모드 | Fleet 명령 거부 | 정비 중 미션 불가 |

---

## Phase 2: 서비스 Port (제공 방향) + 시설 연동

### 2.1 ServicePort

고객 시스템에 데이터/API를 **로봇이 노출**하는 방향:

```
ServicePort
  ├── start/stop
  ├── expose 항목 설정 가능
  └── 프로토콜 독립
```

| 어댑터 | 프로토콜 | 용도 |
|--------|---------|------|
| probe-service-opcua | OPC UA | 제조업 MES/SCADA 연동 |
| probe-service-rest | REST API | 범용 데이터 노출 |
| probe-service-mqtt-pub | MQTT 퍼블리셔 | IoT 연동 |
| probe-service-custom-* | 고객 전용 | 고객사별 요구 |

### 2.2 FacilityPort (시설 연동)

Fleet Orchestrator가 경로에 시설이 있으면 Task DAG에 자동 삽입:

```
FacilityPort
  ├── facility_type() → Door, Elevator, Charger, Gate
  ├── state() → Ready, Busy, Error
  ├── request(action) → Open, Close, Call, Dock
  └── is_ready() → bool
```

| 구현체 | 대상 | 통신 |
|--------|------|------|
| probe-facility-door-plc | 차단문 | Modbus/OPC UA |
| probe-facility-elevator | 엘리베이터 | 제조사별 API |
| probe-facility-charger | 충전 스테이션 | 제조사별 |
| probe-facility-autogate | 자동문 | relay/HTTP |

미션 실행 예:
```
A → 차단문 앞 → FacilityRequest(Open) → 대기 → 통과 → FacilityRequest(Close) → B
```

### 2.3 Fleet Plugin: 간이 MCS / WMS

중소 고객용 올인원 옵션:

| Plugin | 기능 | 활성화 조건 |
|--------|------|------------|
| probe-plugin-mcs | 반송 명령 큐, 우선순위, 설비 호출 | 고객에 MCS 없을 때 |
| probe-plugin-wms | 재고 위치, 입출고 오더, 재고 조회 | 고객에 WMS 없을 때 |

```toml
# 대기업: plugin 비활성, API 연동
[fleet.plugins]
mcs = "none"
wms = "none"
[fleet.integrations]
mcs_endpoint = "http://customer-mcs:8080"

# 중소: plugin 활성, 올인원
[fleet.plugins]
mcs = "builtin-simple"
wms = "builtin-simple"
```

---

## Phase 3: 알고리즘 외부 제공 SDK

고객/파트너가 자체 알고리즘을 프레임워크에 플러그인으로 제공:

| Tier | 전달 방식 | RT 가능 | 언어 | 적합 대상 |
|------|----------|---------|------|----------|
| **1** | Rust 크레이트 | O | Rust | 깊은 통합, 파트너사 |
| **2** | Dynamic library (.dll/.so) | O | C ABI (C/C++/Rust) | 제조사 독자 알고리즘 |
| **3** | WASM plugin | △ | 다양 | 안전한 서드파티 |
| **4** | gRPC / IPC | X (지연) | 무관 (Python 등) | 연구/실험, 비RT |

```toml
[algorithms.localization]
source = "builtin"           # Tier 0: 프레임워크 기본 제공

[algorithms.navigation]
source = "dynamic_lib"       # Tier 2: 고객 제공 .so
path = "/opt/plugins/libcustom_nav.so"

[algorithms.path_planner]
source = "grpc"              # Tier 4: 연구팀 Python
endpoint = "localhost:50051"
```

### SDK 구성

- Port Trait 정의 + stub 구현을 포함한 SDK 크레이트
- 문서 + 예제 프로젝트
- 테스트 하네스 (시뮬레이션 환경에서 알고리즘 검증)

---

## Phase 4: 영상 스트리밍

### 4.1 DVR / 블랙박스

로봇 시스템과 **분리**:
- 로봇은 RTSP 엔드포인트만 제공 (항상 켜짐)
- 녹화는 외부 DVR 시스템 (Frigate, ZoneMinder 등)
- 로봇 제어에 영향 없음

### 4.2 관제 라이브 뷰

**온디맨드 WebRTC 스트리밍**:

```
VideoStreamPort
  ├── available_streams() → [StreamInfo]
  ├── start_stream(id) → StreamEndpoint (WebRTC offer)
  ├── stop_stream(id)
  └── active_streams() → usize
```

- 대역폭 보호: 동시 시청 수 제한 (기본 1대)
- 관제 UI: 로봇 우클릭 → 컨텍스트 메뉴 → 영상 보기/끄기
- 해상도 자동 조절 (네트워크 적응)

---

## 클라이언트 뷰 확장 (MS-007 연계)

기존 4개 뷰에 추가:
- **키오스크 뷰**: 구역별 대형 스크린 — 작업 현황, 큰 글씨, 전체 화면, 자동 새로고침
- **관제 라이브 뷰**: 영상 오버레이 컴포넌트 (WebRTC player)

WebGL 공통 렌더링 엔진은 기존 모든 뷰와 공유.

---

## 관련 문서

- ADR-006: Robot Port Architecture
- ADR-004: Hexagonal Architecture
- ADR-001: RobotAdapter Trait API (FleetInterfacePort 선행)
- MS-005: Fleet Server MVP (선행 — Orchestrator, Plugin 구조)
- MS-007: Solution Client (연계 — 키오스크 뷰, 라이브 뷰)
- MS-010: Device & Attachment Framework (연계 — 디바이스 Port)
