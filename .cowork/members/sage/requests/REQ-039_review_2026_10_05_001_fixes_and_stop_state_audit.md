# REQ-039 TASK-195 P7 (Pulse) + 리뷰 2026-10-05 002 수정 (메인)

| 항목 | 내용 |
| --- | --- |
| 요청자 | 주 세션 #247. 리뷰 001 수정(R1 · R2 메인 `c454844b` · R3 ~ R8 Pulse)과 정지 상태 감사는 리뷰 2026-10-05 002 가 `72cd2573..672320bb` 범위로 이미 봤다 — 이 요청은 그 뒤 |
| 범위 | **① Pulse P7**(merge 예정 — 커밋은 merge 뒤 확정) `a29b24c7` · `2602e0dc`(안전 브레이크 = 전용 장치 스레드 · 안전 루프는 체결 요구와 고장 읽기만) · `623a8b54`(장치 복구를 실시간 밖에서) · 문서 `40f2c711` · `5fd9350e` · 메인 시험 크레이트 `core/probe-tests/src/{ms010_device_attachment,safety_bms_integration}.rs` **② 메인 리뷰 002 R1 · R2 수정**(커밋 예정) — 정지 해제를 그 Stopping 전이(`solutions.version`)로 가리기 · 별도 잠금 연결에 풀의 획득 기한 |
| 렌즈 | **P7(Pulse #250 로그)**: ㉕ 체결 요구가 장치 스레드의 다음 쓰기까지 걸리는 시간(장치 주기 하나) · 안전 루프가 「체결 요구」를 내리는 순간(전체 정지가 풀린 첫 주기)에 장치 스레드가 아직 체결을 싣는가 ㉖ 종료 뒤 마지막 쓰기가 Error 상태 · 끊긴 장치에서 생략되는 것 · 다른 장치(스캐너 · BMS)에 한 번 더 publish + write 가 나가도 되는가 ㉗ `step_down` 실패 때 그 자리에서 복구하는 것 · 잡무 CPU 목록이 비었을 때 ㉘ 처음 연결도 실시간 밖에서 하는 것(기동 직후 지연) ㉙ `BRAKE_CONTROLLER_COMM_LOSS` 를 Danger 로 둔 것(다른 통신 끊김과 같은 등급). **메인**: ① `version` 으로 가리는 판정 — 정지 중에 솔루션을 편집해 `version` 이 오르면 정당한 해제도 닫지 못하고 정지 일꾼의 다음 질의로 넘어가는 것이 안전한가 · 다른 전이 경로가 `version` 을 올리지 않는 곳 ② 획득 기한이 연결 · 인증까지만이고 잠금 대기는 보유자의 기한(커미셔닝 RPC 30 s × 2 + DB)에 기대는 것 |
| 배경 | 처리 절 = `review_2026-10-05_001.md` · `review_2026-10-05_002.md` §처리 · ADR-084 D1 소비자 쪽 기록 규칙 · TASK-195 P7 · ADR-079 |
| 기준점 | `672320bb` |
| 알려진 한계 | 고치기 전 실패는 변이로만 · P7 은 대상 PC 미실행 · CI 미실행(10 월 잔여 부족 — 로컬 게이트만) · e2e 미실행 |
| 재현 테스트 | 순서 · 경합이 얽힌 지적은 재현 테스트 초안을 보고서에 함께 적어 주세요(PROP-006 D5). 도우미 = `tests/common/stand_in_fleet.rs` `hold_next_open` · `hold_next_shutdown` · `tests/solution_overrides.rs` `a_late_release_does_not_settle_the_next_runs_stop`(join 으로 REST 와 나란히) |
