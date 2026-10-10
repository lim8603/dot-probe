# TASK-205 — 주문 사이의 짐 기억 · 단위동작 (ADR-035 Amendment 2)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#277)** — S1 Done(`0c38630f`) · S2 · S3a · S3b · S4 Done(#277) · 다음 = S5 문서 · 화면 = 디자인 요청 37 · Master 「권고대로」 · 결정 = [ADR-035 Amendment 2](../../03_design_artifacts/adrs/ADR-035_Payload_Presence_Determination.md)(정본) |
| 담당 | Forge + Sage · 로봇 쪽 검토 = Pulse |
| Milestone | MS-005 · MS-008 |
| Intent | INT-007 |
| 유래 | TASK-203 S2(관제 투입 판정)의 짐 항목이 ADR-037(받기로 끝나는 주문 허용)과 맞부딪힘 → Master #275 「단위동작을 열어 준다」 |
| 관련 | ADR-035 · ADR-037 · ADR-088 D2 · ADR-033 · PROP-007 · TASK-203 S2 · 이월 B26 · B103 |

## 조각

각 조각은 시험 먼저 · 이웃 경계 시험 · 변이 확인.

### S1. 짐 기억 · 완료 보고 · 할당 (A2-1 · A2-2 · A2-3) — ✅ Done (#275 `0c38630f`)
- 결과: `FleetCore.laden` — 미션이 끝날 때(`release_mission` · `release_cancelled_mission`) 마지막으로 끝낸 짐 다루기가 받기면 넣고 놓기면 뺀다(짐 다루기가 없는 미션은 그대로 = 짐을 든 채 이동 · 작업 지시). 사람이 보류를 정리하면 뺀다(정리 = 짐이 로봇 밖). `carrying_robots` 에 합침(충전 · 교체 전 이동 제외) · `gather_robot_views` 에서 제외(지정 주문만 = `allocate_pinned`). 완료 보고 = 마지막 짐 다루기가 받기면 `OnRobot`(`completed_ending`). `judge` = 첫 짐 다루기가 놓기인 미션은 그 전까지 「있음 · 로봇 위」. `try_hold` = 이동 주문도 받기 · 놓기 단계가 있으면 보류 대상. 시험 넷 · 변이 일곱 모두 잡힘 · 관제 스위트 806/0.
- 짐을 든 로봇의 충전 = 가지 않고 알람 `robot_charge_held_laden`(A2-7 · `9e9104d4` — Warning → Danger 15 % → Emergency 8 % · 오르기만).
- 남김: 기억은 휘발(재시작 = S4).
- `FleetCore` 로봇별 짐 기억: 받기 태스크 완료 = 넣음 · 놓기 태스크 완료 = 뺌(이벤트 · 상태 보고의 완료 목록 둘 다). `carrying_robots` 에 합침 → 충전 · 교체 전 이동 제외.
- 완료 보고 · 원장의 짐 위치: 마지막 짐 다루기가 받기면 로봇 위.
- `payload_hold::judge` 첫 구간 가정: 지정 로봇이 짐을 든 채 시작한 미션은 첫 구간에도 「있음」.
- 할당: 짐을 든 로봇은 지정 주문만(`gather_robot_views` · R4 재시도 경로도).
- 시험: 받기만 → 완료 보고 = 로봇 위 · 다음 지정 없는 받기는 다른 로봇 · 충전 안 감 / 지정된 놓기 → 내려놓고 기억 지움 · 다시 지정 없는 일 받음 / 짐을 든 채 지정된 이동 · 작업 지시(작업대 로봇) / 놓기 첫 이동 중 실패 → 예외 대기(실패 아님).

### S2. 로봇 지정 칸 · 놓기 주문의 지정 요구 (A2-4) — ✅ 구현 (#277)
- 결과: `SubmitOrderRequest.robot = 14`(serial · 종류 무관 · 비움 = 관제가 고름) · 포트 `HostOrder.robot` + `pinned_to()`(이동은 `Move.robot` 에 · 그 밖은 주문에 — 콘솔 이동 지정과 같은 자리) · `HostOrder::pinned_robot()` 이 두 자리를 함께 봄 · intake 선-바인딩이 이것을 읽음. admit: 없는 로봇 지정 = `UnknownRobot` 를 이동만이 아니라 모든 종류로 · **첫 받기 · 놓기가 놓기 ∧ 지정 없음 = `DropWithoutRobot`**(proto `REJECTION_DROP_WITHOUT_ROBOT = 14` · 포트 · 관제 미러 · 콘솔 문구 로캘 셋 · order-sim = 분포 밖 거절). 콘솔 `POST /orders` 의 `robot` = 소프트웨어 업데이트 말고 모든 종류(작업양식 포함 · 빈 문자열 = 지정 없음). `interface_contract.md` §3.6 `SubmitOrderRequest` 를 현재 proto 로 맞추고 지정 규칙 문단. 시험 다섯(fleet_core 셋 · gRPC 변환 · 콘솔 변환). 지정 로봇에 짐 기억이 없을 때 = 접수는 받는다(S3 불일치 규칙 몫).
- 미룸(소비자 없음): ⓐ order-sim **예약**의 로봇 지정 — Solution 예약 DB 칸(마이그레이션) · 예약 편집 화면 · `ReservationRule` proto 가 함께 필요하고, 놓기로 시작하는 예약이 없다(데모 예약 넷 = 받기 먼저). 트리거 = 짐 든 로봇 시나리오를 order-sim 으로 돌릴 때 ⓑ 콘솔 작업양식 탭의 로봇 지정 칸(화면 · 서버는 받음).
- `proto/order.proto` `SubmitOrderRequest` 에 로봇 지정 칸(serial) — 주문 종류 무관. `HostOrder` 로 옮기고 `pinned_robot()` 이 두 자리를 함께 본다(콘솔 `Move{robot}` 과 한 규칙).
- 접수: 첫 짐 다루기가 놓기인데 지정이 없으면 새 거절 사유(proto · 원장 · 콘솔 로캘 셋). 지정 로봇이 짐 기억이 없으면? → 접수는 받고 실행 때 S3 불일치 규칙(감지가 있으면 그대로 · 없으면 대기 + 알람) — 착수 때 대조해 확정.
- order-sim 이 칸을 채울 수 있게 · `interface_contract.md` §3.

### S3. 기억 ↔ 감지 불일치 (A2-5 · TASK-203 S2 짐 항목) — S3a ✅ (#277 `71c648c4`) · S3b 는 S4 와 한 조각으로
- **S3a 결과**: `readiness::judge_payload(expected, sensed)` · 사유 `payload_mismatch`(인계 `not_ready`) · 알람 `robot_payload_mismatch`(Warning · `variant` = `unexpected` 관제가 모르는 짐 / `missing` 기억한 짐이 없음 · 로캘 셋 · 둘이 맞으면 스스로 해제). 기대값 = 기억(`laden`) ∨ 로봇에 지정된 시작 전 미션이 놓기로 시작(상위가 짐이 있다고 말함 — 「감지가 있으면 그대로」). 판정하지 않음 = 센서 보고 없음(기억만) · 단계 수행 중(`reported_task`) · 보류 · 진행 중 미션(단계 사이에 센서가 진행을 앞질러 읽는다 — 그 일의 증거가 답한다 · ADR-085). 〔발견 · 고침〕 **지정된 일은 투입 판정을 보지 않았다**(`allocate_pinned` — 계약 판 · 레이아웃 · 시계로 「새 일 불가」인 로봇도 지정 주문은 받음 · 짐 든 로봇은 지정 주문만 받으므로 S3 가 효과를 내려면 필수) → 시작 전 미션은 지정이어도 기다린다 · 예외 = 진행 중 미션(가진 일은 계속) · 소프트웨어 업데이트(계약 판이 다른 로봇을 고치는 길). 시험 일곱(관제 여섯 · 판정 하나) · 변이 N1 – N6 모두 잡힘(N6 은 처음에 놓쳐 시험 추가).
- **S3b(S4 와 함께)**: 사람이 정리하는 조작 = 관제 REST(짐 있음 / 없음 확인) + 감사 — 선례 = 비상정지 걸쇠 원장 표(`ledger.estop_latch` · 덧붙이기만 · 누가 · 마지막 행을 재시작이 읽음). 같은 표가 S4 복원의 원천이 된다(주문 원장의 「로봇 위」만으로는 사람이 정리한 뒤의 재시작이 옛 기억을 되살린다). 감지 능력이 없는 로봇의 기억을 비우는 길도 이것뿐. 화면 칸 = 디자인 요청 대상.
- `readiness` 에 짐 사유: 기억 없음 · 감지 있음 / 기억 있음 · 감지 없음 → 투입 불가 + 알람(로캘 셋). 감지 능력(`payload_presence_detection`)이 없는 로봇은 기억만.
- 사람이 정리하는 조작: 관제 REST(감사 기록) — 기존 예외 대기 정리 관용구. 화면 칸은 그다음(디자인 필요 여부 대조).

### S4. 재시작 복원 (A2-6) — ✅ S3b 와 함께 (#277 `5116aed8`)
- **결과(S3b + S4)**: 관제 마이그레이션 `0014_robot_payload.sql`(덧붙이기만 · 로봇 id · 있음/없음 · 주문 id · 누가 · 언제 · `(robot_id, id DESC)` 색인) · 코어 `PayloadMark`(주문이 끝나 기억이 **실제로 바뀐** 것만 · 받기만 하는 주문 = 있음 · 놓기 · 사람의 보류 정리 = 없음) → 틱 루프 `offer_tick` 이 그 틱의 주문 행과 한 트랜잭션으로(outbox `Payload` · 주문별 재시도 때는 짐 행만 따로) · 원장 없는 관제와 `FleetServer` 는 비움. 복원 = `Ledger::laden_robots`(로봇마다 마지막 행) → `FleetPersistSnapshot.laden` → `FleetCore::restore`. 사람 = `POST /robots/{id}/payload {aboard}`(200 · 202 · 404 · 409 진행 중 / 보류 · 400 · 누가 = 원장 · 200 은 원장이 쥔 뒤) · OpenAPI · `generatedFleet.ts`. 시험 여덟(코어 넷 · 원장 둘 = outbox 직접 + 실제 관제 루프의 받기만 주문 · HTTP 하나 · 스키마 표 목록) · 변이 P1 – P6 모두 잡힘.
- 〔발견 · 고침 `77584eda`〕 **묶이지 않은 미션의 첫 태스크는 그 태스크의 능력만 봤다** — 주행만 하는 로봇이 더 가까우면 받기 미션의 첫 주행을 가져가 미션이 묶이고, 받기는 아무도 못 해 멈췄다(원장 시험을 쓰다 재현 · 코어 시험으로 확인). 이제 첫 태스크의 로봇에게 미션의 남은 태스크 능력 전부를 요구한다(PIO 모듈을 이미 그렇게 했다 · 접수 판정과 같은 규칙). 변이 P7 잡힘.
- 남음: 상태 프레임에 「관제가 기억하는 짐」 칸 · 화면(디자인 요청 37) · 원장 행 보존 정리(행이 쌓이기만 한다 — 주문 보존 정리와 함께 볼 것).
- 원장의 마지막 보고 「로봇 위」 → 기억 복원 · 로봇 감지와 대조(S3 규칙).

### S5. 문서
- `interface_contract.md`(로봇 지정 칸 · 거절 사유 · 짐 위치) · ADR-088 D2 짐 행에 포인터 · TASK-203 S2 짐 항목 닫기.

## 범위 밖
- 짐의 수 · 신원(B26) · 로봇 쪽 수락 판정(Pulse) · 사람 탑승 이동(고객 특수 요청 — 고려하지 않음, Master #275).
