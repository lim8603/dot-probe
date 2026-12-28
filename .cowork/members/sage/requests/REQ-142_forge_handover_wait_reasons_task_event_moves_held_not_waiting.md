# REQ-142 Forge — 인계 대기 이유별 알람 · 로봇 태스크 사건은 전이와 함께만 · 보류 임무는 미배정이 아님

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #507 |
| 범위 | `ea17a7ec` — `servers/solution/src/{fleet_handover,fleet_signal}.rs` · `servers/solution/tests/fleet_routing.rs` · `servers/fleet/src/{handover,runtime,serve,fleet_core}.rs` · `deploy/README.md`. 대조 기준 = 리뷰 `review_2026-11-27_001.md` R1 · R2 처리 절 · REQ-140 · REQ-141 · ADR-082(인계) · 도메인 원칙(무언정지 금지) |
| 렌즈 | 무언정지(인계를 받지 못한 관제가 이유 없이 · 알람 없이 서는 길이 남았는가) · 알람 수명(이유가 바뀔 때 · 인계가 올 때 · 부팅 월드로 진행할 때 선 알람이 정확히 하나만 남고 내려가는가) · 사건 기록의 정확성(두 길이 겹칠 때 태스크 사건이 한 번씩 · 순서대로인가) · 계약(`MissionLive.waiting_for_robot`) |
| 배경 | 지운 설치 id 로 재시작한 관제는 Solution 이 「돌릴 솔루션 없음」으로 답해 알람 없이 풀려난 채 기다렸다. Solution 이 모르는 설치를 `NOT_FOUND` 로 거절하고, 관제는 거절 이유가 바뀔 때마다 런타임에 알려 기한을 넘기면 이유별 코드 하나(`fleet_handover_unknown_install{install}` · `_ambiguous{host}` · `_unreachable{after_s}` · 모름 = `fleet_handover_overdue{secs}`)를 세운다. 번역 = Lux `873cd538` |
| 기준점 | `d5393309` — develop · 이 커밋의 부모 |

## 의심

- `handover.rs` `reason_of` — gRPC 코드 분류. Solution 의 `UNAVAILABLE` 은 「Solution 에 닿지 않음」 말고도 「Solution 이 관제에 `InitFleet` 을 넣지 못함」을 뜻한다 → 관제는 둘 다 `unreachable` 로 알린다. `INTERNAL`(DB 오류) 은 이유 없음(overdue). 다른 분류가 맞는가.
- `spawn_request` 는 이유가 바뀔 때만 `ServerCommand::HandoverWaiting` 을 보낸다 — 첫 시도가 `HandoverSent` · `HandoverNone` 이면 보내지 않는다. 기한이 이미 지난 뒤 이유가 바뀌는 순서 · 부팅 월드로 진행해 대기가 끝난 뒤 늦게 오는 이유는 런타임이 버린다.
- `runtime.rs` `handover_waiting` · `end_handover` — 기한 뒤 이유가 바뀌면 옛 코드를 내리고 새 코드를 세운다. 내림이 늘 지금 이유의 코드를 가리키는가.
- `apply_robot_event` 의 `is_none_or(|task| task.start().is_ok())` — 태스크를 모르는 사건은 그대로 기록한다. 이벤트 길만 쓰는 어댑터에서 `Dispatched` 태스크에 시작 없이 완료가 오면 이제 완료 사건도 남지 않는다(전에도 태스크는 `Dispatched` 에 남았다). 그런 어댑터가 있는가.
- `choose` 의 설치 존재 확인은 `sw_instances` 에 행이 있는지만 본다(지움 표시 칸 없음).

## 알려진 한계

- 이유 분류의 단위 시험 · 런타임 시험은 있으나, 실제 gRPC 왕복으로 기한 알람까지 가는 통합 시험은 없다.
- 관제 시험 `wait_bench` 는 이 게이트에서 빼고 돌렸다(Lux e2e 와 겹침) — 마감 게이트에서 따로.
