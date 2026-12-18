# REQ-204 리뷰 2026-12-19 001 고침의 확인 리뷰 · 시험 주소 주장 · 알람 수치 stale

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #570 |
| 범위 | Forge 커밋 셋 — `56bb2aba` · `3df6ef85`(관제: `CountersBacklog.stale` · 알람 `fleet_counters_untaken` 값 `stale` · `backlog_after`) · `4c61fb4f`(Solution 시험: `claim_address` · `claim_solution_addresses` · 시작 18 곳 · 시험만). |
| 렌즈 | ① 보고서 2026-12-19 001 의 R1 · R2 가 처리 절대로 닫혔는가 ② `claim_address` 가 살아 있는 다른 시험의 설치를 옮길 수 있는 경우(같은 주소를 동시에 둘이 쥐는 순서가 있는가 · 한 시험이 두 솔루션에 같은 URL 설치를 쓰는 경우) ③ `stale` 판정(「이번 틱의 집계가 아니고 이월한 수치」)이 틀리는 순서 — 원장이 늦게 붙는 기동 · 집계 성공 뒤 빈 결과 ④ 고치지 않아도 통과하는 시험. |
| 배경 | REQ-202 보고서(2026-12-19 001)의 고침이다. 화면 문구는 Lux(REQ-205). 보고서는 요청 하나에 하나. |
