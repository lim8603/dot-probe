# 표시등 · 리프트 · 컨베이어 요구사항

로봇 차체의 표시 장치(표시등 · 부저 · 바닥 투사)와 로봇 위 이재 장치(리프트 · 컨베이어)가 갖춰야 하는 것과 로봇 SW 에 내 주어야 하는 것을 한 장에 정리한 문서다. 셋은 장치는 다르지만 **「로봇 SW 가 뜻을 정하고, 장치는 그 뜻을 몇 개의 출력과 상태로 옮긴다」**는 점이 같다. 선정 · 구매 · 연동 때 이 문서를 기준으로 삼는다. 기준 코드 = `ports/probe-device/src/indicator/`(`IndicatorPort` · `IndicatorMode`) · `ports/probe-attachment/src/`(`LiftPort` · `ConveyorPort` · `AttachmentPort`) · `core/probe-runtime/src/attachment_runtime.rs`.

> **잠정** — 대표 제품과 통신은 S0 조사에서 옮겼다. 첫 실물 장치 때 공급사 사양서와 대조해 확정한다. 대표 제품 비교 = [representative_devices_survey.md](representative_devices_survey.md) §3.6 · §4.4.

---

## 1. 표시등 · 부저 · 바닥 투사

### 1.1 구성

- 로봇 SW 는 **뜻**(`IndicatorMode`: 대기 · 작업 · 주의 · 오류 · 비상정지 · 충전 · 출발 예고 · 리셋 대기 · 리셋 거절 · 사용자 정의)을 하나 낸다. 우선순위 합성(오류가 작업 표시를 덮는 것)은 런타임이 하고(`indicator_mode`), 드라이버는 **뜻 → 색 · 점멸 · 소리**를 설정 파일로 옮긴다.
- 장치는 **24 V DIO 직결이 기본**이다(타워 · 띠 · 부저 · 블루 스팟). 색 · 패턴을 많이 쓰면 IO-Link 띠형이 있지만 IO-Link 마스터가 따로 필요하고 Rust 스택이 미성숙하다(S0 §3.6).
- 능력 = 램프(`LAMP`) · 부저(`BUZZER`) · 화면(`DISPLAY`).

### 1.2 요구

| 구분 | 항목 | 요구 · 로봇이 쓰는 곳 |
|---|---|---|
| 필수 | 뜻마다 다른 표시 | 최소 = 대기 · 작업 · 오류 · 비상정지 · 출발 예고를 사람이 구별할 수 있다 — **색만으로 뜻을 나누지 않는다**(점멸 · 소리를 함께 · 색각 차이) |
| 필수 | 출발 예고 | 오래 서 있다 출발할 때 잠깐 붙잡고 알린다(`StartWarning`) — 소리 또는 빛 |
| 필수 | 끊김 보고 | 출력 장치가 응답 · 상태를 낸다면 1 s 안 · 끊기면 `INDICATOR_COMM_LOSS`(Danger) · DIO 직결이면 그 DIO 장치의 상태가 이 자리 |
| 권장 | 바닥 투사(블루 스팟) | 사각에서 다가오는 로봇을 미리 알린다 — 장치는 전원 ON / OFF 뿐 |
| 권장 | 부저 음량 · 음성(TTS) | 현장 소음에 맞춘다 · 음성 안내 |

### 1.3 어긋나는 자리

| # | 자리 | 실물 | 지금 | 갈 곳 |
|---|---|---|---|---|
| ① | 진행 방향 표시 | 블루 스팟 · 방향 지시등은 **가는 쪽**(앞 · 뒤 · 좌 · 우)에 켠다 | `IndicatorMode` 는 상태의 뜻만 있고 진행 방향이 없다 | 첫 블루 스팟 · 방향등 때 — 방향을 모드와 별개 입력으로 줄지 판단 |
| ② | 장치 여럿 | 타워 하나 + 블루 스팟 앞뒤 + 부저처럼 여러 장치 | 런타임은 표시 장치 하나에 모드 하나를 쓴다 | 어긋남 아님 — 드라이버가 DIO 여러 개를 한 장치로 묶는다(뜻 → 출력 매핑 파일) |

## 2. 리프트(잭 · 포크 · 상판 승강)

### 2.1 구성

- 리프트는 `LiftPort` 하나다: 올림 · 내림 · 멈춤(`set_motion`), 높이 목표(`set_target` · 능력 `TARGETS` = 높이 피드백 + 중간 정지), 위 · 아래 끝 도달, 높이, 짐 감지.
- 대표 = 제어기 내장 리니어 액추에이터(LINAK LA36 IC · Thomson Electrak HD — CANopen · J1939 · Modbus) · 잭 · 턴테이블을 CiA 402 서보로 짜는 구성(S2 와 같은 드라이브). 공통 버스는 **CANopen** 이다(S0 §4.4).

### 2.2 요구

| 구분 | 항목 | 요구 · 로봇이 쓰는 곳 |
|---|---|---|
| 필수 | 끝 리밋 | 위 · 아래 끝에서 **하드웨어가 모터를 멈춘다**(리밋 스위치 · 액추에이터 내장 리밋) — SW 리밋만으로 끝내지 않는다 · 도달은 `is_up_complete` · `is_down_complete` 로 보고 |
| 필수 | 전원이 끊겨도 떨어지지 않음 | 자기 잠금 나사 · 브레이크로 **전원 차단 · 비상정지에서 짐을 그 높이에 든다** |
| 필수 | 높이 피드백(포크 · 높이 목표를 쓰는 모델) | 연속 높이 · 중간 정지(`TARGETS`) — 포크로 일하는 모델은 진입 높이 · 작업 높이로 보낸다(`port_work`) · 못 닿으면 `LIFT_HEIGHT_NOT_REACHED`(Emergency) |
| 필수 | 끊김 보고 | 주기 보고 · 1 s 안 · 끊기면 **그 장치가 스스로 멈춘다**(CANopen 하트비트 소비 · 통신 중단 반응) |
| 필수 | 과부하 · 고장 보고 | 전류 제한 · 과부하 · 고장 코드 |
| 권장 | 짐 감지(`LOAD_DETECTION`) | 짐이 실렸는지 확인(`TRANSFER_LOAD_MISMATCH`) · 없으면 따로 단 짐 센서 |
| 권장 | 속도 · 가속 설정 | 짐을 흔들지 않게 |

## 3. 컨베이어(롤러 탑)

### 3.1 구성

- 컨베이어는 `ConveyorPort` 하나다: 정방향(받기) · 역방향(넘기기) · 멈춤(`set_motion`), 짐 감지(`is_loaded`), 가변 속도(`VARIABLE_SPEED`). 런타임은 시작만 하고 **컨베이어가 짐 센서로 스스로 멈춘다**(`ConveyorActuator`).
- 대표 = 롤러 드라이브(Interroll EC5000 · Itoh Denki Power Moller) + 제어 카드(DIO · CANopen · EtherCAT). 디지털 I/O 로 직접 돌리는 카드도 흔하다.

### 3.2 요구

| 구분 | 항목 | 요구 · 로봇이 쓰는 곳 |
|---|---|---|
| 필수 | 방향 · 멈춤 | 정 · 역 · 멈춤을 상태로 받는다(되풀이해도 같은 결과) |
| 필수 | 짐 센서 | 양 끝(들어오는 쪽 · 끝 쪽) 광전 센서 — 「받기 = 끝 쪽에 닿으면 멈춤」 · 「넘기기 = 다 빠지면 멈춤」 · 설비 쪽과 PIO 로 맞춘다(S5) |
| 필수 | 끊김 · 막힘 | 통신이 끊기면 **멈춘다** · 정해진 시간 안에 짐이 안 오거나 안 빠지면 멈추고 알린다(막힘 · 과전류) |
| 필수 | 주행 중 짐 고정 | 주행 중에 짐이 굴러 떨어지지 않는다 — 스토퍼 · 가이드(기구) |
| 권장 | 가변 속도 · 가감속 | 무거운 짐 · 가벼운 짐에 맞춘다 |
| 권장 | 위치 결정(EC5000 BI) | 짐을 정해진 자리에 세운다 |

## 4. 지금 포트 계약과 어긋나는 자리 (리프트 · 컨베이어)

| # | 자리 | 실물 | 지금 | 갈 곳 |
|---|---|---|---|---|
| ① | 통신 끊김 알람 | 리프트 · 컨베이어 장치는 끊길 수 있다 | 런타임 알람 목록의 `*_COMM_LOSS` 에 리프트 · 컨베이어 코드가 없다(보호 정지 · 컨택터 · 브레이크 · 표시등 · PIO · 짐 센서 · IMU · 운전 스위치 · 시스템 패널만). 끊긴 장치의 짐 감지는 「모름」으로 읽는다(`load_of`) | 첫 실물 이재 장치 드라이버(B2) — 끊김을 알람으로(무언정지 금지) |
| ② | 짐 감지 `bool` | 끊긴 드라이버가 `false` 를 내면 「모름」이 「빈 차」가 된다 | 포트는 `is_loaded() -> bool` · 런타임이 건강 상태로 감싸 막는다 | 이월 B2(포트를 세 상태로) — 이미 등재 |
| ③ | 실시간 경로 | CANopen · EtherCAT 장치는 버스 주기로 돈다 | 부착물 실행은 tokio 작업이다(버스 I/O 는 P7 에서 실시간 경로로 옮길 예정이라고 코드에 적혀 있음) | B96 · CANopen 마스터 착수 때(S2 §8) |
| ④ | 주행 중 짐 고정 | 롤러 탑은 스토퍼로 짐을 붙잡는다 | `ConveyorPort` 에 스토퍼 상태 · 명령이 없다 | 첫 롤러 탑 로봇 때 — 스토퍼가 동력식이면 포트에 더할지 판단 · 기구식이면 어긋남 아님 |

## 5. 공급사에서 받을 자료

- 표시: 출력 배선(DIO 전압 · 공통) · 색 · 점멸 · 소리 조합 · 음량 · IO-Link 판이면 IODD
- 리프트: 프로토콜(EDS · J1939 PGN · Modbus 맵) · 행정 · 하중 · 속도 · 끝 리밋 방식 · 전원 차단 시 자기 잠금 · 브레이크 · 통신 중단 반응
- 컨베이어: 롤러 드라이브 · 제어 카드 사양 · 센서 배치 · 막힘 판정 · 스토퍼 사양

## 관련

- 결정 — ADR-006 §1.3 · §2(부착물 = 작은 로봇 런타임 · tokio) · ADR-108(리프트 높이와 명령 차례) · ADR-079(알람 등급)
- 코드 — `ports/probe-device/src/indicator/` · `ports/probe-attachment/src/`(`lift.rs` · `conveyor.rs` · `attachment.rs`) · `core/probe-runtime/src/attachment_runtime.rs`(`LiftActuator` · `ConveyorActuator` · `load_of`) · `process.rs`(`indicator_mode` · `attach_attachment_runtime`) · `servers/robot/src/port_work.rs`(포크 높이 · 컨베이어 방향) · 가상 구현 `plugins/devices/indicators/probe-device-indicator-virtual` · `plugins/devices/attachments/`
- 조사 — [representative_devices_survey.md](representative_devices_survey.md) §3.6 · §4.4 · [servo_drive_requirements.md](servo_drive_requirements.md)(CANopen 스택 판단) · [pio_module_requirements.md](pio_module_requirements.md)(설비와 짐 주고받기) · TASK-249 · 이월 B2 · B96
