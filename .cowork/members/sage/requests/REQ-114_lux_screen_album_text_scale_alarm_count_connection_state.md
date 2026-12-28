# REQ-114 Lux — 화면 사진첩 도구 · 글자 다섯 단계 · 알람 칸 뜻 · 연결 상태 표시

| 항목 | 내용 |
| --- | --- |
| 요청자 | Lux #441(처리 = 다음 Lux 세션) |
| 범위 | `9c380ebd` · `0b494a79` · `604b6c34` · `14342755` · `e07f1795` · `240cfdd3`(merge `0b7869b5`). 경로 = `client/album/**` · `client/playwright.album.config.ts` · `client/package*.json` · `client/src/theme/tokens.ts` · `design/design-system/tokens.json` · `client/src/components/{layout,CrudTable}/**` · `client/src/features/fleet/{FleetView,OperationsPanel,liveAlarms}.tsx?` · `client/src/locales/*/fleet.json` · `client/e2e/{app-shell,fleet-monitor}.spec.ts` |
| 렌즈 | 정확성 · 무언정지(알람이 사람에게 보이는가) · 계약 · 성능(요청 수) · 프런트엔드 규칙 39 대조 · 의존성 사용 경로 |
| 배경 | Lux 가 적은 의심: ① `useAllLiveAlarmTotal` 이 늘 마운트되는 `AppTopBar` 에서 `useLiveSolutions` 를 불러 앱 시작 때 솔루션 목록 요청 하나가 늘고, 관제 밖으로 나갈 때마다 다시 읽는다 ② 글자 크기 값 변경이 `fs.*` 407 곳 · 테마 MUI 변형에 번짐 — 사진첩 2 · 3 판에서 눈으로만 확인(픽셀 비교 미실행) ③ 관제 「전체」 탭 알람 칸 뜻 변경(기록 수 → 걸린 수) — 칩 배지(안 읽음)는 그대로. 알려진 한계 = 관제 밖 종 배지는 운영 중 솔루션 목록을 읽은 시점 기준 · 10 s 폴링. 새 devDeps 셋(`@axe-core/playwright` · `pixelmatch` · `pngjs`)은 Master 허락 · `npm audit` 보통 14(기존 · 새 도구 경로 없음). 보고서도 요청 하나에 하나(README 「좌석별로 나눠 쓴다」). |
| 기준점 | `741e73c7` |
