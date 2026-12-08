# ADR-006: Robot Port Architecture — 전체 시스템 플러그인 설계

| 항목 | 내용 |
|------|------|
| 상태 | Accepted |
| 정정됨 | ADR-078. 정정된 자리에는 그 줄에 표지가 있다 — 첫 판의 문장보다 표지를 따른다. |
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

> **위치 정본 (ADR-016, 2026-06-15).** §1~§7 의 Port trait 들의 *위치* 는 ADR-016 (Probe Variant Hexagonal Architecture) 을 따른다 — 모든 Port 계약은 `ports/probe-{slot}/` 에 위치 (R2), 구현체는 `plugins/{strategies,adapters,devices}/` (R3), "1 슬롯 = 1 core 크레이트" 4단 동치는 R4 로 약화(1 Port = 1 모듈 기본). §3 `ControlProfile` 의 위치/조립은 ADR-014 (Bundle Architecture). **본 ADR 의 핵심 결정 — Port trait 패턴, 6 카테고리 Port 분류, 설정 기반 조립, RT/tokio 분리, ControlRuntime 패턴 — 은 모두 유효.** (R0 hard reset: ADR-013 관련 위치 amendment 2건 제거, 위치 정본은 ADR-016 으로 일원화.)

### §2 디바이스 갱신 구조 (확정 — TASK-082)

**(1) DeviceDriver trait**: `read(&mut self)` (HW→내부 상태) + `write(&mut self)` (내부 command→HW) 주기적 cycle 계약. `ports/probe-device` 에 배치 (driver 크레이트가 의존). **(2) Connectable trait**: `connect()` / `disconnect()` / `is_connected()` transport lifecycle. `ports/probe-device` 에 배치. **(3) 소유권: B(상태 분리)**: DeviceTask가 driver를 **단독 소유** (`Box<dyn DeviceDriver>`, `&mut self` 자유). cross-thread 데이터 전달은 기존 SharedState/snapshot 경유 — Port trait은 driver 쪽 계약 (동일 thread), 소비자는 SharedState snapshot으로 읽기. driver의 `read()` 중 소비자 블로킹 없음. **(4) 두 유형 갱신 cycle**: Relay 디바이스 = `SensorUpdateTask` (공유 1개, IoMap fieldbus 일괄 read→distribute→collect→write). Connectable 디바이스 = `DeviceTask` (디바이스별, 자체 주기 read/write). **(5) 3-state**: Input (Port read 메서드 = `latest_telemetry()`) / Command (Port write 메서드 = `set_desired_state()`) / Output (driver 내부 전송 buffer, 소비자 비가시). **(6) DeviceManager**: driver 직접 소유 아님, DeviceTask handle 보유. health 모니터링 + Connectable reconnect 관리. **(7) DeviceFactory (TASK-086)**: driver 인스턴스 생성은 별도 TASK. TASK-082는 "driver를 받아서 돌리는 runtime 인프라"만. 참조 모델: ROS 2 ros2_control `read()→update()→write()` + EtherCAT Process Image + 현장 3-signal 관례 (Input/Output/Command).

> **Amendment 1 (2026-10-05 · TASK-195 P7 · Master 「만들자」) — (4) 의 공유 갱신 cycle 을 필드버스 마스터 태스크로 실현.**
> - **버스 하나 = 태스크 하나.** 필드버스 마스터(`FieldbusPort` · `ports/probe-device/src/fieldbus.rs`)는 `Connectable` 장치로 장치 태스크에서 돈다 — 그 주기가 **교환**이다(EtherCAT LRW 처럼 송수신이 한 번이면 `write` 가 교환, `read` 는 비움). 교환 하나 = 버스 전체의 한 시점.
> - **read → distribute → collect → write.** 교환이 운전 상태(EtherCAT: OP · working counter)로 실어 온 슬레이브마다 `BusSlave::decode`(입력 배분) → 그 포트의 일(장치 스레드에서 하던 것과 **같은 publish 함수**) → `BusSlave::encode`(출력 수집). 슬레이브는 연결을 갖지 않는다(`Connectable` 아님).
> - **슬레이브마다 박동 · 침묵 알람.** 안전 스레드는 버스 위 BMS 와 직렬선 BMS 를 구별하지 못한다(같은 스냅샷 · 같은 감시). 빠진 슬레이브는 제 코드만 세우고 버스의 나머지는 계속 돈다.
> - **실시간**: 버스 등급(`ThreadClass::Bus` · 기본 85 · B 코어 = R 다음 격리 물리 코어, 없거나 형제 목록을 못 읽으면 R 을 함께) · 복구는 다른 장치처럼 실시간 밖(ADR-078).
> - **퇴장**: 버스 없이 장치마다 스레드를 띄우던 `SensorUpdateTask`(`spawn_relay` · `add_relay`) — 운영 사용처 0.
> - 남은 것 = 실 마스터(순수 Rust · 후보 `ethercrab`)와 실기 드릴 — 장비가 들어온 뒤(TASK-195 P7).

> **Amendment 2 (2026-10-24 #353 · TASK-213 S1 · 메인 판정 — 상식 결함이라 Master 질문 없음) — 장치 작업의 Error 는 끝 상태가 아니라 「느린 재접속」이다.**
> - **결정.** 재시도(`max_connect_retries` · `max_cycle_failures`)와 리셋 한 번을 다 쓴 장치는 Error 에 들어가되 재접속을 멈추지 않는다 — `error_retry_interval_ms`(기본 `ERROR_RETRY_INTERVAL_MS` = 5 s)마다 connect 를 한 번 시도하고, 붙으면 Running 으로 돌아간다. 그 동안 실시간 밖에 머무는 것 · `reset()` 한 번 규칙 · 「Error 진입」 로그 한 번은 그대로다. Error 에서 다시 붙었다 주기가 또 실패하면 곧바로 느린 대기로 돌아간다(재시도 횟수를 다시 쓰지 않는다).
> - **근거.** 운전 중 통신 두절 알람(`*_COMM_LOSS` — BMS · 접촉기 제어기 · 안전 스캐너 · 운전 스위치 · 브레이크 제어기 · 표시등 · 시스템 패널 = Danger, PIO · 짐 센서 · IMU = Warning)은 모두 해제 = `Source`(통신이 돌아오면 원천이 내림)인데, 장치 작업이 Error 에서 재접속을 멈추면 그 해제가 재기동 전까지 오지 않는다 — 카탈로그 결정과 런타임이 어긋났다. 이 ADR 은 Error 를 「재시도 초과」로만 적었고 재기동까지 기다릴 이유는 적지 않았다. 기본값으로는 끊김 ≈ 10 s · 무응답 ≈ 4 s 만에 Error 에 들어가 케이블이 잠깐 빠졌다 꽂혀도 그 장치 없이 서 있었다.
> - **남김.** 실시간에서 내려가지 못한 장치(`unrecoverable_on_real_time`)는 지금처럼 Error 에 남는다 — 복구가 실시간 우선순위에서 돌면 안전 · 제어 루프를 밀어낸다.
> - 구현 = `core/probe-runtime/src/device_task.rs`(`wait_in_error` · `out_of_retries`) · 시험 = 링크가 돌아오면 Error 에서 Running 으로 · 느린 대기 중에도 종료를 듣는다.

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

**(#350 정정 — 「고정 3개」는 낡았다: 실시간 스레드 등급은 위 Amendment 1 의 버스(`ThreadClass::Bus`)를 더해 `Bus` · `Safety` · `DeviceIo` · `Control` 넷이다(`core/probe-runtime/src/realtime.rs` · ADR-078) · 아래 그림의 「3개 고정」도 같다)**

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

> **ControlProfile 정본 (ADR-014).** §3 의 `ControlProfile` trait 의 위치/구조는 ADR-014 (Bundle Architecture) 가 정의한다 — 계약은 `ports/probe-profile`, 구체 type-level 조립은 `bundles/robot-bundle-{model}/` 의 구현체. **§3 핵심 (ControlRuntime\<T\> 패턴, Mobile/Attachment/ManipulatorProfile 분류) 은 모두 유효.** 이기종 fleet (한 fleet-bundle 이 여러 robot-bundle 에 의존) 은 ADR-014 §결정 §2. (R0 hard reset: amendment 프레이밍 제거, 위치 정본 일원화.)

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

## 4. 크레이트 구조

> 크레이트/디렉토리 구조의 정본은 **ADR-016 (Probe Variant Hexagonal Architecture)** 이다: 공유 커널은 `core/`, Port 계약은 `ports/probe-{slot}/`, 구현체는 종류별 `plugins/{strategies,adapters,devices}/`, hexagon 바이너리는 `servers/{robot,simulation,fleet,solution,agent,order-sim}/`, 프론트엔드는 `client/`. **§4 의 의도 (core 에는 trait 만, 구현체는 별도 크레이트) 와 명명 패턴 (`probe-{slot}-{name}`) 은 그대로 유효** — 단 위치/그룹화는 ADR-016 R1~R4 로 갱신. (R0 hard reset: 구 크레이트 트리 + ADR-013 amendment box 제거, 위치 정본 ADR-016 일원화.)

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
driver = "vendor-elevator"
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

> **Amendment 3 (2026-12-09 #543 · Master #543 「최소선으로 두자」 · CON-004 개정) — 로봇 기록은 로거에 위임하고, 운영 로봇의 로컬 MCAP 블랙박스를 최소선으로 둔다.**
> - **위임.** 로봇 쪽 기록(제어 · 안전 · 전원 · 알람 · 작업 · 글 로그)은 dot-logger 가 맡는다(#485 · #535 · TASK-259). 위 표의 「서버 InfluxDB 직송」과 §2 그림의 `RecordingTask → InfluxDB/TimescaleDB` · §5 예의 `[recording] influxdb = …` 는 이 개정으로 대체된다.
> - **최소선.** 운영 로봇은 로컬 MCAP 블랙박스(링 + 사건 창)를 켠다 — 끌 수 없다. 사고 증거는 로봇 안에 남아야 하고, 무선은 끊기며 사고는 자주 링크 상실과 같은 때에 온다. 네트워크 출력만으로는 그 순간을 잃는다.
> - **추가 출력은 로봇 제작 쪽 몫.** InfluxDB · 분석 서버로의 네트워크 전송(Grafana · Foxglove 연동)은 로거의 출력 옵션으로 로봇 모델 설정에서 고른다. 그 자원(CPU · 메모리 · SSD · 망)은 로봇을 만드는 쪽의 책임이고, Probe 는 특정 시계열 DB 를 요구하지 않는다. 개발용 로봇이 자세한 데이터를 분석 서버로 바로 보내는 쓰임이 이 자리다.
> - **지켜 둘 것.** 출력이 막혀도 주행을 붙잡지 않는다(버리고 센다 · 손실이 늘면 낮은 등급 알람 · 기록이 소리 없이 멈추지 않음) · 네트워크 출력은 기본 끔 · 켤 때 TLS · 토큰 · 서비스 신원(ADR-041) · RT 스레드는 타입 정해진 레코드만 넘긴다(ADR-078 · TASK-259 계획서 §4).
> - SQLite(예지보전 · 수명 카운터)는 그대로다.

---

## 핵심 원칙 요약

1. **core에는 trait만** — 새 디바이스/프로토콜/알고리즘 = 새 크레이트, core 무변경
2. **RT 전용 스레드는 ~~3개 고정~~ 고정된 등급만**(#350 정정 — 등급 = `Bus` · `Safety` · `DeviceIo` · `Control` · Amendment 1 · ADR-078) — 나머지는 전부 tokio 태스크 풀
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
