# REQ-173 Lux — 지도 팝업 맞춤 이동 · 페이지를 떠나며 끊긴 토큰 갱신 · e2e 시드의 관제 주소

| 항목 | 내용 |
| --- | --- |
| 요청자 | Lux #537 (처리 = Lux) |
| 범위 | `3aa23a14`(`client/src/features/layout/LayoutCanvas.tsx` `panIntoView` 가 현재 프레임 · 미끄럼 없는 자리에서 팝업을 잼) · `e08d3fa1`(`client/src/api/client.ts` `pagehide` 뒤 실패한 갱신은 세션 유지 · `pageshow` 에서 되돌림 · `expireSession` 한 자리 · `client/src/api/client.test.ts` · `client/e2e/seed.setup.ts` `repointFleets`) · merge `d5ea8ad1` |
| 렌즈 | ① `panIntoView` 가 미끄럼을 버리고 재므로, 팝업이 열린 채 사람이 지도를 목표에서 멀리 옮긴 뒤 창 크기가 바뀌거나 팝업이 커지면 지도가 목표 쪽으로 이동한다(#523 이전 동작) — 사람의 지도 조작을 빼앗는 경우가 있는가 ② `pagehide` 전제가 깨지는 경우(다른 브라우저 · 끊긴 요청의 실패가 `pagehide` 보다 먼저 옴 · bfcache 복원)에 세션을 잘못 유지하거나 잘못 끝내는가 · 로그아웃 뒤의 다른 탭 ③ 시드가 다시 가리키는 관제 설치의 범위가 e2e DB 밖(판 스택)을 건드리는가 |
| 배경 | e2e 흔들림 두 건(`fleet-monitor` 「one per press」 105 회 중 11 실패 · `drive-limits` 로그인 튕김 8 회 중 3)의 원인이 모두 화면 결함이었다. 서버 무응답으로 갱신이 실패할 때도 로그아웃하는 계약은 이 범위 밖(다음 Lux 조각에서 바꿈). **보고서도 요청 하나에 하나** — 같은 때의 REQ-171(Forge) · REQ-172(Pulse) 와 한 회차에서 보되 보고서는 요청마다 따로 쓴다. |
| 기준점 | `890dad98` — REQ-168 – 170 의 기준점 `e282d65a` 뒤의 코드 커밋은 REQ-171 – 173 으로 빠짐없다 |

## 알려진 한계

- Lux 확인 = tsc 0 · eslint 0 · vitest 893 · e2e 전체 242 통과 · 1 건너뜀 · 0 실패 · 고친 뒤 60 / 60 · 10 / 10(Chrome). 다른 브라우저 미확인.
