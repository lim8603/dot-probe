# REQ-162 Forge · Lux — 호스트 시계 계약 ⑥-1 · ⑥-2 · 시간 동기화 화면 ⑥ S3 · 리뷰 004 고침 둘

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #525 (처리 = Forge · 화면 몫은 Lux 로 넘김) |
| 범위 | **계약** = `5fcfaed7`(Solution · 마이그레이션 0008 · openapi · generated.ts). **화면** = `09de3048` · `ff296491`(Lux · `client/` · merge `9884e3c9`). **리뷰 004 고침** = `c457dd5c`(R2 · Redis 실행 카운터 끌어올림 · 메인) · `f5ab9dde`(R1 · 설정 저장 기준값 · Lux · merge `c06361d8`) |
| 렌즈 | ① 계약 정확성 — `stale` 를 DB `now()` 로 판정(`measured_at` 도 DB `now()`)하는 것이 한 시계인가 · 3 분(측정 세 번) 경계 · 사유 코드 여섯(`server_host_unknown` · `server_host_loopback` · `agent_unreachable` · `agent_owned_elsewhere` · `agent_call_failed` · `agent_refused`)이 실패가 생기는 모든 자리에서 빠짐없이 매겨지는가(역할 결정 · 역할 전송 · 재동기화 · 시계 감시의 자동 재동기화) · 마이그레이션 전 행(코드 null)이 다음 회차에 채워지는가 ② 화면 — 낡은 호스트를 경고로 세고 낡은 「오류」는 오류로 세지 않는 판단 · 모르는 코드 / null 코드의 문장 처리 · 관리자 아래 버튼 숨김 · 관리 콤보 잠금 · 확인 창의 대상 수(현장 IT 빠짐) · 세 언어 · 접근성 ③ 고침 — 004 R1 · R2 가 처리 절대로 풀렸는가(처리 절은 다음 처리에서 · 지금은 커밋만) |
| 배경 | TASK-214 ⑥ · 계약 요청 = Lux 로그 #523 · 메인 세션 로그 #525 |
| 기준점 | `9884e3c9` — Pulse 의 리뷰 004 고침 여섯은 따로 보낸다 |

## 알려진 한계

- 메인 확인(Windows): Solution lib 378(마이그레이션 수 · openapi 커밋본 일치 포함) · `host_clocks` 5(새 `a_reading_not_renewed_for_three_rounds_is_stale` 포함 · 빨강 먼저) · `time_roles` 1(코드 단언 셋) · event-stream 12(임시 Redis · 빨강 먼저) · client tsc · eslint · vitest 831. Lux = settings e2e 9(표 장면은 응답 가로채기) · 전체 e2e 는 안 돌림(공용 조각 = 아이콘 한 줄).
- 호스트 시계 화면은 실제 에이전트 호스트 여럿으로는 보지 않았다(e2e 데이터 · 가로채기).
