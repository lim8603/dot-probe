# MS-010: Device & Attachment Framework

> 로봇에 연결되는 모든 디바이스(센서, 액추에이터)와 Attachment(컨베이어, 포크, 협동로봇)를 플러그인 구조로 관리하는 프레임워크.

---

## 개요

| 항목 | 내용 |
|------|------|
| Milestone ID | MS-010 |
| 관련 Intent | INT-003 (Robot Control & Simulation) |
| 관련 ADR | ADR-016 (Probe Variant Hexagonal — R3/R4 권위), ADR-017 (Simulation — 가상 device), ADR-012 (2-Layer Device), ADR-006 (Robot Port Architecture — ADR-016 으로 hard reset), ADR-013 (Superseded by ADR-016), **ADR-018 (Teleop Input Binding — JoystickPort 후속 3계층)** |
| 의존 | MS-004 (Robot Control Enrichment) |
| 상태 | **MVP Done (#065) · 후속 In Progress** — TASK-206 · 207(TASK-209 는 Done #352) |
| Task 범위 | TASK-081 ~ TASK-089 + TASK-103 §S + TASK-107~110 |
| 설계 원칙 | **2-Layer Device 추상화** — Layer 1 행동 계약 (시뮬/관제 의존), Layer 2 하드웨어 상세 (실로봇 확장) |

---

## 배경 및 의도

### 해결하려는 문제

실제 AGV/AMR은 다양한 디바이스와 Attachment를 조합한다:

- **디바이스**: 레이저 스캐너, 깊이 카메라, BMS, SoftPLC, 조이스틱 등
- **Attachment**: 컨베이어, 포크(유압/전동), 협동로봇 등
- **통신 방식**: 제각각 (ModbusTCP, EtherCAT, Serial, REST/TCP, PoE, USB)
- **제어 방식**: Relay(공유 IoMap) vs Connectable(자체 통신), Direct vs Command

Port 계약과 구현(드라이버)을 한곳에 섞으면 디바이스 추가마다 비대해지고, 무관한 앱(client, fleet 등)까지 종속된다. → 계약은 `ports/`, 드라이버는 `plugins/devices/` 로 분리한다 (ADR-016 R2/R3).

### 현장에서의 경험

- **Relay 디바이스** (범퍼, 문열림, 램프, 사운드): SoftPLC IoMap 경유, SensorUpdate 스레드 하나에서 일괄 갱신
- **Connectable 디바이스** (R2000 스캐너, RealSense, BMS): 자체 통신 자체 갱신 — "자기 데이터는 자기가 갱신한다"
- **Direct Control Attachment**: 포크(유압+비례밸브+와이어센서) 등 직접 제어 시, 서브 제어 루프(상태머신, 모션제어, 안전로직) 필요 → 사실상 미니 로봇 런타임
- **조이스틱**: 별도 RT 스레드 필수 — 다른 스레드와 공유하면 지연이 위험
- **모듈러 HW**: Attachment 교체 가능(포크 형상 변경), 같은 LiftPort라도 내부 구현(유압/전동/볼스크류)이 완전히 다름

### 핵심 원칙

**Port Trait 는 `ports/probe-device` 단일 크레이트 내 모듈(1 Port = 1 module), 하드웨어 드라이버는 `plugins/devices/<category>/`.**
새 디바이스 카테고리 = `ports/probe-device` 에 모듈 추가, 새 HW 드라이버 = `plugins/devices/` 에 plugin 추가. 별도 크레이트는 무거운 의존성 격리·독립 버전·외부 퍼블리시 등 실익이 있을 때만 승격한다 (ADR-016 R4 YAGNI — **probe-device 는 예외가 아니라 기본값**).

---

## Phase 1: Layer 1 행동 포트 + 인프라 (TASK-081, 107, 108, 089 §B, 082, 083)

> 📌 **구현 전 ADR-006 §1.2, §2 참조 필수** — 디바이스 Port 전체 목록, 스레드/태스크 아키텍처.
> **2-Layer 설계**: Layer 1(행동 계약)을 먼저 정의. Layer 2(하드웨어 상세)는 실로봇 연동 시점에 supertrait 확장.

| Task | 제목 | 상태 | 핵심 산출물 |
|------|------|------|------------|
| TASK-081 | DeviceInfo 공통 trait + Connectable lifecycle + VisionPort + IoMapPort (umbrella) | Planned (Phase-series) | §A (supertrait 흡수) / §B (VisionPort + IoMapPort) 로 분할 — 2026-04-24 #051 (§D 크레이트 해체는 **Cancelled** — ADR-016 R4 YAGNI: probe-device 단일 크레이트 영구 유지) |
| TASK-081 §A | DeviceInfo supertrait 흡수 (BmsPort / ContactorPort / BrakePort 3종 통합) | **Done (2026-04-24 #051)** | 단일 세션 A→B→C. `core/probe-device/src/device_info.rs` 신규 + 3 Port supertrait 전환 + 4 Stub impl 분리. workspace 1247 → 1255 tests (+8), clippy 0 |
| TASK-081 §B | VisionPort + IoMapPort 신규 정의 | **Done (2026-04-24 #053)** | 단일 세션 A→B→C. `vision/` + `iomap/` 각 4-파일 slot 모듈 8 신규 + `Point3D`/`CameraIntrinsics` `crate::types` 승격 + error.rs 3 variants. 7 Port `: DeviceInfo` 통일 완성. workspace 1256 → 1310 tests (+54), clippy 0 warnings, fmt clean |
| TASK-081 §C | Scanner + IMU slot 모듈 분리 + 공통 types.rs 정돈 | **Done (2026-04-24 #052)** | 단일 세션 A→B→C. `scanner/` + `imu/` 8 신규 + types.rs 축소 (3종 공통만, 754→210 lines) + sensor.rs 삭제 (1252 lines). 5 Port `: DeviceInfo` 통일 완성. workspace 1255 → 1256 tests (+1), clippy 0 warnings, fmt clean. 호출처 touch 1줄 |
| TASK-081 §D | ~~probe-device 크레이트 해체~~ | **Cancelled (2026-04-25 #055)** | ADR-016 R4 YAGNI 확정 (구 ADR-013 Amendment, ADR-013 은 ADR-016 으로 Superseded) — device 포트는 `ports/probe-device` 단일 크레이트 내 12 모듈로 영구 유지. 분리 실익 없음 |
| TASK-107 | Layer 1: Protective Stop/Power 행동 포트 (ProtectiveStopPort, PowerStatePort) | **Done (2026-04-25 #055)** | 단일 세션 A→B→C. `protective_stop/` + `power_state/` 각 4-파일 slot 모듈 8 신규. Telemetry frame 미적용 (행동 요약 포트). SafetyZone 4 variants (HW/SW/Warning/Custom, `Ord` derive — 긴급도 순). 9 Port `: DeviceInfo` 통일. workspace 1310 → 1355 tests (+45), clippy 0, fmt clean. 호출처 touch 0 |
| TASK-108 | Layer 1: Operational 행동 포트 (IdentificationPort, IndicatorPort, PositionFeedbackPort) | **Done (2026-04-25 #055)** | ADR-012 Layer 1 5종 완성. 12 Port DeviceInfo 통일. workspace 1355 → 1397 tests (+42), clippy 0, fmt clean |
| TASK-089 §B | BrakePort + power-logic 옵션 (Off-브레이크 / On-브레이크 fail-safe semantic) | **Done (2026-04-24 #050)** | `probe-device::brake` 모듈 4 files + error.rs 수정. 단일 세션 A→B→C. StubBrake + StubBrakeNone. workspace 1213 → 1247 tests (+34), clippy 0 warnings. 후속: Safety runtime 통합 + DeviceInfo supertrait 흡수 (TASK-081 §A 진행 중) |
| TASK-082 | SensorUpdateTask (IoMap 폴링) + DeviceManager (Connectable lifecycle) | **Done (2026-06-16 #063)** | `device_task.rs` + `device_manager.rs` 신규 + DeviceDriver/Connectable trait + 이중 카운터 + auto_connect + RobotProcess 통합. 착수 #055, 구현+리뷰 #056, 종결 #063. workspace → 1432 tests (+24), clippy 0 |
| TASK-083 | JoystickThread RT 스레드 (10ms 전용) + JoystickPort | **Done (2026-06-16 #063)** | 단일 세션 A→B→C→D. `joystick/` 4-파일 slot (13번째 device 포트) + `joystick_thread.rs` 전용 std::thread (staleness/deadman fail-safe→NEUTRAL) + RobotProcess attach_joystick post-spawn 통합. workspace 1432 → 1455 tests (+23), clippy 0. 후속: control auto/manual 중재 |

### 1.1 2-Layer Device 추상화

```
Layer 1 — 행동 계약 (시스템 전체가 의존)
  ├── ProtectiveStopPort    (E-Stop, 안전 스캐너, 범퍼 → "정지해야 하는가?")
  ├── PowerStatePort        (BMS, Contactor → "SOC, 충전 중, 운행 가능?")
  ├── IdentificationPort    (바코드, QR, RFID → "식별된 엔티티?")
  ├── IndicatorPort         (타워 램프, 부저 → "출력 명령")
  └── PositionFeedbackPort  (앱솔루트 엔코더, 경사센서 → "위치/각도 값")

Layer 2 — 하드웨어 상세 (실로봇 어댑터가 확장)
  ├── EStopHardware: ProtectiveStopPort     (이중화 회로 진단)
  ├── BmsHardware: PowerStatePort           (셀별 전압/온도, 보호 플래그)
  ├── ProximitySensorHardware: ProtectiveStopPort  (raw distance, 센서 타입)
  └── ... (실로봇 연동 시점에 정의)
```

**핵심**: 관제/시뮬레이션은 Layer 1만 의존. Layer 2는 어댑터 구현의 자유도.

### 1.2 디바이스 2대 분류

| 분류 | 통신 | 갱신 주체 | 예시 |
|------|------|----------|------|
| **Relay** | SoftPLC / EtherCAT IoMap | 필드버스 마스터 태스크 (버스마다 하나 · 실시간 등급 `Bus`) | 범퍼, 문열림, 운반물 감지, 램프, 사운드 |
| **Connectable** | 자체 프로토콜 | 장치마다 전용 스레드 (실시간 등급 `DeviceIo`) | R2000, RealSense, BMS, Hilscher |

### 1.3 probe-runtime에 추가할 인프라

- 필드버스 마스터 태스크 — relay 디바이스 일괄 교환 · 전용 스레드 (ADR-006 §2 Amendment 1) → TASK-195 P7
- `DeviceManager` — Connectable 디바이스 라이프사이클 (connect, health check, reconnect) → TASK-082
- `JoystickThread` — 전용 스레드 (10ms · 준실시간 · 수동 주행을 연결할 때 실시간 등급으로 올림) → TASK-083

### 1.5 Teleop Input Binding (ADR-018) — JoystickPort 후속 3계층

TASK-083 으로 JoystickPort + JoystickThread(원시 입력 + staleness/deadman fail-safe) 완성. 게임패드 매핑이 **키네마틱스 × 어태치먼트 조합마다 달라** 바인딩을 데이터(ModelConfig)로 집약하는 3계층 구조를 ADR-018 로 확정:

| 계층 | Task | 상태 | 내용 |
|------|------|------|------|
| ① 원시 입력 디바이스 | **TASK-131** | **Done (#063)** | 원시 패드 축(left/right stick + triggers) + `button` 표준 인덱스 모듈 |
| ② 보편 게임패드 드라이버 | **TASK-132** | **Done (#063)** | `plugins/devices/joysticks/probe-device-gamepad` (gilrs 0.11, deadman=enable 버튼) |
| ③ 모델별 바인딩 프로파일 | **TASK-133** | **Done (#063)** | `probe-runtime::teleop` — TeleopBinding(toml) → TeleopCommand. 키네마틱스별 축(비-omni lateral 무시) + 어태치먼트 버튼. control 중재 편입은 후속 |

> Phase 1 + Teleop 3계층 완료. **안전 모델(ADR-018 Amendment)**: 2-모드 상호배타(L1 주행 `&& !R1` / R1 어태치먼트) hold-to-run + `TeleopInterlock` veto. 근거 ISO 3691-4(hold-to-run)/12100(위험저감)/IEC 60204-1. **구체 어태치먼트 인터록 조건(Lift Up 완료/Gripper grip 등)은 Phase 2 TASK-084 AttachmentPort 상태에 바인딩하여 완성** (현재는 PermissiveInterlock + mechanism/seam). control auto/manual 중재(TeleopCommand 소비)는 control 통합 시.

### 1.4 TASK-034와의 경계

MS-004 TASK-034는 로컬라이제이션용 **최소 센서 인터페이스** (LaserScanner, IMU)만 정의. TASK-081에서 DeviceInfo + 전체 카테고리 Port로 **확장·일반화**하되, TASK-034 산출물이 있으면 이를 흡수한다.

---

## Phase 2: Attachment Port Traits + 서브 런타임 (TASK-084~085)

> 📌 **구현 전 ADR-006 §1.3, §3 참조 필수** — Attachment Port, ControlRuntime\<T\> 공통 골격.

| Task | 제목 | 상태 | 핵심 산출물 |
|------|------|------|------------|
| TASK-084 | AttachmentPort/ConveyorPort/LiftPort/**GripperPort**/ManipulatorPort 정의 + AttachmentState | **Done (2026-06-16 #063)** | **D2 확정: 신규 크레이트 `ports/probe-attachment`**. `AttachmentPort: DeviceInfo` + 4 포트(Stub 포함) + AttachmentState/ControlMode. AttachmentInterlock(probe-runtime)로 ADR-018 인터록 완성. 14+4 tests |
| TASK-109 | ValveControllerPort (유압 비례 밸브, CAN 기반 SetPoint/압력 제어) | **Done (2026-06-16 #063)** | `probe-attachment/valve.rs`. `ValveControllerPort: DeviceInfo`(setpoint + current/pressure 피드백) + Stub. Layer 2 액추에이터(AttachmentPort 아님). 6 tests. 실드라이버(HAWE CAN) 후속 |
| TASK-085 | ControlRuntime\<T\> 일반화 (제네릭 골격 + AttachmentProfile 서브런타임) | **Done (2026-06-24 #064)** | `control_runtime.rs`(`ControlRuntime<P>` + `RuntimeMode` fail-safe 상태머신 골격) + `attachment_runtime.rs`(`AttachmentProfile`/`DirectActuator`/`LiftActuator`/`AttachmentRuntime`, **tokio task**) + RobotProcess `attach_attachment_runtime`. ControlProfile 최소 유지(ADR-014). mobile 통합·Manipulator 는 MS-009. workspace 1512 (+16), clippy 0 |

### 2.1 추가할 Attachment Port Trait (`ports/`, ADR-016 R2)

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

## Phase 3: 설정 기반 조립 (TASK-086~088)

> 📌 **구현 전 ADR-006 §4, §5 참조 필수** — 크레이트 구조, 설정 기반 조립 규칙.

| Task | 제목 | 상태 | 핵심 산출물 |
|------|------|------|------------|
| TASK-086 | DeviceFactory + AlgoFactory (ModelConfig.toml → 동적 조립) | **Done (2026-06-24 #064)** | `core/probe-runtime/config.rs`(ModelConfig serde 스키마, plugin 무의존) + `servers/robot/factory.rs`(구체 레지스트리, feature-gate). 계층: core ⊄ plugins. config 4 + factory 5 tests |
| TASK-087 | 가상 디바이스 (리치 행동, 카테고리별 — "행동 not 물리") | **Done (2026-06-24 #064)** | 카테고리별 분리: `attachments/probe-attachment-lift-virtual`(VirtualLift 시간적분, Active→Holding) + `bms/probe-device-bms-virtual`(VirtualBattery SoC 드레인). §3.2 규약(`{type}-virtual`) 준수. 12 tests |
| TASK-088 | Robot Server 단일 바이너리 조립 (servers/robot + feature flag) | **Done (2026-06-24 #064)** | `servers/robot` `#[tokio::main]`: toml→Factory→RobotProcess→가상 디바이스/리프트→데모(Active→Holding)→shutdown. feature default=[reflector,virtual]. #061 slice 대체. workspace 1533 |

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

### 3.2 plugin 구조 (ADR-016 R3 — `plugins/devices/<category>/`)

```
plugins/devices/
  ├── scanners/probe-device-r2000/         ScannerPort (REST/TCP)
  ├── scanners/probe-device-scanner-virtual/  ScannerPort (가상, ADR-017)
  ├── visions/probe-device-realsense/      VisionPort (RJ45/PoE)
  ├── bms/probe-device-bms-can/            BmsPort (CAN/Serial)
  ├── bms/probe-device-bms-virtual/        PowerStatePort (가상 — SoC 드레인, TASK-087)
  ├── iomaps/probe-device-modbus/          IoMapPort (ModbusTCP)
  ├── iomaps/probe-device-hilscher/        IoMapPort (EtherCAT)
  └── attachments/                         (서브타입은 package prefix 로 구분 — 하위폴더 없음)
        ├── probe-attachment-conveyor-io/        Direct Control, relay
        ├── probe-attachment-lift-hydraulic/     Direct Control, 유압+비례밸브
        ├── probe-attachment-lift-virtual/       Direct Control (가상 — 시간적분, TASK-087)
        └── probe-attachment-cobot-ur/           Command Control, UR SDK
```
> **구조 규칙: `plugins/<group>/<category>/<package>` — 정확히 3단.** group 바로 아래 package 금지(카테고리 필수), 4단 sub-category 금지. **카테고리 폴더는 패키지명이 Port 타입을 안 담을 때 둔다** — `devices/` 의 scanner/vision/bms/iomap 은 패키지명이 모델명(`probe-device-r2000`)이라 폴더로 타입을 표기(가상도 `probe-device-bms-virtual` 처럼 카테고리에 배치). 반대로 **attachment 은 Port 타입이 prefix(`probe-attachment-{lift,conveyor,gripper}-*`)에 이미 있어** `attachments/` 카테고리에 flat 배치(하위 lifts/conveyors/ 폴더 없음 — `interfaces/` 와 동일 원리). 명명 `probe-{slot}-{type}-{impl}` (impl = `virtual`/`hydraulic`/`can`…). Port 계약(trait)은 `ports/probe-device`·`ports/probe-attachment` 모듈 (R4 YAGNI).

### 3.3 단일 바이너리 원칙

`servers/robot` = 하나의 바이너리. 새 로봇 모델 = 새 toml 파일.
무거운 디바이스 SDK는 Cargo feature flag로 선택적 컴파일.

---

## 데이터 기록 + 예지보전 (TASK-089)

> 📌 **구현 전 ADR-006 §2 (RecordingTask, MaintenanceTask), §7 (데이터 기록 전략) 참조 필수.**

| Task | 제목 | 상태 | 핵심 산출물 |
|------|------|------|------------|
| TASK-089 | RecordingTask (InfluxDB 시계열 전송) + MaintenanceTask (SQLite 예지보전) | **Done (2026-06-24 #065)** | DeviceInfo `maintenance()` + `ports/probe-recording`(RecordingSink/MaintenanceStore) + RecordingTask/MaintenanceTask(tokio, best-effort) + 실드라이버 `plugins/adapters/recording/probe-recording-influxdb`(line-protocol/reqwest) · `plugins/adapters/maintenance/probe-maintenance-sqlite`(rusqlite bundled) |

디바이스/Attachment에 수명 추적 통합:
- DeviceInfo에 `total_hours()`, `cycle_count()`, `error_count()` 추가
- **RecordingTask** (tokio task) → 실시간 시계열 (pose, 속도, 센서) → InfluxDB/TimescaleDB 전송
- **MaintenanceTask** (tokio task) → 누적 집계 (가동시간, 사이클, 에러) → SQLite 로컬 기록
- 임계치 도달 시 Fleet에 보고
- 분석은 로봇 밖에서 (Grafana + InfluxDB)

### 생산자 와이어링 — 후속 (Deferred, #065 결정)

TASK-089 은 **인프라(Port + Task + 실드라이버)만** 완성. 데이터를 실제로 push 하는 **생산자(sampler)는 의도적으로 후속**으로 분리한다 — 소비자/데이터원천이 없는 상태에서 미리 결선하면 검증 불가(빈 곳에 기록하거나 0만 기록). 두 생산자는 트리거가 다르다:

| 생산자 | 선행 의존 | 결선 트리거 |
|--------|-----------|-------------|
| **Recording** (control tick → pose/속도/센서 RecordPoint) | 시계열을 볼 소비자 = 로컬 InfluxDB + Grafana 스택 | Docker 데이터 티어 구성 시점 (**MS-003 인프라** / 모니터링 도입 시) |
| **Maintenance** (device `maintenance()` 폴링 → MaintenanceRecord) | ① 카운터를 실제로 채우는 디바이스 (현 가상 디바이스는 `MaintenanceCounters::ZERO` default만 반환 → override 필요) ② 임계치 보고 소비자 = Fleet | **MS-005 (Fleet Server)** 와 묶어 — 가상 디바이스 카운터 누적 + Fleet 보고 동시 · → **TASK-207**(#277 등재 · 로봇 누적 데이터로 흡수) |

각 생산자는 해당 milestone의 첫 슬라이스로 처리한다. (런타임 경로 자체는 TASK-110 통합테스트에서 MemorySink/실 SQLite로 검증 완료.)

---

## 통합 테스트 (TASK-110)

| Task | 제목 | 상태 | 핵심 산출물 |
|------|------|------|------------|
| TASK-110 | MS-010 통합 테스트 (Device/Attachment/Factory 전체 플로우) | **Done (2026-06-24 #065)** | `core/probe-tests/ms010_device_attachment.rs` — VirtualBattery+VirtualLift+Brake+Recording+Maintenance(실 SQLite) 1 RobotProcess end-to-end |

---

## Safety 통합 (TASK-103 §S)

> TASK-089 §B (BrakePort) 완료 후 safety runtime 소비 경로 연결. MS-010 Phase 1 진행과 병행 또는 후속.

| Task | 제목 | 상태 | 핵심 산출물 |
|------|------|------|------------|
| TASK-103 §S | Safety Integration — Brake Binding (E-Stop / `AlarmGrade::Critical·Emergency` → `BrakeState::Engaged` + RELEASE/ENGAGE_TIMEOUT → health degrade) | **Done (2026-06-24 #065)** | `core/probe-runtime/brake_binding.rs` — SafetyThread 내부 결선(Essence 승인). one-way override(Engaged only) + ENGAGE_TIMEOUT→Critical / 기타→Danger 피드포워드 + panic·종료 safe-rest engage. RobotProcessConfig `with_brake` |

---

## Open Risks / Design Gaps

- **DeviceInfo supertrait 흡수**: 2026-04-24 #051 에 **TASK-081 §A** 로 분리 후 착수. 현 `probe-device::{bms,contactor,brake}` 모듈 구조 유지, trait 계층만 통합
- ~~**probe-device 크레이트 해체**~~: **TASK-081 §D Cancelled (2026-04-25 #055)**. ADR-016 R4 YAGNI 확정으로 device 포트는 `ports/probe-device` 단일 크레이트 내 12 모듈로 **영구 유지** (구 ADR-013 Amendment, ADR-013 Superseded). 분리 실익 없음
- **회생 제동 CCL 통합 (RSK-012)**: `MotionEnvelope` 단일 `max_accel` 필드로 regen 제약 표현 불가. TASK-104 (Fleet ChargerPort) spec 시점에 해소 + ADR-005 후속 Amendment 수반

---

## 관련 문서

- ADR-016: Probe Variant Hexagonal Architecture (현 구조 권위 — R3 plugins/devices/, R4 단일 크레이트, ADR-013 supersede)
- ADR-017: Simulation Architecture (probe-device-virtual — 가상 device 주입)
- ADR-006: Robot Port Architecture (ADR-016 으로 hard reset)
- MS-004: Robot Control Enrichment (선행 — 알고리즘 Port 기반)
- MS-009: Advanced Kinematics (연계 — ControlRuntime\<T\> 일반화)
- 디바이스/스레드 도메인 분석 (원문 로컬 보관)
