# REQ-210 ADR-113 개정 확인 — REQ-209 지적 8 건이 설계에 바르게 닫혔는가 (코드 전)

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #580 |
| 범위 | 설계 문서만 — `.cowork/03_design_artifacts/adrs/ADR-113_One_Contract_Version_Before_Going_Public.md`(D3 · D4 · D8 개정) · `.cowork/03_design_artifacts/design_notes/contract_v7_fields.md` §6 · 보고서 `review_2026-12-20_001.md` 의 처리 절. 대조 코드는 REQ-209 와 같다. |
| 렌즈 | ① R1 – R8 이 하나씩 닫혔는가(처리 절의 주장과 ADR 본문 대조) ② 고친 모양이 새로 만든 결함 — 특히 `release` 묶음으로 `released_until` 을 바꿀 때 관제의 복원 · 감시 · 시험이 기대는 자리 · `RouteReport` 를 따로 된 메시지로 둔 것의 유실 · 순서(재접속 · 관제 재시작 · 이중화 승격) · `SayRoute` 를 인자 없이 둔 것 ③ 해시 입력 바이트 규격이 모호하지 않은가(제3자가 같은 값을 낼 수 있는가) ④ 대역 로봇이 `held_route` · `release` 를 말하지 않을 때 관제가 바르게 읽는가. |
| 배경 | REQ-209 보고서 8 건(높음 4 · 중간 3 · 낮음 1)을 모두 받아들였다. 판 접기 구현(D1 · D2)은 별도 브랜치에서 진행 중이고 범위 밖이다. 확인 리뷰라 새 범위를 넓히지 않는다 — 새 결함은 고친 자리에서 생긴 것만. 보고서는 요청 하나에 하나. |
