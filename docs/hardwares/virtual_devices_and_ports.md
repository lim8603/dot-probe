# 가상 장치와 장치 포트 구현 현황

로봇 SW 가 장치를 다루는 포트(장치 종류마다 정의된 인터페이스)마다 가상 구현 · 실제 드라이버 · 런타임 연결이 어디까지 와 있는지 한곳에 모은 문서다. 실물 장치를 고르거나 드라이버를 붙일 때, 그리고 시뮬레이션이 어떤 장치 처리까지 실제 코드로 돌리는지 확인할 때 이 문서를 본다.

- **기준 시점** = develop `65ddfd97`(2026-11-16). 포트나 드라이버가 늘면 이 문서를 함께 고친다.
- **기준 코드** = 포트 정의 `ports/probe-device` · `ports/probe-attachment` · `ports/probe-charger` · 바퀴 구동 `core/probe-robot/src/drive.rs` · 가상 장치 `plugins/devices/*/*-virtual` · 모델 `type` 이름과 조립 `servers/robot/src/factory.rs` · 설비 시뮬레이션 `core/probe-handshake/src/sim.rs` · `servers/robot/src/sim_equipment.rs` · `servers/robot/src/sim_doors.rs`.
- **가상 장치가 들어가는 빌드** = 로봇 서버의 기본 기능 `default = ["reflector", "virtual"]`(`servers/robot/Cargo.toml`). 가상 장치는 장치의 동작을 흉내 내는 행위 모델이고(ADR-017), 그 위에서 로봇의 실제 안전 · 알람 · 모드 처리 코드가 그대로 돈다.

---

## 1. 요약

| 묶음 | 포트 수 | 가상 구현 | 실제 드라이버 | 스텁만 |
|---|---|---|---|---|
| 장치(`ports/probe-device`) | 18 | 12 | 1(게임패드) | 5 |
| 부착물(`ports/probe-attachment`) | 6 | 3 | 0 | 3 |
| 충전기(`ports/probe-charger`) | 2 | 0 | 0 | 2 |
| 바퀴 구동(`WheelDrive` · 코어) | 1 | 1 | 0 | 0 |

- 실제 하드웨어 드라이버는 **게임패드(`JoystickPort`) 하나**다. 나머지 포트는 가상 구현으로 시뮬레이션에서 돌거나, 포트 정의만 먼저 세워 둔 자리다.
- 스텁만 있는 포트 가운데 8 개는 런타임에 연결되어 있지 않다(§2 · §3). 일정이 잡힌 것은 필드버스(이월 B96 · EtherCAT)뿐이다.
- 「스텁」 = 포트 크레이트 안의 빈 구현(`Stub*`). 시험용 대역(`Test*` · 시험 모듈 안의 `Bus*`)은 표에서 뺐다.

## 2. 장치 포트

「쓰는 모델」의 줄임말: **기본** = `servers/robot/models/virtual_default.toml` · **안전** = `servers/robot/models/virtual_safety_fields.toml` · **판** = 규모별 리허설 시드 모델 4 종(`deploy/robot-sim/seed-*.toml`) · **개발** = 개발 스택 모델 6 종(`deploy/robot-sim/dev-*.toml`).

| 포트 | 장치 | 가상 구현 (모델 `type`) | 흉내 내는 동작 | 고장 주입 | 실제 드라이버 | 런타임 연결 | 쓰는 모델 |
|---|---|---|---|---|---|---|---|
| `BmsPort` · `PowerStatePort` | 배터리 · BMS | `VirtualBattery` (`virtual_battery`) | 주기마다 충전량이 줄어든다(주행 · 대기 · 리프트 · 컨베이어 부하에 비례). 충전기 전원을 받으면 충전한다. 전압 · 전류 프레임을 내므로 실제 배터리 알람이 돈다 | BMS 고장(과온 · 셀 전압 · 센서) · 통신 두절 | 없음 | 연결됨(안전 스레드) | 기본 · 판 4 · 개발 6 |
| `ProtectiveStopPort` | 안전 스캐너 | `VirtualSafetyScanner` (`virtual_safety_scanner`) | 필드 세트를 전환하고, 시뮬레이션 세계가 보호 · 경고 필드 안의 물체를 판정한다 | E-Stop 누름 · 빈 필드 침범 · 통신 두절 | 없음 | 연결됨 | 안전 · 판 4 |
| `ContactorPort` | 컨택터 | `VirtualContactorBank` (`virtual_contactor`) | 메인 컨택터와 그 뒤의 PLC: 차단을 요청하면 열리고, 요청을 거두면 프리차지 뒤 다시 닫힌다. 충전 컨택터는 로봇 명령을 따른다 | 메인 접점 용착 · 통신 두절 | 없음 | 연결됨 | 안전 · 판 4 · 개발 3(충전) |
| `PioPort` | PIO 모듈 | `VirtualPio` (`virtual_pio`) | 설비와의 핸드셰이크 신호. 무선은 몇 번 접촉한 뒤에 들린다 | 상대 설비 시나리오(N 단계에서 멈춤 · N 단계 오류 · 무응답 · 짐 위치 틀림) · 통신 두절 | 없음 | 연결됨 | 판 4 · 개발 6 |
| `BrakePort` | 브레이크 | `VirtualBrakeBank` (`virtual_brake`) | 바퀴마다 브레이크가 있고 체결 · 해제에 몇 주기가 걸린다. 시작할 때와 리셋 뒤에는 체결 상태다 | 해제된 채 고착 · 통신 두절 | 없음 | 연결됨 | 안전 |
| `OperatingSwitchPort` | 운전 스위치 | `VirtualOperatingSwitch` (`virtual_operating_switch`) | 자동 · 수동 · 정비 위치. 위치가 모드를 정하므로 소프트웨어 스위치는 거부된다 | 레버 돌리기(현장 사람 대신) · 통신 두절 | 없음 | 연결됨 | 안전 · 재합류 드릴 |
| `IndicatorPort` | 표시등 · 부저 | `VirtualIndicator` (`virtual_indicator`) | 탑 램프와 부저가 모드를 표시한다. 출발 경고 포함 | 통신 두절(무응답이면 로봇이 선다) | 없음 | 연결됨 | 안전 |
| `SystemPanelPort` | 시스템 패널 | `VirtualSystemPanel` (`virtual_system_panel`) | 리셋 버튼 | 버튼 누름 · 통신 두절 | 없음 | 연결됨 | 시험에서만 쓴다(모델 파일 0) |
| `ImuPort` | IMU | `VirtualImu` (`virtual_imu`) | 서 있는 로봇의 중력과 자세(수평 또는 기울임). 자이로스코프는 없다 | 기울임 · 통신 두절 | 없음 | 연결됨(위치 추정이 읽음) | 개발 1(기본에는 주석으로만) |
| `PayloadSensorPort` | 짐 센서 | `VirtualPayloadSensor` (`virtual_payload_scan` = 진입 노드에서 · `virtual_fork_seat` = 포크 뿌리에서 · `sim_equipment.rs` 안) | 짐이 있는지 본다 | 없음 | 없음 | 연결됨 | 개발 1(`dev-fork` · 기본에는 주석으로만) |
| `JoystickPort` | 조이스틱 | 스텁 | 없음 | 없음 | **`GamepadDriver`**(`probe-device-gamepad` · 표준 게임패드) | 연결됨(조이스틱 스레드) | 원격 조작 |
| `FieldbusPort` | 필드버스 | 스텁 | 없음 | 없음 | 없음(EtherCAT 어댑터 = 이월 B96) | 버스 스레드 틀(`core/probe-runtime/src/fieldbus.rs`)만 있다 | 없음 |
| `ScannerPort` | 주행용 거리 스캔 | 스텁 | 없음 | 없음 | 없음 | 연결 안 됨(제어 스레드에 `scan: None` 자리만) | 없음 |
| `VisionPort` | 비전 | 스텁 | 없음 | 없음 | 없음 | 연결 안 됨 | 없음 |
| `IdentificationPort` | 짐 라벨 리더(바코드 · QR · RFID · NFC) | `VirtualIdentifierReader` (`virtual_identifier_reader` · `sim_equipment/reader.rs` 안) | 받기로 실은 짐의 id 를 읽는다. 시뮬레이션의 짐에는 라벨이 없으므로 받은 포트 `<설비 id>/<포트>` 로 읽는다. 짐이 아직 포트에 있으면 찾지 못한다. 읽을 수 있는 종류 = `sources`(없으면 넷 모두) | 읽지 못함(N 번 · 고칠 때까지) · 다른 id 로 읽음 · 통신 두절 | 없음 | 연결됨(자기 스레드 · 모델에 하나) | 개발 1(`dev-fork` · 기본에는 주석으로만) |
| `PositionFeedbackPort` | 위치 피드백 | 스텁 | 없음 | 없음 | 없음 | 연결 안 됨 | 없음 |
| `IoMapPort` | IO 맵 | 스텁 | 없음 | 없음 | 없음 | 연결 안 됨 | 없음 |

- 「통신 두절」 = 공통 부품 `LinkCause`(`probe-device-link-virtual` · ADR-101)가 주입하는 두 가지 꼴: 무응답(응답 시간이 다 될 때까지 답하지 않음)과 끊김(링크가 돌아올 때까지 연결 실패). 위 가상 장치 10 종이 이 부품을 함께 쓴다.

## 3. 부착물 · 충전기 · 바퀴 구동 포트

| 포트 | 장치 | 가상 구현 (모델 `type`) | 흉내 내는 동작 | 고장 주입 | 실제 드라이버 | 런타임 연결 | 쓰는 모델 |
|---|---|---|---|---|---|---|---|
| `AttachmentPort` · `LiftPort` | 리프트 · 포크 | `VirtualLift` (`virtual_lift`) | 높이가 일정한 속도로 끝까지 움직인다. 위 끝에서는 짐을 든 상태. 목표 높이로도 간다 | 없음 | 없음 | 연결됨 | 기본 · 판 3 · 개발 1 |
| `AttachmentPort` · `ConveyorPort` | 컨베이어 | `VirtualConveyor` (`virtual_conveyor`) | 짐 센서가 목표 상태가 될 때까지 돈다. 이재 시간의 중간에 짐이 건너가고, 짐이 갈 곳이 없으면 멈출 때까지 계속 돈다 | 없음(설비 시나리오로 대신) | 없음 | 연결됨 | 판 1 · 개발 5 |
| `GripperPort` | 그리퍼 | 스텁 | 없음 | 없음 | 없음 | 연결 안 됨 | 없음 |
| `ManipulatorPort` | 매니퓰레이터 | 스텁 | 없음 | 없음 | 없음 | 연결 안 됨 | 없음 |
| `ValveControllerPort` | 밸브 | 스텁 | 없음 | 없음 | 없음 | 연결 안 됨 | 없음 |
| `ChargerPort` | 충전소(관제 쪽) | 스텁(`StubCharger`) | 관제가 레이아웃의 충전기마다 등록한다(`servers/fleet/src/world_install.rs`) | 없음 | 없음 | 관제에 스텁으로 연결됨 | 모든 관제 |
| `WirelessChargerPort` | 무선 충전소 | 스텁 | 없음 | 없음 | 없음 | 연결 안 됨 | 없음 |
| `WheelDrive`(코어) | 바퀴 구동 | `VirtualDrive` | 바퀴 목표를 받아 실제로 돈 만큼 돌려준다. 오도메트리는 이 피드백으로 계산한다. 조향 포함(ADR-098) | 시험용 `SteerFaultDrive`(조향 고장) · `LaggingDrive`(1 차 지연 + 출력 비율) | 없음 | 연결됨 | 모든 시뮬레이션 로봇 |

- 위치 추정은 포트가 아니라 모델의 `[simulation]` 절에서 시뮬레이션이 자세를 직접 준다. 센서 시뮬레이션은 아직 없다.

## 4. 설비 쪽 시뮬레이션 (포트 밖)

로봇이 상대하는 설비도 로봇 서버 안에서 흉내 낸다. 이것은 로봇의 장치 포트가 아니라 PIO · 컨베이어의 상대편이다.

| 설비 | 자리 | 흉내 내는 동작 | 고장 주입 |
|---|---|---|---|
| 작업 설비 포트 | `SimEquipment` · `sim_equipment.rs` | 작업마다 로봇의 PIO 와 컨베이어 앞에 포트를 세우고, 작업이 기대하는 자리에 짐을 둔다 | 정상 · N 단계에서 멈춤 · N 단계 오류 · 무응답 · 짐 위치 틀림 |
| 충전기 | `SimCharger` | 충전 컨택터를 거쳐 배터리에 연결하고, 만충이면 충전을 끝낸다. 관제의 `ChargerPort` 와는 별개다 | 드릴 모델 `dev-amr-charge-hang`(충전 컨택터 보조 접점이 붙은 채) · `dev-amr-charge-reversed`(뒷바퀴 조향이 반대로 돎) |
| 문 | `SimDoor` · `sim_doors.rs` | 한 프로세스의 로봇들이 같은 문을 함께 쓰고 한 대씩 통과한다(ADR-102) | 안 열림 · 안 닫힘 · 통과 중 닫힘 · 오류 신호 · 통신 불가 · 느린 문짝 |

## 5. 모델별로 붙는 장치

| 모델 | 붙는 가상 장치 |
|---|---|
| 기본(`virtual_default.toml`) | 배터리 · 리프트 (IMU · 짐 센서 둘 · 라벨 리더는 주석) |
| 안전(`virtual_safety_fields.toml`) | 안전 스캐너 · 운전 스위치 · 브레이크 · 컨택터 · 표시등 |
| 판 시드 4 종(`seed-*.toml`) | 배터리 · 컨택터 · PIO · 안전 스캐너 + 리프트(3 종) 또는 컨베이어(1 종) |
| 개발 `dev-amr` · `dev-amr-curve` | 배터리 · PIO · 컨베이어 |
| 개발 `dev-amr-charge` · `-hang` · `-reversed` | 배터리 · 컨택터 · PIO · 컨베이어 |
| 개발 `dev-fork` | 배터리 · PIO · 짐 센서 둘 · 라벨 리더 · IMU · 리프트 |

- 규모별 리허설 판(200 대 등)의 로봇에는 **브레이크 · 표시등 · 운전 스위치 · IMU · 시스템 패널이 붙지 않는다.** 이 다섯 장치의 처리 코드는 판에서는 돌지 않고 안전 모델 · 드릴 · 시험에서만 돈다.

## 6. 빈 자리는 어디서 채우는가

포트 정의는 세션 #019 의 장치 30 종 조사(비공개 보관 · 대응표 = [representative_devices_survey.md](representative_devices_survey.md) §0.4)에서 나왔고, 정의 Task 는 모두 끝났다(TASK-081 · 084 · 104 · 107 · 108 · 109). 남은 것은 실물 드라이버와, 아직 소비처가 없는 포트의 구현이다.

| 빈 자리 | 채우는 곳 | 언제 |
|---|---|---|
| 실물 드라이버 전반(포트 생성자 정리 · 센서 출력 생성자 · 실충전 · 부착물 적재 여부 세 상태) | 이월 B2 「실드라이버 전 묶음」 | 첫 실드라이버 착수 전 |
| `FieldbusPort` 실 마스터(EtherCAT · ethercrab) · CANopen 버스 마스터 | 이월 B96 | EtherCAT 시험 장비 도착 |
| `ScannerPort` 가상 라이다 · 레이캐스팅 | MS-013 센서 시뮬레이션(TASK-117 · 118) | Planned |
| `ChargerPort` 실제 충전기 | 이월 B2(TASK-104 실충전 후속 · 벤더 사양 필요) | 첫 실드라이버 착수 전 |
| `VisionPort` · `PositionFeedbackPort` · `IoMapPort` · `GripperPort` · `ManipulatorPort` · `ValveControllerPort` · `WirelessChargerPort` | 그 포트를 쓰는 기능과 함께(예: 밸브 = 유압 포크 모델 · 그리퍼 · 매니퓰레이터 = 모바일 매니퓰레이터) | 소비 기능이 생길 때. 가상 구현만 먼저 만들지 않는다: 읽는 코드가 없으면 돌려 볼 것이 없다 |
| 실물 장치 대표 제품 조사 · 장치별 요구사항(`bms_requirements.md` 꼴) | 새 Task(Master #447 승인 · 등록 = 메인) | 지금 · Pulse |
