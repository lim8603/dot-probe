# REQ-060 시험 격리 · 전용 DB 쓸기 · 게이트 보고 · 리뷰 003 R1 수정

| 항목 | 내용 |
| --- | --- |
| 요청자 | Master(「이번 게이트 환경 개선과 스위트 개선이 끝나면 이번 변경에 대한 리뷰요청도 같이」) / 주 세션 #287 |
| 범위 | `8a04b34f..0692797b` 의 코드 커밋 둘 — `5df80d0b`(Solution 시험 격리 · 전용 DB · 시험 풀 상한 · 남은 전용 DB 쓸기 · `.cowork/tools/gates.py` 보고) · `0692797b`(리뷰 003 R1 — 트랜잭션 안 ETag 거절). 같은 범위의 문서 커밋은 참고만: ADR-092(Accepted · 접속 의미) · 게이트 규칙(`dev_environment_guide.md` §3-2) |
| 렌즈 | 정확성 · 시험이 실제로 가르는가 · 동시 실행 안전 · 규칙 준수(code-comments · coding_convention) |
| 배경 | Windows Solution DB 스위트가 WSL 의 9 배였던 원인 = 두 스위트가 공용 시험 DB 에 Running 솔루션을 남기고(스탠드인 관제는 사라짐) · 기준정보 저장마다 그 관제들에 차례로 접속 · Windows 는 닫힌 포트 거절에 약 2 s. 고친 뒤 Windows 940 → 115 s. 의심 가는 곳 ① **`sweep_abandoned_scratch`** — 다른 게이트(WSL · Windows)가 같은 Postgres 를 동시에 쓴다. 「이름의 생성 시각 1 h 초과 또는 시각 없음」 + 「`FORCE` 없는 `DROP` = 사용 중이면 Postgres 가 거절」 두 가드로 남의 DB 를 지우지 않는가 · 시각 없는 옛 이름의 생성 직후 창 ② **`scratch_fixture` 의 토큰 사용자 복사** — 공용 DB 에서 읽은 행을 같은 id 로 넣는다 · 캐시 토큰 발급 순서 · 다른 역할(`role_token`)과 겹침 ③ `scratch_fixture` 가 공용 DB 의 스위트 이름공간을 한 번 `reclaim` — 옛 실행이 남긴 행이 정말 다 빠지는가 ④ 시험 풀 상한 3(`TEST_POOL_MAX`) — 3 개를 넘게 쥐는 시험이 대기 끝에 30 s 획득 시한으로 실패할 경로가 남았는가 ⑤ 새 시험 둘이 규칙을 가르는가(`a_save_still_reaches_the_running_fleets_after_one_that_is_gone` · `a_stale_if_match_is_412_on_a_pool_of_one` — 변이 넷은 잡힘) ⑥ R1 — `stale_or_missing` 이 실행기를 받게 바꾼 뒤 다른 호출부(31)가 여전히 트랜잭션을 쥔 채 풀을 쓰는 곳이 없는가 ⑦ `gates.py` 의 남은 전용 DB 보고가 옆 게이트의 DB 를 세지 않는가 |
| 기준점 | (비움 — 이 범위 앞의 Pulse 병합분이 요청 · 보고서로 덮였는지 확인하지 않았다) |
