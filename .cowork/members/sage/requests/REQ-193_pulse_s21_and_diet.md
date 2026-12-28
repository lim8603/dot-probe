# REQ-193 Pulse — TASK-207 S21(대상을 이름하는 카운터 명령) 과 로봇 쪽 코드 다이어트

| 항목 | 내용 |
| --- | --- |
| 요청자 | Pulse #560 |
| 범위 | Pulse 커밋 `a6464996` (S21 · merge `e91a074a`) + `e91a074a..7fc7f7e6` 의 Pulse 커밋 전부(`429af31e` · `938d110f` · `252c5ff7` · `5b587275` · `6d20f03b` · `f8d4c815` · `59815abd` · `c128c200` · `0d90ae54` · `3004cfaf` · `4c2806ea` · `13194150` · `7d35e4c8` · `e31438da` · `8d8af09c` · `7483e8bd` · `3defa1ff` · `e8821d34` · `e9a75537` · `7fc7f7e6` · develop merge `0162e168`). 경로 = `servers/robot` · conduit · maintenance-sqlite · `probe-recording` · `servers/fleet` 의 conduit 시험 둘(허브로 옮김) |
| 렌즈 | ① **무리하게 지운 것이 없는가** — C2-4 · C3-1 – C3-10 · 중복 합치기 · L1(conduit gRPC 전송 은퇴 · `ConduitAdapter` · `ConduitRobotServer` · proto 서비스 · `StateSubscribe` · `HandoverAck`). 걷은 처리가 막던 경우가 지금 **무언정지 · 조용한 오류 · 오더 유실 · 안전**으로 이어지는 순서가 있는지 · 옮기지 않은 시험(「답하지 않는 로봇」의 init · sync 절반)이 지키던 성질이 다른 시험에 남았는가 ② **기한 없는 take-up 대기**(`6d20f03b` · 포트 작업 · 문 통과가 늦게 잡힌 주행을 기다림 · 로그 한 번) — 런타임이 죽었을 때 감독자가 끝내는 길이 실제로 있는가 · 영영 기다리는 순서가 없는가 ③ **C3-7 · C3-8 뒤 충전 점검**(뱅크 침묵 특례 · 충전 끝 대기 은퇴 · ADR-090) — 실패 때 로봇이 충전기에 머무는 것(stay)과 알람이 어느 순서에서도 서는가 ④ **S21**(`RestoreCountersTo` 새 태그 · 명령 머리의 대상 칸 · 하드웨어 값 빈 값 규칙 · `WRONG_CONTROLLER` · 알림의 신원) — TASK-207 §13.8 · §13.9 와 맞는가 ⑤ gRPC 시험을 대신한 허브 시험(`conduit_alarms` · `conduit_recovery`)이 같은 것을 증명하는가 |
| 배경 | S21 은 develop 에 merge 됐지만 독립 리뷰를 받지 않았다. 다이어트는 Master #558 결정(L1 · C3-7 · C3-8)과 승인 항목이다 — 기준 = Sage 프로필의 지적 분류 규칙과 출시 전 호환 불필요. 줄 수 = `.rs` · `.proto` 51,446 → 49,090(−2,356). 게이트 = RT PC 2,438/0 · 관제 conduit 시험 11/0. **지적마다 분류 칸을 채운다**(`dot-probe-review/REVIEWER.md` 형식). 같은 때 쓴 요청 = REQ-192(Forge) · REQ-194(Lux) · 한 회차에서 함께 보되 **보고서는 요청마다 하나**. |
| 기준점 | `6fb4a510` — develop · 세 좌석 merge 와 문서 뒤 |
