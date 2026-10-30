# TASK-239 — 작업을 마친 로봇의 대기 노드 이동 · 기종별 대기 자리

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#375) — S1 · S2 Done `8dd637f9` · S3 Done `9ac61338`(재승격 = ⑱-14 기동 때 Pulse)** — Master 「제안대로 진행하자」 · ADR-104 Accepted · 「시작」 · 「진행」 · 다음 = S4(디자인 요청 43 회신 뒤) · S5(⑱-14) |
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

## 3. 진행

- **S1 · S2 Done (#375 · `8dd637f9`)** — 레이아웃 꾸러미(`LayoutNode`)에는 `wait_models` 를 넣지 않음(로봇 주행과 무관 · 꾸러미 해시 불변 · 시험) · 기종 존재 여부는 S3 승격 검사 몫 · 클라이언트 파서가 구역의 모르는 키도 보존(이월 B88 구역 몫) · 자기 기종 노드가 있으면 열린 노드 경로 비용을 구하지 않음 · 빈 노드 없음 = 5 s 뒤 다시(`WAIT_RETRY_MS`). 게이트 = fmt · clippy 둘 · wasm clippy · Solution 650 · 에이전트 190 · 관제 1,019 · 워크스페이스 · tsc · eslint · vitest 543 · 변이(작업 뒤 이동 끄기 · 층 순서 뒤집기). 미확인 = e2e · WSL · 실제 스택(S3 재승격 뒤).
- **S3 Done (#375 · `9ac61338`)** — 승격 검사 `wait_nodes_enough` 기종별(노드 목록 → 구역 목록 합 → 전부 · 상세 코드 `gate.wait_nodes_short_for_model` · 로캘 셋) · 기종 존재 여부는 따로 검사하지 않음(배정되지 않은 · 지워진 기종 id 는 세는 데 영향 없음) · 시드 = 대기 자리마다 그 구역을 맡는 기종의 대리 id(`model_stand_in`) → `seed_reference.py` 가 저장 전에 실제 id 로 바꿈 · 시작 자리 = 자기 구역 첫 빈자리 → 남은 로봇만 증가 경로(옛 시드에서 다른 구역에서 시작하던 다섯이 자기 구역으로 · 28 대가 같은 구역 안에서 몇 칸 밀림) · 50 대 시드 파일 재생성(`orders.json` 바이트 같음 · 오버레이 = 대기 자리 50 곳에 `wait_models` 만 더함) · **재승격은 스택이 필요 → ⑱-14 기동 때 Pulse 가 `seed_reference.py --promote --start`**.
