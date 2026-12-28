# REQ-172 Pulse — handover 드릴 4 판(그림자 일시정지 R1 · R2) · 드릴 사전 점검의 같은 이름 live 둘

| 항목 | 내용 |
| --- | --- |
| 요청자 | Pulse #536 (처리 = Pulse) |
| 범위 | `eb8569e1`(리뷰 2026-12-07 002 R1 고침 · `deploy/drills/drill_preflight.py` · `deploy/drills/tests/test_drill_preflight.py`) · `1dcb75a2`(wip · 4 판 초안) · `c895c037`(`deploy/drills/handover_drill.py` `--run 4` · `deploy/drills/tests/test_handover_drill.py` 판정 시험 9) · merge `a71dd030` |
| 렌즈 | ① 4 판 판정이 그림자 일시정지의 결함을 놓치는가(R1 = 들림 · 못 들음 동안 Resume 0 · 길이 비면 Resume 한 번 / R2 = 내준 길 노드에 선 로봇을 보고 뒤 로봇을 세움) — 판정이 관제 로그 · 인터럽트를 읽는 순서 · 시각 경합(드릴이 프레임을 읽기 전에 Pause 가 나가는 틱) ② 실패 경로에서 스택 · 지도(`5c4a599b`)가 되돌려지는가 ③ 사전 점검이 같은 이름의 live 둘 · 없음 · 하나에서 바른 안내(멈춤 · seed · start)를 내는가 |
| 배경 | TASK-134 T1c 리뷰 R1 · R2 고침(`3ead6ed9`)을 실제 스택에서 처음 본 드릴과, REQ-169 보고서의 R1 고침이다. 드릴 도구도 판정을 잘못하면 결함을 통과시킨다. **보고서도 요청 하나에 하나** — 같은 때의 REQ-171(Forge) · REQ-173(Lux) 와 한 회차에서 보되 보고서는 요청마다 따로 쓴다. |
| 기준점 | `37447d00` — REQ-168 – 170 의 기준점 `8c591f25` 뒤의 코드 커밋은 REQ-171 – 173 으로 빠짐없다 |

## 알려진 한계

- Pulse 확인 = `deploy/drills/tests/test_*.py` 모두 통과(메인 재확인 13 / 13) · 4 판 세 번째 실행 PASS. 첫 두 실행은 드릴 결함으로 실패(고친 뒤 세 번째). Python lint 는 이 호스트에 없어 돌리지 않았다.
- 그림자가 쥔 동안 다른 hold 의 Resume(구역 · release 단계 · 경로 끝)은 실제 스택에서 일부러 만들지 못했다(결정적 시험만).
