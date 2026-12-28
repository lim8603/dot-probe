# REQ-143 Lux — e2e 데모 층 고정 픽스처 · 기준 시드 이름 · 인계 대기 알람 문구 · 처리율 메뉴 Escape

| 항목 | 내용 |
| --- | --- |
| 요청자 | Lux #505 · #506 (merge = Forge #507) |
| 범위 | Lux 커밋 일곱 — `51b52d63` · `64e8f6a9`(merge `c400b1a6`) · `3ebadd39` · `880be9b5` · `17714f17`(merge `873cd538`) · `09072285` · `23781b90`(merge `96a56184` · 방금 만든 행이 다른 쪽에 놓여도 목록에 남아 상세가 열림). 경로 = `client/src/hooks/useCrudResource.{ts,test.ts}` · `client/src/features/master/BackgroundsView.tsx` · `client/e2e/{fixtures.ts,fleet-monitor.spec.ts}` · `client/album/fleetMock.ts` · `client/playwright.bench.config.ts` · `client/src/features/layout/mapLabels.test.ts` · `client/src/features/fleet/KpiStrip.tsx` · `client/src/locales/{ko,en,zh}/fleet.json`. 대조 기준 = 리뷰 `review_2026-11-27_003.md` R1 처리 절 · `frontend_ux_conventions.md` · 관제 알람 코드 · params(`ea17a7ec` `runtime.rs` `waiting_alarm`) |
| 렌즈 | 시험 틀의 견고함(픽스처가 시험을 다른 층 · 다른 시드에 기대게 하지 않는가) · 키보드 · 포커스 · 문구와 서버 계약의 일치 |
| 배경 | 기준 시드 개명(`BATT-50` 등) 뒤 콘솔 기본 층 고르기가 이름순 첫 실행 솔루션으로 바뀌어 e2e 51 건이 「기본 층 = 데모」에 기대다 실패했다 → 공통 픽스처가 데모 층을 고정. 합친 상태 = tsc 0 · eslint 0 · vitest 755/0 · 전체 e2e 209 통과 / 1 실패(`robots.spec.ts:20` · 무관한 기존 결함 · 다음 Lux 일) |
| 기준점 | `93b4dc89` — develop · 두 merge 의 부모 |

## 의심 (Lux 가 적은 곳)

- 픽스처 `demoFloorId` — 데모 솔루션이 없으면 그 워커의 시험이 전부 실패한다(의도). 다른 실패 방식이 나은가.
- 초기화 스크립트의 「비어 있을 때만」 층을 고정하는 조건 — 시험이 스스로 층을 고른 경우를 덮지 않는가.
- `KpiStrip` 직접 입력 행의 키 처리 — `Escape` 만 상위로 통과시킨다. 다른 닫힘 · 이동 키(`Tab` 등)는.
- `useCrudResource` 의 refresh 가 쥔 행을 id 로 다시 읽는 비동기(쿼리가 바뀌면 버림) · `inScope` 가 목록의 기본 거르기를 정확 일치로 봄(배경의 `name` 거르기는 서버가 부분 일치).
- 인계 대기 알람 세 언어 문구 — params(`install` · `host` · `after_s`)와 관제 메시지 · 조치가 맞는가.

## 알려진 한계

- `browser.newContext()` 로 연 페이지에는 층 고정이 닿지 않는다.
- 쥔 행이 있는 쪽은 21 줄이 되고, 쪽 표시는 서버 합계 그대로다.
