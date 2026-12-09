# REQ-181 Forge — TASK-207 S9 카운터 명령 그릇이 옳은가 (로봇 · 관제 · Solution 빈 구간 채움)

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #545 (처리 = Forge · 로봇 쪽 지적은 Pulse 몫으로 넘김) |
| 범위 | 로봇 쪽 = Pulse merge `df12a374`(커밋 `bc577e6e` · 계약 초안 = TASK-207 §8) · 관제 · Solution 쪽 = `9d383ce7`. 근거 = `.cowork/04_implementation/tasks/TASK-207.md` §7 S9 행 · §8 · ADR-091 D4 · D5 |
| 렌즈 | **사슬 신뢰 · 무언정지 · 관제 루프** — ① 로봇: `on_counters` 가 받은 순서 태스크 밖에서 도는 것(뒤에 오는 dispatch · interrupt 를 늦추지 않는가 · 명령이 몰릴 때) · `CounterBook::chain` 을 보고 기록기가 넣는 시점(그 전 명령 = 지원 안 함이 맞는가) · `chain_reply` 크기 상한(첫 줄은 무거워도 보냄) ② 관제: `counters_command` 의 곧바로 답하는 관문(`silent` · 보고 없음 · 신고에 이름 없음)이 맞는가 · 영수증을 `spawn_blocking` 에서 기다리는 것(동시 요청 수 · 액터 큐 `try_send` 실패 = 연결 없음) ③ Solution: `fill_gap` · `settle_filled` 가 사슬을 `verified` 로 되돌리는 조건(처음부터 끊김 없음 · 줄마다 앞 줄과 대조)이 위조 · 갈래 사슬(같은 seq 다른 hash)을 놓치지 않는가 · `mismatch` 는 되돌리지 않는가 · 한 pull 에 답 8 개 상한과 실패 때 다음 회차 |
| 배경 | 도메인 원칙 = 오더 유실 금지와 같은 결의 「기록 유실 · 위조 금지」(ADR-091 정본 = 로봇) · 무언정지 금지. 관제는 사슬을 판정하지 않고 중계만 한다. |
| 기준점 | `9d383ce7` (develop) |

## 알려진 한계

- Solution 시험은 `TEST_DATABASE_URL`(5432) · 관제 시험은 브로커를 띄운다(`conduit_counters.rs`).
- 측정 창이 열리면(메일로 알림) `cargo` 를 멈춘다.
