# REQ-145 Forge — 래치 · 원장 알람 · 재전송 주문과 취소 · 긴 대기 · 상태 스트림 커서 · 인계 실패 · 서버 숫자 정렬

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #508 |
| 범위 | `312aa57a`(래치 미읽기 · 저장 실패 알람) · `ba018cd3`(끊긴 호출 뒤 재전송 주문 · 응답 잃은 취소 재전송) · `359d5aa6`(늦은 원장 복원 정체 알람 · 상태 보고 길의 코스 변경 정산) · `19a6bb3f`(재부팅 로봇의 실패 · 시작 없는 끝 · 인계 실패 `ABORTED`) · `8e9c460b`(스냅샷 도중 끊긴 스트림 · 답할 수 없는 커서 · 긴 정지 · 월드 교체 대기) · `4ecb9dac`(명령 보류 5 s 유예) · `f51daab9`(Solution 글자 칸 숫자 인식 정렬 · 마이그레이션 0007). 고친 곳 = `servers/fleet/src/{estop_latch,fleet_core,runtime,serve,wire,ledger,ledger_restore,host_queue,handover}.rs` · `servers/fleet/tests/{lease,ledger_restart,ledger_intake,ledger_retention}.rs` · `servers/solution/src/{fleet_signal,page,lib}.rs` · `servers/solution/migrations/0007_natural_sort_collation.sql` · `servers/solution/tests/list_contract.rs` · `proto/order.proto`. 대조 기준 = 리뷰 `review_2026-11-27_004.md` · `review_2026-11-27_006.md` · `review_2026-11-28_001.md` 처리 절 · TASK-220 안정 기준 절 200aa · ADR-077(원장) · ADR-088(래치) · 도메인 원칙(오더 유실 금지 · 무언정지 금지 · 가짜 경보 금지) |
| 렌즈 | 오더 유실 · 이중 실행(재전송 · 재시작 · 스트림 재개가 한 주문을 두 번 넣거나 빠뜨리는 길) · 무언정지(유예 · 기한이 사람이 볼 알람 없이 끝나는 길) · 가짜 경보(유예가 짧아 깜빡이거나 길어 늦는가) · SQL(콜레이션 · 카탈로그 조회 · 잠금) |
| 배경 | 리뷰 18 건 중 메인 몫을 고쳤고(004 R4 는 Master 결정 → 콘솔 몫 Lux · REQ-146), 200aa 판정에서 원장 경보가 한 틱 늦은 커밋에 깜빡여(⑤ 가짜 경보) 유예를 넣었다. 서버 숫자 정렬은 쪽 경계를 넘는 숫자 순서를 위해 |
| 기준점 | `ff8a571d` — develop · #507 마감 |

## 의심

- `ledger.rs` `record_withdrawal` — `FOR UPDATE` 잠금 뒤 `message_id` 중복을 「뒤에 `UpstreamCancel` 상태 사건이 있는가」로 판정한다. 처리 절에 적은 남는 틈(재시작 뒤 복원된 취소와 재전송이 다른 틱에 들어오고 기록기가 커밋하기 전)이 실제로 보류를 끝낼 수 있는가.
- `host_queue.rs` — `handed` · `withdrawn` 집합의 수명. 주문이 끝날 때 비우는데, 끝나지 않고 원장에서 정리(retention)되는 길이 있는가.
- `serve.rs` `StatusFeed::unread` · 커서를 든 `Intake::Unavailable` 거절 — 클라이언트가 `UNAVAILABLE` 을 받고 처음부터 다시 받는 동안 그 사이 사건이 빠지지 않는가(order-sim 의 재연결 경로).
- `runtime.rs` `dispatch_held_since` — 보류가 틱마다 끊기지 않고 이어질 때만 유예가 차는가. 보류 틱 사이에 보낼 것이 없는 틱이 끼면 `None` 으로 돌아가 유예가 다시 시작된다(의도 = 끊김 없는 보류만) — 원장이 느려 한 틱 걸러 한 번씩 보류되는 경우 알람이 영영 안 서는가.
- `fleet_core.rs` `judge_long_waits` — 10 분 · Caution. 정지 · 교체 대기 중 충전이 끝나 수가 바뀔 때 알람 params 가 갱신되는가.
- `page.rs` `is_text` — `information_schema.columns` 를 `current_schemas(false)` 로 본다. 뷰(`*_list`)의 칸 타입이 `text` 로 나오는가(도메인 · 배열 · `citext` 가 있으면). 캐시가 프로세스 수명이라 마이그레이션으로 칸 타입이 바뀌면 재시작 전까지 옛 판단.
- 마이그레이션 0007 — ICU 가 없는 Postgres(현장 Windows 설치판)에서 실패하면 Solution 이 기동하지 않는다.

## 알려진 한계

- 006 R1 의 「커밋 뒤 gRPC 취소」 장애 주입은 재현하지 않았다. Solution gRPC 통합 시험(인계 실패 `ABORTED`)은 없다(관제 단위 시험만).
- 004 R3 의 「정지할 때 충전을 일찍 끝낼지」는 정책 결정이라 정하지 않았다(알람이 수를 보여 준다).
- 200ab(이 고침 위 같은 조건 판)는 밤에 돌고 있고 판정은 다음 세션이다.
- 게이트 = Windows(관제 1,356 · Solution 689 · 로봇 범위 1,614 · 클라이언트 779) · WSL 게이트는 이번 세션에 돌리지 않았다.
