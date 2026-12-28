# REQ-182 Forge — 리뷰 006 고침이 지적을 닫았는가 (TASK-207 S9 · 관제 · Solution)

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #549 (처리 = Forge · 로봇 쪽 지적은 Pulse 몫으로 넘김) |
| 범위 | `6e81a97a` (3 파일 · `servers/fleet/src/runtime.rs` · `servers/solution/src/robot_counters.rs` · `servers/solution/tests/robot_counters.rs`). 지적 원문 = `.cowork/members/sage/reviews/review_2026-12-09_006.md` R2 – R7 · 그 보고서의 처리 절. 로봇 쪽 R1 · R5 는 Pulse 브랜치라 이번 범위 밖(merge 뒤 따로) |
| 렌즈 | **고침 확인 + 고침이 만든 새 구멍** — ① R2 · R3: 채움이 갈래 · 끊긴 사슬을 `mismatch` 로 올리는 조건이 정상 재전송(같은 순번 · 같은 해시)이나 정당한 빈 구간까지 `mismatch` 로 만들지 않는가 · `mismatch` 가 되돌려지지 않는가 ② R4: 채움 응답의 머리보다 새 행을 일반 pull 의 `take` 로 받을 때 머리 · 값이 뒤로 가지 않는가(늦게 도착한 채움) ③ R5 관제: 로봇마다 카운터 명령 하나만 기다리고 나머지는 곧바로 `Failed` — 답을 잃은 명령이 자리를 영영 잡지 않는가(시간 상한 · 연결 끊김 때 풀림) · Solution 의 다음 회차가 기아에 빠지지 않는가 ④ R6: 채움을 pull 에서 떼어 배경 작업으로 돌림 — **자동 시험 없음(미확인)** · 한 회차씩 · 로봇 동시 상한 · 작업이 죽거나 멈추면 알람이 있는가(무언정지 금지) ⑤ R7: 지금 부팅의 신고 전 = `NotConnected` — 신고가 끝내 오지 않는 로봇에서 명령이 조용히 영원히 막히지 않는가 |
| 배경 | 도메인 원칙 = 「기록 유실 · 위조 금지」(ADR-091 정본 = 로봇) · 무언정지 금지 · 한 대가 라인을 세우지 않음. 관제는 사슬을 판정하지 않고 중계만 한다. |
| 기준점 | `6e81a97a` (develop) |

## 알려진 한계

- R6 은 늦게 답하는 대역 관제가 없어 자동 시험이 없다(구조로 막음 · 미확인).
- WSL 게이트는 아직 안 돌렸다(Windows = fmt · clippy 둘 · Solution 720/0 · 관제 1,488/0).
- Solution 시험은 `TEST_DATABASE_URL`(5432) · 관제 시험은 브로커를 띄운다(`conduit_counters.rs`).
- 측정 창이 열리면(메일로 알림) `cargo` 를 멈춘다.
