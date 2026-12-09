# TASK-222 — PIO 단계 타임아웃 알람 · 주행 실패 알람 (ADR-085 §#310)

| 항목 | 값 |
|---|---|
| 상태 | **Done (#519)** — S1 – S9 모두 끝 · S7 = 계약 `89606a0a`(포트 `direct_comm.pause_limit_s` → 프로토콜 본문 사본) · 로봇 Pulse #518 merge `ade11bbd` · 편집기 Lux #520 merge `3f679cec` · 그 전 = S6 드릴 #348 · S5 번역 #452 |
| 담당 | Forge + Sage · 로봇 쪽 = Pulse |
| Milestone | MS-005 · MS-006 |
| Intent | INT-002 · INT-006 |
| 유래 | #310 P16 무언정지 점검 → Master 교정 「PIO 타임아웃은 그 자체가 알람 · 주행 실패는 주행 실패 알람 · 알람은 함께 서고 모두 보고 · 단계마다 코드」 → 권고 T1 – T8 「권고대로」 |
| 관련 | ADR-085 D7 · D9 · §#310 보강(정본) · ADR-079(카탈로그 · Am.10 해제 증거) · P16(`domain_principles.md`) · 근거 표 = [P16_silent_stop_sweep.md](../../03_design_artifacts/design_notes/P16_silent_stop_sweep.md) §0 · B20(콘솔 번역 묶음) |


> **#545 번호 다시 매김 — 끝난 조각까지(Master 「이미 지나간것도 고쳐놓고」)** — 옛 S3b = **S10** · 옛 S3c = **S11** · 옛 S3d = **S12** · 옛 S5a = **S13**. 커밋 메시지 · 세션 로그 · 리뷰 · 요청서는 옛 이름 그대로다(기록).

## 1. 목표

PIO 단계가 시한을 넘으면 그 단계의 알람이 서고, 주행이 실패하면 주행 실패 알람이 선다. 같은 사건의 알람은 서로 가리지 않고 함께
서며, 로봇은 선 알람을 모두 보고한다. 지금은 `PIO_TIMEOUT` 이 「Never raised」이고 주행 실패는 `NavigationFailed` 이벤트뿐이라,
이재 뒤 도크 안 시한(T5)과 물러남 실패(T3)에서 로봇이 알람 없이 `Halted` 로 선다.

## 2. 조각

| # | 내용 | 몫 | 확인 |
|---|---|---|---|
| S1 | 규약 한 번의 실행 16 단계 상한(Solution 저장 때 거절 · `MAX_RUN_STAGES`) | 메인 | ✅ `77238cbf` — 단위 시험(공통 · 갈래 · 표준 본문) · 변이(상한 10 → 표준 본문 검사 실패) |
| S2 | 카탈로그 — `PIO_TIMEOUT_{RECEIVE,DELIVER,CHARGE}_00` – `_15`(옛 `PIO_TIMEOUT` 은 이름만) · `PATH_LEG_UNDRIVABLE` · `PRECISE_LEG_MISSED` · `PATH_DEVIATION` | Pulse | ✅ `45a32629` — 단계 코드 Warning(원인) · `PIO_HALTED_IN_DOCK` Emergency 신설 · 카탈로그 끝에 붙임 · 번호 매기기를 재귀 없는 enum 으로(매크로 재귀 한도 · 번호 불변 시험 통과) |
| S3 | 실행기가 시한을 만난 자리에서 단계 알람을 세우고 해제(T2 – T6 · T8) — 단계 코드 = Warning · 도크 밖에서 신호를 내리면 해제 / 끝날 때 도크 안이면 `PIO_HALTED_IN_DOCK` Emergency · 사람 리셋 / 이재 중은 `PIO_TRANSFER_FAULT` 와 함께(ADR-085 §#310 「등급의 주인」 · Master #309) | Pulse | ✅ `5fa15a8f` — 자리별 여섯 · 안전 루프 · 16 단계 거절 시험 · 변이 다섯 실패 확인 · 알려진 한계 = 실 런타임 결선 통합 시험 없음(S6) |
| S12 | 잠깐 선 알람도 관제에 한 번은 싣는다 — 프레임 사이에 섰다 내려간 알람을 다음 상태 프레임에 한 번 싣는다(도크 밖 단계 코드가 한 안전 주기만 서서 관제에 안 보임 · Master #311 「권고대로」) | Pulse | ✅ `bb7a9918` — 안전 루프가 선 알람을 누적 · 상태 링크가 실제로 발행할 때만 비움 · 브로커 + 로봇 프로세스 끝에서 끝까지 시험 · 변이(누적 안 씀) 5 회 모두 실패 · 남음 = 관제 쪽 서기 · 해제 이벤트(S6) |
| S10 | 신호 없는 받기의 「짐 없음」 = `PAYLOAD_ABSENT_AT_PORT` Warning · 로봇이 진입 노드에 서면 해제(ADR-085 §#310 N2 정정 · Master 「권고대로」) | Pulse | ✅ `9b466b6b` — 진입 전 · 들기 전 두 층 · 안전 루프(서기 · 해제 · 한 주기 · 리셋 · 등급) · 변이 둘 실패 확인 |
| S11 | 설비 pause — 켜지면 `EQUIPMENT_PAUSED` Caution(꺼지면 해제) · 한 번의 pause 가 상한(기본 300 s 잠정)을 넘으면 그 단계의 PIO 타임아웃 알람으로(J3 · Master 「권고대로」) | Pulse | ✅ `54a593b5` — 로봇 상수 `PAUSE_LIMIT_MS` · 넘으면 원인 `EquipmentDelay` · 변이 실패 확인 · 알려진 한계 = drop 가드 `Unpause` 단위 시험 없음(S6) · 물러남 · 신호 내림 대기 중 pause 는 시계를 멈추지 않음(기존 TODO) |
| S4 (가) | 주행 실패 알람(T7) — `LegFault` 를 알람으로 | Pulse | ✅ `8548e56a` — `Kinematics` · `NoTurn` → `PATH_LEG_UNDRIVABLE` · `Missed` → `PRECISE_LEG_MISSED`(둘 다 Emergency · 사람 리셋) · 도킹 진입 `Missed` 도 물러나지 않고 그 자리에 섬 · 변이 실패 확인 |
| S4 (나) | 주행 중 이탈 감시 `PATH_DEVIATION`(선까지 거리 · 헤딩 오차 > 모델 설정 문턱) | Pulse | ✅ 로봇 쪽 `396d6496`(merge `51aaaafd` #313) — #314 Master 「권고대로」 = **전 구간 · 회피 이탈 · 복귀 중엔 감시 멈춤**(`set_avoiding` = 회피 미연결이라 부르는 곳 없음) · 그린 구간과 유지 선 사이는 이탈 아님 · 규칙 없는 구간은 헤딩을 보지 않음 · 문턱 = 계약 전 내장 잠정값(0.5 m · 45°) · `PATH_DEVIATION` Emergency · 사람 리셋. 남음 = 메인 S8(문턱 계약) |
| S8 | ✅ **Done (#317)** — **Pulse `9edd3f01`(merge `e51981d8` #317)**: 잠정값 걷음 · `LegTuning.deviation: Option` · 받은 `deviation` → 추종기 문턱(mm/mrad → m/rad) · 문턱이 없으면 감시하지 않음 · 정하지 않은 칸은 명령 없음(돌던 값 그대로) · 다음 구간부터 적용. **리뷰 003 고침 `c796ac87`(#317)**: 재전송 = 단조 시계 · 15 s 넘게 닿지 않으면 Caution `robot_settings_undelivered` · 로스터에서 빠진 로봇 = 정한 것 없는 설정(빈 해시). 〔#315 메인 몫〕 `7abbb5c5`: 마이그레이션 0105 `robot_models.path_deviation_mm`(> 0) · `heading_deviation_deg`(1 – 180) · 로봇 모델 API · 콘솔 양식(주행 종류만) · 상세 카드 · 승격 검사 `deviation_limits_set`(구성 · 차단 · 배정된 주행 모델에 둘 중 하나라도 없으면 실패 · 팔 = 묻지 않음) · 데모 · 프로토콜 포트 시드(예전 시드도 채움). `8a6e7ec9`: 로스터 `RobotConfig` 칸 둘 · 관제가 °→mrad · conduit `RobotSettings { DeviationLimits }` = InitRobot `robot_settings` + 세대 · SyncRobot `robot_settings` 범위 · 로봇 상태 프레임 `robot_settings_hash` · 관제 = 로스터가 바뀌면 세대를 올리고 인계를 마친 로봇에 보냄 · 로봇이 같은 해시를 보고할 때까지 5 s 간격 재전송(레이아웃 슬롯 보고와 같은 확인 관용구) · 로봇 = 보관 · 보고 · `Orders.settings` 로 내보냄. 〔원래 범위〕 이탈 문턱의 Solution 쪽(#314 Master 「권고대로」 · ADR-085 §#310 T7 · ADR-075 · ADR-088 D1 #314) — 정본 = 로봇 모델 기준정보 칸 둘(선까지 거리 mm · 헤딩 오차 °) · 마이그레이션 0105 · 승격 검사 `deviation_limits_set`(차단) · InitRobot + SyncRobot `robot_settings` 범위(해시 · 통째로) · 콘솔 로봇 모델 화면 입력 | 메인 → Pulse 소비 | 마이그레이션 · 게이트 시험 · conduit 왕복 · 화면 |
| S13 | 관제 충전 알람의 「다시 보냄」 문구 — 로봇이 작업 거절 알람으로 서 있으면 변형 `held`(「로봇 알람이 풀린 뒤」) · J4 | 메인 | ✅ `9db2a2a2` — 관제 시험(변이 = 판정 전체를 거짓 → 실패) · vitest 로캘 셋 |
| S5 | 콘솔 번역 — 새 코드 57 개(`45a32629` 52 · `9b466b6b` `PAYLOAD_ABSENT_AT_PORT` · `54a593b5` `EQUIPMENT_PAUSED` · `0cecf389` `SPEED_HELD_BY_BATTERY_REGEN` #334 · `6916768f` `SPEED_HELD_BY_PAYLOAD` #336 · ADR-099 D7 · `9255d28b` `CHARGER_OUTPUT_NOT_OFF` #402 · ADR-108 D2) · B20 묶음과 함께(콘솔은 아직 로봇 알람 코드를 번역하지 않는다) | Lux | ✅ `a98117ca`(#452) — 로봇 알람 코드 171 개 모두 ko · en · zh(#512 대조) |
| S7 | ✅ **Done #519**(로봇 `ade11bbd` · 편집기 `3f679cec`) — 포트마다 pause 상한 덮어쓰기 `direct_comm.pause_limit_s` — **계약 Done #519 `89606a0a`**(월드 칸 · Solution 검증 0 거절 · IR · 관제가 프로토콜 본문 사본 `ProtocolBody.pause_limit_s` 에 써 넣음 = 설비 · 문 둘 다 · conduit 메시지 그대로 · ADR-085 §설비 일시정지) · **남음** = 로봇이 본문 값을 읽음(없으면 `PAUSE_LIMIT_MS` 300 s · Pulse) · 편집기 칸 + 클라이언트가 `direct_comm` 의 새 키를 버리지 않게(`overlayTypes.ts` `parseDirectComm` · `equipmentPortList.ts` · Lux) | 메인 계약 → Pulse 소비(로봇 TODO 자리 = S11) · Lux 편집기 | 왕복 시험 · 편집기 |
| S6 | 드릴 — 가상 설비로 단계 시한을 일으켜 알람 · 해제 · 보고를 끝에서 끝까지 | 메인 + Pulse | ✅ PIO 단계 시한 드릴 #348(`pio_step_drill.py` · 스택 `-RobotEquipment` 로봇별) — 1회차 T2 도킹 전 · T3 도크 안 이재 전 = 알람 섰다 풀림 · 주문 실패(설비 지연) · 짐 = 출발 포트 PASS / 2회차 T4 이재 중 = 단계 · 이재 결함 · 정지 래치 · 도크 안 정지 넷이 선 채 · 임무 보류 PASS · T6 이재 뒤 진입 노드 = `PIO_TIMEOUT_RECEIVE_09` 섰다 풀림 · 짐 = 로봇 위 보류 PASS (관제 고침 `0215d716` = 한 보고에만 실린 알람을 1 s 붙듦 · T5 = 표준 규약에 그 자리 설비 단계 없음) |
| S9 | ✅ **Done #330 `6eda0348`**(관제 판정 · `/config/drive-stall` · 콘솔 칸 · 로캘 셋 · 확정한 판단 = ADR-085 §#328 「구현 때 확정」) — **주행 정지 감시**(#328 · ADR-085 §#328 · Master 「승인 · 기본 30 초 · 관제 설정에서 수정」) — 이동 작업을 쥔 로봇의 자세가 문턱 동안 진행하지 않으면 관제 알람 `robot_drive_stalled`(Warning) · 진행하거나 작업이 끝나면 해제 · 고장 · 작업 거절 로봇 알람 동안은 제외 · **교통 대기는 센다**(드릴의 정지 둘이 무기한 교통 대기였다 · 사유에 기다리는 구역과 쥔 로봇) · 문턱 = 관제 설정(기본 30 s · 10 – 600 s · 관제 DB) | 메인 | 관제 시험(서기 · 해제 · 제외 둘 · 교통 대기에서 섬 · 설정 반영) · 설정 REST · 콘솔 칸 · 로캘 셋 · 드릴 = TASK-226 S4 스택에서 재현되면 그 자리 |

## 3. 정해진 것 (ADR-085 §#310)

- 흐름 = 타임아웃 → 그 단계의 알람 → 등급대로 처리 → 이벤트(D9 실패 보고)로 오류 보고. 번호 = 실패 보고의 `stage`(공통 단계 뒤 갈래 단계를 이어 센다).
- 이재 전 물러남 · ALL_OFF · 재시도 규칙(D7 · D8)은 그대로다.
- 관제는 로봇 알람 집합을 그대로 받는다 — 새 계약 없음.
- 단계 코드는 원인(Warning)이고 로봇을 세우는 Emergency 는 함께 서는 상태 알람(`PIO_TRANSFER_FAULT` · `PIO_HALTED_IN_DOCK` · 주행 실패 알람)이 맡는다 — 카탈로그 등급은 코드마다 하나이고 단계 번호의 자리는 규약마다 다르다(Master #309). `PIO_HALTED_IN_DOCK` = 「시한이 있었고 끝날 때 도크 안」 전부(Master #311).
