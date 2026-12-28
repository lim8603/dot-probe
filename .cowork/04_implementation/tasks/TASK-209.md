# TASK-209 — 알람 해제 조건 정비 (ADR-079 Amendment 10 처리)

> **ADR-094 (#301)**: `fleet_port_pose_missing` 은 **ADR-094 로 걷힌다**(#301 · TASK-221 S3) — 도크 기하는 승격 검사가 막는다.

| 항목 | 값 |
|---|---|
| 상태 | **Done (#352)** — S6 = 해제 증거 칸(Pulse `23fefe53`) · 만료 = ADR-079 Am.12 로 걷음(#348) · 분류 칸 = 관제 `Alarm.category` → `AlarmLive.category` → 등급 배지 툴팁(`6f97493d`) · 〔#293〕 S1 – S5 Done |
| 담당 | Forge + Lux(콘솔) + Sage · 로봇 쪽 = Pulse |
| Milestone | MS-005 · MS-010 |
| Intent | INT-003 |
| 유래 | TASK-206 Q2 → Master 「경고성 알림은 실제 작업이 잘 되면 자동으로 지워져야 — 논의한 적 없음」 → ADR-079 Amendment 10 → 카탈로그 점검(#284 · 분석 에이전트 · 읽기 전용) |
| 근거 | ADR-079 D4 · Amendment 10(「점검 (#284)」 절에 코드별 목록) · ADR-056(타임라인 이벤트 색인) · ADR-055(알람 원천) |

## 1. 규칙 (Am.10)

- 경고는 「아직 확인되지 않음」 상태로 정의하고 **해제 증거**(정상 동작 중 로봇 · 관제가 스스로 관측하는 것)를 함께 적는다.
- 해제 증거를 적을 수 없는 일회성 사건은 알람이 아니라 **타임라인 이벤트**다.
- 등급별 해제 방식(D4)은 바뀌지 않는다.

## 2. 대상 (점검 결과)

| 몫 | 코드 | 처리 |
|---|---|---|
| 메인 · 관제 | `order_failed` · `order_partially_completed` · `fleet_unclean_stop` · `fleet_host_switched` · `fleet_version_switched` · `fleet_unreadable_orders` · `fleet_failover` · `fleet_crash_loop` · `fleet_db_rejoined` | **이벤트로 확정** — 지금 「알람 레인」에 등급을 달고 실려 미읽음 배지에 섞인다(`raise_fleet_alarm` · `raise_order_alarm` 은 이벤트만 쓰고 `AlarmManager` 에는 서지 않는다). `fleet_unreadable_orders` · `fleet_db_rejoined` 는 정리 완료 신호가 있는지 먼저 확인 |
| 메인 · 관제 | `order_payload_held` · `fleet_handover_overdue` · `order_deadline_exceeded`(보류 갈래) | **서 있는 알람 + 해제 증거** — 보류가 정리 · 재개되면 / 인계가 도착하면(`end_handover`) / 보류가 정리되면. 만료로 끝난 deadline 갈래는 이벤트 |
| 메인 · 관제 | `fleet_standby_lost` | 해제 짝이 있는데 이벤트 레인에 있다 → 서 있는 알람으로 옮길지 판단 |
| 메인 · 관제 | `robot_charge_held_laden` · `_unfit` · `robot_charge_stopped` · `robot_charge_failed`(#285 추가 · 같은 사다리) | SoC 로 Emergency 까지 오르는데 래치 없이 자동 해제 — D4 「Emergency = 사용자 해제」와 어긋남. 등급 상한 또는 래치 판단 |
| 메인 · 관제 | `robot_pulled_off_charger` | 원인(사람이 옮김)과 해제 증거(다음 충전 완료)가 무관 → 이벤트 후보 |
| 메인 · 관제 | `robot_state_mismatch` · `robot_task_mismatch` · `fleet_port_*` · `fleet_robot_pio_missing` | 복구 방식 표기 `Manual` 인데 실제로 자동 해제 — 표기 정정 |
| Pulse · 로봇 | `PIO_TIMEOUT` | 올리는 자리 없음(카탈로그 정의뿐) · 실패는 ADR-085 D9 실패 보고가 진다 → 이벤트로 · 카탈로그 코드는 불변(D7)이므로 「쓰지 않음」으로 남김 |
| Pulse · 로봇 | `SAFETY_LOOP_STOPPED` | Emergency 인데 재기동으로만 풀림(Critical 거동) — 등급 정정 판단 |

## 3. 슬라이스 (초안)

| S | 무엇 | 몫 | 검증 |
|---|---|---|---|
| S1 | 관제 이벤트 확정 9 — 이벤트 레인에서 등급 · 미읽음 배지를 떼고 타임라인 이벤트로 — **Done (#293)**: `AlarmRaised.standing`(기본 true · true 면 직렬화 생략) · `wire.rs` 가 `false` 를 System 레인 · 등급 없음으로(배지 · 띠 · 등급 수 · `/timeline/summary` 에서 빠짐) · 이벤트 8(`fleet_unreadable_orders` 는 정리 경로가 있어 S2 로) · 곁가지 = `TaskFailed` 가 알람 레인 Critical → 로봇 레인 · 등급 없음 | 메인 | 관제 시험 · 콘솔 vitest · e2e |
| S2 | 서 있는 알람 + 해제 증거 3(+ `fleet_standby_lost`) — `AlarmManager` 에 세우고 증거로 내림 — **Done (#293)**: `signal_order_holds`(매 틱 + `finish_tick` 끝 · `held` 에서 다시 맞춤 — 재기동 복원 · 재개 · 정리 · 철회 · 다른 곳으로 보냄이 따라옴) · 보류 갈래 deadline = Danger · `stand_fleet_alarm`(handover_overdue = `end_handover` 에서 해제 · standby_lost) · `fleet_unreadable_orders` = 남은 수 · 마지막 정리에 해제 · 변이 5/5 | 메인 | 관제 시험(세움 → 증거 → 내림 · 증거 없이 남음) · 변이 |
| S3 | 충전 보류 계열 등급 · `robot_pulled_off_charger` · 표기 정정 — **Done (#293)**: 충전 보류 계열 = Danger 상한(Master 「권고대로」 · ADR-035 Am.4) · `robot_pulled_off_charger` = 이벤트(끌려 나간 순간 한 번) · 복구 `Manual` → `Auto` 5(mismatch · task_mismatch · port_protocol · port_pose · robot_pio) | 메인 | 관제 시험 |
| S4 | 콘솔 — 알람 띠 · 타임라인 · 배지의 구분(디자인 확인 한 번) — **Done (#293)**: 디자인 요청 없이 기존 관용구(#198 위임) — System 레인 `AlarmRaised` = 「사건 기록」 · 서 있는 알람 출처 = 「관제」 · 「주문 MES-7」 · B40 띠 중복 키(`<h2>` 안 `<h6>` 남음) | 메인(Lux) | e2e |
| S5 | 로봇 쪽 둘 — **Done (Pulse #286 `bd89351c`)**: `SAFETY_LOOP_STOPPED` = **Critical**(안전 스레드 패닉 → 프로세스 종료 · 사용자 해제를 처리할 루프가 없어 재시작으로만 풀림 → D4 Critical 이 사실과 맞다 · Am.1 은 올림만 허용하므로 모델이 Emergency 로 낮출 수 없다). 패닉 경로의 마지막 발행이 카탈로그 등급을 읽는다(`publish_safety_loop_stopped`) · 관제 보고 = Critical / Manual. `PIO_TIMEOUT` = 올리는 자리 없음 확인(실패는 작업 결과 보고 · 짐이 움직이던 중이면 `PIO_TRANSFER_FAULT`) → 카탈로그 주석 「Never raised · 이름 재사용 금지로 남음」 · 단계 설명(`probe-world` · OpenAPI · 클라이언트 생성 코드)에서 이 코드를 가리키던 문장 정정. 변이 = 카탈로그 등급 되돌림 → 시험 둘 실패 | Pulse | 로봇 시험 |
| S6 | 규칙을 카탈로그 정의 자리에 — 새 코드를 더할 때 해제 증거 칸을 쓰게(시험 또는 리뷰 체크) · #291 받음 = ADR-079 D2 · D3 카탈로그 알람 **만료** · 안전 스레드 적용(`AlarmSpec` 에 칸 없음 — 구현하거나 만료를 걷는 Amendment · 착수 때 판정) · D5 **분류 칸**을 관제 `ReportedAlarm` 에 | 메인 + Pulse | — |

## 4. 이웃

- B20(로봇 알람을 관제 `AlarmManager` 로 보고 · 콘솔 번역) — S2 와 같은 관리자를 만진다.
- TASK-206(브레이크 「풀었다 잡기」 건너뜀 경고 = Am.10 첫 적용 · 구현은 TASK-206).
- B40(관제 알람 띠 React 중복 키) — S4 때 함께.
