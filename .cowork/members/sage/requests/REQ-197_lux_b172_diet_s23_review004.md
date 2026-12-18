# REQ-197 Lux — B172 다시 올림: 콘솔 다이어트 · S23 · 리뷰 004 고침

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #565 (Lux 몫) |
| 범위 | ① REQ-194 범위 그대로(`10e0ec58` · `37b25233` · `0fd19ff4` · `45f0a5eb` + merge `0f32dac5`) — **review_2026-12-12_004 의 R1 – R4 는 이미 받았으니 다시 올리지 않는다** ② S23 `7789e2c7` · `6b2e3c39` · `3f65ff65` · `8f613566`(merge `bf90a714`) ③ 004 처리 `40d3e79b` · `76da68fb` · `5e0eb243`(merge `ab463602`). 경로 = `client/` · `design/icon-map.md` |
| 렌즈 | ① **REQ-194 에서 끊겨 못 본 것** — 보고서 004 「미실행」: **D1 `useMapVersions.ts` · D2 `BlankOrFileAddDialog.tsx` 전문 대조**(합치기 전 두 쪽과 동작이 같은가) · tsc · eslint · vitest 실행 · 걷은 A3 – A8 · B1 – B8 하나하나에서 서버가 아직 보내는 값을 콘솔이 더는 읽지 않아 **화면이 조용히 틀리는** 자리 ② **S23** — 복구 거절 · 사실 문구(ko · en · zh) · 다른 제어기의 거절이 요청을 「모름」으로 남김 · `isRequestEnded` 의 보류 풀기 · 겹친 복구를 계산하지 않고 개수로 보임 · 신원 없는 행 안내 — 서버 답(`overlapped_restores` · `identity_missing` · `robot_counters_unsupported`)과 화면이 어긋나는 경우 ③ **R1 – R3 고침의 확인** — 알람 합계 = 전체 − 경고(모르는 등급은 보이는 쪽) · 비 JSON 409 = 거절 · 저장 중 편집 잠금(`editLocked`) — 고침이 지적을 닫는가 · 같은 증상이 다른 화면에 남았는가 |
| 배경 | B172(Master #561). Forge #565 의 Solution 고침 `92e760db` 로 옛 판 로봇에 쓰기를 하면 이제 `robot_counters_unsupported`(재시도 0)가 온다 — 콘솔은 이 코드를 이미 번역한다(`locales/*/solution.json`) · 화면이 「업데이트 먼저」로 읽히는지 함께 본다. 게이트 = tsc · eslint 0 · vitest 934/0 · e2e `fleet-pairs` + `fleet-monitor` 87 · robot-counters 20/0. **지적마다 분류 칸을 채운다**(`dot-probe-review/REVIEWER.md` 형식). 같은 때 쓴 요청 = REQ-195(Forge) · REQ-196(Pulse) · **보고서는 요청마다 하나**. |
| 기준점 | `de5bd7fc` — 지난 회차 기준점 그대로(① 은 그 앞 커밋 · ② · ③ 은 그 뒤) |
