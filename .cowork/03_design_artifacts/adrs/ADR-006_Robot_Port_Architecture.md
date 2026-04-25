# ADR-006: Robot Port Architecture — 전체 시스템 플러그인 설계

| 항목 | 내용 |
|------|------|
| 상태 | Accepted |
| 날짜 | 2026-04-06 |
| 관련 Intent | INT-001 ~ INT-007 |
| 관련 Milestone | MS-004, MS-005, MS-006, MS-007, MS-008, MS-009 |
| 선행 ADR | ADR-004 (Hexagonal Architecture) |
| 결정자 | lim8603 (Master) |

---

## 컨텍스트

TASK-028 프로세스 아키텍처 구현 후, 실제 AGV/AMR 운영 경험을 바탕으로 프레임워크 전체의 확장성을 논의했다. 현실에서 로봇 시스템은 다음과 같은 복잡성을 가진다:

- 디바이스/센서: 통신 방식이 제각각 (ModbusTCP, EtherCAT, Serial, REST/TCP, PoE)
- Attachment: 컨베이어, 포크(유압/전동), 협동로봇 등 직접 제어 시 서브 런타임 필요
- 관제 프로토콜: VDA5050, 자체 프로토콜 등 고객마다 다름
- 고객 요구: OPC UA 노출, 간이 MCS/WMS, 시설 연동(차단문, 엘리베이터)
- 알고리즘: 고객/파트너가 자체 알고리즘을 플러그인으로 제공하고 싶은 경우
- 영상: DVR/블랙박스 요구(상시 녹화), 관제에서 로봇 카메라 라이브 뷰 요구(온디맨드)

core에 구현체를 넣으면 새 디바이스/프로토콜마다 core가 비대해지고, 무관한 앱까지 종속된다.

---

## 결정

### 원칙: core에는 Port Trait(인터페이스)만, 구현체는 별도 크레이트

ADR-004 Hexagonal Architecture를 전 계층에 일관 적용한다.

---

> **Amendment 2026-04-10 (ADR-013)**: §1.1~§1.6 에 명시된 trait 위치 — 예를 들어 §1.1 의 `core/probe-robot/src/port.rs`, §1.2 의 `core/probe-robot/src/device.rs (예정)`, §1.3 의 `core/probe-robot/src/attachment.rs (예정)` — 는 ADR-013 (Port Slot Layout & Directory Convention) 에 의해 갱신됨. ADR-013 에서는 "1 Port trait = 1 슬롯 = 1 core 크레이트" 룰을 채택하여 모든 trait 이 별도 `core/probe-{slot}/` 크레이트에 위치한다. 현재 분리된 trait 들: `core/probe-localization/`, `core/probe-navigation/`, `core/probe-perception/`. 나머지 trait 들은 해당 MS/TASK 진입 시점에 점진 분리된다. **Port trait 패턴 자체, 6 카테고리 Port 분류, 설정 기반 조립, RT/tokio 분리 등 §1~§7 의 핵심 결정은 모두 유효**. 단지 trait 들의 *위치* 가 ADR-013 으로 갱신된 것.
>
> **Amendment 2026-04-16 (ADR-013 Phase 3)**: §4 의 디렉토리 구조에서 구현체 카테고리 폴더들이 루트에서 `plugins/` 하위로 이동됨. 예: `algorithms/localizations/` → `plugins/localizations/`, `devices/` → `plugins/devices/`. core 크레이트 명명도 `core/probe-port-{slot}/` → `core/probe-{slot}/` 로 갱신됨. 상세는 ADR-013 Amendment 2026-04-16 참조.
>
> §3 의 `ControlProfile` 위치/구조는 ADR-014 (Bundle Architecture) 에서 추가로 명시될 예정 (Phase 2).
>

## 1. Port Trait 전체 목록

### 1.1 알고리즘 Port (`core/probe-robot/src/port.rs`)

| Trait | 역할 | 실행 위치 | 구현 예시 |
|-------|------|----------|----------|
| `LocalizationPort` | 위치 추정 | tokio task (50~100ms) | 반사판, SBRH, 2D/3D LIO |
| `NavigationPort` | 경로 계획 | 전용 OS 스레드 (50ms default, 설정 가능) | A*, MPPI, SMAC Lattice |
| `PerceptionPort` | 장애물 인식 | tokio task (센서 FPS) | Costmap2D, 스캔 매칭 |

- 고객/파트너가 자체 알고리즘을 Rust 크레이트, Dynamic library, WASM, 또는 gRPC로 제공 가능
- Tier 1 (RT 필요): Rust 크레이트 / Dynamic library
- Tier 2 (non-RT): gRPC / WASM → 검증 후 Tier 1 승격

### 1.2 디바이스 Port (`core/probe-robot/src/device.rs` — 예정)

| Trait | 역할 | 갱신 방식 | 구현 예시 |
|-------|------|----------|----------|
| `ScannerPort` | 2D/3D 레이저 스캔 | 자체 갱신 (Connectable) | R2000 (REST/TCP), SICK TiM |
| `VisionPort` | 깊이/RGB 카메라 | 자체 갱신 (Connectable) | RealSense (RJ45/PoE) |
| `ImuPort` | 관성 측정 | 자체 갱신 (Connectable) | 제조사별 |
| `BmsPort` | 배터리 관리 | 자체 갱신 (Connectable) | CAN/Serial/Ethernet |
| `IoMapPort` | SoftPLC relay I/O | SensorUpdateTask (공유) | Modbus, EtherCAT, Hilscher |
| `JoystickPort` | 수동 조작 입력 | 전용 RT 스레드 | USB HID, 시리얼 |

디바이스 2대 분류:
- **Relay 디바이스**: SoftPLC/EtherCAT IoMap 경유, `SensorUpdateTask`가 일괄 갱신 (범퍼, 문열림, 램프, 사운드 등)
- **Connectable 디바이스**: 자체 통신 프로토콜, 각 디바이스 객체가 자기 데이터를 자기가 갱신

공통 trait:
```rust
trait DeviceInfo {
    fn device_id(&self) -> &str;
    fn device_type(&self) -> &str;
    fn status(&self) -> DeviceStatus;
    fn is_healthy(&self) -> bool;
}
```

### 1.3 Attachment Port (`core/probe-robot/src/attachment.rs` — 예정)

| Trait | 역할 | 제어 모드 | 구현 예시 |
|-------|------|----------|----------|
| `AttachmentPort` | 공통 인터페이스 | - | 모든 Attachment |
| `ConveyorPort` | 컨베이어 적재/하역 | Direct / Command | relay I/O, 자체 PLC |
| `LiftPort` | 리프트/포크 승강 | Direct / Command | 유압+비례밸브, 전동+엔코더 |
| `ManipulatorPort` | 협동로봇 제어 | Command / 협조 | UR SDK, Doosan SDK |

제어 모드:
- **Direct Control**: 주행SW가 액추에이터 직접 제어 → **서브 ControlRuntime** 필요 (자체 상태머신, 모션제어, 안전로직)
- **Command Control**: Attachment 자체 컨트롤러에 명령 전달

Mobile Manipulator (코봇 N대 협조): Attachment가 아닌 KinematicsModel에 편입.

### 1.4 통신 Port — 수신 방향

| Trait | 역할 | 구현 예시 |
|-------|------|----------|
| `FleetInterfacePort` | 관제 명령 수신/상태 보고 | VDA5050/MQTT, 자체 프로토콜, REST |
| `HmiRemotePort` | 주행 UI 통신 (현장 엔지니어) | WebSocket, REST |
| `HmiPanelPort` | 물리 패널 / 터치 LCD | IoMap relay, 로컬 웹서버 |

- 관제 통신과 주행 UI 통신은 **별개 채널**, 동시 존재 가능
- 우선순위: E-Stop > HMI Manual > Fleet 미션

### 1.5 통신 Port — 제공 방향

| Trait | 역할 | 구현 예시 |
|-------|------|----------|
| `ServicePort` | 외부 시스템에 데이터/API 노출 | OPC UA, 고객 전용 프로토콜 |
| `VideoStreamPort` | 온디맨드 카메라 영상 스트리밍 | WebRTC, RTSP |

- 고객사가 직접 로봇 사용시간 관리, MES/SCADA 연동 등을 위해 ServicePort 요청.
- DVR/블랙박스: 로봇은 RTSP 엔드포인트만 제공, 녹화는 외부 DVR 시스템(Frigate, ZoneMinder 등)이 담당. 로봇 제어와 완전 분리.
- 관제 라이브 뷰: 온디맨드 WebRTC 스트리밍. 대역폭 보호를 위해 동시 시청 수 제한(기본 1대). 관제 UI에서 로봇 클릭 → 컨텍스트 메뉴 → 영상 보기/끄기.

### 1.6 시설 연동 Port (Fleet 영역)

| Trait | 역할 | 구현 예시 |
|-------|------|----------|
| `FacilityPort` | 시설/설비 제어 | 차단문 PLC, 엘리베이터, 자동문, 충전기 |

Fleet Orchestrator가 경로에 시설이 있으면 Task DAG에 자동 삽입.

### 1.7 상위 시스템 연동 Port (Fleet 영역)

| Trait | 역할 | 구현 예시 |
|-------|------|----------|
| `HostInterfacePort` | 상위 시스템(MES/MCS/WMS)과의 오더 수신/상태 보고 | REST/gRPC adapter, 고객별 프로토콜 |

- 상위 시스템이 MES든 MCS든 WMS든, Fleet에 내리는 **오더 계약은 동일** — 단일 Port trait으로 통일
- 자체 상위 시스템이 없는 고객은 `builtins/`의 간이 서버(probe-mcs-builtin-simple 등)를 사용
- 대기업 고객은 자사 MES/MCS/WMS에 맞는 `HostInterfacePort` 구현체로 연동

---

## 2. 스레드/태스크 아키텍처

### 구분 기준: RT 필수 여부

| 계층 | 실행 방식 | 대상 |
|------|----------|------|
| **전용 OS 스레드** (고정 3개) | `std::thread` + 고정 주기 | SafetyThread(10ms), ControlThread(20ms), JoystickThread(10ms) |
| **tokio 태스크 풀** (확장 가능) | tokio runtime | 알고리즘, 디바이스 통신, SensorUpdate, Recording, AsyncBridge, Supervisor |

```
RobotProcess
  ├── RT Threads (전용, 3개 고정)
  │     ├── SafetyThread       (10ms, RT-high)
  │     ├── ControlThread      (20ms, RT-mid)
  │     └── JoystickThread     (10ms, RT-high)
  │
  └── tokio Runtime (태스크 풀)
        ├── AlgorithmTask<LocalizationPort>
        ├── AlgorithmTask<NavigationPort>
        ├── AlgorithmTask<PerceptionPort>
        ├── SensorUpdateTask (IoMap 폴링)
        ├── DeviceTask<ConnectableDevice> (N개)
        ├── AttachmentRuntime (Direct Control 시)
        ├── RecordingTask → InfluxDB/TimescaleDB
        ├── MaintenanceTask → SQLite (예지보전)
        ├── AsyncBridge (Command/Event/State)
        ├── ServicePort tasks (OPC UA 등)
        └── Supervisor (heartbeat)
```

---

> **Amendment 2026-04-10 (ADR-014)**: 본 §3 의 `ControlProfile` trait 의 *위치/구조* 는 ADR-014 (Bundle Architecture) 에 의해 정의됨. ControlProfile 은 별도 trait 크레이트 `core/probe-port-control-profile/` 에 위치하며 (ADR-013 의 슬롯 단위 룰), 구체 type-level 조립은 `bundles/robot-bundle-{model}/` 크레이트의 `ControlProfile` 구현체에서 한다. **§3 의 핵심 (ControlRuntime\<T\> 패턴, MobileProfile/AttachmentProfile/ManipulatorProfile 분류) 은 모두 유효**, 단지 ControlProfile 이 어디에 정의되고 어떻게 조립되는지가 ADR-014 에 명시된 것. 이기종 fleet 운영 (한 fleet-bundle 이 여러 robot-bundle 에 의존) 은 ADR-014 §결정 §2 참조.

## 3. 공통 제어 골격 — ControlRuntime\<T\>

이동체와 Attachment가 동일한 제어 구조를 공유:

```
ControlRuntime<T: ControlProfile>
  ├── 상태 머신 (Generic states)
  ├── 모션 제어 루프
  ├── 안전 로직
  └── 디바이스 바인딩

MobileProfile → 이동체 (Kinematics, Planner, Localization)
AttachmentProfile → Attachment 직접 제어 (PID, 센서 피드백)
ManipulatorProfile → 협동로봇 (관절 기구학)
```

---

> **Amendment 2026-04-10 (ADR-013)**: 본 §4 의 디렉토리 트리는 ADR-013 에 의해 갱신됨. 핵심 변화: (1) 모든 구현체 카테고리가 `plugins/` 아래에 배치 (`plugins/localizations/`, `plugins/devices/`, `plugins/attachments/`, `plugins/kinematics/`, `plugins/orchestration/`, `plugins/facilities/`, `plugins/builtins/`, `plugins/services/`, `plugins/streams/`, `plugins/interfaces/` 등). (2) 각 카테고리 안에 슬롯 폴더로 세분화. (3) `externals/` → `builtins/` (간이 상위 시스템 서버), `interfaces/` 에 `host-interface` 슬롯 추가 (Fleet↔상위 시스템 통신). 현재 디렉토리는 ADR-013 §결정 의 카테고리 세트를 따른다. **§4 의 의도 (core 에는 trait 만, 구현체는 별도 크레이트) 와 명명 패턴 (`probe-{slot}-{name}`) 은 그대로 유효**.

## 4. 크레이트 구조

```
core/                           (Port Trait만 — 도메인 계층)
  ├── probe-world
  ├── probe-event
  ├── probe-clock
  ├── probe-adapter
  ├── probe-robot               (알고리즘/디바이스/Attachment/통신 Port Trait)
  ├── probe-runtime             (스레드/태스크 인프라)
  ├── probe-orchestrator        (미션, Task DAG)
  ├── probe-math
  ├── probe-system              (OS 리소스 모니터링 유틸)
  └── probe-tests

devices/                        (디바이스 구현체 크레이트)
  ├── probe-device-r2000/
  ├── probe-device-realsense/
  ├── probe-device-bms-can/
  ├── probe-device-modbus/
  ├── probe-device-hilscher/
  ├── probe-device-virtual/     (시뮬용 전 카테고리)
  └── ...

attachments/                    (Attachment 구현체 크레이트)
  ├── probe-attachment-conveyor-io/
  ├── probe-attachment-lift-hydraulic/
  ├── probe-attachment-cobot-ur/
  ├── probe-attachment-virtual/
  └── ...

adapters/                       (통신 어댑터)
  ├── probe-adapter-vda5050/
  ├── probe-adapter-sim/
  ├── probe-adapter-custom/
  ├── probe-service-opcua/
  └── ...

plugins/                        (Fleet 확장 플러그인)
  ├── probe-plugin-scheduler/
  ├── probe-plugin-traffic/
  ├── probe-plugin-mcs/         (간이 MCS)
  ├── probe-plugin-wms/         (간이 WMS)
  ├── probe-plugin-facility/    (시설 연동 프레임워크)
  ├── probe-facility-door-plc/
  ├── probe-facility-elevator/
  └── ...

servers/                        (앱 바이너리)
  ├── solution/
  ├── fleet/
  ├── robot/                    (단일 바이너리 + ModelConfig.toml)
  ├── simulation/
  ├── agent/
  └── host-sim/

client/                         (React + TypeScript + WASM)
  └── WebGL 공통 렌더링 엔진
        ├── 관제 뷰
        ├── 맵 편집기 뷰
        ├── 시뮬레이션 뷰
        ├── 주행 뷰
        └── 키오스크 뷰 (구역별 대형 스크린)
```

---

## 5. 설정 기반 조립

### Robot Server — 모델별 설정

```toml
# models/diff_agv_conveyor.toml
[robot]
name = "DiffAGV-Conveyor-01"
kinematics = "differential"
wheelbase = 0.52

[devices.scanner]
type = "r2000"
ip = "192.168.1.100"

[devices.plc]
type = "modbus"
ip = "192.168.1.200"

[devices.bms]
type = "serial"
port = "/dev/ttyUSB0"

[devices.joystick]
type = "usb_hid"

[attachment]
type = "conveyor"
control = "direct"
driver = "conveyor-io"

[hmi_panel]
type = "touch_lcd"
local_ui_port = 8080

[fleet_interface]
type = "vda5050"
broker = "mqtt://10.0.0.1:1883"

[services]
opcua = { enabled = true, port = 4840 }

[algorithms.localization]
source = "builtin"
type = "reflector"

[algorithms.navigation]
source = "dynamic_lib"
path = "/opt/plugins/libcustom_nav.so"

[recording]
influxdb = "http://10.0.0.2:8086"
sqlite_path = "/var/probe/maintenance.db"

[safety.scanner_zones]
source = "embedded"
```

### Fleet Server — 고객별 설정

```toml
# deployments/customer_small.toml
[fleet.plugins]
scheduler = "builtin"
traffic = "builtin"
mcs = "builtin-simple"
wms = "builtin-simple"

[[fleet.facilities]]
id = "door_1"
type = "door"
driver = "modbus-plc"
plc_ip = "192.168.1.50"

[[fleet.facilities]]
id = "elevator_b2"
type = "elevator"
driver = "hyundai-elevator"
```

---

## 6. 클라이언트 — WebGL 공통 렌더링

```
공통 WebGL 컴포넌트
  ├── MapRenderer (바닥, Zone, Route, 장애물)
  ├── RobotRenderer (위치, 방향, 상태)
  ├── PathRenderer (계획 경로, 실제 궤적)
  └── SensorOverlay (스캔, 안전 존)

뷰별 모드:
  ├── 편집기 모드   → + 편집 도구
  ├── 시뮬레이션    → + 시간 제어, WASM
  ├── 모니터링      → + WebSocket 실시간
  ├── 주행 뷰       → + 로봇 상세, 수동 제어
  └── 키오스크 뷰   → + 구역 필터, 전체 화면, 대형 글씨
```

---

## 7. 데이터 기록 전략

| DB | 위치 | 데이터 | 용도 |
|----|------|--------|------|
| **InfluxDB/TimescaleDB** | 서버 | 실시간 시계열 (pose, 속도, 센서) | Grafana 모니터링 |
| **SQLite** | 로봇 로컬 | 누적 집계 (가동시간, 사이클, 에러) | 예지보전 |
| **PostgreSQL** | 서버 | 기준정보, 미션 이력, 솔루션 | Solution Server CRUD |

분석은 로봇 밖에서 — Grafana + InfluxDB. 로봇은 기록만 한다.

---

## 핵심 원칙 요약

1. **core에는 trait만** — 새 디바이스/프로토콜/알고리즘 = 새 크레이트, core 무변경
2. **RT 전용 스레드는 3개 고정** — 나머지는 전부 tokio 태스크 풀
3. **단일 바이너리 + 설정 파일** — 새 로봇 모델 = 새 toml, 서버 재빌드 불필요 (feature flag로 선택적 포함)
4. **Direct Control Attachment = 서브 ControlRuntime** — 이동체와 동일 구조 축소판
5. **알고리즘 외부 제공 가능** — Rust 크레이트, Dynamic library, WASM, gRPC 4단계
6. **관제/주행UI/서비스 통신은 별개 채널** — 우선순위 규칙 적용

---

## 영향

- `probe-robot`: device.rs, attachment.rs Port Trait 추가 예정
- `probe-runtime`: JoystickThread, SensorUpdateTask, DeviceTask, AttachmentRuntime 추가 예정
- `probe-orchestrator`: FacilityPort Task DAG 삽입 지원 예정
- 크레이트 구조: `devices/`, `attachments/`, `plugins/` 디렉토리 신설 예정
- 알고리즘 스레드 → tokio task 전환 (TASK-028 리팩터링)
