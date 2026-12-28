# REQ-027 리뷰 2026-10-03 003 처리 — 자동 롤백 잠금 · 짝의 리스 길이 · 격리 저장 재시도

| 항목 | 내용 |
| --- | --- |
| 요청자 | 주 세션 #241 (리뷰 2026-10-03 003 = Master 직접 지시 재검사 Step1 의 실결함 3 처리 · ADR-081 D7 한 줄) |
| 범위 | `ad6305d5..cc2f56bf` 의 코드 커밋 셋. **① 리스 (가장 중요)** `a904cbcc`(`servers/fleet/migrations/0012_fleet_lease_ttl.sql` · `servers/fleet/src/lease.rs` `try_take_lease` · `renew_lease` · `lease_holder` · `wait_for_lease` 의 `terms.ttl.max(h.ttl…)` · `tests/lease.rs` 새 시험) **② 격리 저장** `cc2f56bf`(`servers/fleet/src/ledger_restore.rs` `save_holds` · `quarantine_late` · `servers/fleet/src/bin/serve.rs` `quarantine_at_boot` · `tests/ledger_restart.rs` 새 시험) **③ 에이전트** `9d40319f`(`servers/agent/src/control.rs` `roll_back_on_its_own` 의 `busy.claim` · 단위 시험) |
| 렌즈 | **① 리스**: `round($3 * 1000)` 의 형 변환(double → bigint)이 INSERT · 조건부 UPDATE · 갱신에서 모두 맞는가 · 대기가 **어느 읽기의** `ttl` 을 쓰는가(같은 `renewals` 를 기다리는 동안 행이 바뀌지 않으므로 같은 값이라는 전제) · 쥔 쪽이 TTL 을 바꾸고 다시 기동하는 경우 · 옛 빌드(`ttl_ms` 를 안 쓰는)와 섞인 짝에서 앞 보유자의 남은 값이 판정을 **짧게** 만드는 경로가 있는가 · `min_reader` 를 올리지 않은 판단 **② 격리 저장**: 늦은 경로에서 저장을 재시도하는 동안 틱 루프는 돌고 있다 — 원장 쓰기 일꾼이 `open` 전에 정말 쓰지 않는가 · 같은 행을 반복 저장할 때 그 사이 루프가 바꾼 상태(격리되지 않은 복원 주문)를 덮을 수 있는가 · 부팅 경로에서 DB 가 영영 거절하면 기동이 멈춘다 — 알람 · `/status` 로 보이는가(지금은 로그뿐) **③ 에이전트**: 잠금을 잡은 채 `roll_back_to_previous` 가 하위 축 · 프로세스 정지를 기다리는 동안 수동 Run · Install 이 「busy」로 거절되는 것이 맞는가 · watch 루프가 롤백 동안 다른 패키지의 죽음을 늦게 처리하는 기존 성질이 그대로인가 |
| 배경 | 리뷰 2026-10-03 003 의 R1 · R2 · R3. 처리 판정 = `review_2026-10-03_003.md` §처리 · ADR-081 D7 「짝의 TTL 이 달라도」 |
| 기준점 | `ad6305d5` — 이 앞의 코드는 REQ-001 ~ 026 으로 보냈다 |
| 알려진 한계 | 옛 빌드가 쥔 쪽의 TTL 차이는 막지 못한다 · 격리 저장을 재시도하는 도중 프로세스가 죽으면 저장 전 종료와 같은 창이 남는다 · R1 은 실제 프로세스 · barrier 시험 없이 잠금 상태로만 판정했다 |
| 재현 테스트 | 순서 · 경합이 얽힌 지적은 재현 테스트 초안을 보고서에 함께 적어 주세요(PROP-006 D5). 도우미 = `tests/lease.rs` `take` · `quick_terms` · 소유 풀 `close()` · `tests/ledger_restart.rs` 트리거로 한 주문의 UPDATE 만 거절하는 방식 · agent `control::tests::freshly_updated` |
