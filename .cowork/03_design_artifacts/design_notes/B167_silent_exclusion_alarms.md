# B167 남은 몫 — 관제가 로봇에게 일을 주지 않는 이유를 알람으로 (설계 초안)

| 항목 | 내용 |
|------|------|
| 상태 | #538 — D1 `245c3992` · D2 `d58a3914` · D3 `d5b92698` · D5 `4575ce15` · D4 하지 않음(이미 있음) · 콘솔 몫(차단 해제 버튼 · 사유 낱말 문구) = Lux · 입력 = Sage 보고서 2026-12-08 001(REQ-174 표) |
| 원칙 | P16 무언정지 금지(`domain_principles.md`) — 의도되지 않은 멈춤 · 이상동작 = 알람 · 처리는 등급 |
| 원인 고침 | `80ba1e6c`(차단기 카운터가 상태 보고의 완료를 듣는다) · 재현 = Pulse #536 `storages/drill-536/` |

## 1. 문제: 어느 공통 정책의 사례인가

관제가 로봇을 배정 후보에서 빼는 이유는 여럿이다. 그중 일부는 알람이 있고 일부는 없다.

- 알람 있음: 계약 버전(`robot_contract_unsupported`) · 시계(`robot_clock_off`) · 짐 감지 불일치(`robot_payload_mismatch`) · 경로 없음(`fleet_route_unavailable`) · 쉬는 로봇 뒤 막힘(`fleet_order_behind_idle`) · 작업 거절(`fleet_dispatch_refused`) · PIO 없음(`fleet_robot_pio_missing`).
- 알람 없음: ① 차단기(`RobotInput.tripped` · 실패 셋) ② 관제가 쥔 자기 이동(`holds_own_move` — 대기 노드 · 주차 · 재합류 이동이 남은 동안 지정 작업이 기다림).
- #535 에 「알람 없음」으로 센 레이아웃 불일치(`Unready::Layout`)는 **이미 덮여 있다** — 같은 조건(인계를 마치고 레이아웃 칸을 보고한 로봇)에서 배포 기한(`take_limit_s` 기본 120 s) 뒤 `robot_layout_not_taken`(Warning · `runtime.rs` `send_layouts`)이 선다. Sage 표도 이 줄을 놓쳤다.

그래서 이것은 차단기 한 건의 땜질이 아니라 **공통 정책 한 문장**의 사례다.

> **관제가 로봇에게 일을 주지 않는 모든 이유는, 사유 코드를 단 알람으로 보인다.** 원인 알람이 이미 있으면 그 알람이 답이다(겹쳐 띄우지 않는다). 의도된 대기(사용 해제 · 충전 · DAG 선행 · 예외 대기)에는 일률적인 시간 알람을 붙이지 않는다 — 그 절차의 기한은 그 절차의 감시가 맡는다(Sage 001 설계 입력 4).

## 2. 조각

| # | 무엇 | 자리 | 비고 |
|---|------|------|------|
| D1 | **차단기 알람** — 로봇이 차단되면 그 로봇에 서 있는 알람 `robot_circuit_breaker_tripped`(Warning · 실패 수 · 마지막 실패 사유 · 풀 길). 카운터가 0 이 되면 내림 | `runtime.rs` 틱 입력(`tripped` 판정 자리) → `FleetCore::stand_robot_alarm` | 지금은 로그도 없다 |
| D2 | **사람이 푸는 입구** — `POST /robots/{id}/breaker/reset`(관제 REST · 인증 · `act_record` 로 누가 풀었는지 기록 · `ServerCommand` → `reset_breaker`) + 콘솔 로봇 팝업의 「차단 해제」(Lux) | `serve.rs` · `wire.rs` · `openapi` · 생성물 | 모양 = `/robots/{id}/payload` 와 같다. 역할 = 짐 정리와 같은 권한 |
| D3 | **사람의 비상정지는 로봇의 실패가 아니다** — 로봇이 비상정지로 끝낸 작업은 차단기 카운트에서 뺀다(관제발 비상정지는 이미 `FLEET_ENDINGS` 로 뺀다 · 로봇쪽 버튼은 지금 `path_dropped` 등으로 세어진다) | `session.rs` | 조사 먼저: 로봇이 비상정지로 끝낼 때 보내는 오류 코드 · 상태 보고의 비상정지 칸으로 가를 수 있는가 |
| ~~D4~~ | ~~레이아웃 불일치 알람~~ — **하지 않음**: `robot_layout_not_taken` 이 이미 덮는다(위 §1) | — | — |
| D5 | **지정 작업이 막힌 이유를 보이기** — 새 알람이 아니라 이미 있는 장치(콘솔 로봇 상세의 `IntakeLive.refused`)를 넓힌다: `circuit_breaker` · `fleet_move:park|wait|rejoin`. 배정 제외와 표시가 같은 값을 쓴다(`FleetCore::own_move_of` 를 `holds_own_move` 도 쓴다). 이동이 멈춰 오래 막히는 경우는 `robot_drive_stalled` 가 이미 맡는다 | `fleet_core.rs` · `wire.rs` `with_fleet_holds` · `serve.rs` | Sage 001 설계 입력 1 · 4 |

## 3. 시험

조각마다 빨간 시험 먼저.

- D1 · D2 · D3 = `session.rs` 단위 + 관제 통합(`servers/fleet/tests/` · 실패 셋 → 알람 서 있음 → 입구 → 알람 내림 · 지정 작업 배정).
- D4 = `readiness` · `fleet_core` 단위.
- D5 = 지정 작업이 한도 전에는 조용하고, 한도 뒤에 이유와 함께 알람이 서고, 풀리면 내리는지.
- 실제 스택 = Pulse 의 B167 확인 드릴(비상정지 다섯 번)에 「차단 해제 입구」 장면을 더한다.

## 4. 열린 것

- D3 의 가름 근거(로봇이 보내는 비상정지 표지) — 확정 #538 · #539: 관제는 `emergency_stop` 끝남을 누가 끝냈든 세지 않음(`97c06c9b`) · 로봇은 경로가 사라지는 동안 비상정지가 한 번이라도 섰으면 `EMERGENCY_STOP` 으로 알림(Pulse `88331894` · merge `1701a44d`).
- **남는 빈틈(#542 메인 판단 · 고치지 않음)**: 설비 작업(핸드셰이크 · 충전) 중에 로봇 비상정지가 걸리면 끝남 사유는 그대로 `handshake` · `charge_stopped` 이고, 관제가 그 코드로 짐 위치 · 충전을 처리한다. 무선이 멎은 사이라 관제가 늦게 들으면 상태 칸으로도 못 가려 차단기에 센다. 두지 않고 고치려면 끝남에 「비상정지 아래」 칸을 더하는 계약 변경이 필요하다. 지금 두는 이유 = 차단기에는 D1 알람 · D2 해제 입구가 있어 무언정지가 아니고, 무선 멎음 · 설비 작업 · 비상정지 셋이 겹쳐야 나온다. 다시 여는 조건 = 현장 · 판에서 이 장면으로 차단기가 서는 일이 보일 때.
- D5 의 이유 목록 — REQ-174 표를 받아 보충.
- 콘솔 몫(D2 버튼 · 알람 문구) = Lux · 계약 커밋 때 문구를 함께 넣는다(작은 몫은 쪼개지 않는다 · `tooling_environment_guide.md` §6).
