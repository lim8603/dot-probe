# REQ-171 Forge — 로봇 누적 데이터의 Solution 사본 · 사슬 대조(TASK-207 S5a) · 차단기가 상태 보고의 완료를 셈(B167)

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #535 (처리 = Forge) |
| 범위 | **관제** = `b1f77175`(`FleetService.ListRobotCounters` · `Ledger::robots_counters` · `FleetGrpc::with_counters` · `fleet.proto` 의 `CountersBody` · `CounterValue` · `PartCounters` 옮김 + conduit 와 wire 일치 시험 · Solution 대역 관제 · `Cargo.lock` 간선 한 줄). **Solution** = `97336f5a`(마이그레이션 `0009_robot_counters.sql` · `robot_counters.rs` 의 `judge` · `take` · `pull` · `pull_fleet` · `view` · `GET /robot-instances/{id}/counters` · `openapi.json` · `generated.ts`). **차단기** = `295fe75d`(`servers/fleet/src/session.rs` `take_completions`) |
| 렌즈 | ① **사슬 대조의 정확성** = `judge` 가 위변조 · 되감김 · 빈 구간 · 줄어든 값을 놓치거나, 정상 사슬을 mismatch 로 세우는 길이 있는가(첫 행 · 같은 행 반복 · 동시 반입의 advisory lock · `part_replaced` 행에서 「부품 하나만 모든 값 0」 규칙 · 사유는 처음 것만) ② 사본 머리가 거절된 행으로 바뀌거나, 상태가 나아지는 쪽(mismatch → verified)으로 움직이는 길이 있는가 ③ pull 작업기가 다른 솔루션의 로봇 행을 받아들이거나, 관제 미응답 · 옛 관제(`UNIMPLEMENTED`)에서 멈추는가 ④ 관제 rpc 가 `Volatile` · 연결 전 원장에서 잘못 답하는가 · Solution 만 부를 수 있는가 ⑤ **안전 · 무언정지** = `295fe75d` 뒤에 conduit 로봇의 차단기가 여전히 성공을 듣지 못하거나, 반대로 실패를 지우면 안 되는 때(보내지 않은 작업 · 같은 목록 반복 · 늦게 온 실패) 지우는가 |
| 배경 | TASK-207 S5a(ADR-091 D5 · TASK-207 §7)는 관제가 최신 행만 두고 사슬을 대조하지 않으므로 Solution 이 전부 판정한다. 구현은 서브에이전트가 했고 메인이 검토했다(메인 확인 = `test_support_gate` · `robot_counters` `--features test-support` 14 / 0). B167(차선 중간 비상정지 · reset 뒤 지정 주문이 알람 없이 미배정)의 원인 = 차단기 카운터가 `TaskCompleted` 사건에서만 0 으로 돌아가는데 conduit 는 그 사건을 보내지 않음 → 한 연결 동안 실패 셋이면 로봇이 말없이 일에서 빠짐. 차단기 알람 · 사람이 푸는 입구는 아직 없다(다음 조각). **보고서도 요청 하나에 하나** — 같은 때의 REQ-172(Pulse) · REQ-173(Lux) 와 한 회차에서 보되 보고서는 요청마다 따로 쓴다. |
| 기준점 | `890dad98` — REQ-168 – 170 의 기준점 `e282d65a` 뒤의 코드 커밋은 REQ-171 – 173 으로 빠짐없다 |

## 알려진 한계

- 메인 · 에이전트 확인(Windows): fmt · clippy 관제 · Solution 두 벌씩 · 관제 시험 1,443 / 0(S5a) · 관제 lib 1,045 / 0(`295fe75d` 뒤) · Solution 714 / 0 · 클라이언트 tsc. WSL 게이트는 마감 때.
- 실제 관제 ↔ 로봇 왕복으로 사본이 차는 것은 보지 못했다. `pull()` 이 Running 솔루션을 고르는 연결부는 시험 밖이다.
- `part_replaced` 행 본문을 로봇이 실제로 어떻게 만들지는 S5c 에서 정한다(지금 규칙은 가정).
- `295fe75d` 를 실제 스택에서 다시 드릴하지 않았다(Pulse 의 옛 빌드 재현만 진행 중).
