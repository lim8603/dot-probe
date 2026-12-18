# REQ-196 Pulse — B172 다시 올림: S21 · 로봇 쪽 다이어트 · 리뷰 003 고침 · 드릴 도구

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #565 (Pulse 몫) |
| 범위 | ① REQ-193 범위 그대로(S21 `1115a550` · merge `ad02cbc3` + `ad02cbc3..6906ada6` Pulse 커밋 · merge `bbebeadb`) — **review_2026-12-12_003 의 R1 · R2 는 이미 받았으니 다시 올리지 않는다** ② 그 처리 `ce0c067a`(R1 시험 고정) · `8a47c4f8`(R2 SMBIOS 자르기) · merge `4e137be8` ③ 드릴 도구 `c1304f44`(D11 · merge `86883931`) · `387a2179` · `76deb29a`(D3 = 출시 하한 · merge `b5d6b48e`). 경로 = `servers/robot` · conduit · maintenance-sqlite · `probe-recording` · `core/probe-system` · `servers/fleet` 의 conduit 시험 · `deploy/drills/counters_*.py` |
| 렌즈 | ① **REQ-193 에서 끊겨 못 본 것** — 보고서 003 은 시험을 돌리지 않았고(「미실행」) 렌즈 ① 의 걷은 항목을 하나하나 다루지 않았다: C2-4 · C3-1 – C3-10 각각 · L1(conduit gRPC 전송 은퇴) — 걷은 처리가 막던 경우가 지금 **무언정지 · 조용한 오류 · 오더 유실 · 안전**으로 이어지는 순서 · 옮기지 않은 시험이 지키던 성질 · REQ-193 렌즈 ③ 충전 점검(C3-7 · C3-8) · ⑤ 허브 시험이 같은 것을 증명하는가 ② **R1 · R2 처리의 확인** — R1 은 「전제 불성립」으로 닫았다(수락 대기 중에도 단계 기한이 돌아 `PIO_TIMEOUT_*` 로 끝남 · 시험 둘로 고정): 그 판단이 맞는가 · 기한이 돌지 않는 다른 대기가 남았는가 · R2 SMBIOS 자르기가 정상 길이 표에서 아무것도 바꾸지 않는가 ③ **드릴 판정이 무엇을 놓치는가** — D11(다른 제어기로 다시 보낸 복구 = `WRONG_CONTROLLER` · 명령 없음 · 복구 행 없음) · D3(S21 판 → 지금 판 · 교체 · 셈 이어짐 · `verified`) 의 `judge_*` 가 통과시키면 안 되는 결과를 통과시키는 경우 |
| 배경 | B172(Master #561). 오늘 TASK-207 S24 드릴 D1 – D11 PASS(RT PC D2 · 메인 PC 열 장면 · TASK-207 §13.11). 게이트 = RT PC pulse-gate 2,440/0(`8a47c4f8`) · 드릴 시험 232 OK. **지적마다 분류 칸을 채운다**(`dot-probe-review/REVIEWER.md` 형식). 같은 때 쓴 요청 = REQ-195(Forge) · REQ-197(Lux) · **보고서는 요청마다 하나**. |
| 기준점 | `de5bd7fc` — 지난 회차 기준점 그대로(① 은 그 앞 커밋 · ② · ③ 은 그 뒤) |
