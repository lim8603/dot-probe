# REQ-169 Pulse — 경고한 출발의 다시 섬 · 늦게 온 상한 해제 · 드릴 사전 점검

| 항목 | 내용 |
| --- | --- |
| 요청자 | Pulse #536 (처리 = Pulse) |
| 범위 | **로봇** = `1334aafa`(REQ-167 R4 = 경고가 끝난 틱에 출발이 정지 상태를 지웠는데 바퀴가 돌기 전에 다시 서면 다음 출발에 경고가 빠짐 → 경고한 출발이 끝낸 정지는 움직일 때까지 남김 · R6 = 작업 끝의 상한 해제가 다음 작업 상한과 같은 번호 → 새 명령 `SpeedCapEnd { take }` 는 그 take 이하의 상한만 풂 · merge `f4da44ea`). **드릴** = `62ac51b3`(사전 점검이 이름의 첫 행 대신 살아 있는 Solution 을 고름 · `deploy/drills/drill_preflight.py` · `deploy/drills/tests/test_drill_preflight.py` · merge `b9412ef1`) |
| 렌즈 | ① **안전** = `1334aafa` R4 뒤에도 상한 0 · 일시정지 · 비상정지 · 브레이크 체결이 겹칠 때 경고 없이 출발하는 순서가 남았는가(P 출발 경고 규칙) ② R6 의 `SpeedCapEnd { take }` 가 take 번호가 감기거나 재기동으로 처음부터 셀 때 다음 작업의 상한을 풀거나, 끝난 take 의 늦은 상한을 받아들이는가 ③ `62ac51b3` 의 lifecycle 판정이 살아 있는 Solution 이 둘이거나 없는 경우에 잘못된 지시(start · 다시 시드)를 내는가 |
| 배경 | REQ-167 보고서(`review_2026-12-06_001`)의 로봇 몫 R4 · R6 고침과 그 회차 드릴 도구 고침을 아직 독립 리뷰가 보지 않았다. **보고서도 요청 하나에 하나** — 같은 때의 REQ-168(Forge) · REQ-170(Lux) 와 한 회차에서 보되 보고서는 요청마다 따로 쓴다. 근거 = ADR-103 D12 · `design_notes/TASK-134_T8_speed_cap.md` §4.3 · `interface_contract.md` §4.8(계약 7) |
| 기준점 | `8c591f25` — REQ-167 기준점 `8078da88` 뒤의 코드 커밋은 REQ-168 – 170 으로 빠짐없다 |

## 알려진 한계

- Pulse 확인 = 빨간 시험 먼저 · RT PC 게이트 PASS(develop `115dc649` · 2,417 / 0). 출발 경고 표시등은 실물로 보지 못했다(시험 · 실제 스택 시뮬 로봇만).
