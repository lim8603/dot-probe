# TASK-239 — 작업을 마친 로봇의 대기 노드 이동 · 기종별 대기 자리

| 항목 | 값 |
|---|---|
| 상태 | **Planned (#375)** — Master 「제안대로 진행하자」 · ADR-104 Accepted |
| Milestone | MS-015 교통 정책 |
| 담당 | Forge + Lux + Sage |
| 결정 | [ADR-104](../../03_design_artifacts/adrs/ADR-104_A_Robot_Done_With_Its_Work_Goes_To_The_Nearest_Wait_Node_Its_Model_May_Use.md) · ADR-095 · ADR-097 |
| 연결 | TASK-236(TC-07 · TC-09 · TC-10 · TC-11) · TASK-237 시험대(가상 로봇도 이 동작) · TASK-220 시드 · 디자인 요청 43 |

## 1. 목적

일을 마친 로봇이 도크 진입 노드 · 통로 끝에 남지 않고, 자기 공정 근처의 대기 자리로 가게 한다. 50 대 합격 주행(⑱-14)이 현장 기본
거동으로 돌게 하는 선행 작업이다.

## 2. 조각

- **S1 계약 · 데이터** — `RobotConfig.model_id`(Solution 이 InitFleet 에 실음) · 오버레이 노드 · 대기 구역 `wait_models`(Solution 검증 =
  기종 기준정보에 있는 id · 월드 IR → `probe-world` 노드 · 구역) · 현장 옵션 `work.when_done`(`site_policy.rs`).
- **S2 관제** — 허용 기종 판정(노드 → 구역 합 → 전부) · `free_wait_node_where` 에 기종 거름 + 제한 없는 노드로 물러섬 · 작업 뒤 대기
  이동(ADR-104 D2 · 짐 실은 로봇 제외) · 충전 뒤(ADR-095) · 밀기(ADR-097)가 같은 고르기를 씀 · 시험(작업 뒤 이동 · 가는 중 불러오기 ·
  기종 거름 · 노드가 구역보다 먼저 · 허용 노드가 차면 제한 없는 노드 · 없으면 머묾 · `stay` · 짐 실은 로봇 · 옛 Solution = `model_id` 없음).
- **S3 승격 검사 · 시드** — `wait_nodes_enough` 기종별(ADR-104 D6 · 모자란 기종 · 자리 수를 문구에) · 시드 생성기가 셀마다 대기 자리
  묶음의 `wait_models` 를 그 셀 기종으로 채움 · 50 대 시드 재승격.
- **S4 편집기** — 노드 카드 · 대기 구역 카드 「기다릴 수 있는 기종」(여러 노드 한꺼번에) · 디자인 요청 43 회신 뒤.
- **S5 확인** — TASK-237 시험대 가상 로봇에 같은 동작 · ⑱-14 합격 주행에서 일을 마친 로봇의 대기 이동 수 · 가는 중 불러오기 수 ·
  도크 진입 노드에 남은 쉬는 로봇 0.

순서 = S1 → S2 → S3 → ⑱-14 앞. S4 는 시드가 데이터를 쓰므로 ⑱-14 를 막지 않는다.
