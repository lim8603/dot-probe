# MS-015 — 교통 정책 (Build)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#367)** — Master 「스케줄은 권고대로」 |
| 단계 | Build |
| Intent | INT-004 |
| 유래 | RSK-013 · Master #233 「리스크가 아니라 관제 정책 논의 · MS 하나가 될 수 있다」 · #365 보류 해제 · #367 Q1 – Q4 결정 |
| 결정 | [ADR-103](../../03_design_artifacts/adrs/ADR-103_Traffic_Holds_Nodes_And_Links_Released_In_A_Window.md) · 논의 자료 = [TASK-134_design.md](../tasks/TASK-134_design.md) §6 · §8 |
| Task | TASK-134(T0 · T1a · T1b · T1c · T3 · T3b · T5) · TASK-135(T4 우회) |

## 조각 (순서 = ADR-103 D7)

| # | 조각 | 끝났다고 말할 조건 | 로봇 쪽(Pulse) |
|---|---|---|---|
| T1a | 창 갱신 — base · horizon · order update · VDA5050 매퍼 `released` · `orderUpdateId` · 교통 집행에서 Pause 걷기 | 로봇이 base 끝에서 서고 갱신으로 이어 달린다(결정론 시험 + 실제 스택) | conduit 계약 창 · 개정 번호 · base 끝 정지 |
| T1b | 노드 · 링크 자원 + 교차로 정책(진입 직전 노드 대기 · 경로 충돌 기준 · 「구역 1 대」 선택 규칙) + 정적 충돌표(`gate_geometry` → `probe-world`) + T0 나머지(대기 그래프 고리 · `TrafficIncident` · 교착 알람) — **T1b-1 Done `801fb76e`(#369)**: 노드 배타(서 있는 노드 · 달리는 링크 · 받고 안 지난 release · 끊기 = 바로 앞 노드) · 설 노드 없이 맞댄 구역 = 한 묶음 · 배정 첫 release 도 | 50 대 시드 재주행에서 이웃 교차로 교착이 없다 | — |
| T1c | 주행 그림자 `drive_shadow` | 따라감 · 엇갈림 · 마주 봄 시나리오 · 틱 보고 `core.shadow` ≤ 5 ms(300 대) | 로컬 경로 선택 칸 |
| T3 | 양보 + 짐 든 로봇 양보 옵션 | 이미 맞선 두 대가 대기 노드로 풀린다 | — |
| T3c | 로봇의 실제 회피 배선(#367 Master 「권고대로」) — MPPI 내비게이터 조립(TASK-032 플러그인) · 인지 출력 입력 · `Avoiding` 전이 · 링크 회피 설정 따름 · 회피 중 로컬 경로 · 배선된 모델만 `obstacle_avoidance` 알림 | 회피 가능한 가상 로봇이 장애물을 비켜 가고, 관제가 그 로봇을 그래프 밖 그림자로 판정한다 | **전부 Pulse** |
| T3b | 링크 회피 전역 · 지역 + 능력 `obstacle_avoidance`(B101 남은 링크 속성과 한 계약) | 승격이 링크 최종값을 싣고 능력 없는 로봇은 정지 | 링크 회피 속성 · 능력 알림 |
| T4 | 우회(TASK-135) | 멈춘 로봇이 길목에 있을 때 다른 길로 간다 | — |
| T5 | 승격 게이트(`evasion_space` · `push_chain_finite` · 회피 방향) · 교차로 시뮬레이션 드릴 | 회피 자리 없는 외길 · 벽 쪽 회피가 승격 전에 걸린다 | — |
| 콘솔 | 옵션 화면(N · 짐 든 로봇 양보 · 전역 회피 · 통행 방향) · 편집기 링크 지역 설정 · 그림자 표시 | 디자인 요청 → 반입 → 구현 | — |
