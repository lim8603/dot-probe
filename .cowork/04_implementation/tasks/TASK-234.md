# TASK-234 — 경로 위 문 통과 (ADR-102)

| 항목 | 값 |
|---|---|
| 상태 | **Done (#528)** — ADR-102 Accepted · S1 계약 `7a73835b` · S2 · S3 Pulse merge `4c909a12` · S4 관제 `25c53999` · `e0ae0ac8` · `69c026c9` · S5 게이트 문 검사 넷 · 번역 `1ff05935` · Pulse 실제 스택 드릴 PASS merge `2ee35c6b`(#360) · **S15 사람 해제 · 문 점유 Done #362**(관제 `972f396e` · 콘솔 `24592489`) · e2e 문 시나리오 = `fleet-monitor.spec.ts` 「a door left open」(`24592489` 에 함께 들어감 · Lux 전체 e2e 218 통과 #527 · #528 대조) · 시드 판정 목록(`LAYOUT_CHECKS`)의 문 검사 = TASK-220 S14 몫 |
| 담당 | Forge + Sage · 로봇 쪽 Pulse |
| Milestone | MS-006 |
| Intent | INT-002 · INT-003 |
| 유래 | 이월 B140(#354) — TASK-220 S14 의 스피드 도어가 첫 소비자 · intake #348 메인 결정 · Pulse 설계안 #356 `session_2026-10-24_009.md` §⑮ · 메인 판정 #355 |
| 관련 | ADR-102 · ADR-085 D1 · §#270 · §#271 · §#310 · §#328 · ADR-088 · ADR-101 · B122 · TASK-220 S14 · TASK-164 |


> **#545 번호 다시 매김 — 끝난 조각까지(Master 「이미 지나간것도 고쳐놓고」)** — 옛 S1b = **S6** · 옛 S3d = **S7** · 옛 S4a = **S8** · 옛 S4b = **S9** · 옛 S4c = **S10** · 옛 S4d = **S11** · 옛 S4e = **S12** · 옛 S5a = **S13** · 옛 S5b = **S14** · 옛 S5c = **S15**. 커밋 메시지 · 세션 로그 · 리뷰 · 요청서는 옛 이름 그대로다(기록).

## 1. 조각

| 조각 | 내용 | 몫 | 상태 |
|---|---|---|---|
| **S1** 계약 | `TaskSpec.doors` · `DoorPass` · `TaskFailed.door` · `DoorLeftOpen` · conduit 계약 버전 3(`ACCEPTED_CONTRACTS = 2..=3`) · 규약 v2 마이그레이션(`0002_*` · `protocols` 판 2 + `protocol_versions`) · IR · RF 쌍둥이 · Solution 저장 검증(문 템플릿 = `pass` 하나뿐 · `pass` 는 문 템플릿에만) · 편집기는 동작 · 역할을 그대로 나름(문만의 일 아님) | 메인 | 진행 #357 |
| **S2** 로봇 실행기 | `StageAction::Pass` · `SignalRole::{DoorOpen, DoorClosed}` · `Plan` 문 실행 · 실행기 자리별 실패 · 취소 · `SimDoor` · `DoorCause` · 시험 12 | Pulse | merge #357 |
| **S3** 로봇 서버 | 경로 나누기 · 거절 사유 · `Working` · 알람 셋(`PIO_TIMEOUT_DOOR_*` · `DOOR_NOT_OPEN_ON_PASS` · `PIO_HALTED_IN_DOOR`) · `DoorLeftOpen` · `DoorWorld` + `PUT/DELETE /world/doors/{equipment_id}/causes/{name}` · 드릴(한 대 · 원인 여섯 · 두 대 차례로) | Pulse | S1 뒤 |
| **S4** 관제 | 경로에 `DoorPass` · 문 구역(한 대) · 닫힌 링크(계약 2 · 매체 없음 — `WorldContext::closed_for`) · 배정 판정 · `door_left_open` · 문 앞 실패 처분 · 취소한 로봇은 `cancelled` 전까지 새 일 없음 확인 | 메인 | **Done #359** — §2 |
| **S5** 게이트 · 마감 | `dock_shape` 문 제외 · 문 검사(폭 · 포트 노드 거리 · 통과 링크 속도) · 콘솔 번역 · ADR-102 구현 기록 | 메인 | **게이트 · 번역 Done #360** `1ff05935` — §3 · Pulse ⑰ 실제 스택 드릴 PASS(merge `2ee35c6b` · waiver 없이 재승격) · 남음 = S15 사람 해제 · 문 점유 표시(디자인 요청 42 회신 뒤) |

- 시드 스피드 도어(RF) · 50 대 주행에서 문 통과 = TASK-220 S14.
- 결정 대기 없음. `door_left_open` 등급 = Warning(AI 판단 · ADR-102 승인에 포함).
- **S5 판단 거리 (Pulse S7 `8afefbfa` 실측 · #359 알림)**: 정밀이 아닌 링크의 조각 끝에서 로봇은 노드 도착 반경(기본 0.2 m)만큼 앞에서 멈춘다(경로 추종기 기존 설계) — 문 뒤 노드 N2(2.0) 대신 1.80 에서 닫힘 요청. `DoorPass.after` 는 「문짝 궤적 밖」 전제 → S5 「포트 노드 거리」 검사가 after 노드의 도착 반경(+ 로봇 반 길이)을 세거나 문 통과 링크를 정밀로 요구한다 · 어느 쪽인지는 메인 S4 · S5 판정(로봇 코드 그대로).
  - **판정 = Master(#359)**: 「멈추는 위치가 문제가 되면 노드 위치만 걸리지 않게 이동하고, 이동으로 인해 다른 노드와 너무 좁아지면 다른 노드들의 간격을 살짝씩 조절 — 실제 사용하는 가장 간단한 해법」 → 문 통과 링크를 정밀로 요구하지 않는다. S5 거리 검사 = **멈추는 자리**(노드에서 도착 반경만큼 앞) + 로봇 반 길이가 문짝 궤적 밖 · 실패 안내 = 노드를 옮긴다 · 시드 생성기(TASK-220 S14)도 같은 규칙으로 노드를 놓고 이웃 간격을 맞춘다.

## 2. S4 관제 구현 (#359 · Master 「그렇게 가자」)

| 조각 | 커밋 | 내용 |
|---|---|---|
| S8 경로 · 닫힌 링크 | `25c53999` | 세계가 문을 규약에서 읽는다(포트 둘 · 다른 노드 · `pass` 규약 · 그 사이 링크 = `DoorSpan` · `ProtocolBody::passes_door`). 로봇이 갈 수 있는 길 = `Reach`(곡선 · 문을 지나는 PIO 모듈 = 계약 3 이상 + 문 규약 매체의 모듈) — `closed_for` · `route_for` · `plan_request` · 서비스 지점 · 배정 비용이 모두 `Reach` 를 받는다. 문 포트가 꺼지면 모든 로봇에게 닫힘. `try_plan_route` 가 경로 위 문을 `DoorPass`(들어오는 쪽 포트 · 그 포트의 규약 · 시한 덮어쓰기 · 무선 주소 · 재시도)로 싣는다 |
| S9 문 구역 | `25c53999` | 문마다 교통 구역 `door:<설비 id>`(두 노드와 그 사이 사각형 · 여유 = max(0.5 m, 도착 반경 × 2)) — 교통(`zones_of` · `first_entered`)만 읽고 설계 구역 목록에는 섞지 않는다 |
| S10 `door_left_open` | `e0ae0ac8` | 스냅샷이 프레임 하나의 보고를 `BRIEF_ALARM_HOLD` 동안 붙듦 → `RobotInput.doors_left_open` · 관제는 (작업, 문)마다 한 번 · Warning · 출처 = 문 설비 · 해제 = 그 문을 지난 작업이 보고 없이 **완료** · 실패한 작업은 문에 대해 말하지 않음 |
| S11 문 앞 실패 처분 | `69c026c9` | `TaskFailed.door.place = before`(취소 아님) + 그 문 없이 목적지에 갈 길이 있으면 → 작업을 같은 로봇에게 다시(`go_again`) · 다음 경로는 그 문을 피함(`door_detours`) · 문 안 · 뒤 실패 또는 우회로 없음 = 지금처럼 실패(미션 실패 · 짐 판정 · 주문 원인). 범위 = 그 작업만(ADR 문구) — 다른 로봇에게 문을 닫지 않는다 |
| S12 취소 대기 | `69c026c9` | **빈틈 확인 → 고침**: 취소하면 세션이 작업을 잊어 로봇이 문을 비우는 동안에도 한가해 보였다(새 일 → 로봇 BUSY 거절). 이제 로봇의 원래 보고(`reported_executing`)가 끝난 작업을 말하면 그 작업으로 판정 → 새 일 없음 · 유예 = 문 규약 시한 합 × (재시도 + 1) + 여유(§#271 관용구) · 넘으면 `robot_task_mismatch`(`ended_kept`) |

- 검증: 관제 스위트 977 / 0(DB) · clippy 두 갈래 0 · 문 시험 열(`door` 아홉 + 취소 대기 하나 · 차단 줄을 빼면 취소 대기 시험이 실패함을 확인).
- **S5 로 넘기는 것**: ① `door_left_open` 콘솔 번역 · 사람 해제(ADR D5 「해제 = 다음 닫힘 확인 **또는 사람**」의 사람 몫 = 콘솔 조작 + 관제 입구) ② 교통 구역 상태(`zone_states`)에 `door:<id>` 가 나온다 — 콘솔이 모르는 구역 id 를 어떻게 보일지 ③ 게이트 문 검사(멈추는 자리 기준 · Master #359 판정) · `dock_shape` 문 제외.
- Pulse ⑰ = 관제 + robot-sim 실제 스택 문 드릴(이 S4 뒤).
- **S5 문 검사 기준 = Master 「권고대로」(#359)**: ① 문 폭 = 설비 타입 `width_mm`(열림 폭) ≥ 지나는 모델의 실은 외곽 폭(여유 없음 · 교행 검사와 같은 꼴) ② 문짝 궤적 = 설비 타입 `depth_mm` — 양쪽 노드의 멈추는 자리(도착 반경만큼 앞) + 로봇 반 길이가 그 깊이 밖 · 실패 안내 = 노드 이동 ③ 통과 링크 = 속도 제한이 적혀 있는지만(값은 현장).

## 3. S5 게이트 · 번역 (#360 · Master 「권고대로 진행하자」)

| 조각 | 내용 |
|---|---|
| S13 문 검사 | `gate_doors.rs` 검사 넷(`door_drawn` · `door_links_speed_limited` = 경로 그래프 · `door_wide_enough` · `door_leaf_clear` = 기하 · 모두 차단 · 문구 코드 일곱) · `dock_shape` 문 포트 제외 · 오버레이 보강 `protocol_template` · 배정 모델의 PIO 모듈(`RobotEnvelope.pio`) · 배치별 설비 타입 치수(`placement_sizes`) · 로캘 ko · en · zh. 규칙 = ADR-102 D7 구현 기록 |
| S14 번역 | 관제 알람 `door_left_open`(값 robot · task · stage) 콘솔 문구 ko · en · zh |
| S15 사람 해제 · 문 점유 | **Done #362**(e2e `24592489` · 전체 e2e 218 통과 #527) `972f396e` · `24592489` · 〔#360〕 **디자인 요청 42**(#360) — 알람 행에 조작을 붙인 선례가 없고 문 구역(`door:<id>`)은 레이아웃 구역이 아니라 지금 화면에 안 나온다(날 id 가 새지는 않음). 관제 입구(사람 해제)는 회신과 함께 |

- 판단: 한 검사에 여러 사유를 담으면 문구 코드 하나로 번역할 수 없어(콘솔은 값을 이어 붙이기만 한다) 규칙마다 검사를 갈랐다. 시드 생성기 판정 목록(`LAYOUT_CHECKS`)에는 넣지 않음 — 시드에 문이 없으면 넷 다 「건너뜀」이고 그 시험은 전부 통과를 요구한다 → TASK-220 S14(시드 스피드 도어)에서 함께.
