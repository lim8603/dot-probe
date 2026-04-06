# MS-010: Device & Attachment Framework

> 로봇에 연결되는 모든 디바이스(센서, 액추에이터)와 Attachment(컨베이어, 포크, 협동로봇)를 플러그인 구조로 관리하는 프레임워크.

---

## 개요

| 항목 | 내용 |
|------|------|
| Milestone ID | MS-010 |
| 관련 Intent | INT-003 (Robot Control & Simulation) |
| 관련 ADR | ADR-006 (Robot Port Architecture) |
| 의존 | MS-004 (Robot Control Enrichment) |
| 상태 | Planned |
| Task 범위 | TBD (TASK-081~) |
| 3 Phase | Device Port Traits → Attachment Port Traits → 설정 기반 조립 |

---

## 배경 및 의도

### 해결하려는 문제

실제 AGV/AMR은 다양한 디바이스와 Attachment를 조합한다:

- **디바이스**: 레이저 스캐너, 깊이 카메라, BMS, SoftPLC, 조이스틱 등
- **Attachment**: 컨베이어, 포크(유압/전동), 협동로봇 등
- **통신 방식**: 제각각 (ModbusTCP, EtherCAT, Serial, REST/TCP, PoE, USB)
- **제어 방식**: Relay(공유 IoMap) vs Connectable(자체 통신), Direct vs Command

core에 구현체를 넣으면 디바이스 추가마다 core가 비대해지고, 무관한 앱(client, fleet 등)까지 종속된다.

### 핵심 원칙

**core에는 카테고리 Port Trait만, 구현체는 별도 크레이트.**
새 디바이스 = 새 크레이트, core 무변경. (ADR-004 Hexagonal Architecture + ADR-006)

---

## Phase 1: Device Port Traits + 인프라

### 1.1 core/probe-robot에 추가할 Port Trait

```
device.rs
  ├── DeviceInfo trait         (공통: id, type, status, health)
  ├── ScannerPort              (2D/3D 레이저 스캔)
  ├── VisionPort               (깊이/RGB 카메라)
  ├── ImuPort                  (관성 측정)
  ├── BmsPort                  (배터리 관리: SoC, 전압, 충전 상태)
  ├── IoMapPort                (SoftPLC relay I/O: 비트/레지스터 읽기/쓰기)
  ├── JoystickPort             (수동 조작 입력)
  └── DeviceRegistry           (런타임 디바이스 컨테이너)
```

디바이스 2대 분류:
| 분류 | 통신 | 갱신 주체 | 예시 |
|------|------|----------|------|
| **Relay** | SoftPLC / EtherCAT IoMap | SensorUpdateTask (공유, 1개) | 범퍼, 문열림, 운반물 감지, 램프, 사운드 |
| **Connectable** | 자체 프로토콜 | 각 디바이스 자체 (tokio task) | R2000, RealSense, BMS, Hilscher |

### 1.2 probe-runtime에 추가할 인프라

- `SensorUpdateTask` — IoMapPort 폴링 + relay 디바이스 일괄 갱신 (tokio task)
- `DeviceManager` — Connectable 디바이스 라이프사이클 (connect, health check, reconnect)
- `JoystickThread` — 전용 RT 스레드 (10ms), 지연 허용 불가

### 1.3 TASK-034 확장

기존 TASK-034 (센서 인터페이스 trait)를 ADR-006 기준으로 확장하여 DeviceInfo + 카테고리 Port 설계 반영.

---

## Phase 2: Attachment Port Traits + 서브 런타임

### 2.1 core/probe-robot에 추가할 Port Trait

```
attachment.rs
  ├── AttachmentPort trait     (공통: type, state, execute, cancel)
  ├── ConveyorPort             (적재/하역)
  ├── LiftPort                 (승강, 높이 피드백)
  ├── ManipulatorPort          (협동로봇 관절 제어)
  └── AttachmentState enum     (Idle, Working, Error)
```

제어 모드:
| 모드 | 설명 | 필요 구조 |
|------|------|----------|
| **Direct Control** | 주행SW가 액추에이터 직접 제어 | 서브 ControlRuntime (상태머신 + 모션제어 + 안전) |
| **Command Control** | Attachment 자체 컨트롤러에 명령 | 통신 클라이언트만 |

### 2.2 ControlRuntime\<T\> 일반화 (MS-009과 연계)

이동체와 Attachment가 동일 제어 구조를 공유:
```
ControlRuntime<MobileProfile>      → 이동체
ControlRuntime<AttachmentProfile>  → Direct Control Attachment
ControlRuntime<ManipulatorProfile> → 협동로봇 (MS-009 연계)
```

### 2.3 Mobile Manipulator 경계

- 코봇이 독립 실행 → AttachmentPort (Command Control)
- 코봇 N대가 베이스와 협조 제어 → KinematicsModel 편입 (MS-009 범위)

---

## Phase 3: 설정 기반 조립 (Robot Server)

### 3.1 DeviceFactory + AlgoFactory

ModelConfig.toml → Factory → 동적 조립:
```
[robot] kinematics, wheelbase, ...
[devices.scanner] type, ip, protocol
[devices.plc] type, ip, port
[devices.bms] type, interface
[devices.joystick] type
[attachment] type, control, driver
[algorithms.localization] source, type
[algorithms.navigation] source, path
```

### 3.2 크레이트 구조

```
devices/
  ├── probe-device-r2000/          ScannerPort (REST/TCP)
  ├── probe-device-realsense/      VisionPort (RJ45/PoE)
  ├── probe-device-bms-can/        BmsPort (CAN/Serial)
  ├── probe-device-modbus/         IoMapPort (ModbusTCP)
  ├── probe-device-hilscher/       IoMapPort (EtherCAT)
  └── probe-device-virtual/        전 카테고리 가상 구현 (시뮬용)

attachments/
  ├── probe-attachment-conveyor-io/     Direct Control, relay
  ├── probe-attachment-lift-hydraulic/  Direct Control, 유압+비례밸브
  ├── probe-attachment-cobot-ur/        Command Control, UR SDK
  └── probe-attachment-virtual/         시뮬용
```

### 3.3 단일 바이너리 원칙

`servers/robot` = 하나의 바이너리. 새 로봇 모델 = 새 toml 파일.
무거운 디바이스 SDK는 Cargo feature flag로 선택적 컴파일.

---

## 예지보전 (SQLite)

디바이스/Attachment에 수명 추적 통합:
- DeviceInfo에 `total_hours()`, `cycle_count()`, `error_count()` 추가
- MaintenanceTask (tokio task) → SQLite 로컬 기록
- 임계치 도달 시 Fleet에 보고
- 분석은 로봇 밖에서 (Grafana + InfluxDB)

---

## 관련 문서

- ADR-006: Robot Port Architecture
- ADR-004: Hexagonal Architecture
- MS-004: Robot Control Enrichment (선행 — 알고리즘 Port 기반)
- MS-009: Advanced Kinematics (연계 — ControlRuntime\<T\> 일반화)
