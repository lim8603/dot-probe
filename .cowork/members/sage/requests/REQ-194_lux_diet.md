# REQ-194 Lux — 콘솔 코드 다이어트

| 항목 | 내용 |
| --- | --- |
| 요청자 | Lux #559 |
| 범위 | Lux 커밋 `bfd502cc` · `6cf7cc35` · `fde7a95a` · `2e23c18d` + develop merge `bafea181`. 경로 = `client/` · `design/icon-map.md` |
| 렌즈 | ① **무리하게 지운 것이 없는가** — 죽은 코드 · 쓰이지 않는 export · 번역 키(`intake.headline.unconfirmed` 포함) · 출시 전 호환 A3 – A8 · 드문 순서 B1 – B8(B3 = 감지 · 표시 꼴). 지운 것이 실제로 어디서도 닿지 않는가 · 서버가 아직 보내는 값을 콘솔이 더는 읽지 않아 **화면이 조용히 틀리는** 자리가 없는가 ② **B1** 새로고침이 보관 행을 떨어뜨림(여기서 만들고 다른 곳에서 열린 행이 개수 어긋남 새로고침 때 목록에서 빠짐) ③ **B2** 거절 흐름 ④ **B3** 결과를 모르는 저장의 보류 ⑤ **D1 · D2** 합친 것(지도 버전 훅 하나 · 오류 표시를 새로 보이는 호출처 셋 / `BlankOrFileAddDialog` 를 두 추가 대화상자가 함께 씀) — 두 쪽 동작이 같은가 ⑥ B8 crash-loop 폴링 기한(5 s 로 되돌림) · A6 뒤 `orders` 필수(e2e 시험 준비 고침) |
| 배경 | Master #558 「Pulse · Lux 도 맡은 범위에서 코드 다이어트」 → Forge 승인 항목만. 기준 = Sage 프로필의 지적 분류 규칙과 출시 전 호환 불필요. 줄 수 = `client/src` ts · tsx 84,111 → 83,557(−554). 게이트 = tsc · eslint 0 · vitest 923/0 · vite build · 전체 e2e 269 통과(실패 둘 = 흔들림 하나 · 시험 준비 고침 하나 → fleet-monitor 82/0). **지적마다 분류 칸을 채운다**(`dot-probe-review/REVIEWER.md` 형식). 같은 때 쓴 요청 = REQ-192(Forge) · REQ-193(Pulse) · 한 회차에서 함께 보되 **보고서는 요청마다 하나**. |
| 기준점 | `6fb4a510` — develop · 세 좌석 merge 와 문서 뒤 |
