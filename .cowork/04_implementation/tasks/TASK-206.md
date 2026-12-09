# TASK-206 — 로봇 부팅 자가 검증 단계

> **ADR-094 (#301)**: S2 의 도킹 표지 해제 조건(「관제 경로를 끝까지 주행 = 지움」 · `6c474955`)은 **ADR-094 D12 로 정정**됐다(#301 — 지움 = 언도킹이 진입 노드에 닿을 때 또는 표지의 접점에서 출발한 경로가 그 접점을 떠나는 링크를 끝냈을 때). S2 본체는 TASK-221 Pulse 재작성 뒤.

| 항목 | 값 |
|---|---|
| 상태 | **Done (#525)** — S0 – S6 Done · 실기 확인 = 이월 B165 · 〔이력〕 S0 – S11 · S8 Done · **S5 Done(대조 #519 — 진행 단계 칸 = #327 `7fccf764` · 번역 다섯 = 세 언어 · 리셋 직후 = 관제가 초기화 중 · 고장 로봇에 일을 주지 않음 `snapshot.rs` `not_ready`)** · **S12 Done #521**(`bdb554f1` · `10f40a99` · `3000634a`) · **S6 (가) – (라) PASS #522 · #526**(판 1 · 2 · 3 · 3 = 브레이크 재체결 미확인 경고가 첫 출발 뒤 첫 정지에서 사라짐 · merge `f50f37ca`) · **S6 판 4 패널 리셋 왕복 PASS #526**(merge `d7e9a3af`) · 리뷰 2026-12-03 002 R2 · R3 · R5 고침(merge `0e3e0e00` · `e42ad5c7`) |
| 담당 | Forge + Sage · 로봇 쪽 = Pulse |
| Milestone | MS-005 · MS-010 |
| Intent | INT-003 |
| 유래 | Pulse #276 → 메인 전할 말 A-1 · Master 「부팅 자가 검증 단계도 따로 계획 · 메인에서 계획하도록」 |
| 관련 | ADR-079 D3 · D4 · ADR-011 · TASK-204(ADR-079 Am.8 · `initializing` 거절 사유) · TASK-193(관제 부팅 시퀀스 — 이름만 비슷) · Pulse 커밋 `4b84dd61`(`pulse/docking-motion` · develop 미합류) |


> **#545 번호 다시 매김 — 끝난 조각까지(Master 「이미 지나간것도 고쳐놓고」)** — 옛 S1b = **S7** · 옛 S1c = **S8** · 옛 S2a = **S9** · 옛 S2b = **S10** · 옛 S4b = **S11** · 옛 S5b = **S12**. 커밋 메시지 · 세션 로그 · 리뷰 · 요청서는 옛 이름 그대로다(기록).

## 0. 유래

Pulse #276 에서 Critical 고장은 **재기동으로만** 풀기로 정했다(`4b84dd61` — Emergency 하나라도 = `EmergencyStop` · Critical 만 = `Fault` + `CRITICAL_FAULT` 래치 · E-Stop 리셋은 Critical 을 풀지 않는다). ADR-079 D4 표 「Critical 해제 = 점검 · 재시작」과 일치해 ADR 변경은 없었다.

Master 근거(#276): *「SW 는 HW 조치가 어떻게 됐는지 모르니 부팅 때 자가검증 단계를 다시 거치게 하는 것이 최소한의 선택」.* 그런데 그 자가 검증 단계가 로봇 SW 에 없다.

## 1. 있는 것 · 없는 것 (#276 Pulse 조사 · #277 대조)

- **지금 재기동이 하는 일** = 래치 비움 · 장치 다시 읽기 · 초기화(첫 위치 · ADR-011). 초기화 → 준비 사이에 장치 점검 관문이 없다.
- **없다**: 브레이크 체결 시험 · 컨택터 개방(융착) 확인 · 안전 센서 응답 확인 같은 부팅 단계. 이름(`self_test` · `selftest` · 자가 진단)과 동작(브레이크 · 컨택터 시험) 둘 다로 찾았다. 스캐너 스텁 주석에 「self-test failure」라는 낱말이 한 번 나올 뿐 단계는 아니다. 프리차지는 PLC 몫이다.
- **있는 재료**: `SafetyMonitor::report_critical_fault` · `clear_critical_fault`(호출처 없음 · `CRITICAL_FAULT` 래치) · 장치 `DeviceInfo` 연결 상태 · 통신 끊김 알람(Critical · Emergency) · TASK-204 수락 판정의 `initializing` 사유.
- **Critical 코드의 성질**: 대부분 한 순간에만 관측된다(융착 = 열 때만 · 브레이크 체결 시한 = 체결 명령 때만 · BMS 플래그 유지는 펌웨어마다). 그래서 「센서가 풀림 = 원인 해결」을 SW 가 보장하지 못하고, 부팅 때 능동 시험으로 다시 확인할 자리가 필요하다.

## 2. 계획 때 정할 쟁점

1. **무엇을 검증하나** — 브레이크 체결 · 컨택터 융착 · 안전 센서(스캐너 · 범퍼 · 비상 스위치) · BMS · 구동기 응답. 모델마다 장착이 다르므로 장착 능력에서 목록을 만든다.
2. **현장 물리 절차** — 브레이크 체결 시험 중 구동 토크를 거는가 · 컨택터를 열고 닫는 순서 · 사람이 곁에 있어야 하는가. **추론하지 않고 Master 에게 묻는다.**
3. **실패하면** — Critical 유지(재기동 반복 = 같은 시험) · 어떤 실패가 Emergency 인가 · 알람 코드.
4. **순서** — 자가 검증 → 초기화(첫 위치)인가, 병행인가. 첫 위치 찾기에 주행이 필요한 모델과의 관계.
5. **관제가 보는 상태** — 실행 축 `Initializing` 의 하위 단계인가 별도 사유인가(TASK-204 `initializing` · conduit `RobotState.run_state`) · 콘솔 표시.
6. **ADR** — 승격 판단(안전 · 운영 영향이 길다 → ADR-079 Amendment 또는 새 ADR).

## 3. 계획 초안 (#284 · 조사 = 두 트리 읽기 · Master 질문 대기)

**지금 재기동 경로**(`servers/robot/src/main.rs` 기준): 프로세스 시작(새 boot id) → 모델 로드 → `RobotProcess::spawn`(새 `SafetyMonitor` = `critical_fault: false` — **재기동이 Critical 래치를 비우는 실제 메커니즘**, `clear_critical_fault` 호출처는 시험뿐) → 장치 부착(장치마다 비동기 연결 · **기다리지 않는다**) → 하위 축 바인드(`Alive.ready` = `run != Initializing`) → `Initialize` 즉시 송신 → 첫 위치를 찾으면 `Idle`. 장치가 한 번도 응답하지 않아도 첫 위치만 잡히면 `Idle` 이 되고 통신 끊김 알람(**카탈로그 기본 Danger** — §1 의 「Critical · Emergency」는 현장 경험 이야기, 모델 `[alarms]` 로만 올림)만 남는다.

**있는 재료**: 브레이크 `set_desired_state` · `TransitionResult` · `BRAKE_ENGAGE_TIMEOUT`(Critical — 피드백 있는 모델은 기동 직후 「선 동안 체결」에서 체결 실패를 이미 잡는다) · 컨택터 `WELD_DETECTION` 능력 · `CONTACTOR_WELD_DETECTED` · 주 컨택터는 차단 요청만(투입 = PLC) · 스캐너 필드 세트 반송 확인(`SAFETY_FIELD_SET_UNCONFIRMED` — 유일한 능동 명령 + 반송) · BMS 플래그 읽기뿐 · **구동기 포트 없음**(TASK-195 P7). 가상 장치에 고장 주입 없음(스텁의 `inject_*` 는 시험 전용 · 조작 입구 = B99).

**꽂을 자리(권고)** = 제어 스레드의 기동 관문 — `Initialize` 보류 조건을 「첫 위치」에서 「첫 위치 ∧ 자가 검증 판정」으로 넓힌다(ADR-011 「초기화 = 별도 단계」를 잇고, 판정이 실시간 경로 안에 남는다).

| S | 무엇 | 몫 | 검증 |
|---|---|---|---|
| S0 | 설계 · ADR(Master 답 Q1–Q9 반영) · 알람 코드 · 모델 절 `[self_test]` | 메인 · Pulse 검토 | Master 승인 |
| S1 | ✅ **Done (#292 Pulse `e3b5a9a1`)** — 기동 관문 뼈대: 모든 감시 장치의 **첫 응답**을 본다 · 장치마다 첫 응답 시한(드라이버 값 · 기본 60 s · 모델 `first_answer_s`)을 전원이 선 때부터(`power = control | main_contactor`) · 시한 안 = 기다림(통신 끊김 아님) · **시한 초과 = `DEVICE_NO_ANSWER_AT_BOOT`(Critical) → 실행 `Idle` · 고장 `Fault`**(ADR-090 D6-1 — 옛 문구 「초기화에 머물고 알람」 정정) · 안전 루프가 매 주기 다시 세움(리셋 자리) · `[self_test]` 모든 모델 필수 · 못 하는 단계 = 기동 거절 · 모델 최상위 모르는 키 거절 | Pulse | 단위 시험 · 프로세스 수준(연결 안 되는 시험 BMS) |
| S7 | ✅ **Done (#292 Pulse `ce7f15ef` · `fbc88f2e` · `07133f36` · merge #293 `57778cdf` · 리뷰 REQ-063 고침 `7910067c` · `30264937` 함께)** 리셋 두 가지(ADR-090 D6-1) — `SystemPanelPort`(리셋 버튼 눌림 · 지난 주기 값) · 놓을 때 런타임이 단조 시계로 판정 · **짧게 = 알람 리셋**(ADR-079 Am.11 — 언제나 받음 · `clear_estop` 의 Critical 거절 갈래를 걷음 · 원천이 다음 안전 주기에 다시 세움 · 리셋 뒤 첫 주기 결과부터 수락 · 보고 · 누산) · **길게 = 시스템 리셋**(받는 조건 표 · 거절 = 표시등 + 조건 이름 이벤트 · 정해진 종료 코드로 끝남 · 매니페스트 `respawn_exit_codes` · 에이전트 없으면 거절 = ADR-048 Am.9) | Pulse | 단위 시험 · `clear_estop_rejected_when_battery_critical` 을 Am.11 로 고침(리셋 받음 → 한 주기 뒤 다시 섬) · 가상 패널 짧게 / 길게 · 조건 표 칸마다 |
| S8 | ✅ **Done (#435 `16ffe49f`)** — 에이전트 몫(ADR-048 Am.9) — 시스템 리셋 종료 코드는 재기동 옵션 「끔」이어도 다시 띄움(`servers/agent/src/restart.rs` `Off → Leave` 의 예외) · 반복 죽음 창에는 넣지 않음 · #292 계약 = 매니페스트 `respawn_exit_codes` → 환경 변수 `PROBE_RESPAWN_EXIT_CODES`(쉼표 목록)로 넘김 · 로봇 매니페스트에 75(ADR-048 Am.9) | 메인 | 에이전트 스위트 · 옵션 끔 + 그 코드 = 재기동 · 다른 코드 = 그대로 둠 |
| S2 | **✅ Done (#315 merge · Pulse #314)** — S9 `c78d9339` = `brake = "feedback"` 실행(모든 브레이크의 상태 · 해제 스위치가 체결을 보고할 때까지 기동 판정 대기 · 그 전 `ENGAGE_TIMEOUT` = `BRAKE_ENGAGE_TIMEOUT` 불합격 · 가상 브레이크 `stuck_released`) · S10 `422cc5c9` = `brake_release_test` 실행(조건 = 도킹 아님 · 짐 없음 · 필드 비어 있음 · 기울기 ≤ `level_limit_deg` · 정지 요구 없음 → 해제 → 재체결 · 단계마다 5 s · 할 수 없으면 `BRAKE_REENGAGE_UNCONFIRMED` Warning · 짝 조건 = `brake = "feedback"` + `level_limit_deg` + IMU · ADR-090 D3 · D6 #315). 남은 한계 = 실기 브레이크 · IMU 없음 · 5 s 값 잠정 · 짐 센서 없는 모델은 늘 건너뜀. 〔원래 범위〕 브레이크 능동 시험(Q1 · Q2 답대로) · 가상 브레이크 고장 시나리오 · #292 Master 「권고대로」 = 움직이는 단계를 만들 때 **도킹 표지를 지우는 조건**을 더 정한다(도크에서 켜진 로봇이 포트 작업의 언도킹이 아닌 길 — 사람이 밀기 · 일반 주행 — 로 떠나면 표지가 남아 다음 기동마다 움직이는 단계를 건너뜀 = 안전 쪽 오류) · **#299 Master 「권고대로」 · 구현 Pulse `6c474955`(merge 대기)**: 표지의 주인 = 핸드셰이크 한 번이 아니라 로봇 링크(`RobotFeed`) · 해제 = 언도킹 끝 + **관제가 보낸 경로가 끝까지 주행됐을 때**(도중에 떠난 경로는 그대로 · 출발이 아니라 완료) — 도크에서 기동한 로봇 · 언도킹 전에 끝난 핸드셰이크(실패 · 사람 충전 중단 · 끌려감 · 정지) 뒤의 다음 작업이 여기서 지움 · **읽지 못하면 붙어 있음**(데이터 디렉터리 · 표지 확인 오류 → `AssembledRobot::docked_at_start` = 관문이 읽을 값) · 사람이 밀기 · 끌기 = 위치 추정 결선 뒤(보고 포즈 = 명령 속도 오도메트리 · 예정된 구현) · ADR-090 D7 문구 개정 = 메인 | Pulse | 고장 모델 = `Fault` + 코드 · 재기동 = 같은 시험 |
| S3 | ✅ **Done (#315 · Pulse `017c27a9`)** — `main_contactor = "open_request"`(기동 거절 걷음 · `main_contactor_reclose` 필수) · 판정 사슬 `MainOpenCheck` · 처음 열림 = 합격 · 처음 도통 = 차단 요청(`boot_cut`) → 열림 보면 거둠 → PLC · 사람이 다시 붙임 · 2 s(잠정) 도통 = `CONTACTOR_WELD_DETECTED` + 불합격 · 곁가지 = 주 컨택터 뒤 장치의 첫 응답 시한을 마지막으로 붙은 때부터. 변이 13 잡힘 · RT PC 1,784 · Windows 1,798 통과. Pulse 미확인 1 = `fleet_port_work.rs` `a_host_short_of_memory_is_reported_to_the_fleet_and_its_danger_refuses_work` 한 번 실패(재현 안 됨). 〔원래 범위〕 컨택터 시험(Q3 · Q4 답대로 — ADR-079 Am.5 「SW 진단 없음」을 바꿀 수 있다) | Pulse (계약 변경 = 메인) | 같은 방식 |
| S4 | ✅ **Done (#316 · Pulse `641449d0` · `c9d4cac9`)** — `ProtectiveStopPort::self_test()`(기본 `NotReported`) · 능력 `SELF_TEST` · `ProtectiveFieldStatus.self_test` · 새 코드 `SAFETY_SELF_TEST_FAILED`(Critical · SafetySensor · `Failed` = 기동 불합격 · 새 프로세스까지 고정) · BMS · 컨택터 뱅크의 첫 응답 = 첫 프레임(`FirstReport` · 필드버스 슬레이브 `reporting`) · 보호 플래그 = Master #316 (가) 기존 코드 · 카탈로그 등급 그대로 · 개별 보조 접점 값 = 상세(알람 = 뱅크 플래그 · `c9d4cac9`) · 가상 스캐너 `self_test_fails`. 변이 8 잡힘 · Windows 1,778 · RT PC 1,774 통과. 남은 것 = 구동기 점검은 포트가 생길 때(TASK-195 P7). 〔원래 범위〕 안전 센서 · BMS(Q5 · Q9) · 구동기는 포트가 생길 때(P7) · #292 S1 에서 넘어옴 = 보호 플래그 · 스캐너 필드 세트 반송 · 첫 필드 프레임 · BMS 「첫 상태 보고」 발행 시퀀스 · 충전 컨택터 보조 접점 세 값 · `ProtectiveStopPort::self_test` | Pulse | 같은 방식 |
| S11 | ✅ **Done (#322 merge `7bbe0202` · Pulse #323 `19f64285`)** — 새 코드 `SAFETY_SELF_TEST_NO_RESULT` · 모델 `self_test_s` · 가상 `self_test_silent` · ADR-090 D4 구현 기록 · 변이 8 · RT PC 1,878. 〔원래 범위〕 **자체 시험 시한(#322 Master 「권고안 (가)로 가자 · 기본값은 60 s」 · ADR-090 D4 개정)** — `SELF_TEST` 를 선언한 보호 정지 장치마다 결과 시한(드라이버 선언 · 모델 `[[devices]]` 덮어쓰기 · 기본 60 s) · 그 장치의 첫 응답부터 잼 · 결과 전 = 기동 판정 대기(칸 22 단계 = 진행 중 · 경과 / 한도) · 초과 = 새 Critical(장치 이름 · 예 `SAFETY_SELF_TEST_NO_RESULT`) → 불합격 · `Fault` · 새 프로세스까지 · 늦은 `Passed` 로 안 풀림 · 가상 스캐너에 「결과를 내지 않는」 시나리오 | Pulse (장치 계약 칸 = 메인 검토) | 단위 · 프로세스 시험 · 변이 |
| S5 | 계약 · 관제 · 콘솔 — 진행 단계 = `RobotState` 선택 칸 · 새 코드 번역 · 디자인 요청 · #292 받음 = 새 코드 둘의 콘솔 번역(`DEVICE_NO_ANSWER_AT_BOOT` · `ROBOT_DATA_STORE_FAILED` — 로캘 셋) · #292 S7 받음 = `SYSTEM_PANEL_COMM_LOSS`(Danger) 번역 · #316 S4 받음 = `SAFETY_SELF_TEST_FAILED`(Critical) 번역(안내 예 「안전 스캐너(또는 안전 컨트롤러)가 자체 시험 실패를 보고했습니다 — 장치를 점검한 뒤 시스템 리셋하세요」 · B20 묶음) · **#322 S11 받음 = `SAFETY_SELF_TEST_NO_RESULT`(Critical) 번역**(안내 예 「안전 스캐너(또는 안전 컨트롤러)가 시한 안에 자체 시험 결과를 보고하지 않았습니다 — 장치를 점검한 뒤 시스템 리셋하세요」 · B20 묶음) · #315 S2 받음 = `BRAKE_REENGAGE_UNCONFIRMED`(Warning) 번역(안내 예 「부팅 때 브레이크 재체결 시험을 하지 못했습니다 — 첫 출발 · 정지에서 확인되면 사라집니다」 · B20 묶음) · 이벤트 `SystemResetRequested` / `SystemResetRefused{reason}` 를 관제 · 콘솔로 올릴지(지금은 로봇 로그뿐) · **관제 리셋 흐름 = 리셋 직후 보낸 작업은 로봇이 첫 안전 주기 전이라 거절 → 관제는 `fault` 가 풀린 것을 보고 보낸다** | 메인 | conduit · 스냅숏 시험 · vitest · e2e |
| S12 | **✅ Done (#521) — 계약 · 관제 `bdb554f1` · 로봇 발행 Pulse #522 `5035eae8`(merge `10f40a99`) · 번역 Lux #523 `af44b6cd`(merge `3000634a`)** — `RobotState` 칸 32 `system_reset_refusals`(`{seq, reason}` · 한 프레임 · 끊기면 다시 · 이유 = moving · automatic_with_nothing_to_recover · no_agent · 모르는 값 = unknown) · 칸 33 `ending_for_system_reset`(받은 때부터 프로세스 끝까지 매 프레임) · 관제 = 알람이 아니라 타임라인 사건(ADR-079 Am.10) `robot_system_reset_refused`(params `variant` = 이유 · `(robot, boot, seq)` 한 번) · `robot_system_reset`(부팅마다 한 번) · 리셋 뒤 침묵 = `robot_comms_lost` 그대로 + `variant = system_reset`(일을 쥔 `holding` Danger 가 먼저). 계약 판 그대로(추가만) · 생성물 차이 없음. **남은 확인** = 실제 패널 긴 누름 → 관제 타임라인 왕복(S6 드릴) · 번역(Lux · `alarm.message` 의 두 코드 + 변형 넷 + `robot_comms_lost_system_reset`). 근거 = 세션 로그 #521. 〔원래 범위〕 리셋 이벤트 `SystemResetRequested` / `SystemResetRefused{reason}` 를 관제 · 콘솔로 — 사람이 리셋을 눌렀는데 로봇이 거절하면 콘솔엔 고장 알람만 보이고 이유는 로봇 로그뿐(무언정지 원칙의 빈틈 · #519 판단) · 계약 = 메인 · 로봇 발행 = Pulse · 번역 = Lux | 메인 → Pulse · Lux | conduit · vitest |
| S6 | 관제를 거치는 가상 왕복 드릴 · 실기는 장비가 생길 때 — **#522 Pulse 드릴 판 1 · 2 PASS((가) · (나) 두 갈래 · (다)) · #526 판 3 PASS((라)) · #526 판 4 PASS(패널 긴 누름 → 관제 타임라인 왕복 = S12 남은 확인 · 기록 = §6) · 드릴 몫 남음 없음 · 관제 관찰 셋(§6 · 메인)** · #518 Pulse 조사 · 설계(관제 결함 없음 · 기록 = Pulse 세션 로그 #518): (가) 정상 부팅 = 있는 키 + 점검 켠 드릴 모델 toml(스캐너 `self_test_s` 로 진행 단계를 프레임에서 봄) · (나) `DEVICE_NO_ANSWER_AT_BOOT` = 주입 입구 없음 → 「부팅 뒤 N 초 무응답」 키 새로(로봇 · 빨강 먼저) · 시한 안 응답 = 이어 감 · 시한 넘긴 응답 = 풀지 않음(ADR-090 D6-1) 둘 다 봄 · (다) `self_test_fails` · `self_test_silent` 로 됨 · 리셋 = robot-sim 은 시스템 리셋을 거절(다른 로봇까지 내려감) → 드릴은 프로세스 다시 띄우기로 대신 · 관제 → 로봇 리셋 경로는 없음(사람이 로봇에서) · (라) 브레이크 재체결 미확인 = 모델 조합으로 됨 · 관제 배정 막힘은 `block_work_until_tested` 켤 때만. 다음 순서 = ① (나) 입구 키 ② 모델 toml 넷 ③ `boot_check_drill.py`(Redis 이벤트 흐름 판정) ④ 이 PC 스택 판 | Pulse + 메인 | 드릴 기록 |

**쟁점 권고**: ① 목록 = 장착 능력에서 자동 · 수동 점검은 언제나 · 능동 시험은 모델 설정에 장치마다 켬/끔을 **기본값 없이** 적게 한다(Am.3 선례) ③ 시험 불합격 = Critical 래치(재기동 = 같은 시험) · 응답 없음 = 초기화에 머묾 + 알람 · 기동 때 이미 선 E-Stop · 필드 침범은 시험 실패가 아니다(기존 Emergency) · 같은 관측이면 기존 코드 ④ 움직이지 않는 점검은 첫 위치 찾기와 병행 · 움직임이 필요한 단계는 그 뒤 · `Idle` 은 둘 다 끝나야 ⑤ 실행 축 enum 은 늘리지 않는다(시험 중 = `Initializing`) · 실패 = 알람 · 실패하면 `Idle` + 고장 축 `Fault`(거절 사유가 `initializing` 이 아니라 고장 코드가 되고, TASK-208 자동 시작이 1분 대기에 걸리지 않는다) ⑥ 새 ADR 권고(ADR-079 Am.5 의 반전 가능성 · Amendment 여덟) — Q3 · Q4 답이 「PLC · 하드웨어가 이미 한다」면 ADR-079 Am.9 로 충분.

**Master 에게 물을 현장 절차 (답에 따라 설계가 갈린다)**
- Q1 브레이크 체결 시험 때 구동 토크를 거는가 → 걸면 구동기 포트(P7)가 먼저 · 안 걸면 체결 피드백 확인뿐(피드백 없는 모델은 시험할 것이 없다)
- Q2 부팅 때 브레이크를 실제로 풀었다 다시 잡는가 → 그러면 경사 · 짐 · 사람 조건(IMU · B97)이 관문에 든다
- Q3 주 컨택터 융착 — 부팅 때 PLC 에 차단을 요청해 열림을 확인하는가 · 재투입은 리셋 버튼(사람)인가 PLC 자동인가 · PLC 가 자기 기동 시퀀스에서 이미 검사하는가 → 사람 재투입이면 원격 재기동만으로 Critical 이 풀리지 않는다
- Q4 충전 컨택터를 부팅 때 닫았다 여는가 · 충전기 위에서 재기동해도 하는가 → ADR-085 와 엮인다
- Q5 비상 스위치 · 범퍼 · 스캐너를 사람이 눌러 보는가, 안전 컨트롤러가 자체 시험하고 결과만 주는가 → 사람이면 로봇 쪽 사람 입력(B98)이 필요
- Q6 원격 재기동으로 자가 검증을 시작해도 되는가, 사람이 곁에 있어야 하는가 → 「사람 확인」 단계 · 원격 재기동 제한(TASK-208 자동 시작과 겹침)
- Q7 시험 중이나 첫 위치를 찾는 중에 로봇이 움직여도 되는가
- Q8 짐을 실은 채 · 설비 포트 앞 · 크래시 뒤 재기동에서도 같은 시험인가 → 다르면 기동 종류(부팅 식별 `check_boot`)를 관문 입력으로
- Q9 BMS 에 부팅 진단 명령을 내리는가, 플래그 읽기로 충분한가

이웃: TASK-204(거절 순서 불변) · TASK-208(준비 판정 · 부팅 구분) · TASK-207(시험이 브레이크 · 컨택터 작동 횟수를 늘림) · TASK-195 P7 · ADR-085 · B97 · B98 · B99.

## 4. Master 답 (#284 · 한 개씩)

- **Q1 브레이크 시험 토크** — 「로봇 모델마다 다를 것 · 설정이나 옵션으로 처리하고 설정에 따라 행동」. → 모델 설정 칸(예: `[self_test] brake = "none" | "feedback" | "holding_torque"`) · 로봇은 그 값대로만. `holding_torque` 는 구동기 포트(TASK-195 P7) 전에는 기동 때 설정 오류로 거절한다(시험한 척 넘어가지 않는다).
- **Q2 부팅 때 브레이크를 풀었다 잡나** — Master 「IMU 가 있을 때만 옵션을 설정할 수 있게?」 → 권고대로: 「풀었다 잡기」 시험 옵션은 IMU 장착 모델에서만(없이 켜면 기동 때 설정 오류) · 시험 직전 조건 = IMU 수평(범위 = 모델 설정) · 짐 없음 · 안전 필드 비어 있음 · Master 「경사에서는 시험하면 안 되니 기본값은 경고?」 → **기본 = 건너뛰고 경고 · 작업은 받는다** · 현장 옵션 「시험을 마칠 때까지 작업 거절」(기본 꺼짐). Master 「경고는 실제 작업이 잘 되면 자동으로 지워져야」 → **ADR-079 Amendment 10**: 경고 = 「브레이크 재체결 확인되지 않음」 상태 · 해제 증거 = 정상 작업의 첫 출발 · 정지에서 풀림 · 재체결이 제시간 안에 끝남.
- **Q3 주 컨택터 융착 확인 주체** — 「만들어진 로봇마다 다를 것 · Q1 처럼」 → 모델 설정 `main_contactor = "plc"`(PLC 가 검사 · 로봇은 결과만 읽음) `| "open_request"`(로봇이 부팅 때 차단 요청 → 열림 확인 · 다시 붙이기 = `plc_auto | manual_reset` 도 설정) `| "none"`. `manual_reset` 모델은 원격 재기동 뒤 기존 `CONTACTOR_MAIN_OPEN`(Danger · 안내 「리셋 버튼을 눌러 주 컨택터를 붙여 주세요」)에서 서므로 새 알람이 필요 없다 — 자동 시작(TASK-208)이 주행 서버를 띄워도 사람이 리셋할 때까지 작업은 받지 않는다(Am.8 Danger 거절).
- **Q4 충전 컨택터** — Master 「초기 위치를 잡기 전에는 충전기 접점에 닿았는지 모른다(꺼지기 전 마지막 위치로 추정할 뿐) · 충전기 쪽은 충전하러 가서 그때 해도 괜찮지 않나 · 굳이 위험을 감수할 필요는 없다」 → **부팅 때 닫았다 여는 시험은 하지 않는다.** 정상 충전 순서가 곧 시험이다(떼라고 한 뒤에도 도통 = `INTERLOCK_CHARGE_CONTACTOR_CONDUCTING` Emergency · Am.7). 충전 전에는 확인되지 않은 상태가 위험으로 이어지지 않으므로 Am.10 「확인되지 않음」 경고도 두지 않는다. 부팅 때는 수동 점검만 — 열림 명령 상태에서 보조 접점이 열림을 보고하는지(`AUX_FEEDBACK` 능력이 있을 때).
- **Q5 비상 스위치 · 범퍼 · 스캐너** — 「(나) · 수많은 로봇을 사람이 직접 눌러 보는 일은 없다」 → 안전 컨트롤러 · 스캐너의 **자체 시험 결과만 읽는다**. 장치 포트에 자체 시험 결과 칸(통과 · 실패 · 보고 안 함) · 실패 = Critical(재기동 = 다시 판정) · 보고 안 함 = 수동 점검만(경고 없음 — 확인할 길이 없는 것을 경고로 두면 영원히 남는다 · Am.10).
- **Q6 원격 재기동** — 「원격 · 권고대로 · 위에서 설정으로 둔 것은 어느 때든 그 설정을 따른다」 → 자가 검증은 기동 경로(사람 · 관제 · 에이전트 자동 시작)를 가리지 않고 언제나 같은 설정대로 돈다 · 사람 확인 단계 없음 · 브레이크 「풀었다 잡기」의 안전은 Q2 조건(IMU 수평 · 짐 없음 · 안전 필드 비어 있음)이 진다.
- **Q7 시험 · 첫 위치 찾기 중 움직임** — 「주행이 필요한 위치 찾기 모델은 아직 별로 없지만, 로봇청소기처럼 제자리 회전 정도는 안전 센서의 걸림이 없는 걸 확인하고 자동으로」 → 움직이지 않는 점검은 첫 위치 찾기와 병행 · 움직임이 필요한 단계(브레이크 「풀었다 잡기」 · 위치 찾기 움직임)는 움직이지 않는 점검을 모두 통과한 뒤 · 모델 설정 위치 찾기 움직임 = `none`(기본) `| rotate_in_place` · 회전 전 = 안전 필드 비어 있음 · 회전 중 = 안전 필드 평소대로(들어오면 멈추고 비면 이어서) · 시한 = 기존 `LOCALIZATION_INIT_TIMEOUT`(ADR-011). 직선 주행 위치 찾기는 그런 모델이 생길 때.
- **Q8 작업 도중 재기동** — 「짐을 실은 채 죽어서 재시작하는 경우도 간혹 · 이적재하다 죽은 것은 그 이적재 작업은 실패 처리하고 짐 위치에 따라 작업 정리는 사람이 · 권고대로」 → 시험은 언제나 같게(Q6) · 꺼지기 전 마지막 상태가 「도킹 중」이면 움직이는 단계(회전 위치 찾기 · 브레이크 「풀었다 잡기」)를 건너뛰고 Am.10 「확인되지 않음」 경고 · 해제 = 다음 정상 출발 · 정지. 짐 · 작업 정리는 **이미 있는 길**(확인 #284): 관제가 새 부팅으로 돌아온 로봇이 작업을 모르면 「작업을 잃음」으로 판정해 짐이 실려 있을 수 있으면 사람이 정리할 예외 대기, 아니면 실패로 끝내 상위에 보고한다(`servers/fleet/src/fleet_core.rs` `end_unclaimed_mission` · PROP-007 · ADR-051) — TASK-206 이 새로 만들 것 없음. 「꺼지기 전 마지막 상태」를 남기는 자리는 로봇 쪽에 아직 없다(TASK-207 의 로봇 로컬 저장과 같은 자리 · S1 에서 함께).
- **Q9 BMS 부팅 진단** — 「BMS 모델에 따라 다르지만 정상 부팅 · 작동하면 보통은 실시간 상태(SoC · 평균 온도 · 알람 코드 등) 보고만 계속 받고, 문제가 있을 때는 받아온 상태에 알람 코드가 실려 있다」 → **진단 명령 없음** · 부팅 수동 점검 = 첫 상태 보고가 왔고 알람 코드가 깨끗함. BMS 포트에 명령을 더하지 않는다. (Master 「BMS 표준이 없는데 우리가 표준 프로토콜을 만들어 제시?」 → 권고 = 새 외부 표준 대신 BMS 포트 항목을 「BMS 요구 사양」으로 공급사에 제시 · 공개 표준(CANopen CiA 418 · SMBus SBS) 지원 BMS 우선 · 나머지는 드라이버 — Master 결정 대기)
- **현장 사실 (Master #284)** — 「RS 시리얼 통신은 한두 번 데이터가 잘못 들어와도 재요청하면 다시 잘 오기도 해서, 대략 3 번 정도는 재요청하고 알람을 내기도 했다 · 유의」. 확인: `core/probe-runtime/src/device_task.rs` 는 `read()` 가 **한 번만 실패해도** 연결을 끊고 `retry_interval_ms`(1 s) 뒤 다시 붙는다 → 그사이 보고가 1 s(`DEVICE_STALE_MS`) 넘게 끊겨 통신 끊김 알람(로봇 멈춤)이 날 수 있다. 권고(Pulse 몫 · 전달 = Master 경유): `DeviceError::Protocol` · `Timeout` 은 같은 주기 안에서 3 번(장치 설정 값)까지 다시 요청한 뒤 주기 실패로 세고, `Transport` · `NotConnected` 는 지금처럼 다시 연결. 1 s 끊김 판정이 그대로 상한. S1(수동 점검 · 첫 응답)과 같은 자리.
  - **Done (Pulse #286 `a78a2837`)** — `ReconnectConfig::request_retries`(기본 3) · 모델 `[[devices]] request_retries = 0–10`. `Protocol` · `Timeout` 은 같은 주기 안에서 다시 요청하고, `Transport` · `NotConnected` · `InvalidState` 는 곧바로 주기 실패. `read()` · `write()` 둘 다(드라이버 계약: 다시 읽기 전 실패한 응답의 잔여분을 버림 · 다시 쓸 때 보내지 못한 명령을 유지). 다시 요청하는 동안 heartbeat 가 뛰지 않으므로 끊김 알람이 상한. 정정: 주기 실패 뒤의 재연결은 1 s 대기 없이 곧바로다(대기는 connect 실패에만) — 위험은 재연결(포트 다시 열기) 시간과 연결 실패 대기에서 온다. 시험 = `request` 갈래 둘 · 주기 루프 둘(깨진 프레임에 연결 유지 · 네 번 실패하면 재연결) · 변이(재요청 갈래 끔 → 셋 실패). 리눅스 미실행.

## 5. S0 재료 — 로봇 쪽 사실 (Pulse #286 · 읽기 전용 조사 · 핵심 줄 직접 대조)

ADR 이 기댈 사실과, 사실만으로는 정할 수 없어 ADR 이 정할 것을 나눈다. 줄 번호는 `5df6f1e8` 기준.

**꽂을 자리 · 실패 경로**
- 기동 관문 = `control_thread.rs` 명령 루프의 보류 조건(`Initialize` ∧ `!pose.found()` → 버림 · `:583-590`)과 매 tick `wait_for_pose()`(`:632-642` · 정의 `:691-710`). 두 곳의 `found` 를 「첫 위치 ∧ 자가 검증 판정」으로 넓히면 된다. 판정 전달 = `SafetyInputs` 원자(브레이크 `brakes_released` 와 같은 꼴) — 제어 tick 은 `assert_no_alloc` 아래라 원자 하나 읽기가 맞다.
- 실패 → Critical: 새 장치가 필요 없다. 판정자가 원자를 쓰고 → 안전 루프가 Critical 코드를 올리면(`brake_fault` 와 같은 꼴 · `safety_thread.rs:1246`) → 전체 정지 → `runtime.full_stop` → `latch_critical` → 고장 축 `Fault` + `CRITICAL_FAULT`(`runtime.rs:641-658`). 전체 정지라 브레이크 체결 · 주 컨택터 차단 요청이 함께 걸린다. 재기동이 래치를 비우는 것은 새 프로세스의 새 `SafetyMonitor` 이므로 「재기동 = 같은 시험」이 저절로 성립한다.
- **함정**: `stop_and_latch` 는 실행 축이 active(`Navigating · Working · Avoiding`)일 때만 `Idle` 로 내린다(`runtime.rs:671-673` · `state.rs:63-65`). 시험 중(`Initializing`)에 실패하면 실행 축이 `Initializing` 에 남고, 수락 판정은 `run == Initializing` 을 맨 먼저 거절하므로(`admission.rs:56-58`) 사유가 고장 코드가 아니라 `initializing` 이 된다 → §3 ⑤ 「실패 = `Idle` + `Fault`」는 관문이 실패 판정에서도 `initialize()` 를 부르게 ADR 에 명시해야 한다.

**장치별 재료**
- 브레이크: 명령 = `set_desired_state`(접수만 · 완료는 텔레메트리) · `TransitionResult`(`Pending · Completed · TimedOut · Rejected`)는 **런타임이 읽지 않는다** · 피드백 = 능력 `RELEASE_SWITCH_FEEDBACK` + `release_switch_feedback: Option<bool>`. `BRAKE_ENGAGE_TIMEOUT`(Critical)은 드라이버 플래그 → `brake_binding::fault_of` → 안전 루프 경로이고, 바인딩이 선 동안 매 주기 `Engaged` 를 명령하므로 계약을 지키는 피드백 드라이버면 부팅 직후 체결 실패를 이미 잡는다 — **실제 드라이버로는 미확인**(플러그인 = 가상 하나 · 능력 없음 · 고장 주입 없음). → `brake = "feedback"` 판정 = 능력 확인 + `release_switch_feedback == Some(false)`.
- 컨택터: 주 컨택터 차단 요청의 입력은 안전 판정 `main_cut_wanted()` 하나 = **전체 정지일 때만**(`safety_thread.rs:575-582`) → Q3 `open_request` 는 「전체 정지가 아닌 차단 요청」이라는 새 입력(계약 변경 · ADR-079 Am.5 를 바꿈). 충전 컨택터 수동 점검 재료 = 스냅숏 `state == Open ∧ aux_feedback_matches == Some(true)` — 그런데 안전 스레드로 가는 요약은 `any_aux_mismatch: bool` 뿐이라 「일치 확인됨」과 「보고 안 함」을 가르지 못한다 → 장치 스레드 안에서 판정하거나 요약에 칸을 더한다.
- 안전 센서(Q5): `ProtectiveStopPort` 에 자체 시험 칸이 **없다**(이름 · health · flags · 능력으로 확인). 공통 `health()` 는 런타임이 읽지 않는다. 최소안 = 기본 구현 메서드 `self_test() -> SelfTest { Passed | Failed | NotReported }`(기본 `NotReported` → 기존 드라이버 무변경) + 능력 비트 `SELF_TEST` + 요약 `ProtectiveFieldStatus` 한 칸.
- BMS(Q9): 「깨끗함」 = `protection_flags.is_empty()` 로 판정 가능. 「첫 상태 보고」는 깨끗한 판정 수단이 없다(heartbeat 는 텔레메트리 없이도 뛰고 · 방송 채널에 발행 횟수 없음 · `timestamp_ms == 0` 대용은 약함) → 발행 시퀀스 같은 표식 하나가 필요(작은 런타임 변경).
- IMU(Q2): 포트는 있으나 부착 경로 · 플러그인 · 팩토리 종류가 없다(`control_thread.rs` 위치 찾기 입력 `imu: None`). 「IMU 장착 모델에서만」 검증의 근거인 「장착 IMU」 개념이 아직 없다 → S2 「풀었다 잡기」의 선행 작업 = IMU 부착.
- 제자리 회전(Q7): 회전 경로가 없다 — 움직임 명령은 `StartNavigation` 하나이고 `can_dispatch()` 가 `Initializing` 을 거절한다 · 위치 찾기 입력도 비어 있다(오도메트리만 · `scan: None` · `imu: None`). 「안전 필드 비어 있음」은 `field_status()` 로 볼 수 있으나 `UNKNOWN` 도 비어 있음으로 읽히므로 첫 프레임 확인을 함께. → `rotate_in_place` = 기동 중 허용 움직임 + 위치 찾기 배선 + 회전 필드 세트가 함께 필요한 예정된 구현.
- 마지막 상태(Q8): 로봇 서버에 영속 저장이 없고(파일 쓰기 = 진단 tick 보고서뿐), 로봇 `Boot` 는 프로세스마다 새 UUID 라 호스트 재부팅 여부도 모른다(`check_boot` 는 에이전트만). 기존 SQLite 정비 어댑터 · `attach_maintenance` 는 있으나 호출처 = 시험뿐 → TASK-207 S1 의 저장소에 얹는 것이 신설이 아니라 연결.

**모델 설정 `[self_test]`**
- Am.3 「기본값 없음」의 선례는 serde 필수 필드다(`SafetyFieldsSection` · 빠지면 `ConfigError::Parse`). 다만 절 자체는 `Option` — 「절이 있으면 다 적는다」이지 「절이 반드시 있다」가 아니다. 능력 교차 검증(구동기 포트 없는 `holding_torque` · IMU 없는 「풀었다 잡기」 거절)은 `from_toml_str` 의 의미 검증 자리에.
- 하위 절 다수는 `deny_unknown_fields` 이지만 **최상위 `ModelConfig` 는 아니다** → `[self_tset]` 같은 오타 절은 조용히 무시된다. 확인(#286): 저장소 모델 파일 6 개의 최상위 키 9 종이 모두 `ModelConfig` 필드 → 최상위에 `deny_unknown_fields` 를 붙여도 저장소 안 파일은 깨지지 않는다(시험 코드 안 문자열 모델 · 현장 파일은 미대조).

**ADR 이 정할 것 (사실만으로 못 정함)**
1. 실패 판정 때 실행 축 — `Idle` + `Fault` 로 놓아준다(§3 ⑤ 권고)는 것을 관문 동작으로 명시.
2. 판정자 위치 — 안전 루프가 코드를 올리고 제어 루프는 원자만 읽는가, 비실시간 조정자를 두는가.
3. `[self_test]` 강제 수준 — 절 필수 / 최상위 `deny_unknown_fields`(위 대조로 저장소 영향 없음).
4. 주 컨택터 `open_request` 의 새 입력(Am.5 변경) — Q3 이 `plc` · `none` 만 쓰는 현장이면 미룰 수 있다.
5. 안전 센서 자체 시험 칸의 모양 · 능력 비트 · 실패 코드 이름 · 등급.
6. BMS 「첫 보고」 표식.
7. 브레이크 `feedback` 판정에 `TransitionResult` 를 쓸지 · 피드백 없는 모델 = 「시험할 것 없음」 확정.
8. IMU 부착 · 수평 문턱 · `rotate_in_place` 범위(위치 찾기 배선이 먼저).
9. 마지막 상태의 저장 매체 · 기록 시점(도킹 단계 진입 때 쓰고 정상 종료 때 지움 등) · 비정상 종료 판정.

미확인: 실제 브레이크 · 컨택터 · 스캐너 드라이버가 계약대로 플래그를 내는지(가상뿐) · `reflector` 위치 찾기가 스캔 없이 첫 위치를 찾는지.

## 6. S6 드릴 기록 (Pulse #522 · 2026-12-02)

관제를 거치는 가상 왕복 드릴이다. 주입 키는 `c9e8bcfa`(모델 키 `silent_at_boot_s`, 가상 장치만, 1 – 600 s)이고, 모델은 `deploy/robot-sim/boot-*.toml` 넷, 판정 스크립트는 `deploy/drills/boot_check_drill.py`(Redis `probe:fleet:events` 프레임)이다. 스택은 rt worktree 에서 `-Conduit -Plaintext -NoPatrol -NoBuild -SwInstanceId <dev-robot-cells 관제 설치본>` 으로 띄웠고, 판마다 스택을 다시 띄운 직후 드릴을 돌렸다. 주문은 셀마다 하나(`drill-pallet`)이고, 드릴이 끝날 때 취소한다.

| 판 | 로봇 · 모델 | 관제에서 본 것 | 판정 |
|---|---|---|---|
| 1 | CONDUIT-01 `boot-normal`(스캐너 자체 시험 통과) | 점검 단계 `FirstPose` · `DevicesAnswer` · `SafetySelfTest` 모두 Passed → 시작 끝 → 1.1 s 에 일 받음 · 시작 중 일 0 | PASS |
| 1 | CONDUIT-02 `boot-slow-device`(배터리 45 s 무응답 · 시한 90 s) | 44 s 동안 `DevicesAnswer` = Running · `waiting_for = [battery_main]` · 알람 없음 · 일 없음 → 배터리가 답한 순간 시작 끝 · 같은 프레임 묶음에서 일 받음 | PASS |
| 2 | CONDUIT-01 `boot-dead-device`(배터리 20 s 무응답 · 시한 8 s) | 5.3 s 에 `DEVICE_NO_ANSWER_AT_BOOT` + `CRITICAL_FAULT` · 상태 Fault · 20 s 의 늦은 응답 뒤에도 알람이 서 있음 · 일 0 | PASS |
| 2 | CONDUIT-02 `boot-self-test-fails`(스캐너 자체 시험 실패) | `SafetySelfTest` = Failed · `SAFETY_SELF_TEST_FAILED` + `CRITICAL_FAULT` · 상태 Fault · 일 0 | PASS |
| 3 (#526) | CONDUIT-01 `boot-brake-unconfirmed`(브레이크 스위치 · IMU · 풀림 시험 켬 · 적재 센서 없음) | 시작 점검 `BrakeReleaseTest` = Unconfirmed + `BRAKE_REENGAGE_UNCONFIRMED`(Warning · 관제 sim 2.6 s 올림) · 상태 Ready · 시작 끝 → 1.3 s 에 N1 → CH 이동 주문 받음 → 11.3 s 출발 → 42.8 s CH 에 멈춤 = 그 프레임에 단계 Passed → 44.0 s 경고 사라짐(관제 `AlarmCleared` sim 49.2 s) · 끝까지 다시 서지 않음 | PASS |
| 3 (#526) | CONDUIT-02 `boot-brake-tested`(같은 로봇 + 적재 센서 있는 컨베이어) | 시작 중 `BrakeReleaseTest` Running → Passed(풀었다 다시 잡음 · 로봇 로그 「passed」) · 경고 없음 · 고장 없음 | PASS |
| 4 (#526) | CONDUIT-02 `panel-reset`(robot-sim · 긴 누름 2 s) · 정지 · 자동 운전 · 복구할 고장 없음 | 3 s 누름 → 관제 타임라인 `robot_system_reset_refused` `variant = automatic_with_nothing_to_recover` 한 번(sim 14.0 s) | PASS |
| 4 (#526) | CONDUIT-02 · N3 → CH 이동 중 | 3 s 누름 → `robot_system_reset_refused` `variant = moving` 한 번(sim 24.4 s) | PASS |
| 4 (#526) | CONDUIT-01 `panel-reset-boot`(단독 robot-server · `PROBE_RESPAWN_EXIT_CODES=75` · 시작 중에 모델이 20 s 부터 3 s 누름) | 리셋 받음(09:46:26.021) → 144 ms 뒤 종료 코드 75 · 「종료 프레임 없이 끝남」 경고 없음 → 관제 `robot_system_reset` 한 번(sim 33.4 s) → 10 s 뒤 `robot_comms_lost` Warning `variant = system_reset`(sim 43.4 s · 「재시작 중」 문구) · 거절 기록 없음 | PASS |

- (나) 의 규칙은 코드대로 판정했다. 첫 응답 시한 안에서는 알람 없이 대기하고(초기화에 머묾), 시한을 넘기면 알람과 고장이 서며 늦은 응답으로는 풀리지 않는다(ADR-090 D6-1). 지시문의 「머무는 동안 알람」과는 다르다.
- (다) 의 「리셋 → 같은 시험 다시」는 새 프로세스로 대신했다(robot-sim 은 시스템 리셋을 거절한다). 판 2 를 다시 띄우면 같은 시험이 다시 돌고 같은 결과가 나왔다.
- (라) 는 판 3(#526 · 2026-12-03)에서 봤다. 모델 = `deploy/robot-sim/boot-brake-*.toml` 둘(`virtual_safety_fields` 꼴 + 배터리 · 위치 찾기 · IMU, 차이는 컨베이어 하나) · 주문 = 이재 없는 이동(`ORDER_KIND_MOVE` · CONDUIT-01 지정 · N1 → `CH`). 경고는 출발이 아니라 **첫 출발 뒤 첫 정지**에서 사라진다(풀림은 출발 때 보이고 다시 잡힘은 정지 때 보임 · 알람 정의 「the first drive away and stop」과 같다). 경고가 선 동안에도 일을 받는다(`block_work_until_tested` 끈 모델 · 켠 모델의 배정 막힘은 이 판에서 보지 않음).
- 판 4(#526 · 2026-12-03 · `deploy/drills/panel_reset_drill.py`)는 S12 의 남은 확인인 「패널 긴 누름 → 관제 타임라인 왕복」이다. robot-sim 은 한 프로세스에 여러 로봇이 돌아 시스템 리셋을 agent 없음으로 늘 거절하므로(`restarted_on_reset: false`), 받는 장면 (3) 은 스택이 첫 로봇을 robot-sim 에서 빼고(`run-local-stack.ps1 -FirstRobotOutside` · 관제 목록에는 남음) 드릴이 단독 robot-server 로 띄워 봤다(드릴이 agent 노릇 · 다시 띄우지는 않음). 이를 위한 로봇 쪽 드릴 입구 둘 = robot-sim `POST /robots/{id}/reset?held_s=`(0 초과 60 이하 · 없으면 짧은 누름) · 가상 패널 모델 키 `reset_held_from_s`(0 – 600) · `reset_held_for_s`(1 – 60)(둘 함께 · 가상 패널만). 이동은 판 3 처럼 `-CurveDrill` 의 `CH` 로.
- 판 4 는 리뷰 002 R2 고침(`56d1542d` · 종료 프레임을 브로커가 받은 뒤 종료)을 실제 경로에서 처음 지났다: 리셋 → 종료가 144 ms 이고 1 s 상한 경고가 없었다.
- 판 3 의 곁 관찰(결함 아님): CONDUIT-01 이 달리는 동안 `SPEED_HELD_BY_PAYLOAD` 가 섰다 = 적재 센서가 없으면 「모름 = 실은 것」(ADR-099)이라 짐 실은 감속으로 크리프까지 눌림(11.2 m 를 31.5 s). `robot_capability_missing` 은 솔루션 명단이 주는 능력(`load_handling` · `pio_rf` 등)을 드릴 모델이 안 알려서 선다(드릴 모델 탓 · 일 없는 이동에는 무관). 배터리 첫 응답 때 `robot_soc_fell` 은 관찰 ② 그대로 다시 봤다.
- 판 3 의 자리: 지금 dev-robot-cells 는 `-CurveDrill` seed 가 들어간 판이라 N1 에서 링크 하나로 가는 일반 노드 `CH` 가 있다(기본 seed 는 N1 · N3 뿐이고 이동은 도크로 갈 수 없다 · ADR-094). 첫 시도는 CONDUIT-01 을 링크 가운데 (14, 20) 에 동쪽을 보게 세웠는데, 관제가 `robot_stranded_on_link`(링크 방향을 보지 않고 링크 위에 섬 · 링크 중간에서 돌지 않음)로 배정하지 않았다 = 관제 설계대로.
- 드릴 도구 고침(#526): ① `boot_check_drill.py` 가 이벤트 흐름의 알람 · 주문 · 임무 기록을 「알람 없는 프레임」으로 읽어 서 있는 알람을 비웠다 → 프레임(`robots` 칸)만 읽음(판 1 · 2 의 「끝에 서 있음」 판정도 이 길을 썼다 · 다시 돌리지 않음) ② `run-local-stack.ps1` 이 `-RobotModels` 모델 하나(또는 `-Fork`)를 글자 하나로 읽어 기동이 깨짐 → `@()` ③ 같은 스크립트의 요약 줄이 실제 모델 대신 `dev-amr.toml` 을 찍음 → 고른 모델로.
- 판 3 준비: Forge 허락으로 BATT-300 을 stop(곧바로 `Stopping` 이었다가 confirm-stop 전인 17:58:49 에 `Stopped` 가 됨 · 까닭 미확인 · 뒤의 confirm-stop 은 409) · dev-robot-cells start(Running(Live) 로 둠).
- 관제 쪽 관찰(메인 몫 · 결함인지는 판정하지 않음): ① 로봇이 시작 중(`run_state` = Initializing)인 44 s 동안 프레임의 `status` 는 `Ready` 였다(`not_ready` 는 일을 주지 않았다 · 콘솔이 이 칸을 쓰면 시작 중 로봇이 「준비」로 보인다). ② 배터리가 처음 답하는 순간 관제 알람 `robot_soc_fell` 이 섰다(판 1 · 판 2 모두). ③ 개발 스택의 관제는 graceful 멈춤 확인을 Solution 에 올리지 않아 솔루션이 `Stopping` 에 머문다(BATT-300 · dev-robot-cells 모두 `confirm-stop` 으로 넘김 · Forge 허락).
- 드릴 준비 중 함정: 스택을 주문 도중 내리면 그 임무가 「운반물을 실었을 수도 있음」으로 묶여 다음 판의 로봇을 붙잡는다. 그래서 드릴은 묶인 임무가 있으면 멈추고, 끝날 때 자기 주문을 취소한 뒤 끝날 때까지 기다린다.
