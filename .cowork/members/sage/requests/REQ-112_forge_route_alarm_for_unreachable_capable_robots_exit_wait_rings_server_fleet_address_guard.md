# REQ-112 Forge — 능력 있는 로봇이 못 닿는 작업의 경로 알람 · 출구 대기 고리 · 서버 관제 주소로 라이브 관제 넘겨받기 막기

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #442 |
| 범위 | `135585fe`(관제 코어 — 리뷰 2026-11-15 001 R1 · R2 고침) · `741e73c7`(Solution 시작 검사 — 설치본 없는 초안이 서버 관제 주소로 라이브 관제를 넘겨받던 길) · `6ce273d5`(`.cowork/tools/hygiene_check.py` H5 — worktree 에서 메인 checkout 의 세션 로그까지 봄). 경로 = `servers/fleet/src/fleet_core.rs` · `servers/solution/src/{solution_fleets,fleet_client}.rs` · `servers/solution/src/entities/solutions.rs` · `servers/solution/tests/solution_fleet_installs.rs` · `.cowork/tools/hygiene_check.py` |
| 렌즈 | 정확성 · 무언정지 · 안전(시뮬레이션이 실로봇이 붙는 관제에서 도는 길) · 판정 하나로 맞췄는지 · 시험이 결함을 실제로 잡는지 |
| 배경 | ① R1 고침은 목적지 예상에 그 작업을 할 능력 있는 로봇이 하나도 없으면 작업의 `place` 를 지워 ADR-109 D6 경로(첫 적합 → 경로 없음 알람)로 보낸다(`unestimated_where_none_can`). 의심 = 예상에는 쉬는 로봇만 들어가므로 「능력 있는 로봇이 모두 일하는 중」이면 경로 없음 Warning 이 선다 — 메인 판단은 목적지 단위 D6 이 같은 조건에서 이미 세우는 알람과 같은 판정이라는 것. 이것이 운영자에게 오경보로 읽히는지 · 다른 소비처(`call_back_from_wait` · `offer_elsewhere`)가 지워진 `place` 로 다르게 움직이는지 본다. ② R2 고침 `freed_by` 의 메모(걷는 중 = `false`)가 고리가 아닌 경우를 고리로 잘못 읽는 순서가 있는지. ③ Solution 가드는 서버 주소와 설치본 주소를 host:port 문자열로 맞춘다 — 같은 호스트의 다른 이름(`localhost` · `127.0.0.1`)은 못 잡는다(관제 쪽 방어 = 이월 B158). `serving_elsewhere` 의 설치본 없는 갈래가 이제 그 주소에 닿는 설치본의 실행 중 솔루션까지 세는데, 이것이 정당한 시작을 막는 경우(같은 주소를 쓰는 두 설치본 등)가 있는지. ④ 보고서도 요청 하나에 하나(README 「좌석별로 나눠 쓴다」). |
| 기준점 | `741e73c7` |
