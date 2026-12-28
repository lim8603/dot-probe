# TASK-135 — 이동 중 재계획

| 항목 | 값 |
|---|---|
| 상태 | **Done (#634)** — 일부는 이미 됨: 막힌 로봇을 다시 내보냄(`reroute_blocked` · #379) · 끈 링크 · 노드를 돌아감 `6a1a5610c`(#496) · 피할 노드 목록 · 진행 추적은 다른 일로 됐다 · 멈춘 로봇을 돌아가기 · 구역을 켜서 막힌 길 = 끝(#632 `607a02443` · `0e798a196`) · 길을 바꾼 까닭의 기록(S3) = 끝(#634) |
| Milestone | MS-015 교통 정책 |
| 담당 | Forge · 콘솔 문구 = Lux |
| 근거 | [ADR-103](../../03_design_artifacts/adrs/ADR-103.md) D9 · [ADR-068](../../03_design_artifacts/adrs/ADR-068.md) 결정 6 · 이월 B58 |

> **#634 번호 다시 매김** — 옛 135-1 = **S1** · 옛 135-2 = **S2** · 옛 135-3 = **S3**.

## 조각

- **S1 멈춘 로봇을 돌아가기** — 끝(`607a02443`). 규칙 = ADR-103 D9 의 #632 줄. 시험 = `traffic_bench.rs` 의 `a_robot_faulted_on_its_way_is_gone_round` 외 셋.
- **S2 켜진 구역을 돌아가기** — 끝(`0e798a196` · 색인 `df0e33d86`). 규칙 = ADR-068 결정 6 의 개정.
- **S3 길을 바꾼 까닭의 기록** — 끝(관제 `6cdf5091f` · 콘솔 `863668454` · `3133c633c`). 새 이벤트 타입이 아니라 있던 한 번의 기록(`note_event`)에 코드 `robot_route_changed` 를 더함. 규칙 = ADR-103 D9 의 #634 줄. 시험 = 까닭 여섯이 저마다 있던 장면에 붙음(`lifecycle` · `traffic` · `world` · `traffic_bench`). 콘솔 문구 셋(이 기록 · `robot_charge_waiting` 의 `holders` · `robot_passed_switched_off` 의 `zone`)도 끝. 화면에서의 모습은 묶음 끝의 e2e 에서 본다.

## 확인하지 못한 것

- 돌아가기까지의 10 초(`STOPPED_AFTER_MS`)는 실측한 값이 아니다. 규모 판에서 본다.
- 새 주문은 처음부터 멈춘 로봇을 피해 계획되지 않는다. 그 앞까지 갔다가 돌아간다.
