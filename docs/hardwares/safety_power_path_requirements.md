# 안전 경로 요구사항 — 안전 컨트롤러 · 메인 컨택터 · 브레이크

로봇이 서고, 구동 전원을 끊고, 바퀴를 붙잡는 **안전 경로 하나**에 들어가는 장치 — 안전 컨트롤러(안전 PLC) · 메인 컨택터와 프리차지 · 브레이크 — 가 갖춰야 하는 것과 로봇 SW 에 내 주어야 하는 것을 정리한 문서다. 안전 경로 설계 · 장치 선정 · 시운전 때 이 문서를 기준으로 삼는다.

세 장치는 따로 일하지 않는다. **안전 컨트롤러가 E-Stop · 스캐너 · 범퍼 · 리셋 버튼을 입력으로 받아 드라이브 STO · 브레이크 · 메인 컨택터를 한 고리로 끊고**, 로봇 SW 는 그 고리 밖에서 비안전 게이트웨이로 상태를 읽고 요청만 한다(도메인 원칙: 최종 방어선 = 로봇의 하드웨어). 이 문서는 그 고리가 갖춰야 할 최소 조건과 **「드라이버가 채울 수 있도록 장치가 내 주어야 하는 것」**을 정한다. 스캐너 쪽은 [safety_scanner_requirements.md](safety_scanner_requirements.md)(S1), 드라이브의 STO · SBC 는 [servo_drive_requirements.md](servo_drive_requirements.md)(S2)가 정했다. 기준 코드 = `ports/probe-device/src/contactor/`(`ContactorPort`) · `brake/`(`BrakePort`) · `system_panel.rs`(`SystemPanelPort`) · `core/probe-runtime/src/contactor_binding.rs` · `brake_binding.rs`.

> **잠정** — 시간 값은 지금 로봇 SW 의 판정값에서 끌어냈고, 프리차지 문턱 · 리셋 규칙은 2 차 자료(공급사 노트 · 규격 요약)에서 옮겼다. 첫 실물 안전 경로를 설계할 때 적용 규격(ISO 13849-1 · ISO 3691-4) 원문 · 공급사 사양서와 대조해 확정한다. 대표 제품 비교 = [representative_devices_survey.md](representative_devices_survey.md) §2.4 · §3.3 · §3.4.

---

## 1. 구성: 고리 하나, 로봇에 보이는 포트 넷

| 구분 | 장치 · 신호 | 고리에서 하는 일 | 로봇에 보이는 포트 |
|---|---|---|---|
| 입력 | E-Stop · 스캐너 안전 출력 · 범퍼 | 안전 컨트롤러가 받아 정지를 결정 | `ProtectiveStopPort`(S1) |
| 입력 | 리셋 버튼 | 사람이 정지를 푼다 — 안전 컨트롤러의 안전 입력으로 | `SystemPanelPort`(`reset_pressed`) |
| 출력 | 드라이브 STO · SS1 | 토크를 끊는다 | 드라이브 상태(S2 §6 ②) |
| 출력 | 브레이크(드라이브 SBC 또는 안전 컨트롤러 출력) | 바퀴를 붙잡는다 | `BrakePort` |
| 출력 | 메인 컨택터 · 프리차지 | 구동 전원을 끊고, 리셋 뒤 다시 넣는다 | `ContactorPort`(`Main` · `Precharge`) |
| 로봇 자신 | 충전 컨택터 | 충전 순서가 여닫는다 — 안전 고리 밖의 로봇 몫(ADR-079 Am.5) | `ContactorPort`(`Charge`) |

- **안전 컨트롤러가 기본이다.** AMR 은 스캐너 둘 · E-Stop · 범퍼 · 드라이브 둘 이상을 한 고리로 묶어야 하므로, 안전 릴레이를 하나하나 엮는 구성보다 설정형 안전 컨트롤러(SICK Flexi Soft · Pilz PNOZmulti 2 · Banner SC10)가 맞다(S0 §3.4). 로봇 PC 는 그 게이트웨이(Modbus TCP 가 가장 흔함 · EtherCAT 게이트웨이도 있음)로 읽는다.
- 그래서 **한 장치(안전 컨트롤러 게이트웨이)가 포트 넷을 함께 내 주는 꼴이 흔하다** — §6 ① 이 이 자리다.

## 2. 안전 기능 (로봇 SW 와 무관하게 갖춰야 하는 것)

| 항목 | 요구 | 근거 |
|---|---|---|
| 안전 등급 | 안전 컨트롤러 · 고리 전체 **PL d 이상**(S1 의 스캐너와 같은 등급) | AMR 대표 제품이 이 등급이다(S0 §1.1 · §3.4). 적용 규격 원문 대조는 설계 때 |
| 정지 순서 | 정지 요구 → **STO(또는 SS1 감속 뒤 STO) → 브레이크 체결** · E-Stop 은 여기에 **메인 컨택터 차단**까지 | 서는 일은 드라이브가, 붙잡는 일은 브레이크가, 에너지를 끊는 일은 컨택터가 한다. 실제 정지 감속 ≥ 모델 `brake_decel_mps2`(S2 §2) |
| 메인 컨택터는 로봇 SW 가 닫지 않는다 | **안전 컨트롤러가 리셋 뒤 프리차지를 거쳐 닫고, 안전 고리가 연다.** 로봇 SW 는 「끊어 달라」는 요청만 낸다(전체 정지 때 · 시작 시험 때) | 지금 런타임이 그렇게 되어 있다(`contactor_binding.rs`). 로봇 SW 가 늦거나 멈춰도 전원이 다시 들어가지 않는다 |
| 수동 리셋 | 정지를 푸는 것은 **사람이 누르는 리셋 버튼** · 리셋 자체가 움직임을 시작하지 않는다 · 버튼을 눌렀다 놓는 신호 변화로 받는다 · 모든 보호 장치가 정상일 때만 받는다 | ISO 13849-1 리셋 요구(공급사 요약 · 원문 대조는 설계 때). 로봇 SW 는 안전 컨트롤러를 원격으로 리셋하지 않는다 — `ContactorPort::reset_bank`(능력 `REMOTE_RESET`)를 런타임은 부르지 않는다 |
| 브레이크 체결형 | **전원이 끊기면 체결**(스프링 · 영구자석) | 전원 차단 · 케이블 단선 · 컨택터 차단에서도 바퀴를 붙잡는다(S0 §2.4) |
| 컨택터 융착 감지 | 주 컨택터에 **기계적으로 연동된 보조 접점**(미러 접점)이 있고, 안전 컨트롤러가 지령과 대조해 융착이면 다시 넣지 않는다 | 융착된 컨택터는 끊었다고 믿는 전원을 계속 흘린다 |
| 프리차지 | DC 링크 전압이 배터리 전압의 정해진 비율(흔히 **90 %**) 이상이 된 뒤에만 주 컨택터를 넣는다 · 정해진 시간 안에 못 올라가면 멈추고 고장으로 | 드라이브 DC 링크 커패시터의 돌입 전류로 접점이 붙는다. 충전 시간 ≈ RC 시정수의 3 배(95 %) |

## 3. 필수 상태 보고 (없으면 그 구성은 쓸 수 없다)

| 항목 | 로봇이 쓰는 곳 | 포트 · 알람 |
|---|---|---|
| 보고 방식 · 주기 | 상태를 **주기적으로 계속 보고** · 1 s 안에 반드시 한 번 | `CONTACTOR_CONTROLLER_COMM_LOSS` · `BRAKE_CONTROLLER_COMM_LOSS` · `SYSTEM_PANEL_COMM_LOSS` |
| 메인 컨택터 실제 상태(보조 접점 기준) | 끊겼으면 알리고, 시작 시험(`open_request`)에서 열렸는지 본다 | `ContactorState` · `CONTACTOR_MAIN_OPEN` |
| 끊기 요청 받기 | 전체 정지 · 시작 시험 때 로봇이 「끊어 달라」를 낸다 · 요청은 상태로 계속 낸다(가장자리 신호 아님) | `set_desired_state(Main, Open)` |
| 융착 · 지령 불일치 | 다시 넣지 않고 서비스 대기 | `CONTACTOR_WELD_DETECTED`(Critical) · `CONTACTOR_AUX_FEEDBACK_MISMATCH` |
| 프리차지 실패 | 원인을 알린다 | `CONTACTOR_PRECHARGE_TIMEOUT` · `CONTACTOR_PRECHARGE_VOLTAGE_LOW` |
| 브레이크 상태(브레이크마다) | **해제 보고를 받은 뒤에만 주행**한다 · 체결 지령에 체결되지 않으면 전체 정지 | `BrakeState` · `BRAKE_ENGAGE_TIMEOUT`(Critical) · `BRAKE_FAULT` |
| 브레이크 해제 · 체결 요청 받기 | 주행 중 해제 · 서 있으면 체결 · 안전 정지면 언제나 체결 | `set_desired_state` |
| 리셋 버튼 | 사람의 리셋을 본다 — 안전 고리가 받는 그 버튼과 같은 것 | `SystemPanelPort::reset_pressed` |

## 4. 권장 항목 (있으면 기능이 늘어난다)

| 항목 | 있으면 | 없으면 |
|---|---|---|
| **브레이크 해제 확인 스위치**(마이크로스위치 · 근접 센서) | 시작 시험 `brake = "feedback"` · 체결 실패를 바로 안다(`ENGAGE_TIMEOUT`) · 브레이크 해제 시험(IMU 와 함께) | 체결을 지령 + 지연으로 미루어 본다 — 체결 실패를 모른다(§6 ②) |
| 코일 전류 · 온도(브레이크 · 컨택터) | 코일 단선 · 과열을 미리 안다(`BRAKE_FAULT` · `CONTACTOR_COIL_*`) | 동작이 실패할 때 처음 안다 |
| 드라이브별 STO 상태 비트 | 「안전 정지라서 토크가 없다」와 고장을 가른다(S2 §4) | 드라이브 상태로 미루어 판정 |
| 시작 시험 결과 보고(안전 컨트롤러가 컨택터 · 브레이크를 시험) | `main_contactor = "plc"` 의 결과를 로봇이 확인한다 | 지금처럼 「PLC 가 시험한다」고 믿는다(§6 ⑤) |
| 컨택터 투입 횟수 · 제어 전원 전압 | 접점 수명 · 제어 전원 처짐을 관리 | 고장 뒤에 안다 |
| 충전 분리 인터락 | 충전 단자가 붙은 채 주행하지 않는다(`CHARGE_SEPARATION_INTERLOCK`) | 로봇 SW 의 충전 순서만 믿는다 |

## 5. 시간 (로봇이 기대하는 값)

| 값 | 기본 | 뜻 · 장치에 요구하는 것 |
|---|---|---|
| 보고 주기 · 통신 끊김 판정 | 장치 주기 이하 · 1 s | `DEVICE_STALE_MS` |
| 브레이크 체결 시간 | 모델 `reaction_s` 안 | S1 §5 보호 필드 길이에 들어간다 → 공급사 체결 시간을 받는다 |
| 브레이크 해제 시간 | 짧을수록 좋다 | 로봇은 해제 보고 뒤에 출발하므로 출발이 그만큼 늦어진다 |
| 끊기 요청 → 컨택터 열림 | 공급사 값(수십 ms 급) | 넘으면 `CONTACTOR_COMMAND_TIMEOUT` |
| 프리차지 | 시정수의 3 배 안팎 · 시간 초과는 설계값(예 5 s) | 넘으면 `CONTACTOR_PRECHARGE_TIMEOUT` |

## 6. 지금 포트 계약과 어긋나는 자리

| # | 자리 | 실물 | 지금 | 갈 곳 |
|---|---|---|---|---|
| ① | 한 장치 · 여러 포트 | 안전 컨트롤러 게이트웨이 하나가 보호 정지 · 컨택터 · 브레이크 · 리셋 버튼을 함께 낸다 | 필드버스에서는 **슬레이브 하나를 바인딩 하나에만** 묶는다(`attach_fieldbus` 가 같은 슬레이브를 두 번 묶으면 거절). Modbus TCP 로는 포트마다 따로 연결 · 따로 장치 스레드가 되고, 게이트웨이 하나가 죽으면 통신 끊김 알람이 포트 수만큼 뜬다 | 첫 안전 컨트롤러 드라이버(B2) — 슬레이브 하나가 여러 포트를 내는 바인딩, 또는 연결 하나를 여러 포트가 나눠 읽는 꼴. 알람은 「안전 컨트롤러 통신 끊김」 하나로 |
| ② | 스위치 없는 브레이크 | 서보용 · 휠 모듈 내장 브레이크는 해제 확인 스위치가 대개 없다(S0 §2.4) | 런타임은 브레이크가 「해제」를 보고해야 출발하고, 체결 실패는 스위치로만 안다. 스위치 없는 드라이버는 지령 + 지연으로 보고할 수밖에 없고, 시작 시험은 `brake = "none"` 뿐이다 | 브레이크를 실제로 시험하는 길은 `holding_torque`(드라이브 토크 · S2 ⑨) — B96 이후. 그 전까지 스위치 없는 브레이크는 시험되지 않는다는 것을 시운전 기록에 남긴다 |
| ③ | 드라이브가 거는 브레이크(SBC) | 브레이크가 드라이브의 SBC 출력에 물리면 브레이크 상태는 드라이브가 안다 | `BrakePort` 는 따로 있는 브레이크 장치를 전제한다 | ① 과 같은 자리(드라이브 슬레이브 하나가 구동기와 브레이크를 함께 냄) — B96 · S2 ③ |
| ④ | STO 상태 | 안전 컨트롤러 · 드라이브가 STO 를 걸었는지 안다 | 어느 포트에도 STO 칸이 없다 | S2 ② 의 드라이브 상태와 함께(B96) |
| ⑤ | 시작 시험 결과 | 안전 컨트롤러가 컨택터 · 브레이크를 시험할 수 있다 | `main_contactor = "plc"` 는 「PLC 가 시험한다」고 적지만, 컨택터 · 브레이크 포트에 시험 결과 칸이 없다(보호 정지 포트에는 `SelfTest` 가 있다) | 첫 안전 컨트롤러 드라이버 때 — 결과를 받을 칸을 더할지 판단 |
| ⑥ | 리셋 버튼 하나 | 안전 고리의 리셋과 로봇 SW 가 보는 리셋이 **같은 버튼**이어야 두 번 누르지 않는다 | `SystemPanelPort` 는 버튼 하나를 읽는다 · 안전 고리 쪽 배선은 정하지 않았다 | 어긋남 아님 — 설계 조건으로 둔다(버튼 하나 → 안전 입력 + 게이트웨이 비트). 버튼 위치 · 누가 누르는가는 현장 절차라 시운전 때 Master 에게 묻는다 |
| ⑦ | 프리차지 순서 | 안전 컨트롤러(또는 BMS)가 프리차지 → 주 컨택터 순서를 지킨다 | 로봇은 메인 컨택터를 닫지 않으므로 순서를 맡지 않는다 · `Precharge` id 와 실패 알람은 이미 있다 | 어긋남 아님 |

## 7. 공급사에서 받을 자료

- 안전 컨트롤러: 게이트웨이 프로토콜 · 비트 매핑 · 갱신 주기 · 동시 연결 수 · 안전 인증서 · 설정 파일 반출 방법
- 컨택터: 투입 · 개방 시간 · 보조 접점(미러 접점) 사양 · 차단 정격(48 V DC) · 수명
- 프리차지: 저항 · 시정수 · 문턱 · 시간 초과(BMS 가 하는 구성이면 BMS 자료)
- 브레이크: 체결 · 해제 시간 · 유지 토크 · 해제 확인 스위치 유무 · 코일 전압 · 전류 · 수동 해제 방법
- 리셋: 리셋 회로 배선도(안전 입력 · 게이트웨이 비트)

## 관련

- 결정 — ADR-079(알람 등급 · 브레이크 규칙 · Am.5 충전 컨택터) · ADR-090(시작 시험 `[self_test]` · `brake` · `main_contactor` · `main_contactor_reclose`)
- 코드 — `ports/probe-device/src/contactor/` · `brake/` · `system_panel.rs` · `protective_stop/` · `core/probe-runtime/src/contactor_binding.rs` · `brake_binding.rs` · `process.rs`(`attach_fieldbus` · `bus_*`) · `config.rs`(`MainContactorTest` · `ContactorReclose` · `BrakeTest`) · `core/probe-robot/src/alarm.rs`(`CONTACTOR_*` · `BRAKE_*`) · 가상 구현 `plugins/devices/contactors/probe-device-contactor-virtual` · `brakes/probe-device-brake-virtual` · `panels/probe-device-system-panel-virtual`
- 조사 — [representative_devices_survey.md](representative_devices_survey.md) §2.4 · §3.3 · §3.4 · [safety_scanner_requirements.md](safety_scanner_requirements.md) · [servo_drive_requirements.md](servo_drive_requirements.md) · TASK-249 · 이월 B2 · B96
- 출처 — [SICK Flexi Soft 게이트웨이](https://cdn.sick.com/media/docs/8/18/218/operating_instructions_flexi_soft_gateways_hardware_en_im0033218.pdf) · [SICK 게이트웨이 릴리스 노트](https://cdn.sick.com/media/docs/1/31/231/technical_information_flexi_soft_gateways_release_notes_en_im0058231.pdf) · [PLCnext 리셋 요구 요약(ISO 13849-1)](https://engineer.plcnext.help/latest/safetyrequirements_RESET.htm) · [TÜV Rheinland AGV 백서(ISO 3691-4)](https://tuv.com/content-media-files/master-content/services/industrial-services/pdf/tuv-rheinland-automated-guided-vehicle-whitepaper-2021.pdf) · [Gigavac 프리차지 설계 백서](https://www.tti.com/content/dam/ttiinc/manufacturers/gigavac/resources/gigavac-designing-precharge-circuits-evs-whitepaper.pdf) · [48 V 프리차지 순서 예(공급사 블로그 · 2 차)](https://industrialmonitordirect.com/ko/blogs/knowledgebase/electric-motorcycle-48v-wiring-system-design-reference-guide)
