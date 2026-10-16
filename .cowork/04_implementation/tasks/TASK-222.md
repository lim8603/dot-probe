# TASK-222 — PIO 단계 타임아웃 알람 · 주행 실패 알람 (ADR-085 §#310)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#310)** — 메인 S1 Done(`77238cbf`) · Pulse S2 – S4 대기 |
| 담당 | Forge + Sage · 로봇 쪽 = Pulse |
| Milestone | MS-005 · MS-006 |
| Intent | INT-002 · INT-006 |
| 유래 | #310 P16 무언정지 점검 → Master 교정 「PIO 타임아웃은 그 자체가 알람 · 주행 실패는 주행 실패 알람 · 알람은 함께 서고 모두 보고 · 단계마다 코드」 → 권고 T1 – T8 「권고대로」 |
| 관련 | ADR-085 D7 · D9 · §#310 보강(정본) · ADR-079(카탈로그 · Am.10 해제 증거) · P16(`domain_principles.md`) · 근거 표 = [P16_silent_stop_sweep.md](P16_silent_stop_sweep.md) §0 · B20(콘솔 번역 묶음) |

## 1. 목표

PIO 단계가 시한을 넘으면 그 단계의 알람이 서고, 주행이 실패하면 주행 실패 알람이 선다. 같은 사건의 알람은 서로 가리지 않고 함께
서며, 로봇은 선 알람을 모두 보고한다. 지금은 `PIO_TIMEOUT` 이 「Never raised」이고 주행 실패는 `NavigationFailed` 이벤트뿐이라,
이재 뒤 도크 안 시한(T5)과 물러남 실패(T3)에서 로봇이 알람 없이 `Halted` 로 선다.

## 2. 조각

| # | 내용 | 몫 | 확인 |
|---|---|---|---|
| S1 | 규약 한 번의 실행 16 단계 상한(Solution 저장 때 거절 · `MAX_RUN_STAGES`) | 메인 | ✅ `77238cbf` — 단위 시험(공통 · 갈래 · 표준 본문) · 변이(상한 10 → 표준 본문 검사 실패) |
| S2 | 카탈로그 — `PIO_TIMEOUT_{RECEIVE,DELIVER,CHARGE}_00` – `_15`(옛 `PIO_TIMEOUT` 은 이름만) · `PATH_LEG_UNDRIVABLE` · `PRECISE_LEG_MISSED` · `PATH_DEVIATION` | Pulse | 카탈로그 시험 |
| S3 | 실행기가 시한을 만난 자리에서 단계 알람을 세우고 해제(T2 – T6 · T8) — 도크 밖 Warning · ALL_OFF 를 마치면 해제 / 이재 중 · 이재 뒤 도크 안 Emergency · 사람 리셋 / 이재 중은 `PIO_TRANSFER_FAULT` 와 함께 | Pulse | 단계 자리마다 시험 · 물러남 성공 · 실패 · 함께 서는 알람 |
| S3b | 신호 없는 받기의 「짐 없음」 = `PAYLOAD_ABSENT_AT_PORT` Warning · 로봇이 진입 노드에 서면 해제(ADR-085 §#310 N2 정정 · Master 「권고대로」) | Pulse | 진입 전 · 들기 전 두 층 시험 |
| S3c | 설비 pause — 켜지면 `EQUIPMENT_PAUSED` Caution(꺼지면 해제) · 한 번의 pause 가 상한(기본 300 s 잠정)을 넘으면 그 단계의 PIO 타임아웃 알람으로(J3 · Master 「권고대로」) | Pulse | pause 시작 · 해제 · 상한 초과 시험 |
| S4 | 주행 실패 알람(T7) — `LegFault` 를 알람으로 · 주행 중 이탈 감시(선까지 거리 · 헤딩 오차 > 모델 설정 문턱) | Pulse | 이탈 시험 · 모델 설정 |
| S5a | 관제 충전 알람의 「다시 보냄」 문구 — 로봇이 작업 거절 알람으로 서 있으면 변형 `held`(「로봇 알람이 풀린 뒤」) · J4 | 메인 | ✅ `9db2a2a2` — 관제 시험(변이 = 판정 전체를 거짓 → 실패) · vitest 로캘 셋 |
| S5 | 콘솔 번역 — 새 코드들 · B20 묶음과 함께(콘솔은 아직 로봇 알람 코드를 번역하지 않는다) | 메인 | vitest · 로캘 셋 |
| S7 | 포트마다 pause 상한 덮어쓰기 `direct_comm.pause_limit_s` — 월드 칸 · Solution 검증 · 편집기 · conduit → 로봇(없으면 기본 300 s) | 메인 계약 → Pulse 소비 | 왕복 시험 · 편집기 |
| S6 | 드릴 — 가상 설비로 단계 시한을 일으켜 알람 · 해제 · 보고를 끝에서 끝까지 | 메인 + Pulse | 개발 스택 드릴 |

## 3. 정해진 것 (ADR-085 §#310)

- 흐름 = 타임아웃 → 그 단계의 알람 → 등급대로 처리 → 이벤트(D9 실패 보고)로 오류 보고. 번호 = 실패 보고의 `stage`(공통 단계 뒤 갈래 단계를 이어 센다).
- 이재 전 물러남 · ALL_OFF · 재시도 규칙(D7 · D8)은 그대로다.
- 관제는 로봇 알람 집합을 그대로 받는다 — 새 계약 없음.
