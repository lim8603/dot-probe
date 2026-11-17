# 서보 드라이브 요구사항

로봇의 주행 · 조향 바퀴를 돌리는 서보 드라이브(와 드라이브를 품은 휠 모듈)가 갖춰야 하는 것과 로봇 SW 에 내 주어야 하는 것을 정리한 문서다. 드라이브 · 휠 모듈 선정 · 구매 · 연동 때 이 문서를 기준으로 삼는다.

서보 드라이브는 두 가지 일을 한다. 하나는 **로봇 SW 가 낸 바퀴 목표를 따라 모터를 돌리고, 돈 만큼을 되돌려 주는 일**(구동 · 피드백)이고, 다른 하나는 **안전 신호가 오면 SW 를 거치지 않고 토크를 끊고 브레이크를 거는 일**(STO · SBC)이다. 뒤의 것은 안전 컨트롤러 · 드라이브가 하드웨어로 닫는 고리이고 로봇 SW 는 상태만 읽는다. 이 문서는 앞의 것에서 **「드라이버가 채울 수 있도록 장치가 내 주어야 하는 것」**을 정하고, 뒤의 것이 갖춰야 할 최소 조건을 정한다. 기준 코드 = `core/probe-robot/src/drive.rs`(`WheelDrive` · `SteerSwitches`) · `ports/probe-device/src/fieldbus.rs`(`FieldbusPort` · `BusSlave`) · `core/probe-runtime/src/fieldbus.rs`(`SlaveBinding`).

> **잠정** — 객체 번호는 CiA 402(IEC 61800-7-201) · ETG.6010 의 일반 정의를 따랐고, 시간 값은 지금 로봇 SW 의 판정값에서 끌어냈다. 첫 실물 드라이브를 고를 때 공급사 객체 사전 · ESI / EDS · 안전 매뉴얼과 대조해 확정한다. 대표 제품 비교 = [representative_devices_survey.md](representative_devices_survey.md) §2.1 – §2.4.

---

## 1. 구성: 로봇에 보이는 것은 「바퀴 구동기」 하나다

로봇 런타임은 바퀴 구동기를 **`WheelDrive` 하나**로 본다. 틱마다 바퀴 목표(`WheelVelocities` · 바퀴 선속도 m/s 와 조향각 rad)를 내보내고, 바퀴가 실제로 한 것을 같은 꼴로 되읽는다(ADR-098). 드라이브가 몇 대이든 이 하나 뒤에 묶인다.

| 기구학 | 축 | 대표 구성 |
|---|---|---|
| 차동(`Differential`) | 주행 2 | 2 축 드라이브 하나(ZLAC8015D · Delta ASDA-D3) 또는 휠 모듈 둘(iTAS · ROKIT) |
| 단일 조향(`SingleSteer`) | 주행 1 + 조향 1 | 조향 구동 유닛(ArgoDrive + 외장 드라이브 둘) |
| 이중 조향(`DoubleSteer`) | 주행 2 + 조향 2 | 조향 구동 유닛 둘 |
| 메카넘(`Mecanum`) | 주행 4 | 드라이브 넷 또는 2 축 드라이브 둘 |

- 버스는 **EtherCAT(CoE · CiA 402)이 기본**이다. 48 V 급 고급 드라이브가 이 꼴로 모이고, 순수 Rust 마스터(`ethercrab`)를 이미 골랐다(이월 B96). **CANopen(CiA 402)은 보급형**(허브 서보 · 저전압 DC 서보)에 받는다. 제조사 고유 CAN(Curtis · ZAPI 의 견인 컨트롤러)은 프로토콜 문서를 받는 것이 먼저라 이 문서의 범위 밖이다(B2).
- 축 하나하나가 CiA 402 축이다. 2 축 드라이브는 축마다 객체 사전이 따로 있다(CiA 402 의 다축 규칙 · 0x6800 대역).
- 조향 바퀴는 「주행 축 + 조향 축 + 조향 원점 · 스위치」가 한 단위다. `WheelDrive` 가 이미 이 단위다(`steer_switches` 가 조향 드라이브의 디지털 입력 0x60FD 를 읽는다).

## 2. 안전 기능 (로봇 SW 와 무관하게 갖춰야 하는 것)

| 항목 | 요구 | 근거 |
|---|---|---|
| STO(Safe Torque Off) | **필수 · SIL 2 / PL d 이상**(대표 제품은 대개 SIL 3 / PL e) · 안전 입력 두 채널 또는 FSoE | 보호 필드 침범 · E-Stop 이 안전 컨트롤러를 거쳐 STO 로 토크를 끊는다(S1 §2). 최종 방어선 = 로봇의 하드웨어(도메인 원칙) |
| 브레이크 체결 | 토크가 끊기면 브레이크가 체결된다 — 전원 차단 시 체결형 브레이크 + **드라이브 SBC 출력** 또는 안전 컨트롤러의 브레이크 출력 | STO 만으로는 바퀴가 굴러간다(경사 · 관성). SBC 는 브레이크를 먼저 걸고 설정 지연 뒤 STO 로 가는 순서를 드라이브가 지킨다(Synapticon SBC 설명) |
| 정지 범주 | 보호 정지는 SS1(감속 뒤 STO) 또는 STO + 브레이크 중 하나로 정하고, **실제로 서는 감속도가 모델 `brake_decel_mps2` 이상**이어야 한다 | 보호 필드 길이를 이 감속도로 계산한다(S1 §5 · `field_sizing.rs`). 정지가 이보다 느리면 필드가 짧다 |
| 통신 끊김 정지 | 버스가 끊기면 드라이브가 **스스로 선다** — EtherCAT 은 SM 워치독(기본 100 ms) 만료 → SAFE-OP · 출력은 대체값, CANopen 은 하트비트 소비자 만료 → 「통신 중단 반응」(0x6007 = 2 Disable voltage 또는 3 Quick stop) | 로봇 PC 가 멈춰도 바퀴가 마지막 목표로 계속 돌면 안 된다. **0x6007 의 공장 기본값은 제조사마다 다르다**(Kollmorgen 0 = 아무것도 안 함 · Nanotec 1) — 시운전 때 반드시 설정한다 |
| 회생 에너지 | 감속 때 되돌아오는 에너지가 배터리 · 제동 저항으로 빠져 **과전압으로 드라이브가 꺼지지 않는다** | 배터리가 가득 찼거나 BMS 가 충전 전류를 막으면 DC 링크 전압이 오른다. 48 V 계통은 배터리로 받는 것이 기본이고, 못 받으면 60 V 아래에서 동작하는 제동 초퍼를 둔다(SEW · maxon 자료). 드라이브의 최대 전압과 공급 전압 사이에 10 V 쯤 여유를 둔다(maxon 권고) |

## 3. 필수 항목 (없으면 그 드라이브는 쓸 수 없다)

| 항목 | 요구 | 로봇이 쓰는 곳 |
|---|---|---|
| 드라이브 프로파일 | **CiA 402** · EtherCAT 은 ETG.6010(CiA 402 구현 지침) 준수 | 상태기계 하나로 EtherCAT · CANopen 드라이브를 함께 다룬다(S0 §0.2 ③) |
| 상태기계 | 0x6040 Controlword · 0x6041 Statusword(Shutdown · Switch on · Enable operation · Quick stop · Fault reset) | 주행 전에 Operation enabled 로 올리고, 서면 내린다(§6 ③) |
| 운전 모드 | 0x6060 / 0x6061 — **주행 축 = CSV(9)** · **조향 축 = CSP(8)** · CANopen 보급형은 PV(3) · PP(1) 허용 | 런타임이 주는 것은 바퀴 속도와 조향각이다. 가감속 · 저크는 런타임이 이미 다듬어 보낸다(ADR-099) — 동기 모드(CSV · CSP)는 드라이브 안의 프로파일 생성기를 거치지 않는다 |
| 목표 · 실제값 | 0x60FF 목표 속도 · 0x607A 목표 위치 · **0x6064 실제 위치** · 0x606C 실제 속도 | 오도메트리는 **실제 위치의 증분**으로 만든다(§6 ⑤) |
| 고장 보고 | 0x603F Error code · 0x1001 Error register · 고장 상태(Statusword) · 오류 코드표 문서 | 드라이브 고장을 알람으로 낸다(§6 ②) |
| 퀵 스톱 | 0x605A Quick stop option · 0x6085 Quick stop deceleration | SW 정지 요청이 드라이브 안에서 정해진 감속으로 끝난다 |
| 통신 중단 반응 | 0x6007 Abort connection option 을 2 또는 3 으로 설정할 수 있다 | §2 통신 끊김 정지 |
| 주기 교환 | EtherCAT = **DC SYNC0 동기**(사이클 1 – 4 ms 지원) · CANopen = SYNC 기반 PDO(사이클 10 ms 이하) | 런타임 제어 주기 20 ms 보다 빠르게 돈다(§5) |
| PDO 설정 | PRE-OP 에서 SDO 로 PDO 매핑(0x1600 · 0x1A00 · 0x1C12 · 0x1C13)을 쓸 수 있거나, 고정 매핑에 위 객체가 다 들어 있다 | 드라이버가 드라이브 설정 파일로 매핑을 주입한다. 매핑은 대개 전원을 켤 때마다 다시 써야 한다(Synapticon) |
| 조향 스위치 | 조향 축은 디지털 입력 0x60FD(bit 0 = 음 리밋 · bit 1 = 양 리밋 · bit 2 = 원점) | 조향 점검이 엔코더와 모터가 함께 뒤집힌 바퀴를 스위치로 가려낸다(ADR-090 · `steer_check.rs`) |
| 조향 각 기준 | 조향 축은 **절대 각**(절대 엔코더) 또는 기동 때 원점 복귀(0x6098 Homing method · 원점 스위치) | 런타임은 조향각 0 을 「직진」으로 안다. 원점을 모르는 바퀴는 돌리지 않는다(§6 ⑦) |

## 4. 권장 항목 (있으면 기능이 늘어난다)

| 항목 | 있으면 | 없으면 |
|---|---|---|
| STO 상태를 비안전 경로로 보고(예 Synapticon 0x6621 Safety statusword · Kollmorgen 0x345A) | 「안전 정지라서 섰다」와 「드라이브 고장으로 섰다」를 가른다 — 보호 정지 중의 STO 는 알람이 아니라 예상된 상태다 | 안전 컨트롤러 상태(S1 장치)로 미루어 판정 |
| 토크 명령(CST · 0x6071) · 실제 토크(0x6077) | 기동 때 **브레이크 유지 토크 시험**(모델 `brake = "holding_torque"`) — 브레이크를 건 채 토크를 걸어 바퀴가 돌지 않는지 본다 | 그 시험은 기동 때 거절된다(지금 `config.rs` 가 「구동기 포트가 없다」로 거절) |
| 드라이브 · 모터 온도(제조사 객체) | 과열 전에 경고하고 속도를 낮춘다(`MOTOR_OVERHEAT` 코드가 이미 있다) | 과열로 드라이브가 꺼질 때 처음 안다 |
| DC 링크 전압(0x6079) | 회생 과전압 · 배터리 처짐을 미리 본다 | BMS 전압만 본다 |
| 추종 오차(0x60F4 · 창 0x6065) | 바퀴가 목표를 못 따라가면(걸림 · 미끄럼 아닌 과부하) 알린다 | 런타임이 목표와 피드백 차이로 따로 본다 |
| 진단 이력(0x10F3) | 고장 직전 경위를 남긴다 | 0x603F 마지막 하나만 남는다 |
| 브레이크 지연 객체(제조사 객체 · 예 Kollmorgen 브레이크 지연) | 드라이브가 브레이크 체결 · 해제 시간을 지킨다 | 런타임이 브레이크 장치로 따로 순서를 맞춘다(S3) |

## 5. 시간과 주기 (로봇이 기대하는 값)

| 값 | 기본 | 뜻 · 장치에 요구하는 것 |
|---|---|---|
| 제어 주기 | **20 ms**(모델 `[robot] control_interval_ms`) | 런타임이 바퀴 목표를 바꾸는 간격. 드라이브는 그 사이 목표를 그대로 따른다 |
| 버스 주기 | 1 – 4 ms(드라이브가 지원하는 범위 안 · Synapticon 권장 0.25 – 8 ms) | 버스 스레드가 B 코어에서 돌린다(ADR-078 · 이월 B96 의 지터 드릴로 확정) |
| 피드백 지연 | 버스 1 – 2 주기 | ADR-098 D1 이 받아들인 지연. 조향 준비도는 한 틱 전 피드백으로 판정한다 |
| 목표 신선도 기한 | 제어 주기 셋(60 ms) 안 | 제어 스레드가 목표를 새로 쓰지 않으면 버스 쪽이 퀵 스톱으로 바꾼다(§6 ④) |
| 통신 끊김 정지 | SM 워치독 100 ms 이하 · 버스 주기의 열 배 이상 | §2. 드라이브가 스스로 서는 시간 |
| 통신 끊김 알람 | 슬레이브가 교환에서 빠지면 그 슬레이브의 하트비트가 멎는다(`SlaveBinding`) | 드라이브마다 알람 코드 하나(§6 ②) |
| 정지 감속 | 퀵 스톱 감속(0x6085) · SS1 감속 ≥ 모델 `brake_decel_mps2` | §2 정지 범주 |
| 반응 시간 | STO 응답 + 브레이크 체결 시간이 모델 `reaction_s` 안 | S1 §5 의 보호 필드 길이에 들어간다 |

## 6. 지금 런타임 계약과 어긋나는 자리

| # | 자리 | 실물 | 지금 | 갈 곳 |
|---|---|---|---|---|
| ① | 구동기 장치 포트 · 버스 바인딩 | 드라이브는 필드버스 슬레이브다 | `WheelDrive` 는 코어 트레잇이고 제어 스레드 안에서 동기 호출된다. 장치 포트(`probe-device`)와 버스 바인딩(`bus_drive`)이 없다(BMS · 컨택터 · 스캐너 · 브레이크만 있다) | B96 — 드라이브 장치 포트 + `BusSlave` + 제어 스레드 ↔ 버스 스레드 사이의 잠금 없는 칸(목표 쓰기 · 피드백 읽기)을 `WheelDrive` 구현 하나로 |
| ② | 드라이브 상태 · 고장 | 드라이브는 고장 · STO · 과전압 · 과열 · 추종 오차를 낸다 | `WheelDrive` 는 속도 · 각 · 스위치만 돌려준다. 드라이브 고장 · 통신 끊김 알람 코드가 없다 — 고장 난 드라이브는 「목표를 못 따라가는 바퀴」로만 보인다 | B96 — 드라이브 상태를 포트에 싣고 알람(드라이브 고장 · 통신 끊김 · 예상 밖 STO)을 더한다. 무언정지 금지(도메인 원칙) |
| ③ | 활성화 순서 | 주행 전 Operation enabled → 브레이크 해제 → 주행, 선 뒤 브레이크 체결 → 지연 → 비활성. 브레이크가 드라이브 내장이면 드라이브가 순서를 지킨다 | 런타임은 `brake_release_wanted` 로 브레이크 장치에만 요청한다. 드라이브 활성화 단계가 없다(가상 구동기는 늘 켜져 있다) | B96 + S3(브레이크) — 활성화를 `brake_release_wanted` 앞뒤에 묶는다. 브레이크가 드라이브 SBC 로 걸리는 꼴과 따로 있는 브레이크 장치 꼴을 둘 다 받는다 |
| ④ | 제어 주기와 버스 주기 | 드라이브는 1 – 4 ms 마다 목표를 받는다 · 끊기면 스스로 선다 | 제어 20 ms 마다 `drive(target, dt)` 한 번 · 제어 스레드가 멈췄을 때 버스 쪽이 목표를 거두는 장치는 이번 조사에서 찾지 못했다(가상 구동기는 제어 스레드 안에서 돌아 그럴 일이 없다) | B96 — 버스 스레드가 목표의 나이를 보고 기한(§5)을 넘으면 퀵 스톱. 목표는 주기 사이 그대로 두되(계단), 계단이 거슬리면 선형 보간을 그때 판단 |
| ⑤ | 오도메트리 원천 | 엔코더 위치(0x6064)가 원본이고 실제 속도(0x606C)는 드라이브가 거른 값이다 | 포트가 속도(`WheelVelocities`)만 받는다 | 어긋남 아님 — 드라이버가 **위치 증분 ÷ 실제 경과 시간**(DC 시각)으로 속도를 만든다. 0x606C 적분은 쓰지 않는다 |
| ⑥ | 단위 환산 | 드라이브는 엔코더 카운트 · 감속비 · 사용자 단위(0x608F · 0x6091 · 0x60A9)로 말한다 | 모델에 바퀴 반지름 · 감속비 · 엔코더 분해능 칸이 없다(가상 구동기는 m/s 로 바로 돈다) | B96 — 드라이브 설정 파일(축 번호 · 매핑 · 환산 · 방향 부호)을 모델이 가리킨다. S1 의 게이트웨이 비트 매핑 파일과 같은 꼴 |
| ⑦ | 조향 원점 | 인크리멘털 조향 축은 기동 때 원점 복귀가 필요하다 | 기동 절차에 원점 복귀가 없다. 조향 점검은 0 이 직진이라고 믿고 돈다 | 절대 엔코더 조향을 기본으로 권한다(S0 §2.5). 인크리멘털이면 원점 복귀를 기동 자가 검증(ADR-090) 앞에 둔다 — 그때 판단 |
| ⑧ | 회생 · 충전 한계 | BMS 가 충전 전류를 막으면 회생 에너지가 갈 곳이 없다 | BMS 의 충전 허용 전류가 드라이브 쪽으로 가지 않는다 | 장치 선정 몫(§2 회생) — 초퍼가 없는 구성이면 첫 실물 때 BMS 충전 한계와 감속도의 관계를 확인 |
| ⑨ | 브레이크 유지 토크 시험 | 토크 명령으로 시험한다(일부 드라이브는 SBT 를 안전 기능으로 갖는다) | `brake = "holding_torque"` 는 기동 때 거절된다 | B96 이후 — 토크 명령(§4)이 있는 드라이브에서 연다 |

## 7. 공급사에서 받을 자료

- 객체 사전(CiA 402 지원 범위 · 제조사 객체) · **ESI(EtherCAT) 또는 EDS(CANopen)**
- 지원 운전 모드 · 최소 · 최대 버스 주기 · DC 동기 조건
- 오류 코드표(0x603F) · 고장 반응 · 통신 중단 반응(0x6007) 기본값과 바꾸는 법
- 안전 매뉴얼(STO · SBC · SS1 의 인증 등급 · 응답 시간 · 배선) · 안전 인증서
- 브레이크 체결 · 해제 지연 · 브레이크 출력 사양
- 정격 · 최대 전압 · 과전압 차단 문턱 · 제동 초퍼 필요 여부
- 엔코더 종류(절대 · 인크리멘털 · 분해능) · 조향 축 원점 복귀 방법

## 8. 정할 것 (메인을 거쳐 Master 에게)

S0 §0.2 ④ 가 남긴 두 가지다. 둘 다 **첫 실물 드라이브 착수(B96 · B2) 때 정하면 된다** — 지금 정해야 막히는 일은 없다. 판단 자료와 권고는 이렇다.

| 정할 것 | 후보 | 판단 자료 | 권고 |
|---|---|---|---|
| CANopen 스택 | ① `canopen-rs` 0.6.1 사용 ② Probe 안에 최소 마스터를 직접 | `canopen-rs` = 2026-07 생성 · 판 8 개 · 내려받기 765 · 개인 저장소 · `no_std` 우선 · CiA 301(SDO 빠른 · 분할 · PDO · NMT · SYNC · EMCY). 드라이브 마스터가 쓰는 것은 NMT 시작 · SDO 클라이언트(설정) · PDO 송수신 · SYNC 생산 · 하트비트 소비 · EMCY 수신뿐이다 | **② 직접** — 쓰는 부분이 작고, 주기 경로는 TASK-195 규칙(잠금 0 · 할당 0)을 지켜야 하며, 생긴 지 넉 달 된 1 인 crate 를 안전에 닿는 경로에 두기 이르다. `canopen-rs` 는 시험 상대(교차 검증)로 쓴다 |
| CiA 402 상태기계 · ESI 처리 | ① `taktora-cia402` 0.1.5 · `taktora-ethercat-esi` 0.5.3 사용 ② Probe 안에 | 두 crate = 2026-05 – 06 생성 · 같은 개인 저장소 · 내려받기 수백. CiA 402 상태기계는 상태 여덟 · 명령 일곱의 작은 표다. ESI 는 실행 중에 필요 없다 — `ethercrab` 이 슬레이브 EEPROM(SII)을 읽고, 매핑은 PRE-OP 에서 SDO 로 쓴다 | **상태기계 = ② Probe 안**(EtherCAT · CANopen 이 함께 쓰는 필드버스 무관 모듈 하나 · 시험을 우리 규칙으로) · **ESI = 실행 경로에 두지 않는다** — 드라이브 설정 파일을 손으로 쓰고, 필요하면 ESI 에서 그 파일을 만드는 오프라인 도구에 `taktora-ethercat-esi` 를 검토 |

## 관련

- 결정 — ADR-078(PREEMPT_RT · 버스 스레드 · B 코어) · ADR-090(기동 자가 검증 · 조향 점검 · 브레이크 시험) · [ADR-098](../../.cowork/03_design_artifacts/adrs/ADR-098_The_Odometry_Moves_By_What_The_Drives_Report.md)(구동기 경계) · ADR-099(가감속 · 저크) · ADR-006(장치 갱신 주기 = 필드버스 마스터)
- 코드 — `core/probe-robot/src/drive.rs` · `steer_check.rs` · `field_sizing.rs` · `ports/probe-device/src/fieldbus.rs` · `core/probe-runtime/src/fieldbus.rs` · `process.rs`(`bus_*` · `attach_fieldbus`) · `config.rs`(`BrakeTest::HoldingTorque` 거절)
- 조사 — [representative_devices_survey.md](representative_devices_survey.md) §2.1 – §2.5 · §6 · [safety_scanner_requirements.md](safety_scanner_requirements.md)(STO 로 가는 안전 경로) · TASK-249 · 이월 B2 · B96
- 출처 — [ETG.6010 CiA 402 구현 지침](https://www.ethercat.org/de/downloads/downloads_733ABB98E11545EA901D80D9A4CA7F80.htm) · [CiA 402 상태기계 정리(ethercat_driver_ros2)](https://icube-robotics.github.io/ethercat_driver_ros2/developer_guide/cia402_drive.html) · [Synapticon CoE · CiA 402](https://doc.synapticon.com/actilink_s/system_integration/coe_cia_402.html) · [Kollmorgen 0x6007](https://webhelp.kollmorgen.com/studio/Content/Kollmorgen%20Studio/Object%20Dictionary/Abort_connection_option_.htm) · [Nanotec 0x6007](https://en.nanotec.com/products/manual/n5-canopen-en/object_dictionary%2Fod_motion_0x6007.html) · [Beckhoff 워치독 설정](https://infosys.beckhoff.com/content/1033/el72x1/1036979339.html) · [Kollmorgen 0x345A 브레이크 제어](https://webhelp.kollmorgen.com/akd/english/Content/CANopen/Object%20345Ah%20Brake%20Control.htm) · [SEW 회생 운전](https://download.sew-eurodrive.com/download/html/31977715/en-EN/38264130827.html) · [maxon 회생 에너지](https://support.maxongroup.com/hc/en-us/articles/360006243333) · crates.io(2026-11-17 조회: `canopen-rs` · `taktora-cia402` · `taktora-ethercat-esi` · `ethercrab`)
