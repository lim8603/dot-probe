# TASK-135 — 이동 중 재계획

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#632)** — 일부는 이미 됨: 막힌 로봇을 다시 내보냄(`reroute_blocked` · #379) · 끈 링크 · 노드를 돌아감 `3030ab0b8`(#496) · 피할 노드 목록 · 진행 추적은 다른 일로 됐다 · 멈춘 로봇을 돌아가기 · 구역을 켜서 막힌 길 = 끝(#632 `92f08d00f` · `e17f400fb`) · 남음 = `RouteReplanned` 이벤트(135-3) |
| Milestone | MS-015 교통 정책 |
| 담당 | Forge · 콘솔 문구 = Lux |
| 근거 | [ADR-103](../../03_design_artifacts/adrs/ADR-103.md) D9 · [ADR-068](../../03_design_artifacts/adrs/ADR-068.md) 결정 6 · 이월 B58 |

## 조각

- **135-1 멈춘 로봇을 돌아가기** — 끝(`92f08d00f`). 규칙 = ADR-103 D9 의 #632 줄. 시험 = `traffic_bench.rs` 의 `a_robot_faulted_on_its_way_is_gone_round` 외 셋.
- **135-2 켜진 구역을 돌아가기** — 끝(`e17f400fb` · 색인 `63a77a8eb`). 규칙 = ADR-068 결정 6 의 개정.
- **135-3 길을 바꾼 이벤트 `RouteReplanned`** — 남음. 까닭 = 막은 로봇 · 멈춘 로봇 · 꺼진 링크 · 켜진 구역 · 문. 콘솔 몫 = 이벤트의 문구, `robot_charge_waiting` 의 `holders` 칸, `robot_passed_switched_off` 의 `variant = zone`(지금 문구는 「꺼진 경로」).

## 확인하지 못한 것

- 돌아가기까지의 10 초(`STOPPED_AFTER_MS`)는 실측한 값이 아니다. 규모 판에서 본다.
- 새 주문은 처음부터 멈춘 로봇을 피해 계획되지 않는다. 그 앞까지 갔다가 돌아간다.
