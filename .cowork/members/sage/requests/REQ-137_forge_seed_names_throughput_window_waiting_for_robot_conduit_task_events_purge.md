# REQ-137 Forge — 꺼진 링크 앞 정지 판정 · 기준 시드 이름 · 처리량 창 · 로봇 대기 · conduit 태스크 사건 · 시험 데이터 정리 도구

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #502 |
| 범위 | 메인 커밋 다섯 — `df785c90`(리뷰 002 R1 · #499) · `de747827`(시드 이름) · `e01a88ae`(처리량 창 · 로봇 대기 계약) · `26f0d010`(conduit 태스크 사건) · `b8e7563c`(정리 도구). 경로 = `servers/fleet/src/{fleet_core,serve,wire,timeline_index,openapi}.rs` · `servers/fleet/openapi.json` · `servers/solution/src/seed/{knowledge,spec,layout_tests,tests}.rs` · `servers/solution/src/bin/seed.rs` · `data/site_knowledge/vocabulary.toml` · `data/reference_seeds/BATT-*.toml` · `deploy/purge-test-data.mjs`. 대조 기준 = ADR-056(운영 기록) · ADR-051(복구 보고) · ADR-100(기준 시드) · ADR-068 결정 6 #496 · 도메인 원칙(무언정지 · 단조 시계 · 한 시계) |
| 렌즈 | 정확성(사건이 두 번 · 0 번 나오는 길) · 한 시계(이동 창 끝과 운영 기록 도장이 같은 시계인가) · 계약(OpenAPI · 생성물 · 필수 칸 추가가 옛 소비자를 깨는가) · 데이터 안전(정리 도구가 사람의 작업을 지우는 길) |
| 배경 | Master #502 「임무 진척 12 % 43/364 … 받은 오더 대비 완료 비율의 단위시간?」 → 처리율 칸(1 · 2 · 4 · 8 · 24 시간 + 커스텀 10 – 1440 분). Lux 발견 「미배정 늘 0」 · 「오늘 완료 태스크 0」 → 실제 로봇 링크(conduit)는 상태 보고로 태스크를 맞추며 사건을 내지 않았다(운영 기록 Task* 0 건). 시드 이름 = Master #493 결정(`{산업 code}-{대수}[-{variant}]`) |
| 기준점 | `be363d1a` — develop · 메인 #499 마감 |

## 의심

- **① `26f0d010` 사건 두 번**: 태스크 사건도 보내고 상태 보고에 `reported_task` 도 싣는 로봇에서, 보고가 먼저 `InProgress` 를 만들면 사건 길은 다시 내지 않는다(`noted`). 반대 순서(사건이 먼저 `start()` → 같은 틱 보고)와, `start()` 가 실패하는 상태(`Assigned` 에서 바로 `TaskStarted`)에서 사건이 빠지거나 두 번 나오는 길이 있는가.
- **② `26f0d010` 재시작 복구**: 관제가 다시 떠서 복구 보고의 완료 목록을 받으면, 그동안 끝난 태스크마다 지금 시각으로 `TaskStarted` + `TaskCompleted` 가 나간다 — 운영 기록 · 처리량이 재시작 순간에 몰려 세는 것을 받아들일 수 있는가 · 이미 끝낸 태스크가 원장 복원 뒤 비종료로 돌아와 다시 세지는 길.
- **③ `26f0d010` 보류 임무의 늦은 단계**: `Cancelled` 인 단계를 「끝난 것은 끝난 것」으로 `Completed` 로 바꿀 때 `TaskCompleted` 를 낸다 — 취소된 뒤 완료로 바뀐 태스크가 처리량에 세지는 것이 맞는가.
- **④ `e01a88ae` 이동 창**: 창 끝 = 지금 + 1 ms(벽시계 `wall_now_ms`) · 운영 기록 도장 = 프레임의 같은 함수. 벽시계가 뒤로 가면(NTP 보정) 창이 비거나 겹치는가 · `window_minutes` 0 · 매우 큰 값의 clamp.
- **⑤ `e01a88ae` `waiting_for_robot`**: 의존이 끝난 `Pending` 태스크가 있으면 참 — 보류(사람 확인) 임무 · 충전 · 비켜 주기 같은 관제 내부 임무도 「미배정」으로 세지는가(콘솔은 주문 단위로 셈 · Lux `2b3a0230`).
- **⑥ `de747827` 이름 계산**: spec 파일 이름 ≠ 계산된 이름이면 생성기가 거절 — 산업 `code` 를 바꾸면 이미 적재된 Solution 행(맵 · 설비 타입 이름 앞머리)과 어긋나는 길 · `variant` 검사.
- **⑦ `b8e7563c` 정리 도구**: 작업지시서 · 배경을 시험 이름으로만 — 시험 이름 규칙(`TEST_NAME`)이 사람 이름과 겹치는 경우(`t-%` · `wi-%`).
- **⑧ `df785c90`**: 릴리스로 달리는 로봇이 꺼진 링크 앞 노드에서 서는 판정 — 처리 절(`review_2026-11-26_002.md`)과 같은가.

## 알려진 한계

- `26f0d010` 의 실스택 확인 = 200aa 판(BATT-200 · 21:04 –)에서 운영 기록 Task* 수로 — 이 요청 시점에는 미확인.
- 처리율 · 미배정 실화면 = Lux 확인(`storages/e2e/shots/503-live/`) · 관제 API 를 Solution 토큰으로 직접 부르면 `wrong token type`(정상).
- `b8e7563c` 은 도구를 실행하지 않았다(대상 세기 질의만 읽기 전용으로).
- 운영 기록 요약 `/timeline/summary` 는 콘솔 소비처가 없어졌지만 남긴다(ADR-056 계약).
