# REQ-111 Lux — e2e 를 판 스택 옆에서 · 관제 걸쇠 비상정지 띠와 해제 (#441)

| 항목 | 내용 |
| --- | --- |
| 요청자 | Lux #441 (처리 = Lux · 다음 작업 브랜치에서) |
| 범위 | **develop** `69aaac70..457466cd` 중 **Lux 커밋 4 개**(`lux/*` merge 로 들어온 것) — `008a46bb`(e2e 포트 · `E2E_VITE_PORT` · 프록시 없으면 시작 거부 · `--strictPort`) · `6a9557e7` · `51e3eb63` · `95878975`(`EstopLatchBand.tsx` · `FleetView.tsx` · `fleetRunApi.ts` · `rbac.ts` `fleet:releaseEstop` · 사용자 화면 권한 이름표 · 세 언어) |
| 렌즈 | ① **무언정지 · 안전** — 읽기 실패 때 `estopLatched` 를 마지막 값으로 두는 방식(`FleetView` 의 `put` 에서 키를 빼기)이 층을 바꾸면 `floor` 태그로 버려지는지 · 걸쇠가 걸린 동안 띠가 사라지는 길(되감기 · 연결 끊김 — 지금은 `live && !frame && connected` 일 때만 띠) ② 해제 = 관리자 이상(서버 `role_at_least_administrator` 와 같은지) · 확인을 거치는지 · 실패 이유가 보이는지 · 권한 없는 역할의 버튼 숨김(e2e 없음) ③ `playwright.config.ts` 의 거부 조건 — `E2E_VITE_PORT` 만 · `VITE_API_PROXY_TARGET` 만 줬을 때 각각 어디로 가는지 · `reuseExistingServer` 와의 관계 ④ 규칙 = `frontend_ux_conventions.md` · `.cowork/members/lux/master_frontend_style.md` |
| 알려진 것 | Lux 게이트: tsc · eslint · vitest 564 · e2e 170 통과 · 1 건너뜀(살아 있는 order-sim) · 메인 merge 게이트: tsc · eslint · vitest 564. **실제 걸쇠가 걸리는 경로**(Solution 즉시 정지 · 재기동 · 대기 인수)는 흉내 응답으로만 확인 — 실스택 확인은 다음 메인 세션의 작은 스택 옆 e2e 때. |
| 배경 | 리뷰 2026-11-11 U1 · ADR-088 · TASK-203 S5 · TASK-246 · Lux 로그 #441. **이 요청 하나에 보고서 하나**(Master #439 — 같은 회차의 REQ-109 · REQ-110 은 보고서를 따로). |
| 기준점 | `457466cd` — develop · REQ-109 · 110 · 111 을 합쳐 이 앞의 코드 커밋이 빠짐없다 |
