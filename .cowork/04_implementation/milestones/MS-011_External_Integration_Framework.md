# MS-011: External Integration Framework

> 로봇과 외부 시스템(관제, 고객 MES/SCADA, 현장 UI, 시설 설비) 사이의 모든 통신을 플러그인 구조로 관리하는 프레임워크.

---

## 개요

| 항목 | 내용 |
|------|------|
| Milestone ID | MS-011 |
| 관련 Intent | INT-001 ~ INT-007 |
| 관련 ADR | ADR-016 (Probe Variant Hexagonal — 현 구조 권위), ADR-017 (Simulation Architecture), ADR-001 (FleetInterfacePort), ADR-006 (Robot Port Architecture — ADR-016 으로 hard reset), ADR-013 (Superseded by ADR-016) |
| 의존 | MS-005 (Fleet Server MVP) |
| 상태 | Planned · **TASK-152 Done(#291)** — ⑤ = 이월 B1 · 생성자 감사 = B2 |
| Task 범위 | TASK-090 ~ TASK-098 + TASK-111, TASK-112 |
| 4 Phase | 통신 Port → 서비스 Port → 알고리즘 SDK → 영상 스트리밍 |

---

## 배경 및 의도

### 해결하려는 문제

현실의 AGV/AMR 프로젝트에서 "로봇 자체"만 개발하면 끝나지 않는다. 고객마다 다른 외부 연동 요구가 존재한다:

1. **관제 프로토콜**: VDA5050일 수도, 자체 개발 프로토콜일 수도 있다
2. **주행 UI**: 관제 통신과 별개 채널 — 현장 엔지니어가 직접 로봇을 조작/튜닝
3. **HMI 패널**: 물리 버튼/키 패널일 수도, 터치 LCD일 수도, 없을 수도 있다
4. **고객 서비스 프로토콜**: OPC UA로 로봇 데이터를 자사 MES/SCADA에 직접 연동
5. **시설 연동**: 차단문 PLC 직접 제어, 엘리베이터 호출, 충전 스테이션 도킹
6. **간이 MCS/WMS**: 중소 고객은 별도 상위 시스템 없이 관제에서 모든 걸 원한다
7. **영상**: DVR/블랙박스 요구(상시), 관제에서 로봇 카메라 라이브 뷰(온디맨드)
8. **알고리즘 외부 제공**: 고객/파트너가 자체 키네마틱스, 경로 추종 등을 플러그인으로

### 현장에서의 경험

- 관제 통신과 주행 UI 통신이 섞여서 우선순위 충돌 발생
- 고객마다 다른 프로토콜 요구에 하드코딩으로 대응 → 유지보수 불가
- 시설 연동(차단문, 엘리베이터)을 로봇 SW에 직접 구현 → 프로젝트마다 중복 개발
- 카메라 영상 요구에 별도 CCTV 4채널을 물리 설치로 해결 (시스템 미통합)

### 핵심 원칙

**모든 외부 인터페이스도 Port Trait 로 정의한다 (`ports/` 의 모듈, 기본 1 Port = 1 module — R4 YAGNI).**
새 프로토콜/연동 = `plugins/adapters/` 아래 새 어댑터 구현, `ports/` 무변경. 별도 크레이트는 실익이 있을 때만 승격. (ADR-016 R2/R3/R4)

---

## Phase 1: 통신 Port Traits (TASK-090~092(090 §A 포함))

> 📌 **구현 전 ADR-016 (헥사곤·플러그인 구조) 및 ADR-006 §1.4, §1.5, §1.7 참조 필수** — 통신 Port 전체 목록, 우선순위 규칙, 상위 시스템 연동.

| Task | 제목 | 상태 | 핵심 산출물 |
|------|------|------|------------|
| TASK-090 | FleetInterfacePort 확장 (양방향 전체) | Planned | `ports/probe-fleet-interface`, 프로토콜 독립 trait |
| TASK-090 §A | HostInterfacePort (Fleet↔상위 시스템 주문 수신/상태 보고) | Planned | MES/MCS/WMS 공통 계약, `ports/probe-host-interface` (기본 모듈; order-sim 헥사곤 연동) |
| TASK-091 | HmiRemotePort (주행 UI 통신, 현장 엔지니어용) | Planned | WebSocket/REST, 모드 전환, 파라미터 튜닝 |
| TASK-092 | HmiPanelPort (물리 패널 / 터치 LCD / 더미) + 우선순위 규칙 | Planned | IoMap relay 또는 로컬 웹서버 |

### 1.1 FleetInterfacePort 확장

기존 `probe-fleet-interface`의 `FleetInterfacePort` (구 `RobotAdapter`) trait을 양방향 전체로 확장:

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
| probe-fleet-interface-vda5050 (기존) | MQTT + VDA5050 3.0 | 표준 관제 |
| probe-fleet-interface-custom-* | 자체 프로토콜 | 고객별 |
| probe-fleet-interface-rest | REST/WebSocket | 범용 |
(위 구현체는 모두 `plugins/adapters/` 에 위치)

### 1.2 HmiRemotePort (주행 UI)

관제 통신과 **별개 채널** — 현장 엔지니어용:

```
HmiRemotePort
  ├── 수동 모드 전환 (Auto/Manual/Maintenance)
  ├── 수동 속도 명령
  ├── 파라미터 튜닝
  ├── 디바이스 상태 확인
  └── 진단/로그 접근
```

### 1.3 HmiPanelPort (물리 패널)

| 타입 | 구현 | UI 필요 |
|------|------|---------|
| 물리 패널 (키/버튼) | IoMapPort 경유, relay 읽기 | No |
| 터치 LCD | 로컬 웹서버 (경량 Axum) | **Yes** |
| 패널 없음 | 더미 구현 (항상 Auto) | No |

### 1.4 HostInterfacePort (상위 시스템 연동)

상위 시스템(MES/MCS/WMS)과의 통신 계약. 단일 Port trait으로 통일:

```
HostInterfacePort
  ├── 주문 수신 (반송 요청, 작업 지시)
  ├── 상태 보고 (주문 진행률, 완료/실패)
  ├── 마스터 데이터 동기화 (맵, 포인트, 존)
  └── 프로토콜 독립
```

- 상위 시스템 종류(MES/MCS/WMS)에 관계없이 동일한 주문 계약 사용
- 자체 상위 시스템이 없는 고객 → `plugins/adapters/builtins/`의 간이 서버 사용
- 대기업 고객 → 자사 시스템에 맞는 `HostInterfacePort` 구현체로 연동

### 1.5 우선순위 규칙

| 상황 | 우선 | 이유 |
|------|------|------|
| E-Stop (어디서든) | 최우선 | 안전 |
| HMI → Manual 전환 | Fleet보다 우선 | 현장 판단 |
| Fleet 임무 중 UI 모니터링 | 공존 | 읽기는 항상 가능 |
| Maintenance 모드 | Fleet 명령 거부 | 정비 중 임무 불가 |

---

## Phase 2: 서비스 Port (제공) + 시설 연동 (TASK-093~095)

> 📌 **구현 전 ADR-016 (헥사곤·플러그인 구조) 및 ADR-006 §1.5, §1.6 참조 필수** — ServicePort, FacilityPort, MCS/WMS 규칙.

| Task | 제목 | 상태 | 핵심 산출물 |
|------|------|------|------------|
| TASK-093 | ServicePort 정의 + probe-service-opcua 참조 구현 | Planned | OPC UA 노출, 프로토콜 독립 trait |
| TASK-094 | FacilityPort 정의 + probe-facility-door-plc 참조 구현 | Planned | Fleet Task DAG 삽입, MS-005 연계 |
| TASK-095 | 간이 상위 시스템: probe-mcs-builtin-simple + probe-wms-builtin-simple | Planned | builtins/, HostInterfacePort 사용, 중소 고객 올인원 |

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

임무 실행 예:
```
A → 차단문 앞 → FacilityRequest(Open) → 대기 → 통과 → FacilityRequest(Close) → B
```

### 2.3 간이 상위 시스템 서버 (`plugins/adapters/builtins/`)
(NOTE: ADR-016 R3 매핑상 builtins 는 잠정적으로 adapters/ 에 두며, 향후 servers/order-sim 과의 관계에 따라 재분류 여지 있음)

중소 고객용 올인원 옵션 — `HostInterfacePort`를 통해 Fleet과 통신:

| 서버 | 기능 | 활성화 조건 |
|------|------|------------|
| probe-mcs-builtin-simple | 반송 명령 큐, 우선순위, 설비 호출 | 고객에 MCS 없을 때 |
| probe-wms-builtin-simple | 재고 위치, 입출고 주문, 재고 조회 | 고객에 WMS 없을 때 |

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

## Phase 3: 알고리즘 외부 제공 SDK (TASK-096)

> 📌 **구현 전 ADR-016 (헥사곤·플러그인 구조) 및 ADR-006 §1.1 (알고리즘 Port), 핵심 원칙 5 (알고리즘 외부 제공 4단계) 참조 필수.**

| Task | 제목 | 상태 | 핵심 산출물 |
|------|------|------|------------|
| TASK-096 | 알고리즘 외부 제공 SDK (4 Tier: Rust 크레이트 / DynLib / WASM / gRPC) | Planned | SDK 크레이트, 문서, 테스트 하네스 |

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

## Phase 4: 하드웨어 통신 + 영상 (TASK-111, 097, 112)

> 📌 **구현 전 ADR-016 (헥사곤·플러그인 구조) 및 ADR-006 §1.5 (VideoStreamPort) 참조 필수** — DVR 분리 원칙, WebRTC 온디맨드.

| Task | 제목 | 상태 | 핵심 산출물 |
|------|------|------|------------|
| TASK-111 | MotorControlUnitPort (MCU CANOpen 다채널) | Planned | 9벤더 (구 TASK-096 §A) |
| TASK-097 | VideoStreamPort (RTSP 엔드포인트 + WebRTC 온디맨드 스트리밍) | Planned | 동시 시청 제한, 해상도 자동 조절, MS-007 TASK-106 연계 |
| TASK-112 | CctvPort PTZ 제어 (Pan/Tilt/Zoom, Modbus TCP 서보) | Planned | ServoStar 참조 (구 TASK-097 §A) |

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

## 통합 테스트 (TASK-098)

| Task | 제목 | 상태 | 핵심 산출물 |
|------|------|------|------------|
| TASK-098 | MS-011 통합 테스트 (통신/서비스/시설/영상 전체 플로우) | Planned | E2E 검증 |

---

## 클라이언트 뷰 확장 (MS-007 연계)

기존 뷰에 추가 (MS-007에서 TASK 배치):
- **키오스크 뷰** → MS-007 TASK-060 §A
- **관제 라이브 뷰** → MS-007 TASK-060 §B (TASK-097 VideoStreamPort 연계)

WebGL 공통 렌더링 엔진은 기존 모든 뷰와 공유.

---

## 관련 문서

- ADR-016: Probe Variant Hexagonal Architecture (현 구조 권위 — R3 plugins/adapters/, ADR-013 supersede)
- ADR-017: Simulation Architecture (order-sim 헥사곤, sim-agnostic Fleet)
- ADR-006: Robot Port Architecture (ADR-016 으로 hard reset)
- ADR-001: RobotAdapter Trait API (구 명칭 — 현 FleetInterfacePort 의 선행, ADR-016 에서 개명)
- MS-005: Fleet Server MVP (선행 — Orchestrator, Plugin 구조)
- MS-007: Solution Client (연계 — 키오스크 뷰, 라이브 뷰)
- MS-010: Device & Attachment Framework (연계 — 디바이스 Port)
